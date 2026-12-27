//! Clean-room PE Import Directory (.idata) resolution and pluggable ExportProvider.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.4:
//! "The .idata Section".

use crate::error::ImportError;
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_IMPORT};
use crate::plan::{ImportBinding, VirtualAddress};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use carrick_wire::{laid_out, record, wrong, Cursor};
use core::fmt;

record! {
    /// On-disk `IMAGE_IMPORT_DESCRIPTOR` (20 bytes).
    struct RawImportDescriptor {
        original_first_thunk: u32,
        time_date_stamp: u32,
        forwarder_chain: u32,
        name_rva: u32,
        first_thunk: u32,
    }
    /// On-disk `IMAGE_DELAYLOAD_DESCRIPTOR` (32 bytes).
    struct RawDelayLoadDescriptor {
        attributes: u32,
        dll_name_rva: u32,
        module_handle_rva: u32,
        iat_rva: u32,
        int_rva: u32,
        bound_iat_rva: u32,
        unload_iat_rva: u32,
        time_date_stamp: u32,
    }
}
const _: () = {
    laid_out(size_of::<RawImportDescriptor>() == 20);
    laid_out(size_of::<RawDelayLoadDescriptor>() == 32);
};

/// Maximum length in bytes of an imported DLL or symbol name (excluding NUL).
/// This limit is our own choice.
pub const MAX_IMPORT_NAME_LEN: usize = 1024;

/// Maximum number of import entries accepted from an import directory.
/// This limit is our own choice.
pub const MAX_IMPORTS: usize = 4096;

/// Symbol to import: either a named function or an ordinal number.
///
/// Microsoft PE and COFF Specification (Rev 11.0) Section 6.4: Import Lookup Table.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImportSymbol {
    /// Import by function name (e.g. "WriteFile").
    Named(String),
    /// Import by ordinal (bottom 16 bits of thunk entry when bit 63 is set).
    Ordinal(u16),
}

/// Borrowed form of [`ImportSymbol`], used when imports are resolved as they are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSymbolRef<'a> {
    /// Import by function name slice from the PE image.
    Named(&'a str),
    /// Import by ordinal.
    Ordinal(u16),
}

impl ImportSymbolRef<'_> {
    /// Converts into an owned [`ImportSymbol`].
    pub fn to_owned(self) -> ImportSymbol {
        match self {
            ImportSymbolRef::Named(name) => ImportSymbol::Named(String::from(name)),
            ImportSymbolRef::Ordinal(ord) => ImportSymbol::Ordinal(ord),
        }
    }
}

impl fmt::Display for ImportSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportSymbol::Named(name) => write!(f, "{name}"),
            ImportSymbol::Ordinal(ord) => write!(f, "#{ord}"),
        }
    }
}

/// Pluggable provider that resolves DLL exports into virtual addresses.
pub trait ExportProvider {
    /// Resolves an exported symbol or ordinal from the specified DLL.
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError>;
}

/// A stub / mock export provider for host testing.
#[derive(Debug, Clone, Default)]
pub struct StubExportProvider {
    /// Map of `(dll_lower, symbol)` to virtual address.
    entries: BTreeMap<(String, ImportSymbol), VirtualAddress>,
    /// Optional synthetic base address generator for automatic mock resolution.
    synthetic_base: Option<u64>,
}

impl StubExportProvider {
    /// Creates an empty stub export provider.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            synthetic_base: None,
        }
    }

    /// Creates a stub provider that automatically synthesizes sequential addresses
    /// starting at `base` for any un-registered symbol.
    pub fn with_synthetic_fallback(base: u64) -> Self {
        Self {
            entries: BTreeMap::new(),
            synthetic_base: Some(base),
        }
    }

    /// Registers a named function export.
    pub fn add_symbol(&mut self, dll: &str, symbol: &str, va: VirtualAddress) {
        self.entries.insert(
            (dll.to_ascii_lowercase(), ImportSymbol::Named(symbol.into())),
            va,
        );
    }

    /// Registers an ordinal export.
    pub fn add_ordinal(&mut self, dll: &str, ordinal: u16, va: VirtualAddress) {
        self.entries.insert(
            (dll.to_ascii_lowercase(), ImportSymbol::Ordinal(ordinal)),
            va,
        );
    }
}

impl ExportProvider for StubExportProvider {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let found = self.entries.iter().find(|((k_dll, k_sym), _)| {
            k_dll.eq_ignore_ascii_case(dll)
                && match (k_sym, symbol) {
                    (ImportSymbol::Named(a), ImportSymbolRef::Named(b)) => a == b,
                    (ImportSymbol::Ordinal(a), ImportSymbolRef::Ordinal(b)) => *a == b,
                    _ => false,
                }
        });
        if let Some((_, &va)) = found {
            return Ok(va);
        }

        if let Some(base) = self.synthetic_base {
            // Hash the dll and symbol to produce a deterministic synthetic address
            let mut h = base;
            for b in dll.bytes() {
                h = h.wrapping_mul(31).wrapping_add(b as u64);
            }
            match symbol {
                ImportSymbolRef::Named(name) => {
                    for b in name.bytes() {
                        h = h.wrapping_mul(31).wrapping_add(b as u64);
                    }
                }
                ImportSymbolRef::Ordinal(ord) => {
                    h = h.wrapping_mul(31).wrapping_add(ord as u64);
                }
            }
            // Align to 16 bytes
            let synthetic_va = VirtualAddress::new((h & 0x7FFF_FFFF_FFF0) | 0x1000);
            return Ok(synthetic_va);
        }

        match symbol {
            ImportSymbolRef::Named(name) => Err(ImportError::SymbolNotFound {
                dll: dll.into(),
                symbol: name.into(),
            }),
            ImportSymbolRef::Ordinal(ord) => Err(ImportError::OrdinalNotFound {
                dll: dll.into(),
                ordinal: ord,
            }),
        }
    }
}

/// The import mechanism type: standard import or delay-loaded import.
///
/// Conforms to Microsoft PE and COFF Specification (Rev 11.0) Sections 6.4 (.idata)
/// and 6.6 (Delay-Load Directory Table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ImportKind {
    /// Standard dynamic link import from .idata (IMAGE_DIRECTORY_ENTRY_IMPORT).
    Standard,
    /// Delay-loaded dynamic link import from .didat (IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT).
    DelayLoad,
}

impl fmt::Display for ImportKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportKind::Standard => write!(f, "standard"),
            ImportKind::DelayLoad => write!(f, "delay-load"),
        }
    }
}

/// A parsed import entry without symbol resolution.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawImport {
    /// Name of the target DLL or API set (e.g. "KERNEL32.dll" or "api-ms-win-core-synch-l1-2-0.dll").
    pub dll_name: String,
    /// Imported function name or ordinal.
    pub symbol: ImportSymbol,
    /// Import mechanism: standard or delay-load.
    pub kind: ImportKind,
    /// Optional ordinal hint from IMAGE_IMPORT_BY_NAME if imported by name.
    pub hint: Option<u16>,
    /// RVA in the IAT where the address will be loaded.
    pub iat_rva: u32,
}

/// Reads a NUL-terminated UTF-8 string slice from `file_bytes` starting at `offset`,
/// bounded by [`MAX_IMPORT_NAME_LEN`].
fn read_bounded_name(
    file_bytes: &[u8],
    offset: usize,
    on_invalid: impl FnOnce() -> ImportError,
) -> Result<&str, ImportError> {
    let Some(remaining) = file_bytes.get(offset..) else {
        return Err(on_invalid());
    };
    let longest = remaining.len().min(MAX_IMPORT_NAME_LEN.saturating_add(1));
    let text = remaining.get(..longest).unwrap_or(remaining);
    let Some(text) = Cursor::new(text).text() else {
        if remaining.len() > MAX_IMPORT_NAME_LEN {
            return Err(ImportError::NameTooLong {
                offset,
                limit: MAX_IMPORT_NAME_LEN,
            });
        }
        return Err(on_invalid());
    };
    text.to_str().map_err(|_| on_invalid())
}

/// The next function in a list that begins at `rva`, or `None` at the zero that ends it.
fn next_thunk(list: &mut Cursor<'_>, rva: u32) -> Result<Option<u64>, ImportError> {
    match list.take::<u64>() {
        Some(0) => Ok(None),
        None if wrong!(AnImportWithoutAnEnd) => Ok(None),
        None => Err(ImportError::NoEnd { rva }),
        more => Ok(more),
    }
}

/// Visits standard imports in `.idata` as they are read, with a limit on name length and count.
fn visit_import_directory<'a, F>(
    headers: &PeHeaders,
    file_bytes: &'a [u8],
    mut on_import: F,
) -> Result<(), ImportError>
where
    F: FnMut(&'a str, ImportSymbolRef<'a>, Option<u16>, u32) -> Result<(), ImportError>,
{
    let import_dir = match headers.data_directory(IMAGE_DIRECTORY_ENTRY_IMPORT) {
        Some(d) if d.is_present() && d.size > 0 => d,
        _ => return Ok(()),
    };

    let dir_rva = import_dir.virtual_address;
    let dir_size = import_dir.size as usize;

    let dir_offset = headers
        .rva_to_file_offset(dir_rva, file_bytes.len())
        .map_err(|_| ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: import_dir.size,
        })?;

    if dir_offset
        .checked_add(dir_size)
        .is_none_or(|end| end > file_bytes.len())
    {
        return Err(ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: import_dir.size,
        });
    }

    let mut desc_cursor =
        Cursor::starting(file_bytes, dir_offset).ok_or(ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: import_dir.size,
        })?;
    let mut desc_offset = dir_offset;
    let mut import_count = 0usize;

    // Loop through IMAGE_IMPORT_DESCRIPTOR entries (20 bytes each)
    loop {
        let desc: RawImportDescriptor =
            desc_cursor
                .take()
                .ok_or(ImportError::DescriptorOutOfBounds {
                    offset: desc_offset,
                })?;

        // An all-zero entry marks the end of the Import Directory Table
        if desc.original_first_thunk == 0
            && desc.time_date_stamp == 0
            && desc.forwarder_chain == 0
            && desc.name_rva == 0
            && desc.first_thunk == 0
        {
            break;
        }

        let original_first_thunk = desc.original_first_thunk;
        let name_rva = desc.name_rva;
        let first_thunk = desc.first_thunk;

        if name_rva == 0 && original_first_thunk == 0 && first_thunk == 0 {
            break;
        }

        // Validate that DLL Name RVA points into a mapped section
        if headers.find_section_by_rva(name_rva).is_none() {
            return Err(ImportError::UnmappedDllNameRva(name_rva));
        }

        let dll_name_offset = headers
            .rva_to_file_offset(name_rva, file_bytes.len())
            .map_err(|_| ImportError::UnmappedDllNameRva(name_rva))?;

        let dll_name = read_bounded_name(file_bytes, dll_name_offset, || {
            ImportError::InvalidDllName(dll_name_offset)
        })?;

        // Use OriginalFirstThunk (ILT) if non-zero, otherwise FirstThunk (IAT)
        let thunk_rva = if original_first_thunk != 0 {
            original_first_thunk
        } else {
            first_thunk
        };

        if headers.find_section_by_rva(thunk_rva).is_none() {
            return Err(ImportError::UnmappedThunkRva(thunk_rva));
        }

        let thunk_offset = headers
            .rva_to_file_offset(thunk_rva, file_bytes.len())
            .map_err(|_| ImportError::UnmappedThunkRva(thunk_rva))?;

        let mut thunk_cursor = Cursor::starting(file_bytes, thunk_offset)
            .ok_or(ImportError::UnmappedThunkRva(thunk_rva))?;
        let mut entry_index = 0u32;

        while let Some(thunk_entry) = next_thunk(&mut thunk_cursor, thunk_rva)? {
            import_count = import_count.saturating_add(1);
            if import_count > MAX_IMPORTS {
                return Err(ImportError::TooManyImports { limit: MAX_IMPORTS });
            }

            let (symbol, hint) = if (thunk_entry & 0x8000_0000_0000_0000) != 0 {
                // Bit 63 is set: import by ordinal
                let ordinal = (thunk_entry & 0xFFFF) as u16;
                (ImportSymbolRef::Ordinal(ordinal), None)
            } else {
                // Bit 63 is clear: import by name (RVA points to IMAGE_IMPORT_BY_NAME)
                let ibn_rva = (thunk_entry & 0x7FFF_FFFF) as u32;

                // Validate that ibn_rva points inside a mapped section
                if headers.find_section_by_rva(ibn_rva).is_none() {
                    return Err(ImportError::UnmappedImportByNameRva(ibn_rva));
                }

                let ibn_offset = headers
                    .rva_to_file_offset(ibn_rva, file_bytes.len())
                    .map_err(|_| ImportError::UnmappedImportByNameRva(ibn_rva))?;

                // IMAGE_IMPORT_BY_NAME: 2 bytes hint + ASCII name null-terminated
                let mut ibn_cursor = Cursor::starting(file_bytes, ibn_offset)
                    .ok_or(ImportError::UnmappedImportByNameRva(ibn_rva))?;
                let parsed_hint: u16 = ibn_cursor
                    .take()
                    .ok_or(ImportError::UnmappedImportByNameRva(ibn_rva))?;

                let sym_name = read_bounded_name(file_bytes, ibn_offset.saturating_add(2), || {
                    ImportError::UnmappedImportByNameRva(ibn_rva)
                })?;
                (ImportSymbolRef::Named(sym_name), Some(parsed_hint))
            };

            let iat_rva = first_thunk
                .checked_add(
                    entry_index
                        .checked_mul(8)
                        .ok_or(ImportError::UnmappedThunkRva(first_thunk))?,
                )
                .ok_or(ImportError::UnmappedThunkRva(first_thunk))?;

            on_import(dll_name, symbol, hint, iat_rva)?;

            entry_index = entry_index.saturating_add(1);
        }

        desc_offset = desc_offset.saturating_add(size_of::<RawImportDescriptor>());
    }

    Ok(())
}

/// Parses the standard import directory (.idata) without resolving symbols.
///
/// Conforms to Microsoft PE and COFF Specification (Rev 11.0) Section 6.4: The .idata Section.
pub fn parse_import_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Vec<RawImport>, ImportError> {
    let mut imports = Vec::new();
    visit_import_directory(headers, file_bytes, |dll_name, symbol, hint, iat_rva| {
        imports.push(RawImport {
            dll_name: String::from(dll_name),
            symbol: symbol.to_owned(),
            kind: ImportKind::Standard,
            hint,
            iat_rva,
        });
        Ok(())
    })?;
    Ok(imports)
}

/// Parses the delay-load import directory (.didat) without resolving symbols.
///
/// Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.6:
/// "The Delay-Load Directory Table (Image Only)".
pub fn parse_delay_import_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Vec<RawImport>, ImportError> {
    use crate::headers::IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT;

    let delay_dir = match headers.data_directory(IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT) {
        Some(d) if d.is_present() && d.size > 0 => d,
        _ => return Ok(Vec::new()),
    };

    let dir_rva = delay_dir.virtual_address;
    let dir_size = delay_dir.size as usize;

    let dir_offset = headers
        .rva_to_file_offset(dir_rva, file_bytes.len())
        .map_err(|_| ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: delay_dir.size,
        })?;

    if dir_offset
        .checked_add(dir_size)
        .is_none_or(|end| end > file_bytes.len())
    {
        return Err(ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: delay_dir.size,
        });
    }

    let mut imports = Vec::new();
    let mut desc_cursor =
        Cursor::starting(file_bytes, dir_offset).ok_or(ImportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: delay_dir.size,
        })?;

    // Loop through IMAGE_DELAYLOAD_DESCRIPTOR entries (32 bytes each)
    loop {
        let offset = file_bytes.len().saturating_sub(desc_cursor.rest().len());
        let Some(desc) = desc_cursor.take::<RawDelayLoadDescriptor>() else {
            return Err(ImportError::DescriptorOutOfBounds { offset });
        };
        // Terminated by an all-zero descriptor
        if desc.attributes == 0
            && desc.dll_name_rva == 0
            && desc.module_handle_rva == 0
            && desc.iat_rva == 0
            && desc.int_rva == 0
            && desc.bound_iat_rva == 0
            && desc.unload_iat_rva == 0
            && desc.time_date_stamp == 0
        {
            break;
        }

        let dll_name_rva = desc.dll_name_rva;
        let iat_rva_base = desc.iat_rva;
        let int_rva = desc.int_rva;

        // Without the list of names nobody knows what to look up. The addresses lead only to the code that does so at the first call.
        if (dll_name_rva == 0 || iat_rva_base == 0 || int_rva == 0) && !wrong!(ADelayedImportInPart)
        {
            return Err(ImportError::DelayedInPart { offset });
        }

        // Validate DLL Name RVA
        if headers.find_section_by_rva(dll_name_rva).is_none() {
            return Err(ImportError::UnmappedDllNameRva(dll_name_rva));
        }

        let dll_name_offset = headers
            .rva_to_file_offset(dll_name_rva, file_bytes.len())
            .map_err(|_| ImportError::UnmappedDllNameRva(dll_name_rva))?;

        let dll_name = read_bounded_name(file_bytes, dll_name_offset, || {
            ImportError::InvalidDllName(dll_name_offset)
        })?;

        let thunk_rva = int_rva;
        if headers.find_section_by_rva(thunk_rva).is_none() {
            return Err(ImportError::UnmappedThunkRva(thunk_rva));
        }

        let thunk_offset = headers
            .rva_to_file_offset(thunk_rva, file_bytes.len())
            .map_err(|_| ImportError::UnmappedThunkRva(thunk_rva))?;

        let mut thunk_cursor = Cursor::starting(file_bytes, thunk_offset)
            .ok_or(ImportError::UnmappedThunkRva(thunk_rva))?;
        let mut entry_index = 0u32;

        while let Some(thunk_entry) = next_thunk(&mut thunk_cursor, thunk_rva)? {
            if imports.len() >= MAX_IMPORTS {
                return Err(ImportError::TooManyImports { limit: MAX_IMPORTS });
            }

            let (symbol, hint) = if (thunk_entry & 0x8000_0000_0000_0000) != 0 {
                let ordinal = (thunk_entry & 0xFFFF) as u16;
                (ImportSymbol::Ordinal(ordinal), None)
            } else {
                let ibn_rva = (thunk_entry & 0x7FFF_FFFF) as u32;

                if headers.find_section_by_rva(ibn_rva).is_none() {
                    return Err(ImportError::UnmappedImportByNameRva(ibn_rva));
                }

                let ibn_offset = headers
                    .rva_to_file_offset(ibn_rva, file_bytes.len())
                    .map_err(|_| ImportError::UnmappedImportByNameRva(ibn_rva))?;

                let mut ibn_cursor = Cursor::starting(file_bytes, ibn_offset)
                    .ok_or(ImportError::UnmappedImportByNameRva(ibn_rva))?;
                let parsed_hint: u16 = ibn_cursor
                    .take()
                    .ok_or(ImportError::UnmappedImportByNameRva(ibn_rva))?;

                let sym_name = read_bounded_name(file_bytes, ibn_offset.saturating_add(2), || {
                    ImportError::UnmappedImportByNameRva(ibn_rva)
                })?;
                (
                    ImportSymbol::Named(String::from(sym_name)),
                    Some(parsed_hint),
                )
            };

            let iat_rva = entry_index
                .checked_mul(8)
                .and_then(|behind| iat_rva_base.checked_add(behind))
                .ok_or(ImportError::UnmappedThunkRva(iat_rva_base))?;

            imports.push(RawImport {
                dll_name: String::from(dll_name),
                symbol,
                kind: ImportKind::DelayLoad,
                hint,
                iat_rva,
            });

            entry_index = entry_index.saturating_add(1);
        }
    }

    Ok(imports)
}

/// Parses both standard and delay-load imports from the PE file.
pub fn parse_all_imports(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Vec<RawImport>, ImportError> {
    let mut all = parse_import_directory(headers, file_bytes)?;
    let mut delay = parse_delay_import_directory(headers, file_bytes)?;
    all.append(&mut delay);
    Ok(all)
}

/// Resolves imports as they are read, with a limit.
///
/// Conforms to Microsoft PE and COFF Specification (Rev 11.0) Section 6.4: The .idata Section.
pub fn parse_and_resolve_imports<P: ExportProvider>(
    headers: &PeHeaders,
    file_bytes: &[u8],
    actual_base: VirtualAddress,
    provider: &P,
) -> Result<Vec<ImportBinding>, ImportError> {
    let mut bindings = Vec::new();
    visit_import_directory(headers, file_bytes, |dll_name, symbol, _hint, iat_rva| {
        let resolved_va = provider.resolve(dll_name, symbol)?;
        let iat_va = actual_base
            .checked_add(iat_rva as u64)
            .ok_or(ImportError::UnmappedThunkRva(iat_rva))?;

        bindings.push(ImportBinding {
            iat_rva,
            iat_va,
            resolved_va,
        });
        Ok(())
    })?;
    Ok(bindings)
}

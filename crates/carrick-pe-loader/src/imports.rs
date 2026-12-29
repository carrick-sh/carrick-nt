//! Clean-room PE Import Directory (.idata) resolution and pluggable ExportProvider.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.4:
//! "The .idata Section".

use crate::error::ImportError;
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, IMAGE_DIRECTORY_ENTRY_IMPORT};
use crate::plan::{ImportBinding, VirtualAddress};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use carrick_nt_abi::{Bytes, Image, NoText, Part, Rva};
use carrick_wire::{laid_out, record, wrong};
use core::fmt;

record! {
    /// On-disk `IMAGE_IMPORT_DESCRIPTOR` (20 bytes).
    struct RawImportDescriptor {
        original_first_thunk: Rva,
        time_date_stamp: u32,
        forwarder_chain: u32,
        name_rva: Rva,
        first_thunk: Rva,
    }
    /// On-disk `IMAGE_DELAYLOAD_DESCRIPTOR` (32 bytes).
    struct RawDelayLoadDescriptor {
        attributes: u32,
        dll_name_rva: Rva,
        module_handle_rva: Rva,
        iat_rva: Rva,
        int_rva: Rva,
        bound_iat_rva: Rva,
        unload_iat_rva: Rva,
        time_date_stamp: u32,
    }
}
impl RawDelayLoadDescriptor {
    const NONE: RawDelayLoadDescriptor = RawDelayLoadDescriptor {
        attributes: 0,
        dll_name_rva: Rva(0),
        module_handle_rva: Rva(0),
        iat_rva: Rva(0),
        int_rva: Rva(0),
        bound_iat_rva: Rva(0),
        unload_iat_rva: Rva(0),
        time_date_stamp: 0,
    };
}
const _: () = {
    laid_out(size_of::<RawImportDescriptor>() == 20);
    laid_out(size_of::<RawDelayLoadDescriptor>() == 32);
};

/// Maximum length in bytes of an imported DLL or symbol name (excluding NUL).
/// This limit is our own choice.
pub const MAX_IMPORT_NAME_LEN: usize = 1024;

/// Maximum number of import entries accepted from an import directory. Each library counts as one too.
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
    pub iat_rva: Rva,
}

/// Reads the program's tables of imports.
struct Tables<'a> {
    parts: &'a [Part<'a>],
    image: Image<'a>,
    /// Bare: how many libraries and functions have come so far. Several libraries may share one list, and then each counts.
    so_far: usize,
}
/// What is known of a function that a program imports, and where its address goes.
struct Function<'a> {
    symbol: ImportSymbolRef<'a>,
    hint: Option<u16>,
    iat_rva: Rva,
}
impl<'a> Tables<'a> {
    /// A table or a list. It may go on in the next section, if that lies right behind.
    fn list(&self, at: Rva) -> Option<Bytes<'a>> {
        if wrong!(AListEndsWithItsSection) {
            return Part::find(self.parts, at);
        }
        self.image.at(at)
    }
    /// The table that this directory leads to, if there is one.
    fn directory(
        &self,
        headers: &PeHeaders,
        entry: usize,
    ) -> Result<Option<(Rva, Bytes<'a>)>, ImportError> {
        // Windows doesn't look at the size of the first of the two (`image_rules.json`).
        let size_matters = entry != IMAGE_DIRECTORY_ENTRY_IMPORT || wrong!(NoSizeIsNoImports);
        let its = headers.data_directory(entry);
        let its =
            its.filter(|its| its.virtual_address != Rva(0) && !(size_matters && its.size == 0));
        let Some(its) = its else {
            return Ok(None);
        };
        let (rva, size) = (its.virtual_address, its.size);
        let table = self.list(rva);
        let table = table.ok_or(ImportError::DirectoryOutOfBounds { rva, size })?;
        Ok(Some((rva, table)))
    }
    /// A name of at most [`MAX_IMPORT_NAME_LEN`] bytes.
    fn name(its: Bytes<'a>, rva: Rva, invalid: ImportError) -> Result<&'a str, ImportError> {
        let limit = MAX_IMPORT_NAME_LEN;
        let text = its.text(limit).map_err(|why| match why {
            NoText::IsTooLong => ImportError::NameTooLong { rva, limit },
            NoText::HasNoEnd => invalid.clone(),
        })?;
        core::str::from_utf8(text).map_err(|_| invalid)
    }
    fn one_more(&mut self) -> Result<(), ImportError> {
        self.so_far = self.so_far.saturating_add(1);
        if self.so_far > MAX_IMPORTS {
            return Err(ImportError::TooManyImports { limit: MAX_IMPORTS });
        }
        Ok(())
    }
    fn library(&mut self, rva: Rva) -> Result<&'a str, ImportError> {
        if !wrong!(OnlyFunctionsCount) {
            self.one_more()?
        }
        let its = self.image.at(rva);
        let its = its.ok_or(ImportError::UnmappedDllNameRva(rva))?;
        Self::name(its, rva, ImportError::InvalidDllName(rva))
    }
    /// The functions in the list at `list`, up to the zero that ends it. The first address goes to `addresses`, and the others follow.
    fn functions(
        &mut self,
        list: Rva,
        addresses: Rva,
        mut on_function: impl FnMut(Function<'a>) -> Result<(), ImportError>,
    ) -> Result<(), ImportError> {
        let mut thunks = self.list(list);
        let thunks = thunks.as_mut().ok_or(ImportError::UnmappedThunkRva(list))?;
        let mut to = Some(addresses);
        loop {
            let thunk = match thunks.take::<u64>() {
                Some(0) => return Ok(()),
                Some(thunk) => thunk,
                None if wrong!(AnImportWithoutAnEnd) => return Ok(()),
                None => return Err(ImportError::NoEnd { rva: list }),
            };
            self.one_more()?;
            let iat_rva = to.ok_or(ImportError::UnmappedThunkRva(addresses))?;
            // Bit 63 says that it has a number, in the lowest 16 bits. Otherwise the lowest 31 say where its name is.
            let (symbol, hint) = if thunk >> 63 != 0 {
                (ImportSymbolRef::Ordinal((thunk & 0xFFFF) as u16), None)
            } else {
                let at = Rva((thunk & 0x7FFF_FFFF) as u32);
                let lost = ImportError::UnmappedImportByNameRva(at);
                // IMAGE_IMPORT_BY_NAME: two bytes of hint, and then the name.
                let mut its = self.image.at(at).ok_or(lost.clone())?;
                let hint: u16 = its.take().ok_or(lost.clone())?;
                let name = Self::name(its, at, lost)?;
                (ImportSymbolRef::Named(name), Some(hint))
            };
            on_function(Function {
                symbol,
                hint,
                iat_rva,
            })?;
            to = iat_rva.behind(8);
        }
    }
}

/// Visits standard imports in `.idata` as they are read, with a limit on name length and count. Each library comes once without a function, and then
/// with each of them.
fn visit_import_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
    mut on_import: impl FnMut(&str, Option<Function<'_>>) -> Result<(), ImportError>,
) -> Result<(), ImportError> {
    let parts = headers.parts(file_bytes);
    let mut tables = Tables {
        parts: &parts,
        image: Image::in_file(&parts),
        so_far: 0,
    };
    let Some((rva, mut table)) = tables.directory(headers, IMAGE_DIRECTORY_ENTRY_IMPORT)? else {
        return Ok(());
    };
    loop {
        let desc: RawImportDescriptor = table
            .take()
            .ok_or(ImportError::DescriptorOutOfBounds { rva })?;
        let RawImportDescriptor {
            original_first_thunk: names,
            name_rva,
            first_thunk: addresses,
            ..
        } = desc;
        // An all-zero entry marks the end of the Import Directory Table.
        if [names, name_rva, addresses] == [Rva(0); 3] {
            return Ok(());
        }
        let library = tables.library(name_rva)?;
        // The list of names may be missing. Then the addresses' own places have them, until somebody writes there.
        let list = if names == Rva(0) { addresses } else { names };
        on_import(library, None)?;
        tables.functions(list, addresses, |function| {
            on_import(library, Some(function))
        })?;
    }
}

/// Parses the standard import directory (.idata) without resolving symbols.
///
/// Conforms to Microsoft PE and COFF Specification (Rev 11.0) Section 6.4: The .idata Section.
pub fn parse_import_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Vec<RawImport>, ImportError> {
    let mut imports = Vec::new();
    visit_import_directory(headers, file_bytes, |dll_name, function| {
        let Some(function) = function else {
            return Ok(());
        };
        imports.push(RawImport {
            dll_name: String::from(dll_name),
            symbol: function.symbol.to_owned(),
            kind: ImportKind::Standard,
            hint: function.hint,
            iat_rva: function.iat_rva,
        });
        Ok(())
    })?;
    Ok(imports)
}

/// A library that a file names in its list of imports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedLibrary {
    /// As it stands in the file.
    pub name: String,
    /// The first function that the file wants from it. A file can name a library and want nothing.
    pub first: Option<ImportSymbol>,
}
/// Each library that a file names, in the order of its list, and how many libraries and functions there are together. One that it names twice is there twice.
///
/// Bare: a count.
pub fn parse_named_libraries(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<(Vec<NamedLibrary>, usize), ImportError> {
    let mut all: Vec<NamedLibrary> = Vec::new();
    let mut count = 0usize;
    visit_import_directory(headers, file_bytes, |name, function| {
        count = count.saturating_add(1);
        match (function, all.last_mut()) {
            (Some(function), Some(its)) => {
                its.first.get_or_insert_with(|| function.symbol.to_owned());
            }
            (_, _) => all.push(NamedLibrary {
                name: String::from(name),
                first: None,
            }),
        }
        Ok(())
    })?;
    Ok((all, count))
}

/// Parses the delay-load import directory (.didat) without resolving symbols.
///
/// Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.6:
/// "The Delay-Load Directory Table (Image Only)".
pub fn parse_delay_import_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Vec<RawImport>, ImportError> {
    let parts = headers.parts(file_bytes);
    let mut tables = Tables {
        parts: &parts,
        image: Image::in_file(&parts),
        so_far: 0,
    };
    let mut imports = Vec::new();
    let directory = tables.directory(headers, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT)?;
    let Some((rva, mut table)) = directory else {
        return Ok(imports);
    };
    loop {
        let desc: RawDelayLoadDescriptor = table
            .take()
            .ok_or(ImportError::DescriptorOutOfBounds { rva })?;
        // An all-zero entry marks the end.
        if desc == RawDelayLoadDescriptor::NONE {
            return Ok(imports);
        }
        let (library, addresses, names) = (desc.dll_name_rva, desc.iat_rva, desc.int_rva);
        // Without the list of names nobody knows what to look up. The addresses lead only to the code that does so at the first call.
        if [library, addresses, names].contains(&Rva(0)) && !wrong!(ADelayedImportInPart) {
            return Err(ImportError::DelayedInPart { rva });
        }
        let library = tables.library(library)?;
        tables.functions(names, addresses, |function| {
            imports.push(RawImport {
                dll_name: String::from(library),
                symbol: function.symbol.to_owned(),
                kind: ImportKind::DelayLoad,
                hint: function.hint,
                iat_rva: function.iat_rva,
            });
            Ok(())
        })?;
    }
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
    visit_import_directory(headers, file_bytes, |dll_name, function| {
        let Some(function) = function else {
            return Ok(());
        };
        let resolved_va = provider.resolve(dll_name, function.symbol)?;
        let iat_rva = function.iat_rva;
        let iat_va = actual_base
            .place(iat_rva)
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

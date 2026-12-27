//! Clean-room PE Export Directory (.edata) parsing and PeExportProvider.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.3:
//! "The .edata Section (Image Only)".

use crate::error::{ExportError, ImportError};
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_EXPORT};
use crate::imports::{ExportProvider, ImportSymbolRef};
use crate::plan::VirtualAddress;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use carrick_wire::{laid_out, record, wrong, Cursor};

record! {
    /// On-disk `IMAGE_EXPORT_DIRECTORY` (40 bytes).
    struct RawExportDirectory {
        characteristics: u32,
        time_date_stamp: u32,
        major_version: u16,
        minor_version: u16,
        name_rva: u32,
        ordinal_base: u32,
        num_functions: u32,
        num_names: u32,
        address_table_rva: u32,
        name_pointer_rva: u32,
        ordinal_table_rva: u32,
    }
}
const _: () = laid_out(size_of::<RawExportDirectory>() == 40);

/// Target of an export table entry: either a direct function RVA or a forwarder string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportTarget {
    /// Function RVA relative to module base.
    Rva(u32),
    /// Forwarder string pointing to another DLL and symbol (e.g. "NTDLL.RtlExitUserProcess").
    Forwarder(String),
}

/// A single exported symbol from a PE image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportEntry {
    /// Export ordinal number (`ordinal_base + index`).
    pub ordinal: u16,
    /// Destination: function RVA or forwarder string.
    pub target: ExportTarget,
}

/// Information parsed from a PE image's `IMAGE_EXPORT_DIRECTORY`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportDirectoryInfo {
    /// Internal ASCII DLL name recorded in the export header.
    pub dll_name: String,
    /// Starting ordinal number (typically 1).
    pub ordinal_base: u32,
    /// All exported functions, in the order of their numbers.
    pub exports: Vec<ExportEntry>,
    /// The number of the function with this name. A function can have several names, or none.
    pub names: BTreeMap<String, u16>,
}

impl ExportDirectoryInfo {
    /// Finds an export entry by its name. Microsoft's page about `GetProcAddress`: "The spelling and case" must be those of the library.
    pub fn find_by_name(&self, name: &str) -> Option<&ExportEntry> {
        self.find_by_ordinal(*self.names.get(name)?)
    }

    /// Finds an export entry by ordinal number.
    pub fn find_by_ordinal(&self, ordinal: u16) -> Option<&ExportEntry> {
        let at = self.exports.binary_search_by_key(&ordinal, |e| e.ordinal);
        self.exports.get(at.ok()?)
    }
}

/// Copies names out of the file, as long as all of them together are no longer than it is.
struct Names<'a> {
    file: &'a [u8],
    left: usize,
}
impl Names<'_> {
    fn copy(&mut self, offset: usize) -> Result<String, ExportError> {
        let text = Cursor::starting(self.file, offset)
            .and_then(|mut c| c.text())
            .ok_or(ExportError::InvalidString { offset })?;
        if !wrong!(NamesAreForNothing) {
            let left = self.left.checked_sub(text.to_bytes_with_nul().len());
            self.left = left.ok_or(ExportError::NamesTooLong {
                limit: self.file.len(),
            })?;
        }
        Ok(String::from_utf8_lossy(text.to_bytes()).into_owned())
    }
}

/// Parses the export directory table from a PE image.
///
/// Conforms to PE Specification Section 6.3: The .edata Section.
pub fn parse_export_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Option<ExportDirectoryInfo>, ExportError> {
    let export_dir = match headers.data_directory(IMAGE_DIRECTORY_ENTRY_EXPORT) {
        Some(d) if d.is_present() => d,
        _ => return Ok(None),
    };

    let dir_rva = export_dir.virtual_address;
    let dir_size = export_dir.size;

    let dir_offset = headers
        .rva_to_file_offset(dir_rva, file_bytes.len())
        .map_err(|_| ExportError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: dir_size,
        })?;

    // IMAGE_EXPORT_DIRECTORY is 40 bytes (0x28)
    let raw_export: RawExportDirectory = Cursor::starting(file_bytes, dir_offset)
        .and_then(|mut c| c.take())
        .ok_or(ExportError::HeaderOutOfBounds { offset: dir_offset })?;
    let name_rva = raw_export.name_rva;
    let ordinal_base = raw_export.ordinal_base;
    let num_functions = raw_export.num_functions;
    let num_names = raw_export.num_names;
    let address_table_rva = raw_export.address_table_rva;
    let name_pointer_rva = raw_export.name_pointer_rva;
    let ordinal_table_rva = raw_export.ordinal_table_rva;

    // Read DLL name
    let dll_name_offset = headers
        .rva_to_file_offset(name_rva, file_bytes.len())
        .map_err(|_| ExportError::UnmappedRva {
            rva: name_rva,
            context: "DLL Name",
        })?;
    let mut names = Names {
        file: file_bytes,
        left: file_bytes.len(),
    };
    let dll_name = names.copy(dll_name_offset)?;

    // Map Export Address Table (EAT)
    let eat_offset = headers
        .rva_to_file_offset(address_table_rva, file_bytes.len())
        .map_err(|_| ExportError::UnmappedRva {
            rva: address_table_rva,
            context: "Export Address Table",
        })?;
    let eat_bytes_len =
        (num_functions as usize)
            .checked_mul(4)
            .ok_or(ExportError::UnmappedRva {
                rva: address_table_rva,
                context: "Export Address Table size overflow",
            })?;
    let mut eat_cursor = Cursor::starting(file_bytes, eat_offset)
        .and_then(|mut c| c.bytes(eat_bytes_len))
        .map(Cursor::new)
        .ok_or(ExportError::UnmappedRva {
            rva: address_table_rva,
            context: "Export Address Table exceeds file",
        })?;

    // Map Name Pointer Table & Ordinal Table
    let mut named: Vec<(u16, String)> = Vec::new();
    if num_names > 0 {
        let npt_offset = headers
            .rva_to_file_offset(name_pointer_rva, file_bytes.len())
            .map_err(|_| ExportError::UnmappedRva {
                rva: name_pointer_rva,
                context: "Name Pointer Table",
            })?;
        let ot_offset = headers
            .rva_to_file_offset(ordinal_table_rva, file_bytes.len())
            .map_err(|_| ExportError::UnmappedRva {
                rva: ordinal_table_rva,
                context: "Ordinal Table",
            })?;

        let ends = |rva, context| ExportError::UnmappedRva { rva, context };
        let mut npt_cursor = Cursor::starting(file_bytes, npt_offset)
            .ok_or(ends(name_pointer_rva, "Name Pointer Table"))?;
        let mut ot_cursor = Cursor::starting(file_bytes, ot_offset)
            .ok_or(ends(ordinal_table_rva, "Ordinal Table"))?;
        for _ in 0..num_names {
            let str_rva: u32 = npt_cursor
                .take()
                .ok_or(ends(name_pointer_rva, "Name Pointer Table exceeds file"))?;
            let ord_idx: u16 = ot_cursor
                .take()
                .ok_or(ends(ordinal_table_rva, "Ordinal Table exceeds file"))?;
            let str_off = headers
                .rva_to_file_offset(str_rva, file_bytes.len())
                .map_err(|_| ends(str_rva, "Name"))?;
            named.push((ord_idx, names.copy(str_off)?));
        }
    }

    let mut exports = Vec::with_capacity(num_functions as usize);
    for idx in 0..num_functions as usize {
        let Some(func_rva) = eat_cursor.take::<u32>() else {
            break;
        };
        if func_rva == 0 {
            continue; // Empty export slot
        }

        // Whoever imports by number has 16 bits for it.
        let ordinal = u32::try_from(idx)
            .ok()
            .and_then(|idx| ordinal_base.checked_add(idx))
            .and_then(|number| u16::try_from(number).ok())
            .ok_or(ExportError::NumberTooLarge { base: ordinal_base })?;

        // Forwarder check: does func_rva lie inside the export directory?
        let target = if func_rva >= dir_rva && func_rva < dir_rva.saturating_add(dir_size) {
            // Forwarder string
            let fwd_off = headers
                .rva_to_file_offset(func_rva, file_bytes.len())
                .map_err(|_| ExportError::UnmappedRva {
                    rva: func_rva,
                    context: "Forwarder String",
                })?;
            ExportTarget::Forwarder(names.copy(fwd_off)?)
        } else {
            ExportTarget::Rva(func_rva)
        };

        exports.push(ExportEntry { ordinal, target });
    }

    let mut info = ExportDirectoryInfo {
        dll_name,
        ordinal_base,
        exports,
        names: BTreeMap::new(),
    };
    for (index, name) in named {
        let number = ordinal_base.checked_add(index.into());
        let number = number.and_then(|number| u16::try_from(number).ok());
        let Some(number) = number.filter(|number| info.find_by_ordinal(*number).is_some()) else {
            if wrong!(ANameForNothing) {
                continue;
            }
            return Err(ExportError::NameWithoutFunction { index });
        };
        if wrong!(AFunctionHasOneName) && info.names.values().any(|it| *it == number) {
            continue;
        }
        info.names.insert(name, number);
    }
    Ok(Some(info))
}

/// A real PE Export Provider that resolves symbols against registered in-memory PE images.
#[derive(Debug, Clone, Default)]
pub struct PeExportProvider {
    modules: BTreeMap<String, (VirtualAddress, ExportDirectoryInfo)>,
}

impl PeExportProvider {
    /// Creates an empty PE export provider.
    pub fn new() -> Self {
        Self {
            modules: BTreeMap::new(),
        }
    }

    /// Registers a module with its base virtual address and parsed export directory.
    pub fn register_module(
        &mut self,
        dll_name: &str,
        base_va: VirtualAddress,
        info: ExportDirectoryInfo,
    ) {
        self.modules
            .insert(dll_name.to_ascii_lowercase(), (base_va, info));
    }

    /// Parses and registers a PE binary from its raw file bytes.
    pub fn register_pe_image(
        &mut self,
        dll_name: &str,
        base_va: VirtualAddress,
        headers: &PeHeaders,
        file_bytes: &[u8],
    ) -> Result<(), ExportError> {
        if let Some(info) = parse_export_directory(headers, file_bytes)? {
            self.register_module(dll_name, base_va, info);
        }
        Ok(())
    }

    /// Internal recursive resolution handling export forwarders.
    fn resolve_internal(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
        depth: usize,
    ) -> Result<VirtualAddress, ImportError> {
        if depth > 16 {
            return Err(ImportError::SymbolNotFound {
                dll: dll.into(),
                symbol: "forwarder recursion limit exceeded".into(),
            });
        }

        let (_, (base_va, export_info)) = self
            .modules
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(dll))
            .ok_or_else(|| match symbol {
                ImportSymbolRef::Named(name) => ImportError::SymbolNotFound {
                    dll: dll.into(),
                    symbol: name.into(),
                },
                ImportSymbolRef::Ordinal(ord) => ImportError::OrdinalNotFound {
                    dll: dll.into(),
                    ordinal: ord,
                },
            })?;

        let entry = match symbol {
            ImportSymbolRef::Named(name) => {
                export_info
                    .find_by_name(name)
                    .ok_or_else(|| ImportError::SymbolNotFound {
                        dll: dll.into(),
                        symbol: name.into(),
                    })?
            }
            ImportSymbolRef::Ordinal(ord) => {
                export_info
                    .find_by_ordinal(ord)
                    .ok_or_else(|| ImportError::OrdinalNotFound {
                        dll: dll.into(),
                        ordinal: ord,
                    })?
            }
        };

        match &entry.target {
            ExportTarget::Rva(rva) => base_va
                .checked_add(*rva as u64)
                .ok_or(ImportError::UnmappedThunkRva(*rva)),
            ExportTarget::Forwarder(fwd) => {
                // Parse "DLL.Symbol" or "DLL.#Ordinal"
                let (target_dll, target_sym) =
                    fwd.split_once('.')
                        .ok_or_else(|| ImportError::SymbolNotFound {
                            dll: dll.into(),
                            symbol: fwd.clone(),
                        })?;

                let target_dll_with_ext =
                    if target_dll.ends_with(".dll") || target_dll.ends_with(".DLL") {
                        target_dll.to_string()
                    } else {
                        alloc::format!("{target_dll}.dll")
                    };

                let target_symbol = if let Some(ord_str) = target_sym.strip_prefix('#') {
                    let ord: u16 = ord_str.parse().map_err(|_| ImportError::SymbolNotFound {
                        dll: target_dll_with_ext.clone(),
                        symbol: target_sym.into(),
                    })?;
                    ImportSymbolRef::Ordinal(ord)
                } else {
                    ImportSymbolRef::Named(target_sym)
                };

                self.resolve_internal(&target_dll_with_ext, target_symbol, depth.saturating_add(1))
            }
        }
    }
}

impl ExportProvider for PeExportProvider {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        self.resolve_internal(dll, symbol, 0)
    }
}

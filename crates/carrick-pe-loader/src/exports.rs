//! Clean-room PE Export Directory (.edata) parsing and PeExportProvider.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.3:
//! "The .edata Section (Image Only)".

use crate::error::{ExportError, ImportError};
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_EXPORT};
use crate::imports::{ExportProvider, ImportSymbolRef, MAX_IMPORT_NAME_LEN};
use crate::library::file_name;
use crate::plan::VirtualAddress;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use carrick_nt_abi::{exports::ExportDirectory, Image, NoText, Rva};
use carrick_wire::{wrong, Cursor};

/// A number has 16 bits, so nobody can use more functions than these. A function can have several names, but a list may not have more names than this either.
const MOST: usize = 1 << 16;

/// Target of an export table entry: either a direct function RVA or a forwarder string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportTarget {
    /// Function RVA relative to module base.
    Rva(Rva),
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportDirectoryInfo {
    /// Internal ASCII DLL name recorded in the export header.
    pub dll_name: String,
    /// Starting ordinal number (typically 1).
    pub ordinal_base: u32,
    /// All exported functions, in the order of their numbers.
    pub exports: Vec<ExportEntry>,
    /// The number of the function with this name. A function can have several names, or none. If two functions have the same name, which no
    /// linker writes, this is the last one in the file's list.
    pub names: BTreeMap<String, u16>,
}

impl ExportDirectoryInfo {
    /// Finds an export entry by its name. "The spelling and case" must be the library's, says Microsoft's page about `GetProcAddress`.
    pub fn find_by_name(&self, name: &str) -> Option<&ExportEntry> {
        self.find_by_ordinal(*self.names.get(name)?)
    }

    /// Finds an export entry by ordinal number.
    pub fn find_by_ordinal(&self, ordinal: u16) -> Option<&ExportEntry> {
        let at = self.exports.binary_search_by_key(&ordinal, |e| e.ordinal);
        self.exports.get(at.ok()?)
    }
}

/// Copies names out of the image. None is longer than one in a list of imports can be, and all of them together are no longer than its file.
struct Names<'a> {
    image: Image<'a>,
    limit: usize,
    left: usize,
}
impl Names<'_> {
    fn copy(&mut self, rva: Rva, context: &'static str) -> Result<String, ExportError> {
        let its = self.image.at(rva);
        let its = its.ok_or(ExportError::UnmappedRva { rva, context })?;
        let too_long = ExportError::NamesTooLong { limit: self.limit };
        // The zero counts too.
        let most = self.left.checked_sub(1).ok_or(too_long.clone())?;
        let limit = if wrong!(ExportedNamesHaveNoLimit) {
            usize::MAX
        } else {
            MAX_IMPORT_NAME_LEN
        };
        let text = its.text(most.min(limit)).map_err(|why| match why {
            NoText::HasNoEnd => ExportError::InvalidString { rva },
            NoText::IsTooLong if limit < most => ExportError::NameTooLong { rva, limit },
            NoText::IsTooLong => too_long,
        })?;
        if !wrong!(NamesAreForNothing) {
            self.left = most.saturating_sub(text.len());
        }
        Ok(String::from_utf8_lossy(text).into_owned())
    }
}

/// What the list says of itself, if it doesn't say that it has more functions or names than anybody can use.
fn directory(image: Image<'_>, rva: Rva, size: u32) -> Result<ExportDirectory, ExportError> {
    let its = image.at(rva);
    let mut its = its.ok_or(ExportError::DirectoryOutOfBounds { rva, size })?;
    // IMAGE_EXPORT_DIRECTORY is 40 bytes (0x28)
    let its: ExportDirectory = its.take().ok_or(ExportError::HeaderOutOfBounds { rva })?;
    let mut functions = its.num_functions;
    let mut names = its.num_names;
    if wrong!(AnyNumberOfFunctions) {
        functions = 0;
    }
    if wrong!(AnyNumberOfNames) {
        names = 0;
    }
    if functions.max(names) as usize > MOST {
        return Err(ExportError::TooMany { limit: MOST });
    }
    Ok(its)
}
/// So many functions and names a library says that it has. Nobody has read any of them yet.
///
/// Bare: a file, and a count.
pub fn count_exports(headers: &PeHeaders, file: &[u8]) -> Result<usize, ExportError> {
    let its = headers.data_directory(IMAGE_DIRECTORY_ENTRY_EXPORT);
    let Some(its) = its.filter(|its| its.is_present()) else {
        return Ok(0);
    };
    let parts = headers.parts(file);
    let its = directory(Image::in_file(&parts), its.virtual_address, its.size)?;
    Ok((its.num_functions as usize).saturating_add(its.num_names as usize))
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

    let parts = headers.parts(file_bytes);
    let image = Image::in_file(&parts);
    let raw_export = directory(image, dir_rva, dir_size)?;
    let name_rva = raw_export.name;
    let ordinal_base = raw_export.ordinal_base;
    let num_functions = raw_export.num_functions;
    let num_names = raw_export.num_names;
    let address_table_rva = raw_export.functions;
    let name_pointer_rva = raw_export.names;
    let ordinal_table_rva = raw_export.ordinals;

    let mut names = Names {
        image,
        limit: file_bytes.len(),
        left: file_bytes.len(),
    };
    let dll_name = names.copy(name_rva, "DLL Name")?;

    // A table with so many entries of this length. The file has to have all of it: its length is what limits the work here.
    let table = |rva: Rva, count: u32, each: usize, context| {
        let bytes = (count as usize).checked_mul(each);
        let bytes = bytes.and_then(|bytes| image.at(rva)?.bytes(bytes));
        let bytes = bytes.ok_or(ExportError::UnmappedRva { rva, context });
        bytes.map(Cursor::new)
    };
    let mut eat_cursor = table(address_table_rva, num_functions, 4, "Export Address Table")?;
    let mut named: Vec<(u16, String)> = Vec::new();
    if num_names > 0 {
        let mut npt_cursor = table(name_pointer_rva, num_names, 4, "Name Pointer Table")?;
        let mut ot_cursor = table(ordinal_table_rva, num_names, 2, "Ordinal Table")?;
        while let (Some(at), Some(index)) = (npt_cursor.take::<Rva>(), ot_cursor.take::<u16>()) {
            named.push((index, names.copy(at, "Name")?));
        }
    }

    let mut exports = Vec::with_capacity(num_functions as usize);
    for idx in 0..num_functions as usize {
        let Some(func_rva) = eat_cursor.take::<Rva>() else {
            break;
        };
        if func_rva == Rva(0) {
            continue; // Empty export slot
        }

        // Whoever imports by number has 16 bits for it.
        let ordinal = u32::try_from(idx)
            .ok()
            .and_then(|idx| ordinal_base.checked_add(idx))
            .and_then(|number| u16::try_from(number).ok())
            .ok_or(ExportError::NumberTooLarge { base: ordinal_base })?;

        // Forwarder check: does func_rva lie inside the export directory?
        let inside = func_rva.after(dir_rva).is_some_and(|into| into < dir_size);
        let target = if inside {
            ExportTarget::Forwarder(names.copy(func_rva, "Forwarder String")?)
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
    /// Libraries whose own numbers count for nothing, also not by way of another library. What a file means by a number is known only from here.
    only_by_name: BTreeMap<String, KnownNumbers>,
    /// Which library somebody means who sends a function on to this name.
    other_names: Option<OtherNames>,
}
/// The name of the library behind another name, if this is one.
///
/// Bare: names of libraries.
pub type OtherNames = fn(&str) -> Option<&'static str>;
/// The name of the function that a file means by this number, if anybody knows it.
///
/// Bare: a number in a file, and a function's name.
pub type KnownNumbers = fn(u16) -> Option<&'static str>;

impl PeExportProvider {
    /// Creates an empty PE export provider.
    pub fn new() -> Self {
        Self {
            modules: BTreeMap::new(),
            only_by_name: BTreeMap::new(),
            other_names: None,
        }
    }
    /// The same, and some libraries have more than one name.
    pub fn with_other_names(other_names: OtherNames) -> Self {
        Self {
            other_names: Some(other_names),
            ..Self::new()
        }
    }

    /// The numbers of this library's functions aren't what a file means by them. These are, and a file that has another one is refused.
    pub fn gives_only_by_name(&mut self, dll: &str, known: KnownNumbers) {
        self.only_by_name.insert(dll.to_ascii_lowercase(), known);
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
            let dll = dll.into();
            return Err(if wrong!(ACircleIsNothingSpecial) {
                let symbol = symbol.to_owned().to_string();
                ImportError::SymbolNotFound { dll, symbol }
            } else {
                ImportError::SentOnWithoutEnd { dll }
            });
        }
        let is_sent = depth != 0;
        let other = self
            .other_names
            .filter(|_| is_sent && !wrong!(ASetIsNobodysName));
        let dll = other.and_then(|other| other(dll)).unwrap_or(dll);

        let (_, (base_va, export_info)) = self
            .modules
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(dll))
            .ok_or_else(|| match symbol {
                _ if is_sent && !wrong!(NobodySaysWhereItWasSent) => ImportError::SentOnToNobody {
                    dll: dll.into(),
                    symbol: symbol.to_owned().to_string(),
                },
                ImportSymbolRef::Named(name) => ImportError::SymbolNotFound {
                    dll: dll.into(),
                    symbol: name.into(),
                },
                ImportSymbolRef::Ordinal(ord) => ImportError::OrdinalNotFound {
                    dll: dll.into(),
                    ordinal: ord,
                },
            })?;

        let known = self.only_by_name.get(&dll.to_ascii_lowercase());
        let symbol = match (symbol, known) {
            (ImportSymbolRef::Ordinal(ordinal), Some(known)) if !wrong!(OurNumbersAreWindows) => {
                let name = known(ordinal).ok_or_else(|| ImportError::OnlyByName {
                    dll: dll.into(),
                    ordinal,
                })?;
                ImportSymbolRef::Named(name)
            }
            (symbol, _) => symbol,
        };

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
                .place(*rva)
                .ok_or(ImportError::UnmappedThunkRva(*rva)),
            ExportTarget::Forwarder(fwd) => {
                // "DLL.Symbol" or "DLL.#Ordinal". The last point divides them: `a.b.says` is `says` in the file `a.b` (`late_ends.json`).
                let divided = if wrong!(TheListDividesAtTheFirstPoint) {
                    fwd.split_once('.')
                } else {
                    fwd.rsplit_once('.')
                };
                let (target_dll, target_sym) =
                    divided.ok_or_else(|| ImportError::SymbolNotFound {
                        dll: dll.into(),
                        symbol: fwd.clone(),
                    })?;
                let whole = file_name(target_dll);

                let target_symbol = if let Some(ord_str) = target_sym.strip_prefix('#') {
                    let ord: u16 = ord_str.parse().map_err(|_| ImportError::SymbolNotFound {
                        dll: whole.clone().into_owned(),
                        symbol: target_sym.into(),
                    })?;
                    ImportSymbolRef::Ordinal(ord)
                } else {
                    ImportSymbolRef::Named(target_sym)
                };

                self.resolve_internal(&whole, target_symbol, depth.saturating_add(1))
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

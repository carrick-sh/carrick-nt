//! Clean-room PE32+ parser and validator.
//!
//! Conforms strictly to the Microsoft PE and COFF Specification (Rev 11.0).
//! Used to verify machine architecture, subsystem, and imported symbols of
//! test executables without proprietary SDKs or emulator tooling.

use carrick_wire::{laid_out, record, Cursor};
use std::collections::BTreeMap;
use thiserror::Error;

record! {
    /// On-disk DOS header (64 bytes).
    struct RawDosHeader {
        e_magic: u16,
        _reserved: [u8; 58],
        e_lfanew: u32,
    }
    /// On-disk COFF file header (20 bytes).
    struct RawCoffHeader {
        machine: u16,
        number_of_sections: u16,
        time_date_stamp: u32,
        pointer_to_symbol_table: u32,
        number_of_symbols: u32,
        size_of_optional_header: u16,
        characteristics: u16,
    }
    /// On-disk PE32+ Optional Header standard + Windows fields (112 bytes).
    struct RawOptionalHeader64 {
        magic: u16,
        major_linker_version: u8,
        minor_linker_version: u8,
        size_of_code: u32,
        size_of_initialized_data: u32,
        size_of_uninitialized_data: u32,
        address_of_entry_point: u32,
        base_of_code: u32,
        image_base: u64,
        section_alignment: u32,
        file_alignment: u32,
        major_operating_system_version: u16,
        minor_operating_system_version: u16,
        major_image_version: u16,
        minor_image_version: u16,
        major_subsystem_version: u16,
        minor_subsystem_version: u16,
        win32_version_value: u32,
        size_of_image: u32,
        size_of_headers: u32,
        check_sum: u32,
        subsystem: u16,
        dll_characteristics: u16,
        size_of_stack_reserve: u64,
        size_of_stack_commit: u64,
        size_of_heap_reserve: u64,
        size_of_heap_commit: u64,
        loader_flags: u32,
        number_of_rva_and_sizes: u32,
    }
    /// On-disk data directory entry (8 bytes).
    struct RawDataDirectory {
        virtual_address: u32,
        size: u32,
    }
    /// On-disk section header (40 bytes).
    struct RawSectionHeader {
        name: [u8; 8],
        virtual_size: u32,
        virtual_address: u32,
        size_of_raw_data: u32,
        pointer_to_raw_data: u32,
        pointer_to_relocations: u32,
        pointer_to_linenumbers: u32,
        number_of_relocations: u16,
        number_of_linenumbers: u16,
        characteristics: u32,
    }
    /// On-disk `IMAGE_IMPORT_DESCRIPTOR` (20 bytes).
    struct RawImportDescriptor {
        original_first_thunk: u32,
        time_date_stamp: u32,
        forwarder_chain: u32,
        name_rva: u32,
        first_thunk: u32,
    }
}
const _: () = {
    laid_out(size_of::<RawDosHeader>() == 0x40);
    laid_out(size_of::<RawCoffHeader>() == 20);
    laid_out(size_of::<RawOptionalHeader64>() == 112);
    laid_out(size_of::<RawDataDirectory>() == 8);
    laid_out(size_of::<RawSectionHeader>() == 40);
    laid_out(size_of::<RawImportDescriptor>() == 20);
};

pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
pub const IMAGE_OPTIONAL_HEADER_MAGIC_PE32_PLUS: u16 = 0x020B;
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PeParseError {
    #[error("File is too small to contain a valid PE header (length: {0})")]
    FileTooSmall(usize),
    #[error("Invalid DOS signature (expected 'MZ', got {0:#06x})")]
    InvalidDosSignature(u16),
    #[error("Invalid PE signature offset (e_lfanew: {0:#x})")]
    InvalidPeOffset(usize),
    #[error("Invalid PE signature (expected 'PE\\0\\0', got {0:?})")]
    InvalidPeSignature([u8; 4]),
    #[error("Unsupported machine architecture (expected AMD64 0x8664, got {0:#06x})")]
    UnsupportedMachine(u16),
    #[error("Unsupported optional header magic (expected PE32+ 0x020B, got {0:#06x})")]
    UnsupportedOptionalHeaderMagic(u16),
    #[error("Corrupt section table at offset {0}")]
    CorruptSectionTable(usize),
    #[error("RVA {0:#x} could not be resolved to a file offset in any section")]
    UnmappedRva(u32),
    #[error("String at offset {0} is not valid ASCII or exceeds buffer")]
    InvalidString(usize),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PeVerificationError {
    #[error("Parse error: {0}")]
    Parse(#[from] PeParseError),
    #[error("Subsystem mismatch: expected Windows CUI (3), got {0}")]
    SubsystemMismatch(u16),
    #[error("Unexpected imported DLLs: expected only KERNEL32.dll, found {0:?}")]
    UnexpectedImports(Vec<String>),
    #[error("Missing expected imported symbol: {0}")]
    MissingImportedSymbol(String),
    #[error("Unexpected imported symbol: {0}")]
    UnexpectedImportedSymbol(String),
}

/// Parsed section header information.
#[derive(Debug, Clone)]
pub struct SectionHeader {
    pub name: String,
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub size_of_raw_data: u32,
    pub pointer_to_raw_data: u32,
    pub characteristics: u32,
}

/// Key metadata parsed from a PE32+ binary.
#[derive(Debug, Clone)]
pub struct PeImageInfo {
    pub machine: u16,
    pub number_of_sections: u16,
    pub entry_point_rva: u32,
    pub image_base: u64,
    pub subsystem: u16,
    pub sections: Vec<SectionHeader>,
    /// Map of imported DLL name (lowercase) to list of imported symbol names.
    pub imports: BTreeMap<String, Vec<String>>,
}

/// Parses and extracts PE32+ metadata from raw binary bytes.
pub fn parse_pe(bytes: &[u8]) -> Result<PeImageInfo, PeParseError> {
    // 1. DOS Header: check e_magic ('MZ' = 0x5A4D)
    let raw_dos: RawDosHeader = Cursor::new(bytes)
        .take()
        .ok_or(PeParseError::FileTooSmall(bytes.len()))?;
    if raw_dos.e_magic != 0x5A4D {
        return Err(PeParseError::InvalidDosSignature(raw_dos.e_magic));
    }

    let e_lfanew = raw_dos.e_lfanew as usize;
    let mut cursor =
        Cursor::starting(bytes, e_lfanew).ok_or(PeParseError::InvalidPeOffset(e_lfanew))?;

    // 2. PE Signature & 3. COFF File Header (4 + 20 bytes)
    let pe_sig: [u8; 4] = cursor
        .take()
        .ok_or(PeParseError::InvalidPeOffset(e_lfanew))?;
    let raw_coff: RawCoffHeader = cursor
        .take()
        .ok_or(PeParseError::InvalidPeOffset(e_lfanew))?;
    if pe_sig != *b"PE\0\0" {
        return Err(PeParseError::InvalidPeSignature(pe_sig));
    }

    let machine = raw_coff.machine;
    let number_of_sections = raw_coff.number_of_sections;
    let size_of_optional_header = raw_coff.size_of_optional_header as usize;

    if machine != IMAGE_FILE_MACHINE_AMD64 {
        return Err(PeParseError::UnsupportedMachine(machine));
    }

    // 4. Optional Header (PE32+)
    let opt_bytes = cursor
        .bytes(size_of_optional_header)
        .ok_or(PeParseError::FileTooSmall(bytes.len()))?;
    let mut opt_cursor = Cursor::new(opt_bytes);
    let raw_opt: RawOptionalHeader64 = opt_cursor
        .take()
        .ok_or(PeParseError::FileTooSmall(bytes.len()))?;

    if raw_opt.magic != IMAGE_OPTIONAL_HEADER_MAGIC_PE32_PLUS {
        return Err(PeParseError::UnsupportedOptionalHeaderMagic(raw_opt.magic));
    }

    let entry_point_rva = raw_opt.address_of_entry_point;
    let image_base = raw_opt.image_base;
    let subsystem = raw_opt.subsystem;

    // Import Directory: DataDirectory[1] (skip DataDirectory[0])
    let _export_dir = opt_cursor.take::<RawDataDirectory>();
    let import_dir = opt_cursor.take::<RawDataDirectory>();
    let (import_table_rva, import_table_size) = match import_dir {
        Some(dir) => (dir.virtual_address, dir.size),
        None => (0, 0),
    };

    // 5. Section Headers (40 bytes each)
    let section_table_offset = e_lfanew + 4 + size_of::<RawCoffHeader>() + size_of_optional_header;
    let mut sections = Vec::with_capacity(number_of_sections as usize);

    for i in 0..number_of_sections as usize {
        let sec_offset = section_table_offset + i * size_of::<RawSectionHeader>();
        let raw_sec: RawSectionHeader = cursor
            .take()
            .ok_or(PeParseError::CorruptSectionTable(sec_offset))?;

        let name_end = raw_sec.name.iter().position(|&b| b == 0).unwrap_or(8);
        let name = String::from_utf8_lossy(&raw_sec.name[..name_end]).into_owned();

        sections.push(SectionHeader {
            name,
            virtual_size: raw_sec.virtual_size,
            virtual_address: raw_sec.virtual_address,
            size_of_raw_data: raw_sec.size_of_raw_data,
            pointer_to_raw_data: raw_sec.pointer_to_raw_data,
            characteristics: raw_sec.characteristics,
        });
    }

    // Helper: resolve RVA to file offset
    let rva_to_offset = |rva: u32| -> Result<usize, PeParseError> {
        for sec in &sections {
            let span = sec.virtual_size.max(sec.size_of_raw_data);
            if rva >= sec.virtual_address && rva < sec.virtual_address + span {
                let offset =
                    sec.pointer_to_raw_data as usize + (rva - sec.virtual_address) as usize;
                if offset <= bytes.len() {
                    return Ok(offset);
                }
            }
        }
        Err(PeParseError::UnmappedRva(rva))
    };

    // Helper: read null-terminated ASCII string from RVA
    let read_ascii_string = |rva: u32| -> Result<String, PeParseError> {
        let offset = rva_to_offset(rva)?;
        let cstr = Cursor::starting(bytes, offset)
            .and_then(|mut c| c.text())
            .ok_or(PeParseError::InvalidString(offset))?;
        Ok(String::from_utf8_lossy(cstr.to_bytes()).into_owned())
    };

    // 6. Parse Imports
    let mut imports: BTreeMap<String, Vec<String>> = BTreeMap::new();

    if import_table_rva != 0 && import_table_size != 0 {
        let desc_offset = rva_to_offset(import_table_rva)?;
        if let Some(mut desc_cursor) = Cursor::starting(bytes, desc_offset) {
            while let Some(desc) = desc_cursor.take::<RawImportDescriptor>() {
                // An all-zero entry marks the end of the array
                if desc.original_first_thunk == 0
                    && desc.time_date_stamp == 0
                    && desc.forwarder_chain == 0
                    && desc.name_rva == 0
                    && desc.first_thunk == 0
                {
                    break;
                }

                let dll_name = read_ascii_string(desc.name_rva)?;
                let thunk_rva = if desc.original_first_thunk != 0 {
                    desc.original_first_thunk
                } else {
                    desc.first_thunk
                };

                let thunk_offset = rva_to_offset(thunk_rva)?;
                let mut symbols = Vec::new();

                if let Some(mut thunk_cursor) = Cursor::starting(bytes, thunk_offset) {
                    while let Some(thunk_entry) = thunk_cursor.take::<u64>() {
                        if thunk_entry == 0 {
                            break;
                        }

                        // Bit 63 indicates import by ordinal
                        if (thunk_entry & 0x8000_0000_0000_0000) != 0 {
                            let ordinal = (thunk_entry & 0xFFFF) as u16;
                            symbols.push(format!("Ordinal#{ordinal}"));
                        } else {
                            let ibn_rva = (thunk_entry & 0x7FFF_FFFF) as u32;
                            let ibn_offset = rva_to_offset(ibn_rva)?;
                            if let Some(mut ibn_cursor) = Cursor::starting(bytes, ibn_offset) {
                                // Skip 2-byte Hint, read null-terminated symbol name
                                if ibn_cursor.take::<u16>().is_some() {
                                    if let Some(cstr) = ibn_cursor.text() {
                                        let sym_name =
                                            String::from_utf8_lossy(cstr.to_bytes()).into_owned();
                                        symbols.push(sym_name);
                                    }
                                }
                            }
                        }
                    }
                }

                imports.insert(dll_name.to_lowercase(), symbols);
            }
        }
    }

    Ok(PeImageInfo {
        machine,
        number_of_sections,
        entry_point_rva,
        image_base,
        subsystem,
        sections,
        imports,
    })
}

/// Verifies that a binary satisfies all M0 console hello acceptance criteria:
/// - Architecture is AMD64 (x86_64)
/// - Subsystem is Windows CUI (console)
/// - Imported DLLs are strictly restricted to `KERNEL32.dll`
/// - Imported symbols include exactly `GetStdHandle`, `WriteFile`, `ExitProcess`
pub fn verify_hello_console_pe(bytes: &[u8]) -> Result<PeImageInfo, PeVerificationError> {
    verify_fixture_pe(bytes, &["ExitProcess", "GetStdHandle", "WriteFile"])
}

/// Verifies that a binary satisfies all clean-room echo_cmdline_env acceptance criteria:
/// - Architecture is AMD64 (x86_64)
/// - Subsystem is Windows CUI (console)
/// - Imported DLLs are strictly restricted to `KERNEL32.dll`
/// - Imported symbols include exactly `ExitProcess`, `GetCommandLineW`, `GetEnvironmentVariableW`, `GetStdHandle`, `WriteFile`
pub fn verify_echo_cmdline_env_pe(bytes: &[u8]) -> Result<PeImageInfo, PeVerificationError> {
    let expected_symbols = [
        "ExitProcess",
        "GetCommandLineW",
        "GetEnvironmentVariableW",
        "GetStdHandle",
        "WriteFile",
    ];
    verify_fixture_pe(bytes, &expected_symbols)
}

/// Generic helper to verify a clean-room console fixture PE binary against expected imports.
pub fn verify_fixture_pe(
    bytes: &[u8],
    expected_symbols: &[&str],
) -> Result<PeImageInfo, PeVerificationError> {
    let info = parse_pe(bytes)?;

    if info.subsystem != IMAGE_SUBSYSTEM_WINDOWS_CUI {
        return Err(PeVerificationError::SubsystemMismatch(info.subsystem));
    }

    let dll_keys: Vec<String> = info.imports.keys().cloned().collect();
    let expected_dll = "kernel32.dll";

    if dll_keys.len() != 1 || dll_keys[0] != expected_dll {
        return Err(PeVerificationError::UnexpectedImports(dll_keys));
    }

    let symbols = &info.imports[expected_dll];

    for &sym in expected_symbols {
        if !symbols.iter().any(|s| s == sym) {
            return Err(PeVerificationError::MissingImportedSymbol(sym.to_string()));
        }
    }

    for sym in symbols {
        if !expected_symbols.contains(&sym.as_str()) {
            return Err(PeVerificationError::UnexpectedImportedSymbol(sym.clone()));
        }
    }

    Ok(info)
}

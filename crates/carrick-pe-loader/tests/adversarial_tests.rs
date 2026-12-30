//! Adversarial and malformed PE input tests.
//!
//! Conforms to Microsoft PE and COFF Specification (Rev 11.0).
//!
//! Validates that all malformed and hostile inputs are rejected with
//! typed errors and NEVER panic:
//! - Truncated headers
//! - Overlapping sections
//! - Out-of-bounds RVAs
//! - Relocations that reach behind their section
//! - Import name RVAs outside sections

mod common;
#[expect(dead_code, reason = "others use the rest")]
mod made;

use carrick_nt_abi::Rva;
use carrick_pe_loader::error::{ImportError, PeError, RelocationError};
use carrick_pe_loader::headers::{
    PeHeaders, IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, IMAGE_DIRECTORY_ENTRY_IMPORT,
};
use carrick_pe_loader::imports::{
    parse_delay_import_directory, ExportProvider, ImportSymbolRef, MAX_IMPORTS, MAX_IMPORT_NAME_LEN,
};
use carrick_pe_loader::mapper::PeLoader;
use carrick_pe_loader::plan::VirtualAddress;
use common::{create_pe_with_relocations, get_hello_console_bytes};
use std::cell::Cell;

// ---------------------------------------------------------------------------
// 1. Truncated & Invalid Headers
// ---------------------------------------------------------------------------

#[test]
fn test_truncated_file_too_small() {
    let loader = PeLoader::default();

    // Empty file
    let err = loader.load(&[]).unwrap_err();
    assert!(matches!(err, PeError::FileTooSmall { .. }));

    // Less than DOS header (0x40 bytes)
    let err = loader.load(&[0u8; 0x3F]).unwrap_err();
    assert!(matches!(err, PeError::FileTooSmall { .. }));
}

#[test]
fn test_invalid_dos_signature() {
    let loader = PeLoader::default();
    let mut data = vec![0u8; 0x100];
    data[0] = b'Z';
    data[1] = b'M'; // Reversed or wrong signature
    let err = loader.load(&data).unwrap_err();
    assert!(matches!(err, PeError::InvalidDosSignature(..)));
}

#[test]
fn test_invalid_pe_offset() {
    let loader = PeLoader::default();
    let mut data = vec![0u8; 0x100];
    data[0] = b'M';
    data[1] = b'Z';

    // e_lfanew < 0x40
    data[0x3C..0x40].copy_from_slice(&0x20u32.to_le_bytes());
    let err = loader.load(&data).unwrap_err();
    assert!(matches!(err, PeError::InvalidPeOffset(0x20)));

    // e_lfanew out of bounds
    data[0x3C..0x40].copy_from_slice(&0x5000u32.to_le_bytes());
    let err = loader.load(&data).unwrap_err();
    assert!(matches!(err, PeError::InvalidPeOffset(0x5000)));
}

#[test]
fn test_invalid_pe_signature() {
    let loader = PeLoader::default();
    let mut data = vec![0u8; 0x100];
    data[0] = b'M';
    data[1] = b'Z';
    data[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    data[0x80..0x84].copy_from_slice(b"NE\0\0"); // Not PE
    let err = loader.load(&data).unwrap_err();
    assert!(matches!(err, PeError::InvalidPeSignature(..)));
}

#[test]
fn test_unsupported_machine() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    // Machine field is at e_lfanew + 4
    let machine_offset = e_lfanew + 4;
    // Set to i386 (0x014c)
    bytes[machine_offset..machine_offset + 2].copy_from_slice(&0x014cu16.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert_eq!(err, PeError::UnsupportedMachine(0x014c));
}

#[test]
fn test_unsupported_optional_header_magic() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    // Optional Header starts at e_lfanew + 4 + 20
    let opt_offset = e_lfanew + 24;
    // Set to PE32 (0x010B) instead of PE32+ (0x020B)
    bytes[opt_offset..opt_offset + 2].copy_from_slice(&0x010Bu16.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert_eq!(err, PeError::UnsupportedOptionalHeaderMagic(0x010B));
}

#[test]
fn test_unsupported_subsystem() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    // Subsystem field is at opt_offset + 68
    let subsys_offset = opt_offset + 68;
    // Change subsystem to GUI (2)
    bytes[subsys_offset..subsys_offset + 2].copy_from_slice(&2u16.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert_eq!(err, PeError::UnsupportedSubsystem(2));
}

#[test]
fn test_corrupt_section_table_truncated() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    // NumberOfSections is at e_lfanew + 4 + 2
    let num_sec_offset = e_lfanew + 6;
    // As many as Windows takes, and the file ends before
    bytes[num_sec_offset..num_sec_offset + 2].copy_from_slice(&96u16.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::CorruptSectionTable { .. }));
}

// ---------------------------------------------------------------------------
// 2. Overlapping Sections & Header Overlap
// ---------------------------------------------------------------------------

#[test]
fn test_header_section_overlap() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let size_of_opt =
        u16::from_le_bytes(bytes[e_lfanew + 20..e_lfanew + 22].try_into().unwrap()) as usize;
    let sec_table_offset = opt_offset + size_of_opt;

    // First section virtual address is at sec_table_offset + 12
    // Force first section RVA to 0x100, which is inside SizeOfHeaders (typically 0x400 or 0x1000)
    bytes[sec_table_offset + 12..sec_table_offset + 16].copy_from_slice(&0x100u32.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::HeaderSectionOverlap { .. }));
}

#[test]
fn test_overlapping_sections() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let size_of_opt =
        u16::from_le_bytes(bytes[e_lfanew + 20..e_lfanew + 22].try_into().unwrap()) as usize;
    let sec_table_offset = opt_offset + size_of_opt;

    // Section 0 VirtualAddress is at sec_table_offset + 12
    // Section 1 VirtualAddress is at sec_table_offset + 40 + 12
    let sec0_rva = u32::from_le_bytes(
        bytes[sec_table_offset + 12..sec_table_offset + 16]
            .try_into()
            .unwrap(),
    );
    // Move section 1 VirtualAddress to equal section 0 VirtualAddress (overlap)
    bytes[sec_table_offset + 40 + 12..sec_table_offset + 40 + 16]
        .copy_from_slice(&sec0_rva.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::OverlappingSections { .. }));
}

// ---------------------------------------------------------------------------
// 3. Out-of-Bounds RVAs
// ---------------------------------------------------------------------------

#[test]
fn test_out_of_bounds_entry_point() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    // AddressOfEntryPoint is at opt_offset + 16
    let entry_point_off = opt_offset + 16;
    // Set entry point to 0xF000_0000, exceeding SizeOfImage
    bytes[entry_point_off..entry_point_off + 4].copy_from_slice(&0xF000_0000u32.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::OutOfBoundsRva { .. }));
}

#[test]
fn test_section_exceeds_image_size() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let size_of_opt =
        u16::from_le_bytes(bytes[e_lfanew + 20..e_lfanew + 22].try_into().unwrap()) as usize;
    let sec_table_offset = opt_offset + size_of_opt;

    // Last section VirtualSize at sec_table_offset + 8
    // Inflate VirtualSize to exceed SizeOfImage
    bytes[sec_table_offset + 8..sec_table_offset + 12]
        .copy_from_slice(&0x1000_0000u32.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::InvalidSectionBounds { .. }));
}

#[test]
fn test_data_directory_out_of_bounds() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let dirs_off = opt_offset + 112;

    // Export directory is entry 0: RVA at dirs_off, Size at dirs_off + 4
    bytes[dirs_off..dirs_off + 4].copy_from_slice(&0x8000_0000u32.to_le_bytes());
    bytes[dirs_off + 4..dirs_off + 8].copy_from_slice(&0x1000u32.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(err, PeError::MalformedDataDirectory { entry: 0 }));
}

// ---------------------------------------------------------------------------
// 4. Malformed Relocations
// ---------------------------------------------------------------------------

#[test]
fn test_relocation_crossing_section_end() {
    let base_bytes = get_hello_console_bytes();
    // The section has one page. So the last four of the eight bytes are in none, or in another one.
    let bad_offset = 4092u16;
    let bytes = create_pe_with_relocations(&base_bytes, 0x2000, &[(10, bad_offset)]);

    let loader = PeLoader::default().with_base(VirtualAddress::new(0x200000000));
    let err = loader.load(&bytes).unwrap_err();

    match err {
        PeError::Relocation(RelocationError::RelocationTargetOutOfBounds { target_rva }) => {
            assert_eq!(target_rva, Rva(0x2000 + u32::from(bad_offset)));
        }
        other => panic!("Expected RelocationTargetOutOfBounds, got: {other:?}"),
    }
}

#[test]
fn test_relocation_block_size_too_small() {
    let base_bytes = get_hello_console_bytes();
    let mut bytes = create_pe_with_relocations(&base_bytes, 0x2000, &[(10, 0x10)]);

    let headers = carrick_pe_loader::headers::PeHeaders::parse(&bytes).unwrap();
    let reloc_dir = headers.data_directory(5).unwrap();
    let dir_offset = made::offset(&headers, reloc_dir.virtual_address);

    // Block size is at dir_offset + 4. Set to 6 bytes (< 8 minimum).
    bytes[dir_offset + 4..dir_offset + 8].copy_from_slice(&6u32.to_le_bytes());

    let loader = PeLoader::default().with_base(VirtualAddress::new(0x200000000));
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(
        err,
        PeError::Relocation(RelocationError::BlockSizeTooSmall(6))
    ));
}

#[test]
fn test_unsupported_relocation_type() {
    let base_bytes = get_hello_console_bytes();
    // Type 5 is MIPS_JMPADDR / ARM_MOV32 - unsupported on AMD64
    let bytes = create_pe_with_relocations(&base_bytes, 0x2000, &[(5, 0x10)]);

    let loader = PeLoader::default().with_base(VirtualAddress::new(0x200000000));
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(
        err,
        PeError::Relocation(RelocationError::UnsupportedRelocationType(5))
    ));
}

// ---------------------------------------------------------------------------
// 5. Import Name RVAs Outside Sections
// ---------------------------------------------------------------------------

#[test]
fn test_import_dll_name_rva_outside_sections() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let dirs_off = opt_offset + 112;

    // Import directory is entry 1
    let import_dir_rva = u32::from_le_bytes(bytes[dirs_off + 8..dirs_off + 12].try_into().unwrap());
    let headers = carrick_pe_loader::headers::PeHeaders::parse(&bytes).unwrap();
    let desc_offset = made::offset(&headers, Rva(import_dir_rva));

    // In IMAGE_IMPORT_DESCRIPTOR, Name RVA is at offset 12
    let bad_name_rva = 0x00FF_0000u32; // Unmapped RVA outside any section
    bytes[desc_offset + 12..desc_offset + 16].copy_from_slice(&bad_name_rva.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert_eq!(
        err,
        PeError::Import(ImportError::UnmappedDllNameRva(Rva(bad_name_rva)))
    );
}

#[test]
fn test_import_by_name_rva_outside_sections() {
    let mut bytes = get_hello_console_bytes();
    let e_lfanew = u32::from_le_bytes(bytes[0x3C..0x40].try_into().unwrap()) as usize;
    let opt_offset = e_lfanew + 24;
    let dirs_off = opt_offset + 112;

    let import_dir_rva = u32::from_le_bytes(bytes[dirs_off + 8..dirs_off + 12].try_into().unwrap());
    let headers = carrick_pe_loader::headers::PeHeaders::parse(&bytes).unwrap();
    let desc_offset = made::offset(&headers, Rva(import_dir_rva));

    // OriginalFirstThunk (ILT) is at desc_offset + 0
    let ilt_rva = u32::from_le_bytes(bytes[desc_offset..desc_offset + 4].try_into().unwrap());
    let ilt_offset = made::offset(&headers, Rva(ilt_rva));

    // Point the first ILT entry to an unmapped RVA outside sections
    let bad_ibn_rva = 0x00EE_0000u64;
    bytes[ilt_offset..ilt_offset + 8].copy_from_slice(&bad_ibn_rva.to_le_bytes());

    let loader = PeLoader::default();
    let err = loader.load(&bytes).unwrap_err();
    assert_eq!(
        err,
        PeError::Import(ImportError::UnmappedImportByNameRva(
            Rva(bad_ibn_rva as u32)
        ))
    );
}

// ---------------------------------------------------------------------------
// 6. Imports Are Resolved As They Are Read, With a Limit
// ---------------------------------------------------------------------------

struct CountingProvider {
    calls: Cell<usize>,
    succeed: bool,
}

impl ExportProvider for &CountingProvider {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        self.calls.set(self.calls.get() + 1);
        if self.succeed {
            return Ok(VirtualAddress::new(0x7fff_0000_1000));
        }
        match symbol {
            ImportSymbolRef::Named(name) => Err(ImportError::SymbolNotFound {
                dll: dll.into(),
                symbol: name.into(),
            }),
            ImportSymbolRef::Ordinal(ordinal) => Err(ImportError::OrdinalNotFound {
                dll: dll.into(),
                ordinal,
            }),
        }
    }
}

/// Builds a minimal PE32+ image whose single section at RVA 0x1000 holds `data`
/// and is referenced by `dir_entry`.
fn build_pe_with_data_dir(dir_entry: usize, sec_name: &[u8; 8], data: &[u8]) -> Vec<u8> {
    let file_align = 0x200usize;
    let sec_align = 0x1000usize;
    let raw_size = data.len().max(file_align).next_multiple_of(file_align);
    let virt_size = raw_size.next_multiple_of(sec_align);
    let image_size = sec_align + virt_size;

    let mut pe = vec![0u8; file_align + raw_size];
    pe[0..2].copy_from_slice(b"MZ");
    let pe_off = 0x80usize;
    pe[0x3C..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
    pe[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");

    // COFF header (20 bytes)
    let coff = pe_off + 4;
    pe[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    pe[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes()); // 1 section
    pe[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes()); // SizeOfOptionalHeader
    pe[coff + 18..coff + 20].copy_from_slice(&0x0002u16.to_le_bytes()); // EXECUTABLE_IMAGE

    // Optional header PE32+ (240 bytes)
    let opt = coff + 20;
    pe[opt..opt + 2].copy_from_slice(&0x020Bu16.to_le_bytes()); // PE32+
    pe[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // AddressOfEntryPoint
    pe[opt + 24..opt + 32].copy_from_slice(&0x0000_0001_4000_0000u64.to_le_bytes()); // ImageBase
    pe[opt + 32..opt + 36].copy_from_slice(&(sec_align as u32).to_le_bytes());
    pe[opt + 36..opt + 40].copy_from_slice(&(file_align as u32).to_le_bytes());
    pe[opt + 56..opt + 60].copy_from_slice(&(image_size as u32).to_le_bytes());
    pe[opt + 60..opt + 64].copy_from_slice(&(file_align as u32).to_le_bytes()); // SizeOfHeaders
    pe[opt + 68..opt + 70].copy_from_slice(&3u16.to_le_bytes()); // WINDOWS_CUI
    pe[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes

    // Data directory entry
    let dir = opt + 112 + dir_entry * 8;
    pe[dir..dir + 4].copy_from_slice(&0x1000u32.to_le_bytes());
    pe[dir + 4..dir + 8].copy_from_slice(&(data.len() as u32).to_le_bytes());

    // Section header (40 bytes)
    let sec = opt + 240;
    pe[sec..sec + 8].copy_from_slice(sec_name);
    pe[sec + 8..sec + 12].copy_from_slice(&(data.len() as u32).to_le_bytes()); // VirtualSize
    pe[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes()); // VirtualAddress
    pe[sec + 16..sec + 20].copy_from_slice(&(raw_size as u32).to_le_bytes()); // SizeOfRawData
    pe[sec + 20..sec + 24].copy_from_slice(&(file_align as u32).to_le_bytes()); // PointerToRawData
    pe[sec + 36..sec + 40].copy_from_slice(&0xC000_0040u32.to_le_bytes()); // RW initialized data

    pe[file_align..file_align + data.len()].copy_from_slice(data);
    pe
}

/// Builds a minimal PE32+ image whose single section at RVA 0x1000 holds `idata`.
fn build_pe_with_idata(idata: &[u8]) -> Vec<u8> {
    build_pe_with_data_dir(IMAGE_DIRECTORY_ENTRY_IMPORT, b".idata\0\0", idata)
}

/// Builds a minimal PE32+ image whose single section at RVA 0x1000 holds `didat`.
fn build_pe_with_didat(didat: &[u8]) -> Vec<u8> {
    build_pe_with_data_dir(IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT, b".didat\0\0", didat)
}

#[test]
fn test_imports_stop_at_first_missing() {
    let bytes = get_hello_console_bytes();
    let provider = CountingProvider {
        calls: Cell::new(0),
        succeed: false,
    };
    let loader = PeLoader::new(&provider);
    let err = loader.load(&bytes).unwrap_err();
    assert!(matches!(
        err,
        PeError::Import(ImportError::SymbolNotFound { .. })
    ));
    assert_eq!(provider.calls.get(), 1);
}

#[test]
fn test_import_name_length_limit() {
    // 1. DLL name exceeding MAX_IMPORT_NAME_LEN
    let mut idata = vec![0u8; 40 + 16 + MAX_IMPORT_NAME_LEN + 16];
    let name_rva = 0x1000u32 + 40 + 16;
    let ilt_rva = 0x1000u32 + 40;
    idata[0..4].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[12..16].copy_from_slice(&name_rva.to_le_bytes());
    idata[16..20].copy_from_slice(&ilt_rva.to_le_bytes());
    // Fill DLL name with MAX_IMPORT_NAME_LEN + 1 non-NUL bytes
    for b in &mut idata[56..56 + MAX_IMPORT_NAME_LEN + 1] {
        *b = b'a';
    }
    let pe = build_pe_with_idata(&idata);
    let err = PeLoader::default().load(&pe).unwrap_err();
    assert!(matches!(
        err,
        PeError::Import(ImportError::NameTooLong {
            limit: MAX_IMPORT_NAME_LEN,
            ..
        })
    ));

    // 2. Symbol name exceeding MAX_IMPORT_NAME_LEN
    let mut idata = vec![0u8; 40 + 16 + 16 + 2 + MAX_IMPORT_NAME_LEN + 16];
    let ilt_off = 40usize;
    let dll_off = 56usize;
    let ibn_off = 72usize;
    let ilt_rva = 0x1000u32 + ilt_off as u32;
    let dll_rva = 0x1000u32 + dll_off as u32;
    let ibn_rva = 0x1000u32 + ibn_off as u32;
    idata[0..4].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[12..16].copy_from_slice(&dll_rva.to_le_bytes());
    idata[16..20].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[ilt_off..ilt_off + 8].copy_from_slice(&(ibn_rva as u64).to_le_bytes());
    idata[dll_off..dll_off + 12].copy_from_slice(b"kernel32.dll");
    for b in &mut idata[ibn_off + 2..ibn_off + 2 + MAX_IMPORT_NAME_LEN + 1] {
        *b = b'f';
    }
    let pe = build_pe_with_idata(&idata);
    let err = PeLoader::default().load(&pe).unwrap_err();
    assert!(matches!(
        err,
        PeError::Import(ImportError::NameTooLong {
            limit: MAX_IMPORT_NAME_LEN,
            ..
        })
    ));
}

#[test]
fn test_import_count_limit() {
    let count = MAX_IMPORTS + 1;
    let dll_off = 40usize;
    let ilt_off = 64usize;
    let idata_len = ilt_off + (count + 1) * 8;
    let mut idata = vec![0u8; idata_len];
    let dll_rva = 0x1000u32 + dll_off as u32;
    let ilt_rva = 0x1000u32 + ilt_off as u32;
    idata[0..4].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[12..16].copy_from_slice(&dll_rva.to_le_bytes());
    idata[16..20].copy_from_slice(&ilt_rva.to_le_bytes());
    idata[dll_off..dll_off + 12].copy_from_slice(b"kernel32.dll");
    for i in 0..count {
        let ordinal_thunk = 0x8000_0000_0000_0000u64 | ((i as u64 & 0xFFFF) + 1);
        let off = ilt_off + i * 8;
        idata[off..off + 8].copy_from_slice(&ordinal_thunk.to_le_bytes());
    }
    let pe = build_pe_with_idata(&idata);
    let provider = CountingProvider {
        calls: Cell::new(0),
        succeed: true,
    };
    let loader = PeLoader::new(&provider);
    let err = loader.load(&pe).unwrap_err();
    assert_eq!(
        err,
        PeError::Import(ImportError::TooManyImports { limit: MAX_IMPORTS })
    );
    // The library counts too.
    assert_eq!(provider.calls.get(), MAX_IMPORTS - 1);
}

#[test]
fn test_delay_import_name_length_limit() {
    // 1. Delay-load DLL name exceeding MAX_IMPORT_NAME_LEN
    let desc_size = 64usize; // 32-byte descriptor + 32-byte zero terminator
    let int_off = desc_size;
    let name_off = int_off + 16;
    let mut didat = vec![0u8; name_off + MAX_IMPORT_NAME_LEN + 16];
    let int_rva = 0x1000u32 + int_off as u32;
    let name_rva = 0x1000u32 + name_off as u32;
    didat[0..4].copy_from_slice(&1u32.to_le_bytes()); // Attributes = RVA-based
    didat[4..8].copy_from_slice(&name_rva.to_le_bytes()); // DllNameRVA
    didat[12..16].copy_from_slice(&int_rva.to_le_bytes()); // ImportAddressTableRVA
    didat[16..20].copy_from_slice(&int_rva.to_le_bytes()); // ImportNameTableRVA
    for b in &mut didat[name_off..name_off + MAX_IMPORT_NAME_LEN + 1] {
        *b = b'd';
    }
    let pe = build_pe_with_didat(&didat);
    let headers = PeHeaders::parse(&pe).unwrap();
    let err = parse_delay_import_directory(&headers, &pe).unwrap_err();
    assert!(matches!(
        err,
        ImportError::NameTooLong {
            limit: MAX_IMPORT_NAME_LEN,
            ..
        }
    ));

    // 2. Delay-load symbol name exceeding MAX_IMPORT_NAME_LEN
    let int_off = desc_size;
    let dll_off = int_off + 16;
    let ibn_off = dll_off + 16;
    let mut didat = vec![0u8; ibn_off + 2 + MAX_IMPORT_NAME_LEN + 16];
    let int_rva = 0x1000u32 + int_off as u32;
    let dll_rva = 0x1000u32 + dll_off as u32;
    let ibn_rva = 0x1000u32 + ibn_off as u32;
    didat[0..4].copy_from_slice(&1u32.to_le_bytes());
    didat[4..8].copy_from_slice(&dll_rva.to_le_bytes());
    didat[12..16].copy_from_slice(&int_rva.to_le_bytes());
    didat[16..20].copy_from_slice(&int_rva.to_le_bytes());
    didat[int_off..int_off + 8].copy_from_slice(&(ibn_rva as u64).to_le_bytes());
    didat[dll_off..dll_off + 12].copy_from_slice(b"kernel32.dll");
    for b in &mut didat[ibn_off + 2..ibn_off + 2 + MAX_IMPORT_NAME_LEN + 1] {
        *b = b'f';
    }
    let pe = build_pe_with_didat(&didat);
    let headers = PeHeaders::parse(&pe).unwrap();
    let err = parse_delay_import_directory(&headers, &pe).unwrap_err();
    assert!(matches!(
        err,
        ImportError::NameTooLong {
            limit: MAX_IMPORT_NAME_LEN,
            ..
        }
    ));
}

#[test]
fn test_delay_import_count_limit() {
    let count = MAX_IMPORTS + 1;
    let dll_off = 64usize;
    let int_off = 80usize;
    let didat_len = int_off + (count + 1) * 8;
    let mut didat = vec![0u8; didat_len];
    let dll_rva = 0x1000u32 + dll_off as u32;
    let int_rva = 0x1000u32 + int_off as u32;
    didat[0..4].copy_from_slice(&1u32.to_le_bytes());
    didat[4..8].copy_from_slice(&dll_rva.to_le_bytes());
    didat[12..16].copy_from_slice(&int_rva.to_le_bytes());
    didat[16..20].copy_from_slice(&int_rva.to_le_bytes());
    didat[dll_off..dll_off + 12].copy_from_slice(b"kernel32.dll");
    for i in 0..count {
        let ordinal_thunk = 0x8000_0000_0000_0000u64 | ((i as u64 & 0xFFFF) + 1);
        let off = int_off + i * 8;
        didat[off..off + 8].copy_from_slice(&ordinal_thunk.to_le_bytes());
    }
    let pe = build_pe_with_didat(&didat);
    let headers = PeHeaders::parse(&pe).unwrap();
    let err = parse_delay_import_directory(&headers, &pe).unwrap_err();
    assert_eq!(err, ImportError::TooManyImports { limit: MAX_IMPORTS });
}

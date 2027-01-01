//! Clean-room PE/COFF header parsing and validation.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0).

use crate::error::PeError;
use alloc::string::String;
use alloc::vec::Vec;
use carrick_nt_abi::{Part, Rva};
use carrick_wire::{laid_out, record, wrong, Cursor};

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
        address_of_entry_point: Rva,
        base_of_code: Rva,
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
        virtual_address: Rva,
        size: u32,
    }
    /// On-disk section header (40 bytes).
    struct RawSectionHeader {
        name: [u8; 8],
        virtual_size: u32,
        virtual_address: Rva,
        size_of_raw_data: u32,
        pointer_to_raw_data: u32,
        pointer_to_relocations: u32,
        pointer_to_linenumbers: u32,
        number_of_relocations: u16,
        number_of_linenumbers: u16,
        characteristics: u32,
    }
}
const _: () = {
    laid_out(size_of::<RawDosHeader>() == 0x40);
    laid_out(size_of::<RawCoffHeader>() == 20);
    laid_out(size_of::<RawOptionalHeader64>() == 112);
    laid_out(size_of::<RawDataDirectory>() == 8);
    laid_out(size_of::<RawSectionHeader>() == 40);
};

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.1: MS-DOS 2.0 Compatible EXE Header.
pub const IMAGE_DOS_SIGNATURE: u16 = 0x5A4D; // 'MZ'

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.3: Signature (Image Only).
pub const IMAGE_NT_SIGNATURE: [u8; 4] = *b"PE\0\0"; // 0x00004550

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.3.1: Machine Types.
pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664; // x64

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.3.2: Characteristics.
pub const IMAGE_FILE_RELOCS_STRIPPED: u16 = 0x0001;
pub const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
pub const IMAGE_FILE_LARGE_ADDRESS_AWARE: u16 = 0x0020;
pub const IMAGE_FILE_DLL: u16 = 0x2000;

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4.1: Optional Header Standard Fields (Image Only).
pub const IMAGE_NT_OPTIONAL_HDR64_MAGIC: u16 = 0x020B; // PE32+

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4.2: Windows Subsystem.
pub const IMAGE_SUBSYSTEM_UNKNOWN: u16 = 0;
pub const IMAGE_SUBSYSTEM_NATIVE: u16 = 1;
pub const IMAGE_SUBSYSTEM_WINDOWS_GUI: u16 = 2;
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4.2: DLL Characteristics.
pub const IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE: u16 = 0x0040;
pub const IMAGE_DLLCHARACTERISTICS_NX_COMPAT: u16 = 0x0100;

/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4.3: Optional Header Data Directories.
pub const IMAGE_DIRECTORY_ENTRY_EXPORT: usize = 0;
pub const IMAGE_DIRECTORY_ENTRY_IMPORT: usize = 1;
pub const IMAGE_DIRECTORY_ENTRY_RESOURCE: usize = 2;
pub const IMAGE_DIRECTORY_ENTRY_EXCEPTION: usize = 3;
pub const IMAGE_DIRECTORY_ENTRY_SECURITY: usize = 4;
pub const IMAGE_DIRECTORY_ENTRY_BASERELOC: usize = 5;
pub const IMAGE_DIRECTORY_ENTRY_DEBUG: usize = 6;
pub const IMAGE_DIRECTORY_ENTRY_ARCHITECTURE: usize = 7;
pub const IMAGE_DIRECTORY_ENTRY_GLOBALPTR: usize = 8;
pub const IMAGE_DIRECTORY_ENTRY_TLS: usize = 9;
pub const IMAGE_DIRECTORY_ENTRY_LOAD_CONFIG: usize = 10;
pub const IMAGE_DIRECTORY_ENTRY_BOUND_IMPORT: usize = 11;
pub const IMAGE_DIRECTORY_ENTRY_IAT: usize = 12;
pub const IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT: usize = 13;
pub const IMAGE_DIRECTORY_ENTRY_COM_DESCRIPTOR: usize = 14;
pub const IMAGE_NUMBEROF_DIRECTORY_ENTRIES: usize = 16;

/// Microsoft PE and COFF Specification (Rev 11.0) Section 4.1: Section Flags (Characteristics).
pub const IMAGE_SCN_CNT_CODE: u32 = 0x0000_0020;
pub const IMAGE_SCN_CNT_INITIALIZED_DATA: u32 = 0x0000_0040;
pub const IMAGE_SCN_CNT_UNINITIALIZED_DATA: u32 = 0x0000_0080;
pub const IMAGE_SCN_MEM_DISCARDABLE: u32 = 0x0200_0000;
pub const IMAGE_SCN_MEM_NOT_CACHED: u32 = 0x0400_0000;
pub const IMAGE_SCN_MEM_NOT_PAGED: u32 = 0x0800_0000;
pub const IMAGE_SCN_MEM_SHARED: u32 = 0x1000_0000;
pub const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
pub const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
pub const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

/// Microsoft's page about `IMAGE_FILE_HEADER`: "the Windows loader limits the number of sections to 96".
pub const MAX_SECTIONS: u16 = 96;

/// A file's heads have to lie in so many of its first bytes. Whoever loads a file reads these first, and takes no memory for the rest before he has looked at them. The number is ours.
///
/// Bare: a count of bytes.
pub const MOST_HEADS: usize = 64 << 10;

/// Parsed DOS header.
/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.1: MS-DOS 2.0 Compatible EXE Header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DosHeader {
    /// Magic number, must be 0x5A4D ('MZ').
    pub e_magic: u16,
    /// Offset to the NT headers. Located at offset 0x3C in the DOS header.
    pub e_lfanew: u32,
}

/// Parsed COFF File Header.
/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.3: COFF File Header (Object and Image).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoffHeader {
    /// Target architecture machine type (IMAGE_FILE_MACHINE_AMD64 = 0x8664).
    pub machine: u16,
    /// Number of sections in the section table.
    pub number_of_sections: u16,
    /// Low 32 bits of POSIX time stamp indicating when file was created.
    pub time_date_stamp: u32,
    /// File offset of the COFF symbol table (0 for images).
    pub pointer_to_symbol_table: u32,
    /// Number of entries in symbol table (0 for images).
    pub number_of_symbols: u32,
    /// Size of the optional header that follows the file header.
    pub size_of_optional_header: u16,
    /// Characteristics flags indicating attributes of the file.
    pub characteristics: u16,
}

/// A data directory entry pointing to an image table.
/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4.3: Optional Header Data Directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataDirectory {
    /// Relative Virtual Address (RVA) of the table.
    pub virtual_address: Rva,
    /// Size of the table in bytes.
    pub size: u32,
}

impl DataDirectory {
    const NONE: DataDirectory = DataDirectory {
        virtual_address: Rva(0),
        size: 0,
    };
    /// Returns true if the data directory is present (non-zero RVA and size).
    #[inline]
    pub fn is_present(&self) -> bool {
        self.virtual_address != Rva(0) && self.size != 0
    }
}

/// Parsed Optional Header (PE32+ 64-bit).
/// Microsoft PE and COFF Specification (Rev 11.0) Section 3.4: Optional Header (Image Only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalHeader64 {
    /// Header format magic (IMAGE_NT_OPTIONAL_HDR64_MAGIC = 0x020B).
    pub magic: u16,
    /// Major linker version.
    pub major_linker_version: u8,
    /// Minor linker version.
    pub minor_linker_version: u8,
    /// Size of the code (.text) section.
    pub size_of_code: u32,
    /// Size of the initialized data section.
    pub size_of_initialized_data: u32,
    /// Size of the uninitialized data section (.bss).
    pub size_of_uninitialized_data: u32,
    /// Address of the entry point function RVA.
    pub address_of_entry_point: Rva,
    /// Address of the beginning-of-code section RVA.
    pub base_of_code: Rva,
    /// Preferred base virtual address of the image when loaded.
    pub image_base: u64,
    /// Alignment of sections in virtual memory (must be power of 2, typically 4096).
    pub section_alignment: u32,
    /// Alignment of sections in the image file (power of 2, typically 512).
    pub file_alignment: u32,
    /// Major operating system version required.
    pub major_operating_system_version: u16,
    /// Minor operating system version required.
    pub minor_operating_system_version: u16,
    /// Major image version.
    pub major_image_version: u16,
    /// Minor image version.
    pub minor_image_version: u16,
    /// Major subsystem version.
    pub major_subsystem_version: u16,
    /// Minor subsystem version.
    pub minor_subsystem_version: u16,
    /// Win32 version value (reserved, must be 0).
    pub win32_version_value: u32,
    /// Size of the image in bytes, including all headers, as loaded into memory.
    pub size_of_image: u32,
    /// Combined size of DOS stub, PE header, and section headers rounded up to FileAlignment.
    pub size_of_headers: u32,
    /// Image file checksum.
    pub check_sum: u32,
    /// Subsystem required to run this image (e.g. IMAGE_SUBSYSTEM_WINDOWS_CUI = 3).
    pub subsystem: u16,
    /// DLL characteristics flags.
    pub dll_characteristics: u16,
    /// Size of stack reserve.
    pub size_of_stack_reserve: u64,
    /// Size of stack commit.
    pub size_of_stack_commit: u64,
    /// Size of local heap space to reserve.
    pub size_of_heap_reserve: u64,
    /// Size of local heap space to commit.
    pub size_of_heap_commit: u64,
    /// Loader flags (reserved, must be 0).
    pub loader_flags: u32,
    /// Number of data-directory entries.
    pub number_of_rva_and_sizes: u32,
    /// Data directories array (up to 16 entries).
    pub data_directories: [DataDirectory; IMAGE_NUMBEROF_DIRECTORY_ENTRIES],
}

/// Parsed Section Header.
/// Microsoft PE and COFF Specification (Rev 11.0) Section 4: Section Table (Section Headers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionHeader {
    /// An 8-byte, null-padded UTF-8 / ASCII string.
    pub name: String,
    /// Total size of the section when loaded into memory. If the file says 0, it's the size of the bytes in the file: Windows takes it so
    /// (`image_rules.json`, "a section says that it has no size").
    pub virtual_size: u32,
    /// Virtual address of the section relative to ImageBase (RVA).
    pub virtual_address: Rva,
    /// Size of initialized data on disk.
    pub size_of_raw_data: u32,
    /// File pointer to the first page of the section within the COFF file.
    pub pointer_to_raw_data: u32,
    /// File pointer to relocation entries (0 for executable images).
    pub pointer_to_relocations: u32,
    /// File pointer to line-number entries.
    pub pointer_to_linenumbers: u32,
    /// Number of relocation entries (0 for executable images).
    pub number_of_relocations: u16,
    /// Number of line-number entries.
    pub number_of_linenumbers: u16,
    /// Flags that describe the characteristics of the section.
    pub characteristics: u32,
}

impl SectionHeader {
    /// Returns the virtual span of this section, aligned up to SectionAlignment.
    #[inline]
    pub fn aligned_virtual_span(&self, alignment: u32) -> u32 {
        align_up_u32(self.virtual_size, alignment)
    }

    /// So many bytes of the file go into memory. What a section has in the file beyond its own pages belongs to nobody.
    ///
    /// Bare: a count of bytes.
    pub fn bytes_in_memory(&self, alignment: u32) -> u32 {
        self.size_of_raw_data
            .min(self.aligned_virtual_span(alignment))
    }

    /// Returns the uninitialized bss span (virtual_size - size_of_raw_data if virtual_size > size_of_raw_data).
    #[inline]
    pub fn zero_fill_len(&self) -> u32 {
        self.virtual_size.saturating_sub(self.size_of_raw_data)
    }
}

/// Complete parsed headers of a PE32+ image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeHeaders {
    /// DOS header.
    pub dos: DosHeader,
    /// COFF file header.
    pub coff: CoffHeader,
    /// Optional header (PE32+).
    pub optional: OptionalHeader64,
    /// Section headers table.
    pub sections: Vec<SectionHeader>,
}

/// What somebody wants a file for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// It has to be one for a console.
    Program,
    /// It has to say that it's a library. Whether it's for a console only matters in a program ("Windows Subsystem").
    Library,
}
impl PeHeaders {
    /// Parses PE headers from raw file bytes and validates all constraints.
    pub fn parse(bytes: &[u8]) -> Result<Self, PeError> {
        Self::parse_as(bytes, Wanted::Program)
    }
    /// The same rules for a program and for a library, but for what [`Wanted`] says.
    pub fn parse_as(bytes: &[u8], wanted: Wanted) -> Result<Self, PeError> {
        Self::parse_first(bytes, bytes.len(), wanted)
    }
    /// The same for whoever has only the file's first bytes, and knows how long all of it is. Nobody looks behind the first [`MOST_HEADS`].
    ///
    /// Bare: a count of bytes.
    pub fn parse_first(first: &[u8], file_len: usize, wanted: Wanted) -> Result<Self, PeError> {
        let first = first.get(..MOST_HEADS).unwrap_or(first);
        let headers = Self::parse_raw(first)?;
        let size = headers.optional.size_of_headers;
        if size as usize > MOST_HEADS && !wrong!(HeadsHaveNoLimit) {
            return Err(PeError::HeadsTooLong { size });
        }
        let subsystem = headers.optional.subsystem;
        match wanted {
            Wanted::Program if subsystem != IMAGE_SUBSYSTEM_WINDOWS_CUI => {
                return Err(PeError::UnsupportedSubsystem(subsystem))
            }
            // Whether it's marked as one makes no difference on Windows when a program starts (`entry_points.json`).
            Wanted::Program | Wanted::Library => {}
        }
        headers.validate(file_len)?;
        Ok(headers)
    }

    /// Internal raw parser without cross-section and alignment validation.
    pub fn parse_raw(bytes: &[u8]) -> Result<Self, PeError> {
        // 1. DOS Header
        let raw_dos: RawDosHeader = Cursor::new(bytes).take().ok_or(PeError::FileTooSmall {
            expected: size_of::<RawDosHeader>(),
            actual: bytes.len(),
        })?;
        if raw_dos.e_magic != IMAGE_DOS_SIGNATURE {
            return Err(PeError::InvalidDosSignature(raw_dos.e_magic));
        }

        let pe_offset = raw_dos.e_lfanew as usize;
        if pe_offset < size_of::<RawDosHeader>() {
            return Err(PeError::InvalidPeOffset(pe_offset));
        }

        // 2. PE Signature & 3. COFF File Header (4 + 20 bytes)
        let mut cursor =
            Cursor::starting(bytes, pe_offset).ok_or(PeError::InvalidPeOffset(pe_offset))?;
        let pe_sig: [u8; 4] = cursor.take().ok_or(PeError::InvalidPeOffset(pe_offset))?;
        let raw_coff: RawCoffHeader = cursor.take().ok_or(PeError::InvalidPeOffset(pe_offset))?;
        if pe_sig != IMAGE_NT_SIGNATURE {
            return Err(PeError::InvalidPeSignature(pe_sig));
        }

        if raw_coff.machine != IMAGE_FILE_MACHINE_AMD64 {
            return Err(PeError::UnsupportedMachine(raw_coff.machine));
        }

        if (raw_coff.characteristics & IMAGE_FILE_EXECUTABLE_IMAGE) == 0 {
            return Err(PeError::NotAnExecutableImage(raw_coff.characteristics));
        }

        let coff = CoffHeader {
            machine: raw_coff.machine,
            number_of_sections: raw_coff.number_of_sections,
            time_date_stamp: raw_coff.time_date_stamp,
            pointer_to_symbol_table: raw_coff.pointer_to_symbol_table,
            number_of_symbols: raw_coff.number_of_symbols,
            size_of_optional_header: raw_coff.size_of_optional_header,
            characteristics: raw_coff.characteristics,
        };

        // 4. Optional Header (PE32+)
        let opt_size = raw_coff.size_of_optional_header as usize;
        let opt_bytes = cursor
            .bytes(opt_size)
            .ok_or(PeError::OptionalHeaderTooSmall {
                expected: size_of::<RawOptionalHeader64>(),
                actual: opt_size,
            })?;
        let mut opt_cursor = Cursor::new(opt_bytes);
        let raw_opt: RawOptionalHeader64 =
            opt_cursor.take().ok_or(PeError::OptionalHeaderTooSmall {
                expected: size_of::<RawOptionalHeader64>(),
                actual: opt_size,
            })?;
        if raw_opt.magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC {
            return Err(PeError::UnsupportedOptionalHeaderMagic(raw_opt.magic));
        }

        // Parse Data Directories (up to 16)
        let mut data_directories = [DataDirectory::NONE; IMAGE_NUMBEROF_DIRECTORY_ENTRIES];
        let num_dirs =
            (raw_opt.number_of_rva_and_sizes as usize).min(IMAGE_NUMBEROF_DIRECTORY_ENTRIES);
        for dir in data_directories.iter_mut().take(num_dirs) {
            let Some(raw_dir) = opt_cursor.take::<RawDataDirectory>() else {
                break;
            };
            *dir = DataDirectory {
                virtual_address: raw_dir.virtual_address,
                size: raw_dir.size,
            };
        }

        let optional = OptionalHeader64 {
            magic: raw_opt.magic,
            major_linker_version: raw_opt.major_linker_version,
            minor_linker_version: raw_opt.minor_linker_version,
            size_of_code: raw_opt.size_of_code,
            size_of_initialized_data: raw_opt.size_of_initialized_data,
            size_of_uninitialized_data: raw_opt.size_of_uninitialized_data,
            address_of_entry_point: raw_opt.address_of_entry_point,
            base_of_code: raw_opt.base_of_code,
            image_base: raw_opt.image_base,
            section_alignment: raw_opt.section_alignment,
            file_alignment: raw_opt.file_alignment,
            major_operating_system_version: raw_opt.major_operating_system_version,
            minor_operating_system_version: raw_opt.minor_operating_system_version,
            major_image_version: raw_opt.major_image_version,
            minor_image_version: raw_opt.minor_image_version,
            major_subsystem_version: raw_opt.major_subsystem_version,
            minor_subsystem_version: raw_opt.minor_subsystem_version,
            win32_version_value: raw_opt.win32_version_value,
            size_of_image: raw_opt.size_of_image,
            size_of_headers: raw_opt.size_of_headers,
            check_sum: raw_opt.check_sum,
            subsystem: raw_opt.subsystem,
            dll_characteristics: raw_opt.dll_characteristics,
            size_of_stack_reserve: raw_opt.size_of_stack_reserve,
            size_of_stack_commit: raw_opt.size_of_stack_commit,
            size_of_heap_reserve: raw_opt.size_of_heap_reserve,
            size_of_heap_commit: raw_opt.size_of_heap_commit,
            loader_flags: raw_opt.loader_flags,
            number_of_rva_and_sizes: raw_opt.number_of_rva_and_sizes,
            data_directories,
        };

        // 5. Section Table (40 bytes each)
        if coff.number_of_sections > MAX_SECTIONS && !wrong!(AnyNumberOfSections) {
            return Err(PeError::TooManySections {
                count: coff.number_of_sections,
                limit: MAX_SECTIONS,
            });
        }
        let count = usize::from(coff.number_of_sections);
        let corrupt = PeError::CorruptSectionTable {
            offset: pe_offset
                .saturating_add(4)
                .saturating_add(size_of::<RawCoffHeader>())
                .saturating_add(opt_size),
            count: coff.number_of_sections,
        };
        let mut sections = Vec::with_capacity(count);

        for _ in 0..count {
            let raw_sec: RawSectionHeader = cursor.take().ok_or(corrupt.clone())?;

            let name = raw_sec.name.split(|&b| b == 0).next().unwrap_or_default();
            let name = String::from_utf8_lossy(name).into_owned();

            let has_no_size = raw_sec.virtual_size == 0 && !wrong!(NoSizeIsNoSection);
            sections.push(SectionHeader {
                name,
                virtual_size: if has_no_size {
                    raw_sec.size_of_raw_data
                } else {
                    raw_sec.virtual_size
                },
                virtual_address: raw_sec.virtual_address,
                size_of_raw_data: raw_sec.size_of_raw_data,
                pointer_to_raw_data: raw_sec.pointer_to_raw_data,
                pointer_to_relocations: raw_sec.pointer_to_relocations,
                pointer_to_linenumbers: raw_sec.pointer_to_linenumbers,
                number_of_relocations: raw_sec.number_of_relocations,
                number_of_linenumbers: raw_sec.number_of_linenumbers,
                characteristics: raw_sec.characteristics,
            });
        }

        Ok(PeHeaders {
            dos: DosHeader {
                e_magic: raw_dos.e_magic,
                e_lfanew: raw_dos.e_lfanew,
            },
            coff,
            optional,
            sections,
        })
    }

    /// Performs validation of alignments, bounds, and overlaps.
    pub fn validate(&self, file_len: usize) -> Result<(), PeError> {
        let opt = &self.optional;

        // Section alignment must be >= 4096 (standard x86_64 page size)
        if opt.section_alignment < 4096 || !opt.section_alignment.is_power_of_two() {
            return Err(PeError::InvalidAlignment {
                section_alignment: opt.section_alignment,
                file_alignment: opt.file_alignment,
            });
        }

        // File alignment must be power of 2 between 512 and section_alignment
        if opt.file_alignment < 512
            || !opt.file_alignment.is_power_of_two()
            || opt.file_alignment > opt.section_alignment
        {
            return Err(PeError::InvalidAlignment {
                section_alignment: opt.section_alignment,
                file_alignment: opt.file_alignment,
            });
        }

        // SizeOfImage must be multiple of SectionAlignment
        if opt.size_of_image == 0 || !opt.size_of_image.is_multiple_of(opt.section_alignment) {
            return Err(PeError::InvalidImageSize {
                size: opt.size_of_image,
                alignment: opt.section_alignment,
            });
        }

        // SizeOfHeaders must fit within SizeOfImage
        if opt.size_of_headers > opt.size_of_image {
            return Err(PeError::InvalidImageSize {
                size: opt.size_of_image,
                alignment: opt.section_alignment,
            });
        }

        // Entry point RVA check: if non-zero, must be within SizeOfImage
        if opt.address_of_entry_point != Rva(0)
            && opt.address_of_entry_point >= Rva(opt.size_of_image)
        {
            return Err(PeError::OutOfBoundsRva {
                rva: opt.address_of_entry_point,
                context: "AddressOfEntryPoint exceeds SizeOfImage",
            });
        }

        // Validate sections and detect overlaps
        let mut sorted: Vec<_> = self.sections.iter().collect();
        // It sorts in place: a program has at most 96, and our `ntdll` has no room on its stack for more. Two at one place keep their order.
        sorted.sort_unstable_by_key(|sec| (sec.virtual_address, core::ptr::from_ref(*sec)));
        let after = sorted.iter().skip(1).map(Some).chain([None]);

        for (sec, next_sec) in sorted.iter().zip(after) {
            // Section raw data check
            if sec.size_of_raw_data > 0 {
                let raw_end = (sec.pointer_to_raw_data as usize)
                    .checked_add(sec.size_of_raw_data as usize)
                    .ok_or_else(|| PeError::InvalidSectionBounds {
                        name: sec.name.clone(),
                        rva: sec.virtual_address,
                        virtual_size: sec.virtual_size,
                        raw_size: sec.size_of_raw_data,
                    })?;
                if raw_end > file_len && !wrong!(ASectionGoesPastTheFile) {
                    return Err(PeError::InvalidSectionBounds {
                        name: sec.name.clone(),
                        rva: sec.virtual_address,
                        virtual_size: sec.virtual_size,
                        raw_size: sec.size_of_raw_data,
                    });
                }
            }

            // Virtual span check: section cannot overlap headers
            if sec.virtual_address < Rva(opt.size_of_headers) {
                return Err(PeError::HeaderSectionOverlap {
                    section: sec.name.clone(),
                    sec_rva: sec.virtual_address,
                    size_of_headers: opt.size_of_headers,
                });
            }

            // "They must be a multiple of the SectionAlignment value in the optional header" ("Section Table (Section Headers)"). Otherwise two of them could share a page, and with it its rights.
            if !sec.virtual_address.0.is_multiple_of(opt.section_alignment)
                && !wrong!(ASectionBeginsAnywhere)
            {
                return Err(PeError::InvalidSectionBounds {
                    name: sec.name.clone(),
                    rva: sec.virtual_address,
                    virtual_size: sec.virtual_size,
                    raw_size: sec.size_of_raw_data,
                });
            }

            // Virtual span must not overflow or exceed SizeOfImage
            let span = sec.aligned_virtual_span(opt.section_alignment);
            let sec_end =
                sec.virtual_address
                    .behind(span)
                    .ok_or_else(|| PeError::InvalidSectionBounds {
                        name: sec.name.clone(),
                        rva: sec.virtual_address,
                        virtual_size: sec.virtual_size,
                        raw_size: sec.size_of_raw_data,
                    })?;

            if sec_end > Rva(opt.size_of_image) {
                return Err(PeError::InvalidSectionBounds {
                    name: sec.name.clone(),
                    rva: sec.virtual_address,
                    virtual_size: sec.virtual_size,
                    raw_size: sec.size_of_raw_data,
                });
            }

            // Check overlap with next sorted section
            if let Some(next_sec) = next_sec {
                if sec_end > next_sec.virtual_address {
                    let next_span = next_sec.aligned_virtual_span(opt.section_alignment);
                    return Err(PeError::OverlappingSections {
                        first: sec.name.clone(),
                        second: next_sec.name.clone(),
                        first_span: (sec.virtual_address.0, sec_end.0),
                        second_span: (
                            next_sec.virtual_address.0,
                            next_sec.virtual_address.0.saturating_add(next_span),
                        ),
                    });
                }
            }
        }

        // Validate data directories: if present, must fall within SizeOfImage. Windows doesn't look where delayed imports lie (`late_delayed.json`).
        for (i, dir) in opt.data_directories.iter().enumerate() {
            let matters =
                i != IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT || wrong!(TheLoaderReadsDelayedImports);
            if dir.is_present() && matters {
                let dir_end = dir
                    .virtual_address
                    .behind(dir.size)
                    .ok_or(PeError::MalformedDataDirectory { entry: i })?;
                if dir_end > Rva(opt.size_of_image) {
                    return Err(PeError::MalformedDataDirectory { entry: i });
                }
            }
        }

        Ok(())
    }

    /// The same heads for a file whose bytes lie in memory already, each section in its place. Every reader here takes them together with that memory, and finds what it would find in the file.
    pub fn in_place(&self) -> PeHeaders {
        let mut its = self.clone();
        for sec in &mut its.sections {
            sec.size_of_raw_data = sec.bytes_in_memory(its.optional.section_alignment);
            if !wrong!(MemoryIsReadLikeAFile) {
                sec.pointer_to_raw_data = sec.virtual_address.0
            }
        }
        its
    }

    /// The parts of the program, for [`Image::in_file`](carrick_nt_abi::Image::in_file): the heads and each section. `file` is what these heads were read from.
    pub fn parts<'a>(&self, file: &'a [u8]) -> Vec<Part<'a>> {
        let piece = |from: u32, len: u32| {
            let rest = file.get(from as usize..).unwrap_or_default();
            let goes_on = wrong!(AListGoesOnInTheNextSection);
            rest.get(..len as usize)
                .filter(|_| !goes_on)
                .unwrap_or(rest)
        };
        let heads = self.optional.size_of_headers;
        let heads = Part {
            at: Rva(0),
            len: heads,
            file: piece(0, heads),
        };
        let sections = self.sections.iter().map(|sec| Part {
            at: sec.virtual_address,
            len: if wrong!(NoZerosFollow) {
                sec.size_of_raw_data
            } else {
                sec.aligned_virtual_span(self.optional.section_alignment)
            },
            file: piece(sec.pointer_to_raw_data, sec.size_of_raw_data),
        });
        core::iter::once(heads).chain(sections).collect()
    }

    /// Returns a reference to the specified data directory.
    #[inline]
    pub fn data_directory(&self, entry: usize) -> Option<&DataDirectory> {
        self.optional.data_directories.get(entry)
    }
}

/// Helper function to align up a u32 value to an alignment (power of 2).
#[inline]
pub fn align_up_u32(val: u32, alignment: u32) -> u32 {
    let Some(mask) = alignment.checked_sub(1) else {
        return val;
    };
    (val.saturating_add(mask)) & !mask
}

/// Helper function to align up a u64 value to an alignment (power of 2).
#[inline]
pub fn align_up_u64(val: u64, alignment: u64) -> u64 {
    let Some(mask) = alignment.checked_sub(1) else {
        return val;
    };
    (val.saturating_add(mask)) & !mask
}

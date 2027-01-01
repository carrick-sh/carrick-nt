//! Typed error definitions for PE parsing, relocation, import resolution, and memory mapping.
//!
//! Conforms to Microsoft PE and COFF Specification (Rev 11.0).

use crate::{plan::VirtualAddress, MOST_HEADS};
use alloc::string::String;
use carrick_nt_abi::Rva;
use core::fmt;

/// Top-level error for PE parsing, validation, and mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeError {
    /// File is too small to contain the required structure.
    FileTooSmall { expected: usize, actual: usize },
    /// Invalid DOS magic number (expected 0x5A4D 'MZ').
    /// PE Specification Section 3.1: MS-DOS 2.0 Compatible EXE Header.
    InvalidDosSignature(u16),
    /// e_lfanew points outside the file or is before the DOS header end (0x40).
    /// PE Specification Section 3.1: e_lfanew is offset 0x3C to NT headers.
    InvalidPeOffset(usize),
    /// Invalid PE signature (expected b"PE\0\0" = 0x00004550).
    /// PE Specification Section 3.3: Signature (Image Only).
    InvalidPeSignature([u8; 4]),
    /// The file says that its heads are longer than [`MOST_HEADS`].
    HeadsTooLong { size: u32 },
    /// More sections than the Windows loader takes.
    TooManySections { count: u16, limit: u16 },
    /// Unsupported machine architecture (expected AMD64 0x8664).
    /// PE Specification Section 3.3.1: Machine Types.
    UnsupportedMachine(u16),
    /// File is not marked as an executable image.
    /// PE Specification Section 3.3.2: Characteristics (IMAGE_FILE_EXECUTABLE_IMAGE = 0x0002).
    NotAnExecutableImage(u16),
    /// Optional header magic mismatch (expected PE32+ 0x020B).
    /// PE Specification Section 3.4.1: Optional Header Standard Fields.
    UnsupportedOptionalHeaderMagic(u16),
    /// Optional header is too small to contain declared fields.
    OptionalHeaderTooSmall { expected: usize, actual: usize },
    /// Subsystem is not supported (milestone M1 supports WINDOWS_CUI = 3).
    /// PE Specification Section 3.4.2: Windows Subsystem.
    UnsupportedSubsystem(u16),
    /// The file wants to lie at a place that is no multiple of 64 KiB.
    OddPlace(u64),
    /// Invalid alignment parameters. Section alignment must be >= 4096 and >= file alignment.
    /// PE Specification Section 3.4.2: SectionAlignment and FileAlignment.
    InvalidAlignment {
        section_alignment: u32,
        file_alignment: u32,
    },
    /// SizeOfImage is not a multiple of SectionAlignment or is too small.
    /// PE Specification Section 3.4.2: SizeOfImage.
    InvalidImageSize { size: u32, alignment: u32 },
    /// Section table contains invalid or truncated headers.
    /// PE Specification Section 4: Section Table.
    CorruptSectionTable { offset: usize, count: u16 },
    /// Section headers overlap with image headers.
    HeaderSectionOverlap {
        section: String,
        sec_rva: Rva,
        size_of_headers: u32,
    },
    /// Two sections overlap in virtual address space.
    /// PE Specification Section 4: Section Table.
    OverlappingSections {
        first: String,
        second: String,
        first_span: (u32, u32),
        second_span: (u32, u32),
    },
    /// Section has invalid bounds (RVA or size exceeds image limits or integer overflow).
    InvalidSectionBounds {
        name: String,
        rva: Rva,
        virtual_size: u32,
        raw_size: u32,
    },
    /// Out-of-bounds Relative Virtual Address (RVA).
    OutOfBoundsRva { rva: Rva, context: &'static str },
    /// Data directory entry is out of bounds or malformed.
    /// PE Specification Section 3.4.3: Data Directories.
    MalformedDataDirectory { entry: usize },
    /// Relocation processing error.
    /// PE Specification Section 6.6: The .reloc Section.
    Relocation(RelocationError),
    /// Import directory or thunk resolution error.
    /// PE Specification Section 6.4: The .idata Section.
    Import(ImportError),
    /// The list of what a library offers is damaged.
    /// PE Specification Section 6.3: The .edata Section.
    Export(ExportError),
    /// Thread Local Storage directory error.
    /// PE Specification Section 6.7: The .tls Section.
    Tls(TlsError),
    /// Mapping plan generation or application error.
    Mapping(MappingError),
}

/// Errors occurring during base relocation processing.
/// Conforms to PE Specification Section 6.6: The .reloc Section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelocationError {
    /// Relocation directory bounds exceed file or image.
    DirectoryOutOfBounds { rva: Rva, size: u32 },
    /// Invalid relocation block header.
    InvalidBlockHeader { rva: Rva },
    /// Block size is less than header size (8 bytes) or not a multiple of 2.
    /// PE Specification Section 6.6: Block Size must include the 8-byte header.
    BlockSizeTooSmall(u32),
    /// Block size claims more bytes than remain in the relocation table.
    BlockExceedsDirectory { block_size: u32, remaining: usize },
    /// Unsupported relocation type encountered.
    /// PE Specification Section 6.6.2: Base Relocation Types.
    UnsupportedRelocationType(u8),
    /// Relocation target RVA falls outside of valid sections or image bounds.
    RelocationTargetOutOfBounds { target_rva: Rva },
}

/// Errors occurring during import directory resolution.
/// Conforms to PE Specification Section 6.4: The .idata Section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Import directory bounds exceed file or image.
    DirectoryOutOfBounds { rva: Rva, size: u32 },
    /// Import descriptor entry truncated or unmapped.
    DescriptorOutOfBounds { rva: Rva },
    /// DLL name RVA does not point within any valid mapped section.
    UnmappedDllNameRva(Rva),
    /// DLL name string is not null-terminated within section bounds.
    InvalidDllName(Rva),
    /// Import Lookup Table or Import Address Table RVA is unmapped.
    UnmappedThunkRva(Rva),
    /// Hint/Name table entry RVA does not point within any mapped section.
    /// PE Specification Section 6.4: Hint/Name Table (IMAGE_IMPORT_BY_NAME).
    UnmappedImportByNameRva(Rva),
    /// Symbol could not be resolved by the export provider.
    SymbolNotFound { dll: String, symbol: String },
    /// Ordinal could not be resolved by the export provider.
    OrdinalNotFound { dll: String, ordinal: u16 },
    /// The library is there, and whoever provides it gives its functions only by their names.
    OnlyByName { dll: String, ordinal: u16 },
    /// A library sends the function on to this one of another library, and no list of imports names that. Whether there is a file nobody has looked.
    SentOnToNobody { dll: String, symbol: String },
    /// A function is sent on and on, and the last one would be in this library.
    SentOnWithoutEnd { dll: String },
    /// An import DLL or symbol name exceeds the configured length limit.
    NameTooLong { rva: Rva, limit: usize },
    /// The import table exceeds the configured import count limit.
    TooManyImports { limit: usize },
    /// The file ends before a list of functions does. A zero ends it.
    /// PE Specification Section 6.4.2: Import Lookup Table.
    NoEnd { rva: Rva },
    /// An entry for delayed imports has no library, no list of functions, or no place for their addresses.
    /// PE Specification: The Delay-Load Directory Table.
    DelayedInPart { rva: Rva },
}

/// Errors occurring during export directory parsing.
/// Conforms to PE Specification Section 6.3: The .edata Section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// Export directory bounds exceed file or image.
    DirectoryOutOfBounds { rva: Rva, size: u32 },
    /// Export directory header is truncated or out of bounds.
    HeaderOutOfBounds { rva: Rva },
    /// An RVA within the export directory does not point within any mapped section.
    UnmappedRva { rva: Rva, context: &'static str },
    /// ASCII name or forwarder string is not null-terminated within section bounds.
    InvalidString { rva: Rva },
    /// All names together are longer than the file, so some of them share their text. No linker writes that.
    NamesTooLong { limit: usize },
    /// A name, or the text of a function that is sent on, is longer than any name in a list of imports can be.
    NameTooLong { rva: Rva, limit: usize },
    /// There are more functions or more names than there are numbers for them.
    TooMany { limit: usize },
    /// A name is for the function with this place in the list, and there is none.
    NameWithoutFunction { index: u16 },
    /// Some functions have a number of more than 16 bits. The first number is `base`.
    NumberTooLarge { base: u32 },
}

/// Errors occurring during TLS directory parsing.
/// Conforms to PE Specification Section 6.7: The .tls Section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TlsError {
    /// TLS directory bounds exceed file or image.
    DirectoryOutOfBounds { rva: Rva, size: u32 },
    /// TLS directory header is smaller than IMAGE_TLS_DIRECTORY64 (40 bytes).
    DirectoryTooSmall { expected: usize, actual: usize },
    /// Raw data address range is inverted (start > end).
    InvalidRawDataRange { start: u64, end: u64 },
    /// Callback array address is unmapped.
    UnmappedCallbackAddress(u64),
    /// The file ends before the list of callbacks does.
    NoEnd { rva: Rva },
    /// The first bytes of its data, or the place for its number, are no part of the file.
    OutsideOfTheFile(VirtualAddress),
}

/// Errors occurring during mapping plan generation and buffer application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MappingError {
    /// Buffer provided for mapping is smaller than required SizeOfImage.
    BufferTooSmall { required: usize, actual: usize },
    /// Raw data offset and size exceed file bounds.
    RawDataExceedsFile {
        name: String,
        offset: u64,
        size: u64,
        file_len: usize,
    },
    /// Region bounds exceed total image virtual size.
    RegionOutOfBounds { name: String, va: u64, size: u64 },
    /// The table of relocations is wrong.
    Relocation(RelocationError),
}

impl From<RelocationError> for PeError {
    fn from(e: RelocationError) -> Self {
        PeError::Relocation(e)
    }
}

impl From<ImportError> for PeError {
    fn from(e: ImportError) -> Self {
        PeError::Import(e)
    }
}

impl From<ExportError> for PeError {
    fn from(e: ExportError) -> Self {
        PeError::Export(e)
    }
}

impl From<TlsError> for PeError {
    fn from(e: TlsError) -> Self {
        PeError::Tls(e)
    }
}

impl From<MappingError> for PeError {
    fn from(e: MappingError) -> Self {
        PeError::Mapping(e)
    }
}

impl fmt::Display for PeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PeError::FileTooSmall { expected, actual } => {
                write!(
                    f,
                    "file too small: expected >= {expected} bytes, got {actual}"
                )
            }
            PeError::InvalidDosSignature(magic) => {
                write!(
                    f,
                    "invalid DOS signature: expected 0x5a4d ('MZ'), got 0x{magic:04x}"
                )
            }
            PeError::InvalidPeOffset(off) => {
                write!(f, "invalid PE offset (e_lfanew = 0x{off:x})")
            }
            PeError::InvalidPeSignature(sig) => {
                write!(f, "invalid PE signature: expected 'PE\\0\\0', got {sig:?}")
            }
            PeError::HeadsTooLong { size } => {
                write!(
                    f,
                    "heads of {size} bytes, and nobody reads more than {MOST_HEADS}"
                )
            }
            PeError::TooManySections { count, limit } => {
                write!(f, "{count} sections, and Windows takes at most {limit}")
            }
            PeError::UnsupportedMachine(m) => {
                write!(
                    f,
                    "unsupported machine architecture: expected AMD64 (0x8664), got 0x{m:04x}"
                )
            }
            PeError::NotAnExecutableImage(chars) => {
                write!(
                    f,
                    "image is not marked as executable (characteristics: 0x{chars:04x})"
                )
            }
            PeError::UnsupportedOptionalHeaderMagic(m) => {
                write!(
                    f,
                    "unsupported optional header magic: expected PE32+ (0x020b), got 0x{m:04x}"
                )
            }
            PeError::OptionalHeaderTooSmall { expected, actual } => {
                write!(
                    f,
                    "optional header too small: expected >= {expected}, got {actual}"
                )
            }
            PeError::OddPlace(at) => {
                write!(
                    f,
                    "it wants to lie at {at:#x}, which is no multiple of 64 KiB"
                )
            }
            PeError::UnsupportedSubsystem(s) => {
                write!(
                    f,
                    "unsupported subsystem: expected Windows CUI (3), got {s}"
                )
            }
            PeError::InvalidAlignment {
                section_alignment,
                file_alignment,
            } => {
                write!(f, "invalid alignment: section alignment {section_alignment:#x}, file alignment {file_alignment:#x}")
            }
            PeError::InvalidImageSize { size, alignment } => {
                write!(f, "invalid image size {size:#x}: not a multiple of section alignment {alignment:#x}")
            }
            PeError::CorruptSectionTable { offset, count } => {
                write!(
                    f,
                    "corrupt section table at offset {offset:#x} with {count} sections"
                )
            }
            PeError::HeaderSectionOverlap {
                section,
                sec_rva,
                size_of_headers,
            } => {
                write!(f, "section '{section}' at RVA {sec_rva} overlaps headers (size: {size_of_headers:#x})")
            }
            PeError::OverlappingSections {
                first,
                second,
                first_span,
                second_span,
            } => {
                write!(
                    f,
                    "sections overlap: '{first}' [{:#x}..{:#x}) and '{second}' [{:#x}..{:#x})",
                    first_span.0, first_span.1, second_span.0, second_span.1
                )
            }
            PeError::InvalidSectionBounds {
                name,
                rva,
                virtual_size,
                raw_size,
            } => {
                write!(f, "invalid section bounds for '{name}': RVA {rva}, vsize {virtual_size:#x}, raw {raw_size:#x}")
            }
            PeError::OutOfBoundsRva { rva, context } => {
                write!(f, "out of bounds RVA {rva} in context: {context}")
            }
            PeError::MalformedDataDirectory { entry } => {
                write!(f, "malformed data directory at index {entry}")
            }
            PeError::Relocation(e) => write!(f, "relocation error: {e}"),
            PeError::Import(e) => write!(f, "import error: {e}"),
            PeError::Tls(e) => write!(f, "tls error: {e}"),
            PeError::Export(e) => write!(f, "export error: {e}"),
            PeError::Mapping(e) => write!(f, "mapping error: {e}"),
        }
    }
}

impl fmt::Display for RelocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RelocationError::DirectoryOutOfBounds { rva, size } => {
                write!(
                    f,
                    "relocation directory bounds out of image: RVA {rva}, size {size:#x}"
                )
            }
            RelocationError::InvalidBlockHeader { rva } => {
                write!(f, "invalid relocation block header at RVA {rva}")
            }
            RelocationError::BlockSizeTooSmall(size) => {
                write!(
                    f,
                    "relocation block size {size:#x} is smaller than minimum (8 bytes)"
                )
            }
            RelocationError::BlockExceedsDirectory {
                block_size,
                remaining,
            } => {
                write!(f, "relocation block size {block_size:#x} exceeds remaining directory {remaining:#x}")
            }
            RelocationError::UnsupportedRelocationType(t) => {
                write!(f, "unsupported base relocation type {t}")
            }
            RelocationError::RelocationTargetOutOfBounds { target_rva } => {
                write!(f, "relocation target RVA {target_rva} is out of bounds")
            }
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::DirectoryOutOfBounds { rva, size } => {
                write!(
                    f,
                    "import directory bounds out of image: RVA {rva}, size {size:#x}"
                )
            }
            ImportError::DescriptorOutOfBounds { rva } => {
                write!(f, "import descriptor at RVA {rva} exceeds table bounds")
            }
            ImportError::UnmappedDllNameRva(rva) => {
                write!(f, "import DLL name RVA {rva} is not within any section")
            }
            ImportError::InvalidDllName(rva) => {
                write!(f, "import DLL name string at RVA {rva} is invalid")
            }
            ImportError::UnmappedThunkRva(rva) => {
                write!(f, "import thunk table RVA {rva} is unmapped")
            }
            ImportError::UnmappedImportByNameRva(rva) => {
                write!(f, "import name RVA {rva} is not within any section")
            }
            ImportError::SymbolNotFound { dll, symbol } => {
                write!(f, "symbol '{symbol}' from '{dll}' could not be resolved")
            }
            ImportError::OrdinalNotFound { dll, ordinal } => {
                write!(f, "ordinal #{ordinal} from '{dll}' could not be resolved")
            }
            ImportError::SentOnToNobody { dll, symbol } => {
                write!(
                    f,
                    "a function is sent on to '{symbol}' of '{dll}', and nobody has named that library"
                )
            }
            ImportError::SentOnWithoutEnd { dll } => {
                write!(
                    f,
                    "a function is sent on without an end, and '{dll}' would be next"
                )
            }
            ImportError::OnlyByName { dll, ordinal } => {
                write!(
                    f,
                    "'{dll}' gives no function by its number, and #{ordinal} is wanted"
                )
            }
            ImportError::NameTooLong { rva, limit } => {
                write!(f, "import name at RVA {rva} exceeds limit of {limit} bytes")
            }
            ImportError::TooManyImports { limit } => {
                write!(f, "import count exceeds limit of {limit}")
            }
            ImportError::DelayedInPart { rva } => {
                write!(
                    f,
                    "the delayed import at RVA {rva} has only some of its parts"
                )
            }
            ImportError::NoEnd { rva } => {
                write!(f, "the import list at RVA {rva} has no end")
            }
        }
    }
}

impl fmt::Display for TlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TlsError::DirectoryOutOfBounds { rva, size } => {
                write!(f, "TLS directory out of bounds: RVA {rva}, size {size:#x}")
            }
            TlsError::DirectoryTooSmall { expected, actual } => {
                write!(
                    f,
                    "TLS directory too small: expected {expected}, actual {actual}"
                )
            }
            TlsError::InvalidRawDataRange { start, end } => {
                write!(
                    f,
                    "TLS raw data range invalid: start {start:#x} > end {end:#x}"
                )
            }
            TlsError::NoEnd { rva } => {
                write!(f, "the callbacks at RVA {rva} have no end")
            }
            TlsError::OutsideOfTheFile(at) => {
                write!(
                    f,
                    "thread data or its number at {:#x} isn't in the file",
                    at.as_u64()
                )
            }
            TlsError::UnmappedCallbackAddress(va) => {
                write!(f, "TLS callback array at {va:#x} is unmapped")
            }
        }
    }
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::DirectoryOutOfBounds { rva, size } => {
                write!(
                    f,
                    "export directory out of bounds: RVA {rva}, size {size:#x}"
                )
            }
            ExportError::HeaderOutOfBounds { rva } => {
                write!(f, "export directory header out of bounds at RVA {rva}")
            }
            ExportError::UnmappedRva { rva, context } => {
                write!(f, "export {context} RVA {rva} is unmapped")
            }
            ExportError::InvalidString { rva } => {
                write!(f, "export string at RVA {rva} is not null-terminated")
            }
            ExportError::NameTooLong { rva, limit } => {
                write!(f, "export string at RVA {rva} is longer than {limit} bytes")
            }
            ExportError::TooMany { limit } => {
                write!(f, "there are more than {limit} functions or names")
            }
            ExportError::NameWithoutFunction { index } => {
                write!(
                    f,
                    "a name is for function {index} of the list, and there is none"
                )
            }
            ExportError::NumberTooLarge { base } => {
                write!(f, "exports from number {base} on don't fit into 16 bits")
            }
            ExportError::NamesTooLong { limit } => {
                write!(
                    f,
                    "all exported names together are longer than the file ({limit} bytes)"
                )
            }
        }
    }
}

impl fmt::Display for MappingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MappingError::Relocation(why) => write!(f, "relocation error: {why}"),
            MappingError::BufferTooSmall { required, actual } => {
                write!(
                    f,
                    "mapping buffer too small: required {required}, actual {actual}"
                )
            }
            MappingError::RawDataExceedsFile {
                name,
                offset,
                size,
                file_len,
            } => {
                write!(f, "raw data for section '{name}' [{offset:#x}..{:#x}) exceeds file length {file_len:#x}",
                    offset.saturating_add(*size))
            }
            MappingError::RegionOutOfBounds { name, va, size } => {
                write!(
                    f,
                    "mapped region '{name}' at {va:#x} with size {size:#x} exceeds image span"
                )
            }
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for PeError {}

#[cfg(feature = "std")]
impl std::error::Error for RelocationError {}

#[cfg(feature = "std")]
impl std::error::Error for ImportError {}

#[cfg(feature = "std")]
impl std::error::Error for ExportError {}

#[cfg(feature = "std")]
impl std::error::Error for TlsError {}

#[cfg(feature = "std")]
impl std::error::Error for MappingError {}

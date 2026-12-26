//! Clean-room PE/COFF loader and memory mapping planner for Carrick NT.
//!
//! Conforms strictly to:
//! - Microsoft PE and COFF Specification (Rev 11.0)
//! - Microsoft Learn: x64 Software Conventions
//! - Microsoft Learn: the pages about PEB, TEB and RTL_USER_PROCESS_PARAMETERS
//!
//! Provides a pure, host-testable library (VM-free) that:
//! 1. Parses and validates DOS, COFF, Optional PE32+, and Section headers.
//! 2. Plans section mappings with typed PageProtection, VirtualAddress, and alignment.
//! 3. Evaluates and applies base relocations (.reloc) for dynamic base / ASLR binaries.
//! 4. Resolves imports against a pluggable ExportProvider (with stub providers for testing).
//! 5. Parses Thread Local Storage (.tls) directories and callbacks.
//! 6. Constructs initial user-mode runtime memory structures (TEB, PEB, Process Parameters).

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod error;
pub mod exports;
pub mod headers;
pub mod imports;
pub mod mapper;
pub mod plan;
pub mod process_memory;
pub mod relocations;
pub mod tls;

// Re-export primary types for ease of use
pub use error::{ExportError, ImportError, MappingError, PeError, RelocationError, TlsError};
pub use exports::{
    parse_export_directory, ExportDirectoryInfo, ExportEntry, ExportTarget, PeExportProvider,
};
pub use headers::{
    DataDirectory, DosHeader, OptionalHeader64, PeHeaders, SectionHeader, IMAGE_DOS_SIGNATURE,
    IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC, IMAGE_NT_SIGNATURE,
    IMAGE_SUBSYSTEM_WINDOWS_CUI,
};
pub use imports::{
    parse_all_imports, parse_and_resolve_imports, parse_delay_import_directory,
    parse_import_directory, ExportProvider, ImportKind, ImportSymbol, ImportSymbolRef, RawImport,
    StubExportProvider, MAX_IMPORTS, MAX_IMPORT_NAME_LEN,
};
pub use mapper::PeLoader;
pub use plan::{
    FileRange, ImportBinding, MappedRegion, MappingPlan, PageProtection, RelocationDelta,
    VirtualAddress, VirtualRange,
};
pub use process_memory::{
    encode_command_line, encode_environment_block, ProcessMemoryConfig, ProcessMemoryImage,
};
pub use relocations::{BaseRelocationBlock, RelocationType};
pub use tls::TlsDirectoryInfo;

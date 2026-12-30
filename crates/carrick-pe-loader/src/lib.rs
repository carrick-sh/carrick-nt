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
// This crate reads somebody's file. Nothing may panic, wrap or lose bits, whatever the file says, and `scripts/lint.sh` lets no warning
// pass. A module that needs an exception says so where it's declared.
#![warn(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::string_slice,
    clippy::todo,
    clippy::unimplemented,
    clippy::unreachable,
    clippy::unwrap_used
)]

extern crate alloc;

pub mod error;
pub mod exports;
pub mod headers;
pub mod imports;
pub mod library;
pub mod limits;
pub mod mapper;
#[cfg(carrick_planted)]
pub mod mistakes;
pub mod plan;
#[expect(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "it writes what a new program finds in its memory, and reads nobody's file"
)]
pub mod process_memory;
pub mod relocations;
pub mod tls;

// Re-export primary types for ease of use
pub use carrick_nt_abi::Rva;
pub use error::{ExportError, ImportError, MappingError, PeError, RelocationError, TlsError};
pub use exports::{
    count_exports, parse_export_directory, ExportDirectoryInfo, ExportEntry, ExportTarget,
    PeExportProvider,
};
pub use headers::{
    DataDirectory, DosHeader, OptionalHeader64, PeHeaders, SectionHeader, Wanted,
    IMAGE_DOS_SIGNATURE, IMAGE_FILE_MACHINE_AMD64, IMAGE_NT_OPTIONAL_HDR64_MAGIC,
    IMAGE_NT_SIGNATURE, IMAGE_SUBSYSTEM_WINDOWS_CUI,
};
pub use imports::{
    parse_all_imports, parse_and_resolve_imports, parse_delay_import_directory,
    parse_import_directory, parse_named_libraries, ExportProvider, ImportKind, ImportSymbol,
    ImportSymbolRef, NamedLibrary, RawImport, StubExportProvider, MAX_IMPORTS, MAX_IMPORT_NAME_LEN,
};
pub use library::{file_name, library_heads, BadLibrary, RUNTIME};
pub use limits::{Left, Limit};
pub use mapper::PeLoader;
pub use plan::{
    FileRange, ImportBinding, MappedRegion, MappingPlan, PageProtection, VirtualAddress,
    VirtualRange,
};
pub use process_memory::{
    encode_command_line, encode_environment_block, ProcessMemoryConfig, ProcessMemoryImage,
};
pub use relocations::{Places, Relocations};
pub use tls::TlsDirectoryInfo;

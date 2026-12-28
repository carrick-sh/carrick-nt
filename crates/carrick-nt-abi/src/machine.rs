//! What a program hears about its machine and its handles.
//!
//! Citations:
//! - Microsoft Learn: SYSTEM_INFO structure, GetFileType function
use crate::GuestVa;
use core::mem::{offset_of, size_of};

/// `FILE_TYPE_CHAR` and `FILE_TYPE_PIPE`. There are no files yet.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleKind {
    /// "A character file, typically an LPT device or a console."
    Device = 2,
    /// "A socket, a named pipe, or an anonymous pipe."
    Pipe = 3,
}
impl HandleKind {
    /// Bare: as `GetFileType` returns it.
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// `SYSTEM_INFO`.
///
/// Bare: counts and numbers, as the page has them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemInfo {
    pub architecture: u16,
    pub reserved: u16,
    pub page_size: u32,
    pub lowest: GuestVa,
    pub highest: GuestVa,
    /// A bit for each CPU.
    pub cpus: u64,
    pub count: u32,
    pub kind: u32,
    /// "The granularity for the starting address at which virtual memory can be allocated."
    pub granularity: u32,
    /// The CPU's family.
    pub level: u16,
    /// Its model, and its stepping in the lower byte.
    pub revision: u16,
}
impl SystemInfo {
    /// `PROCESSOR_ARCHITECTURE_AMD64` and `PROCESSOR_AMD_X8664`.
    pub const AMD64: (u16, u32) = (9, 8664);
}
const _: () = {
    assert!(size_of::<SystemInfo>() == 48);
    assert!(offset_of!(SystemInfo, cpus) == 24);
    assert!(offset_of!(SystemInfo, granularity) == 40);
};

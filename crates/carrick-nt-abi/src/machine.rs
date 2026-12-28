//! What a program hears about its machine and its handles.
//!
//! Citations:
//! - Microsoft Learn: SYSTEM_INFO structure, GetFileType function
use crate::GuestVa;
use core::mem::{offset_of, size_of};

/// `FILE_TYPE_DISK`, `FILE_TYPE_CHAR` and `FILE_TYPE_PIPE`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleKind {
    /// "A disk file."
    File = 1,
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

/// `OSVERSIONINFOW`.
///
/// Bare: numbers, as the page has them, and a text.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionInformation {
    /// How long it is, says whoever asks.
    pub len: u32,
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub platform: u32,
    /// The name of a service pack. There is none.
    pub pack: [u16; 128],
}
impl VersionInformation {
    /// `VER_PLATFORM_WIN32_NT`.
    pub const NT: u32 = 2;
    /// The Windows that all of our recordings are from. The text gets its zero. What is behind that stays, and so does the length, which nobody
    /// looks at (`more_answers.json`).
    pub fn says_ours(&mut self) {
        self.major = 10;
        self.minor = 0;
        self.build = 26100;
        self.platform = Self::NT;
        self.pack[0] = 0;
    }
}
const _: () = assert!(size_of::<VersionInformation>() == 276);

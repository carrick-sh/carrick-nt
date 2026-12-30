//! What a program hears about its machine and its handles.
//!
//! Citations:
//! - Microsoft Learn: SYSTEM_INFO structure, GetFileType function
use crate::GuestVa;
use crate::NtHandle;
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
    /// The first and the last address that a program can have (`small_answers.json`).
    pub const LOWEST: GuestVa = GuestVa::new(0x1_0000);
    pub const HIGHEST: GuestVa = GuestVa::new(0x7fff_fffe_ffff);
    /// Bare: how many bytes those are.
    pub const ADDRESSES: u64 = Self::HIGHEST.as_u64() - Self::LOWEST.as_u64() + 1;
}
const _: () = {
    assert!(size_of::<SystemInfo>() == 48);
    assert!(offset_of!(SystemInfo, cpus) == 24);
    assert!(offset_of!(SystemInfo, granularity) == 40);
};

/// `SYSTEM_LOGICAL_PROCESSOR_INFORMATION`: something that some of the machine's processors have in common.
///
/// Bare: numbers, as the page has them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessorInformation {
    /// Which ones, a bit for each.
    pub processors: u64,
    /// `LOGICAL_PROCESSOR_RELATIONSHIP`.
    pub relation: u32,
    pub unused: u32,
    /// What more is to say, which is different for each relation. For a core it's whether its processors share its parts, and for a node its number.
    pub more: [u64; 2],
}
impl ProcessorInformation {
    /// Bare: how long each is.
    pub const LEN: u32 = size_of::<ProcessorInformation>() as u32;
}
const _: () = assert!(ProcessorInformation::LEN == 32);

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
        let VersionInformation {
            major,
            minor,
            build,
            platform,
            ..
        } = Self::OURS;
        self.major = major;
        self.minor = minor;
        self.build = build;
        self.platform = platform;
        self.pack[0] = 0;
    }
    pub const OURS: VersionInformation = VersionInformation {
        len: size_of::<VersionInformation>() as u32,
        major: 10,
        minor: 0,
        build: 26100,
        platform: Self::NT,
        pack: [0; 128],
    };
}
const _: () = assert!(size_of::<VersionInformation>() == 276);

/// `OSVERSIONINFOEXW`: the version that a program wants to compare with.
///
/// Bare: as above.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionWanted {
    pub version: VersionInformation,
    pub pack_major: u16,
    pub pack_minor: u16,
    pub suites: u16,
    pub product: u8,
    pub reserved: u8,
}
const _: () = assert!(size_of::<VersionWanted>() == 284);

/// `STARTUPINFOW`: how a program was started.
///
/// Bare: counts and flags, as the page has them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartupInfo {
    /// How long it is, in bytes.
    pub len: u32,
    pub reserved: GuestVa,
    pub desktop: GuestVa,
    pub title: GuestVa,
    /// Where a window lies, how large it is, and what is in it.
    pub window: [u32; 7],
    pub flags: u32,
    pub show: u16,
    /// How many bytes there are at `more`. A runtime for C passes its open files on like this.
    pub more_len: u16,
    pub more: GuestVa,
    pub standard_input: NtHandle,
    pub standard_output: NtHandle,
    pub standard_error: NtHandle,
}
impl StartupInfo {
    /// `STARTF_USESTDHANDLES`: the three handles mean something.
    pub const HAS_HANDLES: u32 = 0x100;
}
const _: () = {
    assert!(size_of::<StartupInfo>() == 104);
    assert!(offset_of!(StartupInfo, flags) == 60);
    assert!(offset_of!(StartupInfo, more) == 72);
};

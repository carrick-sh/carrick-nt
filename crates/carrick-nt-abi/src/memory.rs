//! What a program says of its pages, and what it hears of them.
//!
//! Citations:
//! - Microsoft Learn: "Memory Protection Constants", "MEMORY_BASIC_INFORMATION structure", "VirtualAlloc function", "VirtualFree function"
use crate::GuestVa;
use core::mem::{offset_of, size_of};

/// For whom memory for an image is, when our `ntdll` asks for some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum WhoseImage {
    /// A library that the program loads as it runs. It can go again.
    ALibrarys = 0,
    /// The program's own file. It stays until the program ends.
    ThePrograms = 1,
}
impl WhoseImage {
    /// Bare: a word of a call.
    pub const fn from_raw(raw: u64) -> Option<Self> {
        match raw {
            0 => Some(WhoseImage::ALibrarys),
            1 => Some(WhoseImage::ThePrograms),
            _ => None,
        }
    }
    /// Bare: the same word.
    pub const fn as_u64(self) -> u64 {
        self as u64
    }
}
/// What may be done with a page.
#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PageKind {
    /// `PAGE_NOACCESS`.
    Nothing = 0,
    /// `PAGE_READONLY`.
    Read,
    /// `PAGE_READWRITE`.
    Write,
    /// `PAGE_WRITECOPY`.
    Copy,
    /// `PAGE_EXECUTE`.
    Run,
    /// `PAGE_EXECUTE_READ`.
    RunRead,
    /// `PAGE_EXECUTE_READWRITE`.
    RunWrite,
    /// `PAGE_EXECUTE_WRITECOPY`.
    RunCopy,
}
impl PageKind {
    /// As they are numbered here. On Windows, each is the bit with the same number.
    const ALL: [PageKind; 8] = [
        PageKind::Nothing,
        PageKind::Read,
        PageKind::Write,
        PageKind::Copy,
        PageKind::Run,
        PageKind::RunRead,
        PageKind::RunWrite,
        PageKind::RunCopy,
    ];
}
/// `PAGE_GUARD`.
const GUARD: u32 = 0x100;
/// `PAGE_TARGETS_INVALID`, and `PAGE_TARGETS_NO_UPDATE` for `VirtualProtect`: which places in the page a call through a pointer may lead to. Our CPUs don't look at that, for any program. So the
/// bit changes nothing, and nobody sees it afterwards (`node_prints.json`).
const TARGETS: u32 = 0x4000_0000;
/// Why a page can't have what a program wants.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum BadProtection {
    /// It's none of the eight.
    Unknown,
    /// Nothing can run there, so nothing leads there either.
    HasNoTargets,
}
/// The protection of a page.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Protection {
    pub kind: PageKind,
    /// `PAGE_GUARD`: the first touch is an exception, and then it's a page like others.
    pub is_guard: bool,
}
impl Protection {
    /// `PAGE_NOACCESS`.
    pub const NOTHING: Self = Self::of(PageKind::Nothing);
    pub const fn of(kind: PageKind) -> Self {
        Protection {
            kind,
            is_guard: false,
        }
    }
    /// `None` if a program has said something else than one of the eight, with or without `PAGE_GUARD`. A page
    /// that nobody may touch can't be a guard.
    ///
    /// Bare: what the program has said.
    pub fn from_raw(raw: u32) -> Option<Self> {
        let mut all = PageKind::ALL.into_iter();
        let kind = all.find(|kind| Self::of(*kind).as_u32() == raw & !GUARD)?;
        let is_guard = raw & GUARD != 0;
        let makes_sense = !is_guard || kind != PageKind::Nothing;
        makes_sense.then_some(Protection { kind, is_guard })
    }
    /// As a program asks for it in a call.
    ///
    /// Bare: what the program has said.
    pub fn asked(raw: u32) -> Result<Self, BadProtection> {
        let its = Self::from_raw(raw & !TARGETS).ok_or(BadProtection::Unknown)?;
        let runs = match its.kind {
            PageKind::Run | PageKind::RunRead | PageKind::RunWrite | PageKind::RunCopy => true,
            PageKind::Nothing | PageKind::Read | PageKind::Write | PageKind::Copy => false,
        };
        if raw & TARGETS != 0 && !runs {
            return Err(BadProtection::HasNoTargets);
        }
        Ok(its)
    }
    /// Bare: as a program sees it.
    pub const fn as_u32(self) -> u32 {
        let guard = if self.is_guard { GUARD } else { 0 };
        1 << self.kind as u32 | guard
    }
    /// In four bits.
    ///
    /// Bare: they mean something only to [`from_bits`](Self::from_bits).
    pub const fn bits(self) -> u8 {
        self.kind as u8 | (self.is_guard as u8) << 3
    }
    /// Bare: what [`bits`](Self::bits) has made. The upper four mean nothing.
    pub fn from_bits(bits: u8) -> Self {
        let [kind, ..] = PageKind::ALL;
        Protection {
            kind: *PageKind::ALL.get(usize::from(bits & 7)).unwrap_or(&kind),
            is_guard: bits & 8 != 0,
        }
    }
}

/// `MEMORY_BASIC_INFORMATION` of a program with 64 bits.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryInformation {
    /// `BaseAddress`: the first page that is meant.
    pub base: GuestVa,
    /// `AllocationBase`: where the whole region begins.
    pub region: GuestVa,
    /// `AllocationProtect`: what it was made with.
    pub made_with: u32,
    /// `PartitionId`, and nothing.
    pub partition: u32,
    /// `RegionSize`: from the first page on, as long as all of this stays the same.
    pub len: u64,
    /// `State`.
    pub state: u32,
    /// `Protect`: 0 where there are only addresses.
    pub protection: u32,
    /// `Type`.
    pub kind: u32,
    pub _padding: u32,
}
impl MemoryInformation {
    /// `MEM_COMMIT`.
    pub const COMMITTED: u32 = 0x1000;
    /// `MEM_RESERVE`.
    pub const RESERVED: u32 = 0x2000;
    /// `MEM_FREE`.
    pub const FREE: u32 = 0x1_0000;
    /// `MEM_PRIVATE`.
    pub const PRIVATE: u32 = 0x2_0000;
    /// `MEM_IMAGE`.
    pub const IMAGE: u32 = 0x100_0000;
}
const _: () = {
    assert!(size_of::<MemoryInformation>() == 48);
    assert!(offset_of!(MemoryInformation, region) == 8);
    assert!(offset_of!(MemoryInformation, made_with) == 16);
    assert!(offset_of!(MemoryInformation, len) == 24);
    assert!(offset_of!(MemoryInformation, state) == 32);
    assert!(offset_of!(MemoryInformation, protection) == 36);
    assert!(offset_of!(MemoryInformation, kind) == 40);
};

/// `MEMORYSTATUSEX`.
///
/// Bare: a count of percents, and counts of bytes, as the page has them.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryStatus {
    /// How long it is, says whoever asks.
    pub len: u32,
    /// So many hundredths of the memory are in use.
    pub load: u32,
    pub memory: u64,
    pub free_memory: u64,
    /// What may be committed at most.
    pub commits: u64,
    pub free_commits: u64,
    pub addresses: u64,
    pub free_addresses: u64,
    /// "Reserved. This value is always 0."
    pub extended: u64,
}
impl MemoryStatus {
    /// Bare: a count of bytes. Whoever says another one gets an error.
    pub const LEN: u32 = size_of::<MemoryStatus>() as u32;
}
const _: () = {
    assert!(MemoryStatus::LEN == 64);
    assert!(offset_of!(MemoryStatus, extended) == 56);
};

/// `PROCESS_BASIC_INFORMATION`: what `NtQueryInformationProcess` says of a program first.
///
/// Bare: a CPU for each bit, how urgent the program is, and two numbers of programs.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ProcessBasics {
    /// What it has ended with, or 259.
    pub code: u32,
    pub block: GuestVa,
    pub cpus: u64,
    pub urgency: i32,
    pub number: u64,
    /// Of whoever has started it.
    pub maker: u64,
}
impl ProcessBasics {
    /// Bare: `ProcessBasicInformation`, which is the number of the question.
    pub const CLASS: u32 = 0;
    /// Bare: a count of bytes. Whoever says another one gets an error.
    pub const LEN: u32 = size_of::<ProcessBasics>() as u32;
}
const _: () = {
    assert!(ProcessBasics::LEN == 48);
    assert!(offset_of!(ProcessBasics, block) == 8);
    assert!(offset_of!(ProcessBasics, maker) == 40);
};

/// Our own: what a process has used until now.
///
/// Bare: counts of bytes, a count, and times in units of 100 ns.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessUse {
    /// Its pages that are there now.
    pub there: u64,
    /// The most that were there at once.
    pub most_there: u64,
    /// All that it holds, with what the kernel needs to find its pages.
    pub holds: u64,
    /// How often it touched a page that the kernel had to bring.
    pub brought: u64,
    /// How long it has run its own instructions.
    pub in_program: u64,
    /// How long the kernel has worked for it.
    pub in_kernel: u64,
    /// How often it has read something, and how often it has written something.
    pub reads: u64,
    pub writes: u64,
    /// How many bytes that were.
    pub read: u64,
    pub written: u64,
}

/// `IO_COUNTERS`.
///
/// Bare: counts, and the last three are of bytes.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct IoCounters {
    pub reads: u64,
    pub writes: u64,
    pub others: u64,
    pub read: u64,
    pub written: u64,
    pub moved_otherwise: u64,
}
/// `PROCESS_MEMORY_COUNTERS`.
///
/// Bare: counts, as the page has them, and all but the first two are of bytes.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryCounters {
    pub len: u32,
    pub faults: u32,
    pub most_there: u64,
    pub there: u64,
    pub most_paged: u64,
    pub paged: u64,
    pub most_unpaged: u64,
    pub unpaged: u64,
    pub taken: u64,
    pub most_taken: u64,
}
/// `PROCESS_MEMORY_COUNTERS_EX`. Windows knows a newer one with two more numbers, and nobody on our way asks for them.
///
/// Bare: a count of bytes.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct MoreMemoryCounters {
    pub its: MemoryCounters,
    pub own: u64,
}
const _: () = {
    assert!(size_of::<MemoryCounters>() == 72);
    assert!(offset_of!(MemoryCounters, there) == 16);
    assert!(offset_of!(MoreMemoryCounters, own) == 72);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_protection_is_the_same_in_four_bits() {
        let numbers = [1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80];
        for (number, kind) in numbers.into_iter().zip(PageKind::ALL) {
            for raw in [number, number | GUARD]
                .into_iter()
                .filter(|raw| *raw != 0x101)
            {
                let its = Protection::from_raw(raw).expect("Windows has it");
                assert_eq!((its.kind, its.as_u32()), (kind, raw));
                assert_eq!(Protection::from_bits(its.bits() | 0x30), its);
            }
        }
        for none in [0, 3, 0x100, 0x101, 0x104 | 0x200, 0x8000_0000] {
            assert_eq!(Protection::from_raw(none), None);
            assert_eq!(Protection::asked(none), Err(BadProtection::Unknown));
        }
    }
}

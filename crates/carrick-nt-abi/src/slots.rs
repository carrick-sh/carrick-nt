//! Where a thread keeps its values for `TlsGetValue`: behind the part of its block that Microsoft's page for `TEB` describes.
use crate::GuestVa;
use core::mem::{offset_of, size_of};

/// What a thread has in each of its process's slots. It begins with zeros.
///
/// A process gives out the same slot again and again, and each time every thread has to find 0 in it. Nobody goes through all threads for that.
/// Each time that a slot is given out or taken back has a number, and a thread notes it beside its value. A value with another number is an old
/// one, and counts as 0.
///
/// Bare: values that only the program knows, and the numbers.
#[repr(C)]
pub struct ThreadSlots {
    /// `TlsSlots` on that page. Programs built by Go use these by themselves, without a call (its runtime for Windows on x86-64, which has a
    /// BSD licence).
    pub first: [u64; ThreadSlots::FIRST],
    /// Up to the end of what the page describes.
    pub reserved: [u64; 34],
    pub noted: [u32; ThreadSlots::ALL],
    pub more: [u64; ThreadSlots::ALL - ThreadSlots::FIRST],
    /// How much of its stack the thread was promised for the worst case (`SetThreadStackGuarantee`).
    pub guarantee: u32,
    pub unused: u32,
    /// Where its values for `FlsGetValue` are, or null as long as it has none. They lie somewhere else, because they are told to a function of the program's, and that can happen after
    /// the thread's end.
    pub told: GuestVa,
    /// How far the thread is with its end: whether it still hears of it. Our `ntdll` knows what the word means.
    ///
    /// Bare: a word of ours.
    pub ended: u64,
    /// How deep the thread is in loads and frees of libraries: a library's own function can load others.
    ///
    /// Bare: a count.
    pub loads: u64,
}
impl ThreadSlots {
    /// "The constant TLS_MINIMUM_AVAILABLE defines the minimum number of TLS indexes": 64.
    pub const FIRST: usize = 64;
    /// "The maximum number of indexes per process is 1,088."
    pub const ALL: usize = 1088;
    /// Where they begin in the thread's block.
    pub const AT: usize = 0x1480;
    /// Bare: how many bytes a thread's block has with them.
    pub const BLOCK_LEN: usize = ThreadSlots::AT + size_of::<ThreadSlots>();
}
const _: () = assert!(ThreadSlots::AT + offset_of!(ThreadSlots, noted) >= 0x1788);

//! What goes between a program and a completion port.
//!
//! Citations:
//! - Microsoft Learn: "OVERLAPPED_ENTRY structure", "GetQueuedCompletionStatusEx function"
use crate::GuestVa;
use core::mem::{offset_of, size_of};

/// `OVERLAPPED_ENTRY`: one packet, as a program gets it.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct OverlappedEntry {
    /// `lpCompletionKey`: whatever its sender has said.
    pub key: u64,
    /// `lpOverlapped`: the same. Nobody looks at that address.
    pub overlapped: GuestVa,
    /// "Reserved."
    pub internal: u64,
    /// `dwNumberOfBytesTransferred`: whatever its sender has said.
    pub bytes: u32,
    pub _padding: u32,
}
const _: () = {
    assert!(size_of::<OverlappedEntry>() == 32);
    assert!(offset_of!(OverlappedEntry, overlapped) == 8);
    assert!(offset_of!(OverlappedEntry, internal) == 16);
    assert!(offset_of!(OverlappedEntry, bytes) == 24);
};

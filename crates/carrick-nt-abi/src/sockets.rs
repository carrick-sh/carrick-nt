//! How a program begins its use of sockets.
//!
//! Citations:
//! - Microsoft Learn: WSAStartup function, WSADATA structure

/// A version of the specification. "The high-order byte specifies the minor version number; the low-order byte specifies the major version number."
///
/// Bare: as a program writes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SocketsVersion {
    pub major: u8,
    pub minor: u8,
}
impl SocketsVersion {
    pub const V2_2: SocketsVersion = SocketsVersion { major: 2, minor: 2 };
    /// Bare: a word of a program's.
    pub const fn from_raw(word: u16) -> SocketsVersion {
        let [major, minor] = word.to_le_bytes();
        SocketsVersion { major, minor }
    }
}
/// `WSADATA`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SocketsBegin {
    /// The one that the program should use.
    pub version: SocketsVersion,
    pub highest: SocketsVersion,
    /// "This member should be ignored for Windows Sockets version 2 and later", and so should the next one.
    ///
    /// Bare: a count.
    pub most_sockets: u16,
    /// Bare: a count of bytes.
    pub longest: u16,
    /// Nobody writes it.
    ///
    /// Bare: an address, once.
    pub maker: u64,
    /// Both texts end with a zero.
    ///
    /// Bare: ASCII for a person.
    pub what: [u8; 257],
    pub state: [u8; 129],
    pub gap: [u8; 6],
}
const _: () = {
    use carrick_wire::laid_out;
    use core::mem::offset_of;
    laid_out(size_of::<SocketsBegin>() == 408 && offset_of!(SocketsBegin, version) == 0);
    laid_out(offset_of!(SocketsBegin, highest) == 2 && offset_of!(SocketsBegin, maker) == 8);
    laid_out(offset_of!(SocketsBegin, most_sockets) == 4);
    laid_out(offset_of!(SocketsBegin, longest) == 6 && offset_of!(SocketsBegin, what) == 16);
    laid_out(offset_of!(SocketsBegin, state) == 273 && offset_of!(SocketsBegin, gap) == 402);
};

//! How a program begins its use of sockets, and what an address of one looks like.
//!
//! Citations:
//! - Microsoft Learn: WSAStartup function, WSADATA structure
//! - Microsoft Learn: addrinfoW structure, sockaddr_in structure, SOCKADDR_IN6_LH structure
use crate::GuestVa;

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

carrick_wire::record! {
    /// `ADDRINFOW`: what a program wishes of an address, and one address that it gets.
    pub struct AddressInfo {
        /// `AI_PASSIVE` and the others.
        ///
        /// Bare: bits, as a program says them. The next three are numbers that somebody else has given out, and a program may write any.
        pub flags: u32,
        pub family: u32,
        pub kind: u32,
        pub protocol: u32,
        /// How long the address is.
        ///
        /// Bare: a count of bytes.
        pub len: u64,
        /// The canonical name, in UTF-16 with a zero. Only the first one of a list has it.
        pub name: GuestVa,
        /// A [`SocketAddress4`] or a [`SocketAddress6`].
        pub address: GuestVa,
        pub next: GuestVa,
    }
    /// `sockaddr_in`.
    pub struct SocketAddress4 {
        /// Bare: `AF_INET`.
        pub family: u16,
        /// Bare: the highest byte is the first, and so it is with the next one.
        pub port: u16,
        pub address: u32,
        /// Bare: "reserved for system use", and all zeros.
        pub zeros: [u8; 8],
    }
    /// `sockaddr_in6`.
    pub struct SocketAddress6 {
        /// Bare: `AF_INET6`.
        pub family: u16,
        /// Bare: the highest byte is the first, and so it is with each of the address's words.
        pub port: u16,
        pub flow: u32,
        pub address: [u16; 8],
        /// Bare: the number of a link, the lowest byte first.
        pub scope: u32,
    }
}

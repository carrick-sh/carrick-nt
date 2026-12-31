//! Clean-room x86_64 Windows console fixture asking which network adapters a machine has: `GetAdaptersAddresses`, with enough room and with too little, and
//! with arguments that can't be.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: `node.exe` v26.15.1. c-ares looks for the servers of names as Node's `dns` is loaded, and libuv lists the adapters for
//! `os.networkInterfaces()`.
//!
//! **It says nothing about the machine's own network:** no address, no name, how many adapters there are, or how long the answer is. Of an adapter it says only
//! whether the one is there that every machine has, on which a program reaches its own machine.
//! It never makes a socket. So nothing leaves the machine, and nothing can come to it.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for &byte in text.as_bytes() {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        Ok(())
    }
}
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.bytes.as_ptr(),
            line.len as u32,
            &mut written,
            null_mut(),
        );
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Far more than any machine needs. An adapter with all that belongs to it takes one or two thousand bytes.
const MUCH: u32 = 1 << 20;
static mut ROOM: [u64; MUCH as usize / 8] = [0; MUCH as usize / 8];
/// No adapter begins with this.
const NOTHING: u64 = 0x2d2d_2d2d_2d2d_2d2d;

/// What a call is given. The rest is as an ordinary call has it.
#[derive(Clone, Copy)]
struct Asks {
    family: u32,
    flags: u32,
    reserved: *const c_void,
    has_room: bool,
    len: u32,
}
const ORDINARY: Asks = Asks {
    family: 0,
    flags: 0,
    reserved: null(),
    has_room: true,
    len: MUCH,
};
impl Asks {
    unsafe fn first() -> *mut IP_ADAPTER_ADDRESSES_LH {
        (&raw mut ROOM).cast()
    }
    fn room(self) -> *mut IP_ADAPTER_ADDRESSES_LH {
        if self.has_room {
            unsafe { Asks::first() }
        } else {
            null_mut()
        }
    }
    /// Which error it is, and what became of the length and the room.
    #[inline(never)]
    unsafe fn runs(self, question: &str) -> u32 {
        *Asks::first().cast::<u64>() = NOTHING;
        let mut len = self.len;
        SetLastError(BEFORE);
        let its = GetAdaptersAddresses(
            self.family,
            self.flags,
            self.reserved,
            self.room(),
            &mut len,
        );
        let error = GetLastError();
        say!(
            "{}: {} last error {}, the length is another one {}, something is written {}",
            question,
            its,
            error,
            len != self.len,
            *Asks::first().cast::<u64>() != NOTHING
        );
        its
    }
}

#[inline(never)]
unsafe fn sizes() {
    let little = |has_room, len| Asks {
        has_room,
        len,
        ..ORDINARY
    };
    little(false, 0).runs("no room, and the length 0");
    little(false, 1).runs("no room, and the length 1");
    little(false, MUCH).runs("no room, and a great length");
    little(true, 0).runs("room, and the length 0");
    little(true, 1).runs("room for 1 byte");
    little(true, 64).runs("room for 64 bytes");
    // It says how much it needs, and that has to be enough, unless somebody plugs in an adapter just now.
    let mut len = 0;
    GetAdaptersAddresses(0, 0, null(), null_mut(), &mut len);
    say!("  it needs more than 64 bytes: {}", len > 64);
}
/// Whether an address is the one on which a program reaches its own machine.
unsafe fn is_own(at: *const SOCKADDR) -> Option<u16> {
    match (*at).sa_family {
        AF_INET => {
            let its = &*at.cast::<SOCKADDR_IN>();
            (its.sin_addr.S_un.S_addr.to_ne_bytes() == [127, 0, 0, 1]).then_some(AF_INET)
        }
        AF_INET6 => {
            let its = &*at.cast::<SOCKADDR_IN6>();
            let one = u128::from_be_bytes(its.sin6_addr.u.Byte) == 1;
            one.then_some(AF_INET6)
        }
        _ => None,
    }
}
/// `IF_TYPE_SOFTWARE_LOOPBACK`.
const OWN_MACHINE: u32 = 24;
/// What is in the room after an ordinary call.
unsafe fn looks() {
    let (mut there, mut four, mut six, mut both, mut elsewhere) =
        (false, false, false, false, false);
    let mut next = Asks::first().cast_const();
    while !next.is_null() {
        let adapter = &*next;
        let (mut its_four, mut its_six) = (false, false);
        let mut address = adapter.FirstUnicastAddress.cast_const();
        while !address.is_null() {
            match is_own((*address).Address.lpSockaddr) {
                Some(AF_INET) => its_four = true,
                Some(_) => its_six = true,
                None => {}
            }
            address = (*address).Next;
        }
        if adapter.IfType == OWN_MACHINE {
            there = true;
            four |= its_four;
            six |= its_six;
            both |= its_four && its_six;
        } else {
            elsewhere |= its_four || its_six;
        }
        next = adapter.Next;
    }
    say!("  an adapter of type 24 is there: {}", there);
    say!("  it has 127.0.0.1: {}, and ::1: {}", four, six);
    say!("  one has both: {}", both);
    say!("  another kind of adapter has one of them: {}", elsewhere);
}
#[inline(never)]
unsafe fn families() {
    for (question, family) in [
        ("both families", 0),
        ("the family 2", 2),
        ("the family 23", 23),
    ] {
        let asks = Asks { family, ..ORDINARY };
        if asks.runs(question) == 0 {
            looks()
        }
    }
    for (question, family) in [
        ("the family 1", 1),
        ("the family 3", 3),
        ("the family 24", 24),
        ("the family 0x10002", 0x1_0002),
        ("the highest family", u32::MAX),
    ] {
        Asks { family, ..ORDINARY }.runs(question);
        let little = Asks {
            family,
            has_room: false,
            len: 0,
            ..ORDINARY
        };
        little.runs("  and no room");
    }
}
#[inline(never)]
unsafe fn flags() {
    for (question, flags) in [
        ("flag 0x1", 0x1),
        ("flag 0x2", 0x2),
        ("flag 0x4", 0x4),
        ("flag 0x8", 0x8),
        ("flag 0x10", 0x10),
        ("flag 0x20", 0x20),
        ("flag 0x40", 0x40),
        ("flag 0x80", 0x80),
        ("flag 0x100", 0x100),
        ("flag 0x200, which has no use yet", 0x200),
        ("flag 0x400", 0x400),
        ("the flags 0xe", 0xe),
        ("flag 0x800, which no page has", 0x800),
        ("flag 0x1000, which no page has", 0x1000),
        ("the highest flag", 0x8000_0000),
        ("all flags", u32::MAX),
    ] {
        Asks { flags, ..ORDINARY }.runs(question);
    }
    let little = Asks {
        flags: 0x8000_0000,
        has_room: false,
        len: 0,
        ..ORDINARY
    };
    little.runs("the highest flag, and no room");
}
#[inline(never)]
unsafe fn reserved() {
    let something = 0u64;
    for (question, reserved) in [
        (
            "something in the reserved place",
            (&raw const something).cast(),
        ),
        ("the number 1 in the reserved place", 1 as *const c_void),
    ] {
        Asks {
            reserved,
            ..ORDINARY
        }
        .runs(question);
        let little = Asks {
            reserved,
            has_room: false,
            len: 0,
            ..ORDINARY
        };
        little.runs("  and no room");
    }
}
/// If Windows reads there without a look, the program ends here, and all other answers are there already.
#[inline(never)]
unsafe fn no_length() {
    for (question, family, flags, room) in [
        ("no place for the length", 0, 0, Asks::first()),
        ("  and no room", 0, 0, null_mut()),
        ("  and a wrong family", 1, 0, Asks::first()),
        ("  and the highest flag", 0, 0x8000_0000, Asks::first()),
    ] {
        SetLastError(BEFORE);
        let its = GetAdaptersAddresses(family, flags, null(), room, null_mut());
        let error = GetLastError();
        say!("{}: {} last error {}", question, its, error);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        sizes();
        families();
        flags();
        reserved();
        no_length();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

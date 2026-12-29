//! Clean-room x86_64 Windows console fixture asking how a program begins its use of sockets: `WSAStartup`, once and again, and with other versions.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It never makes a socket. So nothing leaves the machine, and nothing can come to it.
//!
//! Who needs it: Go's package `net` calls `WSAStartup` with version 2.2 when a program begins (`InitWSA` in `internal/poll`). So every program that names `net`
//! needs it, also one that never makes a connection. Nothing in Go's packages calls `WSACleanup`, so that isn't asked. Neither are sockets: they get programs of
//! their own, when we write them (Go 1.27.5, BSD licence).

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Networking::WinSock::{WSAStartup, WSADATA};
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
/// Letters up to the first zero.
fn letters(text: &[u8]) -> &str {
    let end = text.iter().position(|byte| *byte == 0);
    core::str::from_utf8(&text[..end.unwrap_or(text.len())]).unwrap_or("no text")
}

unsafe fn starts(question: &str, version: u16) {
    let mut its: WSADATA = zeroed();
    its.iMaxSockets = 7;
    its.iMaxUdpDg = 7;
    its.lpVendorInfo = 7 as *mut u8;
    SetLastError(BEFORE);
    let said = WSAStartup(version, &mut its);
    let error = GetLastError();
    say!(
        "{}: {} error {}, version {:#06x} highest {:#06x}",
        question,
        said,
        error,
        its.wVersion,
        its.wHighVersion
    );
    say!(
        "  sockets {} datagrams {} vendor {:?}",
        its.iMaxSockets,
        its.iMaxUdpDg,
        its.lpVendorInfo
    );
    let text = |its: &[i8]| {
        let mut bytes = [0; 64];
        bytes
            .iter_mut()
            .zip(its)
            .for_each(|(to, its)| *to = *its as u8);
        bytes
    };
    let (what, how) = (text(&its.szDescription), text(&its.szSystemStatus));
    say!("  it is `{}`, `{}`", letters(&what), letters(&how));
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        starts("version 2.2", 0x0202);
        starts("once more", 0x0202);
        for (question, version) in [
            ("version 0", 0),
            ("version 1.1", 0x0101),
            ("version 3.0", 0x0003),
        ] {
            starts(question, version);
        }
        // The last one, because the program may end with it.
        SetLastError(BEFORE);
        let said = WSAStartup(0x0202, null_mut());
        say!("no place for the answer: {} error {}", said, GetLastError());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

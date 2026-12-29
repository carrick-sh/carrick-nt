//! Clean-room x86_64 Windows console fixture asking more about texts in UTF-8: damaged ones that don't fit, bytes
//! that no letter has, the other names of the code page, and places that aren't there. `rust_asks` asks the first questions.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::s;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Globalization::{
    MultiByteToWideChar, WideCharToMultiByte, CP_ACP, CP_OEMCP, CP_THREAD_ACP, CP_UTF8,
    MB_ERR_INVALID_CHARS, MB_PRECOMPOSED, WC_ERR_INVALID_CHARS,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, LoadLibraryA};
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

unsafe fn wide(question: &str, how: u32, page: u32, from: &[u8], len: i32, room: i32) {
    let mut to = [0x2du16; 16];
    let place = if room == 0 {
        null_mut()
    } else {
        to.as_mut_ptr()
    };
    SetLastError(BEFORE);
    let got = MultiByteToWideChar(page, how, from.as_ptr(), len, place, room);
    let error = GetLastError();
    say!("{}: {} error {} {:x?}", question, got, error, &to[..8]);
}
unsafe fn narrow(question: &str, how: u32, page: u32, from: &[u16], len: i32, room: i32) {
    let mut to = [0x2du8; 16];
    let place = if room == 0 {
        null_mut()
    } else {
        to.as_mut_ptr()
    };
    SetLastError(BEFORE);
    let from = from.as_ptr();
    let got = WideCharToMultiByte(page, how, from, len, place, room, null(), null_mut());
    let error = GetLastError();
    say!("{}: {} error {} {:x?}", question, got, error, &to[..12]);
}
unsafe fn from_bytes() {
    const STRICT: u32 = MB_ERR_INVALID_CHARS;
    for (question, bad) in [
        ("three bytes for a short letter", &b"a\xe0\x80\x80b"[..]),
        ("  the longest of these", b"a\xe0\x9f\xbfb"),
        ("four bytes for a short letter", b"a\xf0\x8f\xbf\xbfb"),
        ("the first byte is f5", b"a\xf5\x80\x80\x80b"),
        ("  f8", b"a\xf8\x88\x80\x80\x80b"),
        ("two bytes for a letter of one", b"a\xc1\xbfb"),
        ("four bytes without the last", b"a\xf0\x9f\xa6"),
        ("  and then a letter", b"a\xf0\x9f\xa6b"),
        ("two damaged ones side by side", b"\xe2\x82\xe2\x82"),
    ] {
        let len = bad.len() as i32;
        wide(question, 0, CP_UTF8, bad, len, 16);
        wide("  how much room does it need", 0, CP_UTF8, bad, len, 0);
        wide("  and if that's an error", STRICT, CP_UTF8, bad, len, 0);
    }
    let bad = b"a\xffbcd";
    wide("damaged, and room for 3", STRICT, CP_UTF8, bad, 5, 3);
    wide("  and nobody minds", 0, CP_UTF8, bad, 5, 3);
    wide(
        "damaged behind the end of the room",
        STRICT,
        CP_UTF8,
        b"abc\xff",
        4,
        2,
    );
    let good = b"a\xc3\xa9\0";
    for (question, page) in [
        ("the machine's code page", CP_ACP),
        ("the console's", CP_OEMCP),
        ("the thread's", CP_THREAD_ACP),
    ] {
        wide(question, 0, page, good, 3, 16);
        wide("  errors count", STRICT, page, b"a\xff", 2, 16);
    }
    wide(
        "a flag for other code pages",
        MB_PRECOMPOSED,
        CP_UTF8,
        good,
        3,
        16,
    );
    wide("less than no room", 0, CP_UTF8, good, 3, -1);
    wide(
        "two things wrong: no bytes, and a flag",
        0x4000,
        CP_UTF8,
        good,
        0,
        16,
    );
}
unsafe fn from_units() {
    const EXACT: u32 = WC_ERR_INVALID_CHARS;
    let bad = [0x61, 0xd83e, 0x62, 0x63];
    narrow("half a pair, and room for 4", EXACT, CP_UTF8, &bad, 4, 4);
    narrow("  and nobody minds", 0, CP_UTF8, &bad, 4, 4);
    narrow("  half a letter would fit", 0, CP_UTF8, &bad, 4, 2);
    narrow("  how much room does it need", EXACT, CP_UTF8, &bad, 4, 0);
    narrow(
        "the pair is the wrong way round",
        0,
        CP_UTF8,
        &[0xdd80, 0xd83e],
        2,
        16,
    );
    narrow("a flag for other code pages", 0x400, CP_UTF8, &bad, 1, 16);
    let mut to = [0x2du8; 4];
    let mut was = 7;
    SetLastError(BEFORE);
    let (from, to) = (bad.as_ptr(), to.as_mut_ptr());
    let got = WideCharToMultiByte(CP_UTF8, 0, from, 1, to, 4, s!("?"), null_mut());
    say!(
        "with a letter of the program's instead: {} error {}",
        got,
        GetLastError()
    );
    SetLastError(BEFORE);
    let got = WideCharToMultiByte(CP_UTF8, 0, from, 1, to, 4, null(), &mut was);
    say!("  was it used: {} error {}, {}", got, GetLastError(), was);
}
unsafe fn places() {
    let text = b"ab";
    let mut both = *b"ab\0\0\0\0\0\0";
    SetLastError(BEFORE);
    let got = MultiByteToWideChar(CP_UTF8, 0, null(), 2, null_mut(), 0);
    say!("no text: {} error {}", got, GetLastError());
    SetLastError(BEFORE);
    let got = MultiByteToWideChar(CP_UTF8, 0, text.as_ptr(), 2, null_mut(), 4);
    say!("no place, but room: {} error {}", got, GetLastError());
    SetLastError(BEFORE);
    let same = both.as_mut_ptr();
    let got = MultiByteToWideChar(CP_UTF8, 0, same, 2, same.cast(), 4);
    say!("both at one place: {} error {}", got, GetLastError());
    let own = GetModuleHandleA(null());
    let first = own.cast::<u8>();
    say!(
        "no name is the program itself: {}",
        !first.is_null() && *first == b'M'
    );
    SetLastError(BEFORE);
    let its = LoadLibraryA(null());
    say!(
        "a library without a name: {} error {}",
        !its.is_null(),
        GetLastError()
    );
    let mut long = [b'n'; 401];
    long[400] = 0;
    for (question, begins) in [
        ("a name of 300 letters", 100),
        ("  of 259", 141),
        ("  of 260", 140),
    ] {
        SetLastError(BEFORE);
        let its = LoadLibraryA(long.as_ptr().add(begins));
        say!("{}: {} error {}", question, !its.is_null(), GetLastError());
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        from_bytes();
        from_units();
        places();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

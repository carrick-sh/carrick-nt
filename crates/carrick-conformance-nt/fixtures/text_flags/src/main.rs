//! Clean-room x86_64 Windows console fixture asking which flags `MultiByteToWideChar` and `WideCharToMultiByte` take, for each way to name a code page.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! Microsoft's page says that UTF-8 takes only 0 and `MB_ERR_INVALID_CHARS`. `text_rules.exe` has shown that Windows takes `MB_PRECOMPOSED` alone too. A C library asks for the program's own code page
//! (`CP_ACP`) with both flags at once.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Globalization::{GetACP, MultiByteToWideChar, WideCharToMultiByte};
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
/// `CP_ACP`, `CP_OEMCP`, `CP_THREAD_ACP`, UTF-8 and Western European.
const PAGES: [u32; 5] = [0, 1, 3, 65001, 1252];

/// "a", an e with an accent in two bytes of UTF-8, and "b".
const GOOD: &[u8] = b"a\xc3\xa9b";
/// The same without the second byte of that letter.
const BAD: &[u8] = b"a\xc3b";

unsafe fn widens(page: u32, how: u32, text: &[u8]) {
    let mut to = [0x2du16; 6];
    SetLastError(BEFORE);
    let count = MultiByteToWideChar(
        page,
        how,
        text.as_ptr(),
        text.len() as i32,
        to.as_mut_ptr(),
        6,
    );
    say!(
        "  flags {:#x}: {} error {} {:x?}",
        how,
        count,
        GetLastError(),
        to
    )
}
unsafe fn narrows(page: u32, how: u32, text: &[u16]) {
    let mut to = [0x2du8; 6];
    SetLastError(BEFORE);
    let count = WideCharToMultiByte(
        page,
        how,
        text.as_ptr(),
        text.len() as i32,
        to.as_mut_ptr(),
        6,
        null(),
        null_mut(),
    );
    say!(
        "  flags {:#x}: {} error {} {:x?}",
        how,
        count,
        GetLastError(),
        to
    )
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        say!("the program's code page: {}", GetACP());
        for page in PAGES {
            say!("code page {}, a good text becomes wide", page);
            // `MB_PRECOMPOSED`, `MB_COMPOSITE`, `MB_USEGLYPHCHARS`, `MB_ERR_INVALID_CHARS`, and one that nobody has.
            for how in [0, 1, 2, 3, 4, 8, 9, 10, 12, 0x10] {
                widens(page, how, GOOD)
            }
            say!("code page {}, a damaged text becomes wide", page);
            for how in [0, 1, 2, 8, 9, 10] {
                widens(page, how, BAD)
            }
            say!("code page {}, a good text becomes narrow", page);
            // `WC_ERR_INVALID_CHARS`, `WC_COMPOSITECHECK` alone and with `WC_DISCARDNS`, `WC_SEPCHARS` and `WC_DEFAULTCHAR`, and `WC_NO_BEST_FIT_CHARS`.
            for how in [0, 0x80, 0x200, 0x210, 0x220, 0x240, 0x400, 0x480] {
                narrows(page, how, &[0x61, 0xe9, 0x62])
            }
            say!("code page {}, half of a pair becomes narrow", page);
            for how in [0, 0x80, 0x200, 0x400] {
                narrows(page, how, &[0x61, 0xd800, 0x62])
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking what the heap says of a block that it doesn't have. Each word is one question, because the
//! program may end with it:
//!
//! - `size-null`, `size-freed`, `size-middle`: `HeapSize` of nothing, of a block that has been given back, and of an address inside a block.
//! - `again-freed`, `again-middle`: `HeapReAlloc` of the last two.
//! - `long-twice`: a block of a megabyte is given back twice, and nobody has asked for another one in between.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.

#![no_std]
#![no_main]

use core::fmt::{self, Write};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, HeapReAlloc, HeapSize,
};
use windows_sys::Win32::System::Threading::ExitProcess;

struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(fmt::Error)? = byte;
            self.len += 1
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
const LEN: usize = 100;
const LONG: usize = 1 << 20;

/// The program's one word, up to 16 letters. The rest is 0.
unsafe fn word() -> [u8; 16] {
    let line = GetCommandLineW();
    let mut word = [0; 16];
    let mut at = 0;
    while *line.add(at) != 0 && !(*line.add(at) == 32 && *line.add(at + 1) > 32) {
        at += 1
    }
    if *line.add(at) != 0 {
        for letter in &mut word {
            at += 1;
            if *line.add(at) <= 32 {
                break;
            }
            *letter = *line.add(at) as u8
        }
    }
    word
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let word = word();
        let len = word.iter().position(|letter| *letter == 0);
        let word = &word[..len.unwrap_or(word.len())];
        // Without `memcmp`, which would come from a library of Microsoft's.
        let is = |name: &str| word.iter().copied().eq(name.bytes());
        let heap = GetProcessHeap();
        // Neighbours, so that the block isn't the heap's last one.
        let blocks = [(); 3].map(|()| HeapAlloc(heap, 0, LEN).cast::<u8>());
        let its = blocks[1];
        if is("size-freed") || is("again-freed") {
            say!("a block is given back: {}", HeapFree(heap, 0, its.cast()))
        }
        let wrong = if is("size-null") {
            null()
        } else if is("size-middle") || is("again-middle") {
            its.add(32)
        } else {
            its.cast_const()
        };
        if is("size-null") || is("size-freed") || is("size-middle") {
            say!("HeapSize is asked");
            SetLastError(BEFORE);
            let len = HeapSize(heap, 0, wrong.cast());
            let error = GetLastError();
            say!("it says {} error {}", len as isize, error)
        } else if is("again-freed") || is("again-middle") {
            say!("HeapReAlloc is asked");
            SetLastError(BEFORE);
            let new = HeapReAlloc(heap, 0, wrong.cast(), 2 * LEN);
            let error = GetLastError();
            say!("it gives a block {} error {}", !new.is_null(), error)
        } else if is("long-twice") {
            let long = HeapAlloc(heap, 0, LONG);
            say!("a long block is given back: {}", HeapFree(heap, 0, long));
            SetLastError(BEFORE);
            let done = HeapFree(heap, 0, long);
            let error = GetLastError();
            say!("once more: {} error {}", done, error)
        } else {
            ExitProcess(2)
        }
        ExitProcess(6)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking about `LocalAlloc` and `LocalFree`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: every Go program that starts another one. `syscall.StartProcess` gets the memory for its list of attributes so
//! (`newProcThreadAttributeList` in `src/syscall/syscall_windows.go`, Go 1.27.5, BSD licence).
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. An address is never printed.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use windows_sys::Win32::Foundation::{GetLastError, LocalFree, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Memory::{LocalAlloc, LMEM_FIXED, LMEM_ZEROINIT};
use windows_sys::Win32::System::Threading::ExitProcess;

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 512],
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
        let mut line = Line { bytes: [0; 512], len: 0 };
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
/// As many as Go wants for two attributes.
const LEN: usize = 72;

/// Whether all of them have this value.
unsafe fn all_are(block: *mut u8, len: usize, value: u8) -> bool {
    (0..len).all(|nth| block.add(nth).read_volatile() == value)
}
unsafe fn fills(block: *mut u8, len: usize, value: u8) {
    for nth in 0..len {
        block.add(nth).write_volatile(value)
    }
}
/// A block, and how the call has gone. Then all of it is used, and it goes back.
unsafe fn one(question: &str, how: u32, len: usize) {
    SetLastError(BEFORE);
    let block: *mut u8 = LocalAlloc(how, len).cast();
    let error = GetLastError();
    if block.is_null() {
        say!("{}: null, error {}", question, error);
        return;
    }
    say!(
        "{}: there, error {}, at a multiple of 16 {}",
        question,
        error,
        block as usize % 16 == 0
    );
    if how & LMEM_ZEROINIT != 0 {
        say!("  all of it is 0: {}", all_are(block, len, 0))
    }
    fills(block, len, 0x5a);
    say!("  it keeps what is written: {}", all_are(block, len, 0x5a));
    SetLastError(BEFORE);
    let left = LocalFree(block.cast());
    say!(
        "  given back: {}, error {}",
        if left.is_null() { "null" } else { "not null" },
        GetLastError()
    );
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        one("as Go asks", LMEM_FIXED, LEN);
        // Whatever the block before has left there would show.
        one("with zeros", LMEM_ZEROINIT, LEN);
        one("a long one with zeros", LMEM_ZEROINIT, 1 << 20);
        one("without a byte", LMEM_FIXED, 0);
        one("more than there are addresses", LMEM_FIXED, 1 << 60);
        SetLastError(BEFORE);
        let left = LocalFree(null_mut());
        say!(
            "null given back: {}, error {}",
            if left.is_null() { "null" } else { "not null" },
            GetLastError()
        );
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

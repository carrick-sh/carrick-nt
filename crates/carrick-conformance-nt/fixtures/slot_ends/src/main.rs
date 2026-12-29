//! Clean-room x86_64 Windows console fixture asking what happens if a slot's function (`FlsAlloc`) ends the whole program while it hears a value.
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
//! `slot_exits.exe` has shown that a function which ends its thread hears the value again. Here it ends the program with `ExitProcess` instead, the first three times that it's called.
//! How often is it called, what does its slot say, what does a second slot hear, and with which code does the program end? Each word is a run of its own:
//! - `main`: the program's first thread has the values, and ends the program.
//! - `other`: another thread has the values, and returns. The first thread waits for it.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, FlsAlloc, FlsGetValue, FlsSetValue, WaitForSingleObject,
};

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
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long somebody may take that has to come, in milliseconds.
const LIMIT: u32 = 10_000;
static SLOTS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
/// How often the first slot's function was called.
static CALLS: AtomicU32 = AtomicU32::new(0);
/// So often it ends the program.
const ENDS: u32 = 3;

unsafe extern "system" fn first(value: *const c_void) {
    let nth = CALLS.fetch_add(1, SeqCst) + 1;
    let (says, error) = after!(FlsGetValue(slot(0)));
    say!(
        "    call {}: it hears {}, and its slot says {} error {}",
        nth,
        value as usize,
        says as usize,
        error
    );
    if nth > ENDS {
        say!("    it returns");
        return;
    }
    say!("    it ends the program with {}", 100 + nth);
    ExitProcess(100 + nth)
}
unsafe extern "system" fn second(value: *const c_void) {
    say!("    the second slot's function hears {}", value as usize)
}
unsafe extern "system" fn sets_both(_: *mut c_void) -> u32 {
    FlsSetValue(slot(0), 11 as *const c_void);
    FlsSetValue(slot(1), 21 as *const c_void);
    7
}
/// The first letter of the program's first word, or 0.
unsafe fn word() -> u8 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' '.into() && *line.add(at + 1) > b' '.into() {
            return *line.add(at + 1) as u8;
        }
        at += 1
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        SLOTS[0].store(FlsAlloc(Some(first)), SeqCst);
        SLOTS[1].store(FlsAlloc(Some(second)), SeqCst);
        if word() == b'o' {
            say!("another thread returns");
            let ends = CreateThread(null(), 0, Some(sets_both), null(), 0, null_mut());
            let is_over = WaitForSingleObject(ends, LIMIT) == 0;
            say!(
                "  the first thread goes on, and the other one has ended: {}",
                is_over
            )
        } else {
            sets_both(null_mut());
            say!("the first thread ends the program with 8")
        }
        ExitProcess(8)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking how a thread waits until somebody says that a
//! value has changed (`WaitOnAddress`).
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
//! A wait that may never end is made on a thread of its own, and the program says that it still waits.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, Sleep, WaitForSingleObject, WaitOnAddress, WakeByAddressAll,
    WakeByAddressSingle, INFINITE,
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

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Whatever can go on has done so by then, in milliseconds.
const A_WHILE: u32 = 500;
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;

/// Two words, so that a place inside of them can be odd.
static VALUE: [AtomicU64; 2] = [AtomicU64::new(5), AtomicU64::new(5)];
fn at(offset: usize) -> *mut c_void {
    (VALUE.as_ptr() as usize + offset) as *mut c_void
}

unsafe fn once(question: &str, place: *const c_void, with: u64, len: usize, limit: u32) {
    SetLastError(BEFORE);
    let done = WaitOnAddress(place, (&raw const with).cast(), len, limit);
    say!("{}: {} error {}", question, done, GetLastError());
}

struct Waiter {
    offset: usize,
    len: usize,
    limit: u32,
    begun: AtomicU32,
    done: AtomicU32,
    error: AtomicU32,
}
impl Waiter {
    const fn new(offset: usize, len: usize) -> Waiter {
        Waiter {
            offset,
            len,
            limit: INFINITE,
            begun: AtomicU32::new(0),
            done: AtomicU32::new(BEFORE),
            error: AtomicU32::new(BEFORE),
        }
    }
    /// Most likely it sleeps when this returns.
    unsafe fn begins(&self) -> HANDLE {
        let its = self as *const Waiter as *const c_void;
        let thread = CreateThread(null(), 0, Some(waits), its, 0, null_mut());
        while self.begun.load(SeqCst) == 0 {
            Sleep(1)
        }
        // Nobody can see that it sleeps, so this is a guess.
        Sleep(200);
        thread
    }
    unsafe fn says(&self, question: &str, thread: HANDLE) {
        if WaitForSingleObject(thread, A_WHILE) != 0 {
            say!("{}: it still waits", question)
        } else {
            say!(
                "{}: {} error {}",
                question,
                self.done.load(SeqCst),
                self.error.load(SeqCst)
            )
        }
    }
}
unsafe extern "system" fn waits(its: *mut c_void) -> u32 {
    let its = &*(its as *const Waiter);
    // What is there now, so it has to sleep.
    let now = [VALUE[0].load(SeqCst), VALUE[1].load(SeqCst)];
    let now = ((&raw const now) as usize + its.offset) as *const c_void;
    its.begun.store(1, SeqCst);
    SetLastError(BEFORE);
    let done = WaitOnAddress(at(its.offset), now, its.len, its.limit);
    its.error.store(GetLastError(), SeqCst);
    its.done.store(done as u32, SeqCst);
    0
}
/// How many of these threads have ended after a while.
unsafe fn ended(threads: &[HANDLE]) -> usize {
    Sleep(A_WHILE);
    let ended = threads
        .iter()
        .filter(|its| WaitForSingleObject(**its, 0) == 0);
    ended.count()
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        once("another value is there", at(0), 6, 8, 0);
        once("  and there is no time limit", at(0), 6, 8, INFINITE);
        once("the same value, and no time", at(0), 5, 8, 0);
        once("  50 ms", at(0), 5, 8, 50);
        for (question, len) in [
            ("a value of 0 bytes", 0),
            ("  1", 1),
            ("  2", 2),
            ("  3", 3),
            ("  4", 4),
            ("  8", 8),
            ("  16", 16),
        ] {
            once(question, at(0), 5, len, 20)
        }
        once(
            "only the first 4 bytes are the same, and 4 count",
            at(0),
            5 | 1 << 32,
            4,
            20,
        );
        once("  8 count", at(0), 5 | 1 << 32, 8, 20);
        WakeByAddressSingle(at(0));
        WakeByAddressAll(at(0));
        once("somebody was woken before: a wait", at(0), 5, 8, 50);
        let one = Waiter::new(0, 8);
        let thread = one.begins();
        VALUE[0].store(6, SeqCst);
        one.says("the value changes, and nobody says so", thread);
        VALUE[0].store(5, SeqCst);
        WakeByAddressSingle(at(1));
        one.says("  somebody wakes the next byte", thread);
        WakeByAddressSingle(at(8));
        one.says("  somebody wakes the next word", thread);
        WakeByAddressSingle(at(0));
        one.says("  somebody wakes it, and the value is as before", thread);
        CloseHandle(thread);

        let short = Waiter::new(0, 1);
        let long = Waiter::new(0, 8);
        let threads = [short.begins(), long.begins()];
        WakeByAddressAll(at(0));
        short.says("two wait at one place: for 1 byte", threads[0]);
        long.says("  for 8", threads[1]);
        for thread in threads {
            CloseHandle(thread);
        }

        let four = [const { Waiter::new(0, 4) }; 4];
        let mut threads = [null_mut(); 4];
        for (thread, its) in threads.iter_mut().zip(&four) {
            *thread = its.begins()
        }
        say!("four wait: {} have ended", ended(&threads));
        WakeByAddressSingle(at(0));
        say!("  one is woken: {} have ended", ended(&threads));
        four[0].says("    the first one", threads[0]);
        four[3].says("    the last one", threads[3]);
        WakeByAddressSingle(at(0));
        WakeByAddressSingle(at(0));
        say!("  two more: {} have ended", ended(&threads));
        WakeByAddressAll(at(0));
        say!("  all: {} have ended", ended(&threads));

        let timed = Waiter {
            limit: 100,
            ..Waiter::new(0, 4)
        };
        let thread = timed.begins();
        timed.says("nobody wakes it for 100 ms", thread);

        // Whatever goes wrong from here on, the answers above are there.
        for (question, offset, len) in [
            ("4 bytes at an odd place", 1, 4),
            ("  2 behind a multiple of 4", 2, 4),
            ("8 bytes, 4 behind a multiple of 8", 4, 8),
            ("2 bytes at an odd place", 1, 2),
            ("1 byte at an odd place", 1, 1),
        ] {
            // Only the first byte of each word isn't 0.
            once(question, at(offset), 0, len, 20)
        }
        SetLastError(BEFORE);
        WakeByAddressSingle(NOWHERE as *const c_void);
        WakeByAddressAll(null());
        say!("a wake where nothing is: error {}", GetLastError());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

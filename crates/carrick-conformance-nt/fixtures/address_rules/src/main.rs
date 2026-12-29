//! Clean-room x86_64 Windows console fixture asking more about how a thread waits until somebody says
//! that a value has changed (`WaitOnAddress`): with 1, 2 and 4 bytes, which are what locks use, while the thread is
//! suspended, and where nothing is. `address_waits` asks the first questions.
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
//!
//! With the word `value-nowhere` or `other-nowhere` it only waits with one address where nothing is, and its end
//! is the answer. Everything about 8 bytes is in the lines that begin with "8 bytes" and those that belong to them.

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
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, ResumeThread, Sleep, SuspendThread, WaitForSingleObject,
    WaitOnAddress, WakeByAddressAll, WakeByAddressSingle, INFINITE,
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

fn set(value: u64) {
    VALUE[0].store(value, SeqCst)
}
unsafe fn small_questions() {
    once("another value is there", at(0), 6, 4, 0);
    once("  and there is no time limit", at(0), 6, 4, INFINITE);
    once("the same value, and no time", at(0), 5, 4, 0);
    once("  50 ms", at(0), 5, 4, 50);
    once(
        "1 byte counts, and the next ones differ",
        at(0),
        0x105,
        1,
        20,
    );
    once("  2 count", at(0), 0x105, 2, 20);
    once("  another byte is there", at(0), 6, 1, INFINITE);
}
/// A wake of the places beside it isn't meant for it.
unsafe fn odd_places() {
    for (question, offset, len) in [
        ("4 bytes at an odd place", 1, 4),
        ("4 bytes in two words of 8", 6, 4),
        ("2 bytes in two words of 4", 3, 2),
    ] {
        let its = Waiter::new(offset, len);
        let thread = its.begins();
        WakeByAddressSingle(at(offset - 1));
        WakeByAddressSingle(at(offset + 1));
        its.says(question, thread);
        WakeByAddressSingle(at(offset));
        its.says("  somebody wakes that place", thread);
        CloseHandle(thread);
    }
}
unsafe fn who_wakes_whom() {
    let one = Waiter::new(0, 4);
    let thread = one.begins();
    set(6);
    one.says("the value changes, and nobody says so", thread);
    set(5);
    WakeByAddressSingle(at(4));
    one.says("  somebody wakes the next word", thread);
    WakeByAddressSingle(at(0));
    one.says("  somebody wakes it, and the value is as before", thread);
    CloseHandle(thread);

    let several = [
        Waiter::new(0, 1),
        Waiter::new(0, 4),
        Waiter::new(4, 4),
        Waiter::new(0, 2),
    ];
    let mut threads = [null_mut(); 4];
    for (thread, its) in threads.iter_mut().zip(&several) {
        *thread = its.begins()
    }
    say!(
        "four wait, the third elsewhere: {} have ended",
        ended(&threads)
    );
    WakeByAddressSingle(at(0));
    say!("  one is woken: {} have ended", ended(&threads));
    several[0].says("    the first", threads[0]);
    WakeByAddressSingle(at(4));
    several[2].says("  the third is woken", threads[2]);
    WakeByAddressAll(at(0));
    say!("  all are woken: {} have ended", ended(&threads));
    for thread in threads {
        CloseHandle(thread);
    }
}
unsafe fn suspended() {
    let one = Waiter::new(0, 4);
    let thread = one.begins();
    say!(
        "it waits and is suspended: before {}",
        SuspendThread(thread)
    );
    say!("  it goes on: before {}", ResumeThread(thread));
    one.says("  nobody has woken it, and the value is the same", thread);
    set(6);
    WakeByAddressSingle(at(0));
    set(5);
    one.says("  woken, and the value is as before", thread);
    CloseHandle(thread);

    let one = Waiter::new(0, 4);
    let thread = one.begins();
    SuspendThread(thread);
    set(6);
    WakeByAddressSingle(at(0));
    one.says("woken while it's suspended", thread);
    set(5);
    ResumeThread(thread);
    one.says("  it goes on, and the value is as before", thread);
    WakeByAddressSingle(at(0));
    one.says("  woken once more", thread);
    CloseHandle(thread);

    let two = [const { Waiter::new(0, 4) }; 2];
    let threads = [two[0].begins(), two[1].begins()];
    SuspendThread(threads[0]);
    WakeByAddressSingle(at(0));
    two[1].says(
        "two wait, the first is suspended, one is woken: the second",
        threads[1],
    );
    ResumeThread(threads[0]);
    two[0].says("  the first goes on", threads[0]);
    WakeByAddressAll(at(0));
    say!("  all are woken: {} have ended", ended(&threads));
    for thread in threads {
        CloseHandle(thread);
    }

    let timed = Waiter {
        limit: 400,
        ..Waiter::new(0, 4)
    };
    let thread = timed.begins();
    SuspendThread(thread);
    timed.says("its time is over while it's suspended", thread);
    ResumeThread(thread);
    timed.says("  it goes on", thread);
    CloseHandle(thread);
}
/// Only the first byte of each word isn't 0, so 4 behind the first there is a 5 in the upper half.
unsafe fn eight_bytes() {
    say!("8 bytes:");
    once("  4 behind a multiple of 8", at(4), 5 << 32, 8, 20);
    once("  another value there", at(4), 5, 8, INFINITE);
    let its = Waiter::new(4, 8);
    let thread = its.begins();
    WakeByAddressSingle(at(8));
    its.says("  somebody wakes its second half", thread);
    WakeByAddressSingle(at(4));
    its.says("  somebody wakes it", thread);
    CloseHandle(thread);
}
/// The first letter of the program's word, or 0.
unsafe fn word() -> u16 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return *line.add(at + 1);
        }
        at += 1
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let nowhere = NOWHERE as *const c_void;
        let word = word();
        if word == b'v' as u16 {
            once("the value is nowhere", nowhere, 5, 4, 0);
            ExitProcess(0)
        }
        if word == b'o' as u16 {
            let done = WaitOnAddress(at(0), nowhere, 4, 0);
            say!("the other value is nowhere: {}", done);
            ExitProcess(0)
        }
        small_questions();
        odd_places();
        who_wakes_whom();
        suspended();
        eight_bytes();
        // If somebody looks there although the length is wrong, the program ends here, and all answers above are there.
        once("3 bytes where nothing is", nowhere, 5, 3, 0);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

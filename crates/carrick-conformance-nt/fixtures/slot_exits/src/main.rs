//! Clean-room x86_64 Windows console fixture asking what happens if a slot's function (`FlsAlloc`) ends its thread while it hears that thread's value.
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
//! `slot_leaves.exe` with the word `exits` has shown that such a function is called again, until the stack is full. So each function here ends its thread only the first few times.
//! How often it's called, what its slot says, with which code the thread ends, what a second slot hears, and whether `FlsFree` on another thread comes back after that.
//!
//! Each word is a run of its own, because a `FlsFree` that waits for good could hold up what comes after it:
//! - `returns`: the function returns the first time.
//! - `five`: it ends its thread five times, and returns the sixth time.
//! - `zero` and `twelve`: the same, and it sets its slot to that number before.
//! - `meanwhile`: it ends its thread once, and `FlsFree` comes during the second call.
//!
//! **"No" is an answer only for two seconds here:** nobody can see that something never comes.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, FlsAlloc, FlsFree, FlsGetValue,
    FlsSetValue, GetCurrentProcess, GetExitCodeThread, SetEvent, TerminateProcess,
    WaitForSingleObject,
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
/// How long this program waits before it says no.
const A_WHILE: u32 = 2_000;
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;
unsafe fn event(of: &AtomicUsize) -> HANDLE {
    of.load(SeqCst) as HANDLE
}
unsafe fn comes(what: HANDLE) {
    if WaitForSingleObject(what, LIMIT) != 0 {
        say!("something never comes");
        TerminateProcess(GetCurrentProcess(), GIVEN_UP);
    }
}

static SLOTS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
/// How often the first slot's function was called, and how often it ends its thread.
static CALLS: AtomicU32 = AtomicU32::new(0);
static EXITS: AtomicU32 = AtomicU32::new(0);
/// What the function does to its slot before it ends the thread.
static SETS: AtomicUsize = AtomicUsize::new(LEAVES_IT);
const LEAVES_IT: usize = usize::MAX;
/// In which call the function waits, and the two events for it.
static STANDS_IN: AtomicU32 = AtomicU32::new(0);
static STANDS: AtomicUsize = AtomicUsize::new(0);
static GOES_ON: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn exits(value: *const c_void) {
    let nth = CALLS.fetch_add(1, SeqCst) + 1;
    let (says, error) = after!(FlsGetValue(slot(0)));
    say!(
        "    call {}: it hears {}, and its slot says {} error {}",
        nth,
        value as usize,
        says as usize,
        error
    );
    if nth == STANDS_IN.load(SeqCst) {
        SetEvent(event(&STANDS));
        comes(event(&GOES_ON))
    }
    if nth > EXITS.load(SeqCst) {
        say!("    it returns");
        return;
    }
    let sets = SETS.load(SeqCst);
    if sets != LEAVES_IT {
        FlsSetValue(slot(0), sets as *const c_void);
    }
    ExitThread(100 + nth)
}
unsafe extern "system" fn only_hears(value: *const c_void) {
    say!("    the second slot's function hears {}", value as usize)
}
unsafe extern "system" fn sets_both(_: *mut c_void) -> u32 {
    FlsSetValue(slot(0), 11 as *const c_void);
    FlsSetValue(slot(1), 21 as *const c_void);
    7
}
/// Two new slots, and a thread that sets both and returns. The first slot's function ends its thread so often.
unsafe fn begins(exits_so_often: u32, sets: usize, stands_in: u32) -> HANDLE {
    CALLS.store(0, SeqCst);
    EXITS.store(exits_so_often, SeqCst);
    SETS.store(sets, SeqCst);
    STANDS_IN.store(stands_in, SeqCst);
    SLOTS[0].store(FlsAlloc(Some(exits)), SeqCst);
    SLOTS[1].store(FlsAlloc(Some(only_hears)), SeqCst);
    CreateThread(null(), 0, Some(sets_both), null(), 0, null_mut())
}
unsafe fn ends(thread: HANDLE) {
    let is_over = WaitForSingleObject(thread, A_WHILE) == 0;
    let mut code = 0;
    GetExitCodeThread(thread, &mut code);
    let calls = CALLS.load(SeqCst);
    say!("  the thread ends: {}", is_over);
    say!("  its code is {}, and so many calls: {}", code, calls)
}
/// What `FlsFree` has said, and the error above it.
static ANSWER: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn gives_the_first_back(_: *mut c_void) -> u32 {
    let (done, error) = after!(FlsFree(slot(0)));
    ANSWER.store((error as usize) << 32 | done as usize, SeqCst);
    0
}
unsafe fn gives_back() -> HANDLE {
    CreateThread(null(), 0, Some(gives_the_first_back), null(), 0, null_mut())
}
unsafe fn is_given_back(gives: HANDLE) {
    let is_back = WaitForSingleObject(gives, A_WHILE) == 0;
    say!("  FlsFree comes back: {}", is_back);
    if is_back {
        let its = ANSWER.load(SeqCst);
        say!("  it says {} error {}", its as u32, its >> 32)
    }
}
unsafe fn meanwhile() {
    for its in [&STANDS, &GOES_ON] {
        its.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
    }
    let thread = begins(1, LEAVES_IT, 2);
    if WaitForSingleObject(event(&STANDS), A_WHILE) != 0 {
        say!("  there is no second call")
    }
    let gives = gives_back();
    let is_back = WaitForSingleObject(gives, A_WHILE) == 0;
    say!("  FlsFree is back before the function is done: {}", is_back);
    SetEvent(event(&GOES_ON));
    ends(thread);
    is_given_back(gives)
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
        let (exits, sets) = match word() {
            b'r' => (0, LEAVES_IT),
            b'f' => (5, LEAVES_IT),
            b'z' => (5, 0),
            b't' => (5, 12),
            _ => (1, LEAVES_IT),
        };
        if word() == b'm' {
            meanwhile()
        } else {
            ends(begins(exits, sets, 0));
            is_given_back(gives_back())
        }
        // Somebody may wait for good.
        TerminateProcess(GetCurrentProcess(), 0);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

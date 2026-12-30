//! Clean-room x86_64 Windows console fixture asking whether `FlsFree` waits for a thread that ends and stands in another slot's function (`FlsAlloc`).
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
//! `slot_frees.exe` and `slot_leaves.exe` have shown that `FlsFree` waits while a slot's function runs at another thread's end, and for good if the function gives its own slot back there.
//! Here a slot goes back while such a thread stands in **another** slot's function: one whose value it hasn't told yet, and one that it never had. At last the function itself gives another slot back.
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
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, FlsAlloc, FlsFree, FlsSetValue, GetCurrentProcess,
    GetCurrentThreadId, SetEvent, TerminateProcess, WaitForSingleObject,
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

static SLOTS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
/// The first slot's function has begun, and it may go on.
static STANDS: AtomicUsize = AtomicUsize::new(0);
static GOES_ON: AtomicUsize = AtomicUsize::new(0);
/// The thread that ends.
static ENDS: AtomicU32 = AtomicU32::new(0);
/// Whether the first slot's function gives the second slot back, or waits.
static GIVES: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn first(value: *const c_void) {
    say!("    the first slot's function hears {}", value as usize);
    if GIVES.load(SeqCst) == 0 {
        SetEvent(event(&STANDS));
        comes(event(&GOES_ON))
    } else {
        let (done, error) = after!(FlsFree(slot(1)));
        say!("    slot 2 is given back: {} error {}", done, error)
    }
    say!("    the first slot's function is done")
}
unsafe extern "system" fn second(value: *const c_void) {
    say!(
        "    the second slot's function hears {}, on the thread that ends: {}",
        value as usize,
        GetCurrentThreadId() == ENDS.load(SeqCst)
    )
}
unsafe extern "system" fn third(value: *const c_void) {
    say!("    the third slot's function hears {}", value as usize)
}
unsafe extern "system" fn sets_two(_: *mut c_void) -> u32 {
    ENDS.store(GetCurrentThreadId(), SeqCst);
    FlsSetValue(slot(0), 11 as *const c_void);
    FlsSetValue(slot(1), 21 as *const c_void);
    7
}
/// What `FlsFree` has said, and the error above it. The first thread writes it, so that the lines come in one order.
static ANSWER: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn gives_back(nth: *mut c_void) -> u32 {
    let (done, error) = after!(FlsFree(slot(nth as usize)));
    ANSWER.store((error as usize) << 32 | done as usize, SeqCst);
    0
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs, with: usize) -> HANDLE {
    CreateThread(null(), 0, Some(what), with as *const c_void, 0, null_mut())
}
/// Three new slots with a function each. Only the first two get a value.
unsafe fn takes_slots() {
    SLOTS[0].store(FlsAlloc(Some(first)), SeqCst);
    SLOTS[1].store(FlsAlloc(Some(second)), SeqCst);
    SLOTS[2].store(FlsAlloc(Some(third)), SeqCst)
}
/// A thread stands in the first slot's function, and another one gives that slot back.
unsafe fn meanwhile(nth: usize) {
    takes_slots();
    let ends = starts(sets_two, 0);
    comes(event(&STANDS));
    let gives = starts(gives_back, nth);
    let is_back = WaitForSingleObject(gives, A_WHILE) == 0;
    say!(
        "  FlsFree is back before the first function is done: {}",
        is_back
    );
    SetEvent(event(&GOES_ON));
    comes(ends);
    comes(gives);
    let its = ANSWER.load(SeqCst);
    say!(
        "  slot {} is given back: {} error {}",
        nth + 1,
        its as u32,
        its >> 32
    )
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for its in [&STANDS, &GOES_ON] {
            its.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
        }
        say!("a slot goes back that the thread never had");
        meanwhile(2);

        say!("a slot goes back whose value the thread hasn't told yet");
        meanwhile(1);

        // Whoever waits here waits for good, so this comes last.
        say!("the function gives such a slot back itself");
        takes_slots();
        GIVES.store(1, SeqCst);
        let ends = starts(sets_two, 0);
        let is_over = WaitForSingleObject(ends, A_WHILE) == 0;
        say!("  the thread ends: {}", is_over);

        TerminateProcess(GetCurrentProcess(), 0);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

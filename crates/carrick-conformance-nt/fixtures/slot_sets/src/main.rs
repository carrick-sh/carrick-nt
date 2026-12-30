//! Clean-room x86_64 Windows console fixture asking what follows if a thread sets a slot (`FlsSetValue`) while another one gives it back (`FlsFree`).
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
//! `slot_frees.exe` has shown who hears of a value that a slot's function sets itself. Here **another thread** sets the slot while it goes back: `FlsFree` stands in the slot's function,
//! with the value that this thread had, and the function doesn't go on before the thread has set another one. Then the thread ends, once `FlsFree` is back. Does anybody hear of that value,
//! and does the slot's next owner find it?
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
    CreateEventW, CreateThread, ExitProcess, FlsAlloc, FlsFree, FlsGetValue, FlsSetValue,
    GetCurrentProcess, GetCurrentThreadId, SetEvent, TerminateProcess, WaitForSingleObject,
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

/// Which slot this is about.
static SLOT: AtomicU32 = AtomicU32::new(0);
/// The other thread may set the slot, it has done so, it may look, it has looked, and it may end.
static MAY_SET: AtomicUsize = AtomicUsize::new(0);
static HAS_SET: AtomicUsize = AtomicUsize::new(0);
static MAY_LOOK: AtomicUsize = AtomicUsize::new(0);
static HAS_LOOKED: AtomicUsize = AtomicUsize::new(0);
static MAY_END: AtomicUsize = AtomicUsize::new(0);
/// What the other thread's calls have said, and the errors above them. The first thread writes them, so that the lines come in one order.
static SAID: AtomicUsize = AtomicUsize::new(0);
/// The thread that calls `FlsFree`.
static GIVES: AtomicU32 = AtomicU32::new(0);
fn keep((said, error): (usize, u32)) {
    SAID.store((error as usize) << 32 | said, SeqCst)
}
unsafe fn kept(question: &str) {
    let its = SAID.load(SeqCst);
    say!("  {}: {} error {}", question, its as u32, its >> 32)
}

unsafe extern "system" fn function(value: *const c_void) {
    let gives = GetCurrentThreadId() == GIVES.load(SeqCst);
    say!(
        "    the function hears {}, in FlsFree: {}",
        value as usize,
        gives
    );
    if gives && value as usize == 11 {
        SetEvent(event(&MAY_SET));
        let is_set = WaitForSingleObject(event(&HAS_SET), A_WHILE) == 0;
        say!("    the other thread has set it meanwhile: {}", is_set)
    }
}
unsafe extern "system" fn next(value: *const c_void) {
    say!("    the next owner's function hears {}", value as usize)
}
unsafe extern "system" fn sets(_: *mut c_void) -> u32 {
    let slot = SLOT.load(SeqCst);
    FlsSetValue(slot, 11 as *const c_void);
    SetEvent(event(&HAS_SET));
    comes(event(&MAY_SET));
    let (done, error) = after!(FlsSetValue(slot, 12 as *const c_void));
    keep((done as usize, error));
    SetEvent(event(&HAS_SET));
    comes(event(&MAY_LOOK));
    let (value, error) = after!(FlsGetValue(slot));
    keep((value as usize, error));
    SetEvent(event(&HAS_LOOKED));
    comes(event(&MAY_END));
    7
}
/// Whether somebody else has the slot before the thread ends.
unsafe fn meanwhile(has_a_next_owner: bool) {
    let slot = FlsAlloc(Some(function));
    SLOT.store(slot, SeqCst);
    GIVES.store(GetCurrentThreadId(), SeqCst);
    let other = CreateThread(null(), 0, Some(sets), null(), 0, null_mut());
    comes(event(&HAS_SET));
    let (done, error) = after!(FlsFree(slot));
    say!("  FlsFree: {} error {}", done, error);
    kept("the other thread has set it to 12");
    if has_a_next_owner {
        let again = FlsAlloc(Some(next));
        say!("  the next one is the same slot: {}", again == slot)
    }
    SetEvent(event(&MAY_LOOK));
    comes(event(&HAS_LOOKED));
    kept("it looks");
    say!("  it ends");
    SetEvent(event(&MAY_END));
    comes(other);
    if has_a_next_owner {
        let (done, error) = after!(FlsFree(slot));
        say!("  the next owner gives it back: {} error {}", done, error)
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for its in [&MAY_SET, &HAS_SET, &MAY_LOOK, &HAS_LOOKED, &MAY_END] {
            its.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
        }
        say!("a thread sets a slot that is going back");
        meanwhile(false);
        say!("somebody else has the slot before the thread ends");
        meanwhile(true);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

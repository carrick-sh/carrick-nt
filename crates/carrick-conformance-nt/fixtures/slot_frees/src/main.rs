//! Clean-room x86_64 Windows console fixture asking who waits for a slot's function (`FlsAlloc`), and what is told that is set late.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the functions that hear of the end of a thread.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! 1. A thread ends and stands in the slot's function until this program says so. Another one gives the slot back (`FlsFree`). Does that come back before the function is done?
//! 2. The other way round: the function runs because the slot goes back, and a thread that has had a value there ends.
//! 3. The program's own list hears of a thread's end after the slots, and sets a slot then. Who hears of that value?
//! 4. The second slot's function sets the first slot, whose function has run already.
//!
//! **"No" is an answer only for two seconds here:** nobody can see that something never comes. If something that has to come doesn't, the program says so after ten seconds and ends.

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
    GetCurrentThreadId, SetEvent, WaitForSingleObject,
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

/// `IMAGE_TLS_DIRECTORY64`. The program has no such data, only a function that hears of its end.
#[repr(C)]
struct Directory {
    begins: *const u8,
    ends: *const u8,
    index: *const AtomicU32,
    callbacks: *const [Option<Callback>; 2],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);
static NOTHING: [u8; 8] = [0; 8];
static INDEX: AtomicU32 = AtomicU32::new(0);
static CALLBACKS: [Option<Callback>; 2] = [Some(hears), None];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: (&raw const NOTHING).cast(),
    ends: (&raw const NOTHING).cast(),
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 0,
};
/// The slot that the program's list sets to 32 as a thread ends, or 0.
static LISTENS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    /// `DLL_THREAD_DETACH`.
    const THREAD_ENDS: u32 = 3;
    let its = LISTENS.load(SeqCst);
    if reason != THREAD_ENDS || its == 0 {
        return;
    }
    let (found, error) = after!(FlsGetValue(its));
    let (done, late) = after!(FlsSetValue(its, 32 as *const c_void));
    say!(
        "    the program's list finds {} error {}, and sets 32: {} error {}",
        found as usize,
        error,
        done,
        late
    )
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
/// It sets itself back when one has waited for it.
unsafe fn makes_event(of: &AtomicUsize) {
    of.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
}
unsafe fn comes(what: HANDLE) {
    if WaitForSingleObject(what, LIMIT) != 0 {
        say!("something never comes");
        ExitProcess(GIVEN_UP)
    }
}
unsafe fn comes_soon(what: HANDLE) -> bool {
    WaitForSingleObject(what, A_WHILE) == 0
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs, with: usize) -> HANDLE {
    CreateThread(null(), 0, Some(what), with as *const c_void, 0, null_mut())
}
static MAIN: AtomicU32 = AtomicU32::new(0);
/// The thread that gives a slot back.
static GIVER: AtomicU32 = AtomicU32::new(0);
unsafe fn who() -> &'static str {
    let me = GetCurrentThreadId();
    if me == MAIN.load(SeqCst) {
        "the first thread"
    } else if me == GIVER.load(SeqCst) {
        "the one that gives it back"
    } else {
        "another thread"
    }
}

/// A slot's function has begun, and it may go on.
static HAS_BEGUN: AtomicUsize = AtomicUsize::new(0);
static GOES_ON: AtomicUsize = AtomicUsize::new(0);
/// A thread that has set its value may end.
static ENDS: AtomicUsize = AtomicUsize::new(0);
static IS_SET: AtomicUsize = AtomicUsize::new(0);
static SLOTS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
unsafe extern "system" fn stands(value: *const c_void) {
    say!("    the function hears {} on {}", value as usize, who());
    SetEvent(event(&HAS_BEGUN));
    comes(event(&GOES_ON));
    say!("    the function is done")
}
unsafe extern "system" fn says(value: *const c_void) {
    say!("    the function hears {} on {}", value as usize, who())
}
/// It sets the first slot to 42.
unsafe extern "system" fn sets_the_first(value: *const c_void) {
    let (done, error) = after!(FlsSetValue(slot(0), 42 as *const c_void));
    say!(
        "    the second function hears {} on {}, and sets the first slot to 42: {} error {}",
        value as usize,
        who(),
        done,
        error
    )
}

unsafe extern "system" fn sets_and_returns(value: *mut c_void) -> u32 {
    let (found, error) = after!(FlsGetValue(slot(0)));
    say!(
        "  a thread finds {} error {}, and sets {}",
        found as usize,
        error,
        value as usize
    );
    FlsSetValue(slot(0), value);
    if slot(1) != 0 {
        FlsSetValue(slot(1), (value as usize + 100) as *const c_void);
    }
    0
}
unsafe extern "system" fn sets_and_waits(value: *mut c_void) -> u32 {
    FlsSetValue(slot(0), value);
    SetEvent(event(&IS_SET));
    comes(event(&ENDS));
    0
}
unsafe extern "system" fn takes_another(_: *mut c_void) -> u32 {
    SLOTS[1].store(FlsAlloc(None), SeqCst);
    SetEvent(event(&IS_SET));
    0
}
static DONE: AtomicU32 = AtomicU32::new(0);
static ERROR: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn gives_back(_: *mut c_void) -> u32 {
    GIVER.store(GetCurrentThreadId(), SeqCst);
    let (done, error) = after!(FlsFree(slot(0)));
    DONE.store(done as u32, SeqCst);
    ERROR.store(error, SeqCst);
    0
}
unsafe fn says_how_it_went() {
    say!(
        "  given back: {} error {}",
        DONE.load(SeqCst),
        ERROR.load(SeqCst)
    )
}
unsafe fn while_a_thread_ends() {
    say!("a thread ends, its function stands, and another thread gives the slot back");
    SLOTS[0].store(FlsAlloc(Some(stands)), SeqCst);
    let ends = starts(sets_and_returns, 11);
    comes(event(&HAS_BEGUN));
    let gives = starts(gives_back, 0);
    say!(
        "  it comes back before the function is done: {}",
        comes_soon(gives)
    );
    SetEvent(event(&GOES_ON));
    comes(ends);
    comes(gives);
    says_how_it_went()
}
unsafe fn while_it_goes_back() {
    say!("a slot goes back, its function stands, and the value's thread ends");
    SLOTS[0].store(FlsAlloc(Some(stands)), SeqCst);
    let ends = starts(sets_and_waits, 21);
    comes(event(&IS_SET));
    let gives = starts(gives_back, 0);
    comes(event(&HAS_BEGUN));
    let takes = starts(takes_another, 0);
    let is_there = comes_soon(event(&IS_SET));
    say!(
        "  a new slot comes before the function is done: {}",
        is_there
    );
    SetEvent(event(&ENDS));
    say!(
        "  the thread ends before the function is done: {}",
        comes_soon(ends)
    );
    SetEvent(event(&GOES_ON));
    comes(ends);
    comes(gives);
    comes(takes);
    says_how_it_went();
    say!("  the new slot has the same number: {}", slot(1) == slot(0));
    FlsFree(SLOTS[1].swap(0, SeqCst));
}
unsafe fn set_late_by_the_list() {
    say!("the program's list sets the slot after its function has run");
    SLOTS[0].store(FlsAlloc(Some(says)), SeqCst);
    LISTENS.store(slot(0), SeqCst);
    comes(starts(sets_and_returns, 31));
    comes(starts(sets_and_returns, 33));
    LISTENS.store(0, SeqCst);
    say!("  the slot goes back");
    comes(starts(gives_back, 0));
    says_how_it_went()
}
unsafe fn set_late_by_a_function() {
    say!("the second slot's function sets the first slot");
    SLOTS[0].store(FlsAlloc(Some(says)), SeqCst);
    SLOTS[1].store(FlsAlloc(Some(sets_the_first)), SeqCst);
    say!(
        "  the second one has a higher number: {}",
        slot(1) > slot(0)
    );
    comes(starts(sets_and_returns, 41));
    comes(starts(sets_and_returns, 43));
    say!("  the first slot goes back");
    comes(starts(gives_back, 0));
    says_how_it_went()
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        MAIN.store(GetCurrentThreadId(), SeqCst);
        for its in [&HAS_BEGUN, &GOES_ON, &ENDS, &IS_SET] {
            makes_event(its)
        }
        while_a_thread_ends();
        while_it_goes_back();
        set_late_by_the_list();
        set_late_by_a_function();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

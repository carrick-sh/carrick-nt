//! Clean-room x86_64 Windows console fixture asking how a slot's function (`FlsAlloc`) can be left, and what `FlsFree` does while it runs or after that.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the functions that hear of the end of the program.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! `slot_frees.exe` has shown that `FlsFree` waits until a thread that ends has left the slot's function. The words here ask about the rest:
//! - `caught`: the function raises an exception, and a frame above `ExitThread` takes it. The thread goes on. What does the slot say to it? Does `FlsFree` on another thread wait for it?
//! - `exits`: the function ends its thread itself. How often is the value told? Does `FlsFree` come back after that?
//! - `itself`: the function gives back the slot whose value it hears, as its thread ends.
//! - `twice`: two threads give back one slot while its function runs on a third one.
//! - `both`: two slots, and two threads that end. The function of each slot gives the other slot back.
//! - `over`: a thread stands in the function, and the program ends. A function that hears of that gives the slot back.
//! - `watch` and one of these: the program starts itself with that word, and says whether it ends within ten seconds. If not, it's ended from outside.
//!
//! **"No" is an answer only for two seconds here:** nobody can see that something never comes. All words but `over` end the program with `TerminateProcess`, because somebody may still wait then.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::hint::black_box;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    GetLastError, SetHandleInformation, SetLastError, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, RtlUnwindEx, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, ExitThread, FlsAlloc, FlsFree,
    FlsGetValue, FlsSetValue, GetCurrentProcess, GetExitCodeProcess, SetEvent, TerminateProcess,
    WaitForSingleObject, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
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
unsafe fn gives_up(why: &str) -> ! {
    say!("{}", why);
    ExitProcess(GIVEN_UP)
}
unsafe fn comes(what: HANDLE) {
    if WaitForSingleObject(what, LIMIT) != 0 {
        gives_up("something never comes")
    }
}
unsafe fn comes_soon(what: HANDLE) -> bool {
    WaitForSingleObject(what, A_WHILE) == 0
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs, with: usize) -> HANDLE {
    CreateThread(null(), 0, Some(what), with as *const c_void, 0, null_mut())
}

global_asm!(
    ".globl ends_below_a_frame",
    ".seh_proc ends_below_a_frame",
    "ends_below_a_frame:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "mov ecx, 5",
    "call {ends}",
    "xor eax, eax",
    ".globl lands_here",
    "lands_here:",
    "add rsp, 0x28",
    "ret",
    ".seh_handler takes, @except",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
    ends = sym ends_with,
);
unsafe extern "system" fn ends_with(code: u32) -> ! {
    ExitThread(code)
}
extern "system" {
    fn ends_below_a_frame() -> usize;
    fn lands_here();
}
/// The frame takes every exception.
#[no_mangle]
unsafe extern "system" fn takes(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let told = &*told;
    RtlUnwindEx(
        frame,
        lands_here as *const c_void,
        record,
        0x77 as *const c_void,
        told.ContextRecord,
        told.HistoryTable,
    );
    // "ExceptionContinueSearch".
    1
}

/// A slot's function has begun, and it may go on.
static HAS_BEGUN: AtomicUsize = AtomicUsize::new(0);
static GOES_ON: AtomicUsize = AtomicUsize::new(0);
/// A thread has gone on behind its `ExitThread`.
static IS_OUT: AtomicUsize = AtomicUsize::new(0);
static ENDS: AtomicUsize = AtomicUsize::new(0);
static SLOTS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
unsafe extern "system" fn sets_and_returns(value: *mut c_void) -> u32 {
    FlsSetValue(slot(value as usize / 20), value);
    0
}
/// How many have given a slot back, and what each of the first two has heard: the answer, and the error above it.
static ANSWERS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
unsafe extern "system" fn gives_back(nth: *mut c_void) -> u32 {
    let (done, error) = after!(FlsFree(slot(0)));
    ANSWERS[nth as usize].store((error as usize) << 32 | done as usize, SeqCst);
    0
}
unsafe fn says_how_it_went(who: &str, nth: usize) {
    let its = ANSWERS[nth].load(SeqCst);
    say!("  {}: {} error {}", who, its as u32, its >> 32)
}

unsafe extern "system" fn raises(value: *const c_void) {
    say!(
        "    the function hears {}, and raises an exception",
        value as usize
    );
    RaiseException(0xe000_0001, 0, 0, null())
}
/// The slot's value as a function sees it that is called some 16 KiB further down.
#[inline(never)]
unsafe fn from_below(left: u32) -> (*mut c_void, u32) {
    let mut room = [0u8; 1024];
    black_box(&mut room);
    let its = if left == 0 {
        after!(FlsGetValue(slot(0)))
    } else {
        from_below(left - 1)
    };
    black_box(&mut room);
    its
}
unsafe extern "system" fn is_caught(_: *mut c_void) -> u32 {
    FlsSetValue(slot(0), 11 as *const c_void);
    let landed = ends_below_a_frame();
    say!("  the thread goes on: {:#x}", landed);
    let (value, error) = after!(FlsGetValue(slot(0)));
    say!("  the slot says {} error {}", value as usize, error);
    let (value, error) = from_below(16);
    say!("  further down it says {} error {}", value as usize, error);
    SetEvent(event(&IS_OUT));
    comes(event(&ENDS));
    0
}
unsafe fn caught() {
    say!("the function raises an exception, and a frame above ExitThread takes it");
    SLOTS[0].store(FlsAlloc(Some(raises)), SeqCst);
    let ends = starts(is_caught, 0);
    comes(event(&IS_OUT));
    let gives = starts(gives_back, 0);
    say!(
        "  FlsFree comes back before that thread ends: {}",
        comes_soon(gives)
    );
    SetEvent(event(&ENDS));
    comes(ends);
    comes(gives);
    says_how_it_went("given back", 0)
}

unsafe extern "system" fn exits(value: *const c_void) {
    say!(
        "    the function hears {}, and ends its thread",
        value as usize
    );
    ExitThread(6)
}
unsafe fn ends_its_thread() {
    say!("the function ends its thread itself");
    SLOTS[0].store(FlsAlloc(Some(exits)), SeqCst);
    let ends = starts(sets_and_returns, 11);
    say!("  the thread ends: {}", comes_soon(ends));
    let gives = starts(gives_back, 0);
    say!("  FlsFree comes back: {}", comes_soon(gives));
    says_how_it_went("given back", 0)
}

unsafe extern "system" fn frees_its_own(value: *const c_void) {
    say!(
        "    the function hears {}, and gives its own slot back",
        value as usize
    );
    let (done, error) = after!(FlsFree(slot(0)));
    say!("    given back: {} error {}", done, error)
}
unsafe fn itself() {
    say!("the function gives its own slot back as its thread ends");
    SLOTS[0].store(FlsAlloc(Some(frees_its_own)), SeqCst);
    let ends = starts(sets_and_returns, 11);
    say!("  the thread ends: {}", comes_soon(ends))
}

unsafe extern "system" fn stands(value: *const c_void) {
    say!("    the function hears {}", value as usize);
    SetEvent(event(&HAS_BEGUN));
    comes(event(&GOES_ON));
    say!("    the function is done")
}
unsafe fn twice() {
    say!("a thread stands in the function, and two others give the slot back, one after the other");
    SLOTS[0].store(FlsAlloc(Some(stands)), SeqCst);
    let ends = starts(sets_and_returns, 11);
    comes(event(&HAS_BEGUN));
    let first = starts(gives_back, 0);
    say!(
        "  the first comes back before the function is done: {}",
        comes_soon(first)
    );
    let second = starts(gives_back, 1);
    let is_back = comes_soon(second);
    say!(
        "  the second comes back before the function is done: {}",
        is_back
    );
    if is_back {
        says_how_it_went("the second", 1)
    }
    SetEvent(event(&GOES_ON));
    comes(ends);
    comes(first);
    comes(second);
    says_how_it_went("the first", 0);
    says_how_it_went("the second", 1)
}

/// How many functions stand, and how many have given the other slot back.
static STAND: AtomicU32 = AtomicU32::new(0);
static ARE_DONE: AtomicU32 = AtomicU32::new(0);
/// The first slot's function hears 11, and the second one's hears 21.
unsafe extern "system" fn frees_the_other(value: *const c_void) {
    let other = 1 - value as usize / 20;
    STAND.fetch_add(1, SeqCst);
    if value as usize == 11 {
        SetEvent(event(&HAS_BEGUN));
        comes(event(&GOES_ON))
    } else {
        SetEvent(event(&IS_OUT));
        comes(event(&ENDS))
    }
    if FlsFree(slot(other)) != 0 {
        ARE_DONE.fetch_add(1, SeqCst);
    }
}
unsafe fn both() {
    say!("two threads end, and each stands in one slot's function and gives the other slot back");
    for its in &SLOTS {
        its.store(FlsAlloc(Some(frees_the_other)), SeqCst)
    }
    let one = starts(sets_and_returns, 11);
    comes(event(&HAS_BEGUN));
    let other = starts(sets_and_returns, 21);
    say!(
        "  both stand in their functions at once: {}",
        comes_soon(event(&IS_OUT))
    );
    SetEvent(event(&GOES_ON));
    SetEvent(event(&ENDS));
    let ended = [one, other].map(|its| comes_soon(its));
    say!("  each thread ends: {} {}", ended[0], ended[1]);
    say!(
        "  so many have given the other slot back: {}",
        ARE_DONE.load(SeqCst)
    )
}

/// Whether the function in the program's list does something.
static LISTENS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    /// `DLL_PROCESS_DETACH`.
    const PROGRAM_ENDS: u32 = 0;
    if reason != PROGRAM_ENDS || LISTENS.load(SeqCst) == 0 {
        return;
    }
    say!("  the program ends, and its list gives the slot back");
    let (done, error) = after!(FlsFree(slot(0)));
    say!("  given back: {} error {}", done, error)
}
unsafe fn over() -> ! {
    say!("a thread stands in the function, and the program ends");
    SLOTS[0].store(FlsAlloc(Some(stands)), SeqCst);
    starts(sets_and_returns, 11);
    comes(event(&HAS_BEGUN));
    LISTENS.store(1, SeqCst);
    ExitProcess(7)
}

/// The first letters of the program's first two words. One that isn't there is 0.
unsafe fn words() -> [u8; 2] {
    let line = GetCommandLineW();
    let (mut at, mut nth) = (0, 0);
    let mut its = [0; 2];
    while *line.add(at) != 0 && nth < its.len() {
        if *line.add(at) == b' '.into() && *line.add(at + 1) > b' '.into() {
            its[nth] = *line.add(at + 1) as u8;
            nth += 1
        }
        at += 1
    }
    its
}
/// Starts this program with that word, and waits until it ends.
unsafe fn watches(word: u8) {
    static mut PATH: [u16; 1024] = [0; 1024];
    GetModuleFileNameW(null_mut(), addr_of_mut!(PATH).cast(), 1024);
    let mut line = [0u16; 4];
    for (to, from) in line.iter_mut().zip([b'x', b' ', word, 0]) {
        *to = from.into()
    }
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetHandleInformation(out, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    let mut how: STARTUPINFOW = core::mem::zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdOutput = out;
    how.hStdError = out;
    let mut its: PROCESS_INFORMATION = core::mem::zeroed();
    let done = CreateProcessW(
        (&raw const PATH).cast(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        0,
        null(),
        null(),
        &how,
        &mut its,
    );
    if done == 0 {
        gives_up("it can't start itself")
    }
    if WaitForSingleObject(its.hProcess, LIMIT) == 0 {
        let mut code = 0;
        GetExitCodeProcess(its.hProcess, &mut code);
        say!("it has ended with {:#x}", code)
    } else {
        say!("it still goes on after ten seconds, and is ended from outside");
        TerminateProcess(its.hProcess, GIVEN_UP);
        WaitForSingleObject(its.hProcess, LIMIT);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for its in [&HAS_BEGUN, &GOES_ON, &IS_OUT, &ENDS] {
            makes_event(its)
        }
        match words() {
            [b'c', _] => caught(),
            [b'e', _] => ends_its_thread(),
            [b'i', _] => itself(),
            [b't', _] => twice(),
            [b'b', _] => both(),
            [b'o', _] => over(),
            [b'w', word] => watches(word),
            _ => say!("which word?"),
        }
        TerminateProcess(GetCurrentProcess(), 0);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

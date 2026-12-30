//! Clean-room x86_64 Windows console fixture asking what is left of work that is done once, and of a wait, at odd moments: the work says itself that it's done, or an exception leaves it, or
//! the program ends while somebody sleeps for a condition.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the functions that hear of the end of a thread and of the program.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! A thread sleeps for a condition once somebody else can have the lock that it held: it gives that back only as it falls asleep. That a thread waits for good nobody can see: **"it still
//! waits" is an answer for two seconds.** Only one thread writes lines while another one could.
//!
//! With no word the work says itself that it's done, and returns that too. With a word it's another question:
//! - `failed`: the work says that it has failed, and returns that it's done.
//! - `denies`: the work says that it's done, and returns that it has failed.
//! - `leaves`: an exception leaves the work.
//! - `end`: the program ends with `ExitProcess(7)` while a thread sleeps for a condition, and a function of the program that hears of that uses the condition once more.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, RtlUnwindEx, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    AcquireSRWLockExclusive, CreateEventW, CreateThread, ExitProcess, InitOnceComplete,
    InitOnceExecuteOnce, ReleaseSRWLockExclusive, SetEvent, SleepConditionVariableSRW,
    WaitForSingleObject, WakeAllConditionVariable, WakeConditionVariable, CONDITION_VARIABLE,
    INFINITE, INIT_ONCE, SRWLOCK,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(core::fmt::Error)? = byte;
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
global_asm!(
    // It calls its first argument with its second one, and takes every exception.
    ".globl below",
    ".seh_proc below",
    "below:",
    "push rbx",
    ".seh_pushreg rbx",
    "push rbp",
    ".seh_pushreg rbp",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "mov ebx, 0x101",
    "mov ebp, 0x102",
    "mov rax, rcx",
    "mov rcx, rdx",
    "call rax",
    "mov eax, 0",
    "jmp 3f",
    ".globl lands_here",
    "lands_here:",
    "mov eax, 1",
    "3:",
    "mov dword ptr [rip + WHERE], eax",
    "mov dword ptr [rip + FOUND], ebx",
    "mov dword ptr [rip + FOUND + 4], ebp",
    "add rsp, 0x28",
    "pop rbp",
    "pop rbx",
    "ret",
    ".seh_handler below_hears, @except, @unwind",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn below(calls: usize, with: usize);
    fn lands_here();
}
/// Where it went on, and what it had in its registers there.
#[no_mangle]
static WHERE: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static FOUND: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// `EXCEPTION_UNWINDING` and `EXCEPTION_EXIT_UNWIND`.
const LEFT: u32 = 2 | 4;
#[no_mangle]
unsafe extern "system" fn below_hears(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let code = (*record).ExceptionCode as u32;
    if (*record).ExceptionFlags & LEFT == 0 {
        say!("  the frame below the work takes {code:#x}");
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            record,
            null(),
            (*told).ContextRecord,
            (*told).HistoryTable,
        )
    }
    1
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long somebody may take that has to come, and how long nobody comes, in milliseconds.
const LIMIT: u32 = 10_000;
const A_WHILE: u32 = 2_000;
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;
unsafe fn gives_up(why: &str) -> ! {
    say!("{}", why);
    ExitProcess(GIVEN_UP)
}
unsafe fn ends(thread: HANDLE) {
    if WaitForSingleObject(thread, LIMIT) != 0 {
        gives_up("a thread doesn't end")
    }
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs) -> HANDLE {
    CreateThread(null(), 0, Some(what), null(), 0, null_mut())
}
struct Shared<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Shared<T> {}
static LOCK: Shared<SRWLOCK> = Shared(UnsafeCell::new(unsafe { zeroed() }));
static CONDITION: Shared<CONDITION_VARIABLE> = Shared(UnsafeCell::new(unsafe { zeroed() }));
static ONCE: Shared<INIT_ONCE> = Shared(UnsafeCell::new(unsafe { zeroed() }));
/// Set by a thread that has the lock and sleeps next.
static HAS_LOCK: AtomicUsize = AtomicUsize::new(0);
/// How many have come out of a sleep as if somebody had woken them.
static WOKEN: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn sleeps(_: *mut c_void) -> u32 {
    AcquireSRWLockExclusive(LOCK.0.get());
    SetEvent(HAS_LOCK.load(SeqCst) as HANDLE);
    let done = SleepConditionVariableSRW(CONDITION.0.get(), LOCK.0.get(), INFINITE, 0);
    WOKEN.fetch_add(u32::from(done != 0), SeqCst);
    ReleaseSRWLockExclusive(LOCK.0.get());
    0
}
/// A thread that sleeps for the condition now.
unsafe fn a_sleeper() -> HANDLE {
    let its = starts(sleeps);
    if WaitForSingleObject(HAS_LOCK.load(SeqCst) as HANDLE, LIMIT) != 0 {
        gives_up("a thread never comes so far")
    }
    // It gives the lock back only as it falls asleep.
    AcquireSRWLockExclusive(LOCK.0.get());
    ReleaseSRWLockExclusive(LOCK.0.get());
    its
}
/// How often the work was begun.
static BEGUN: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn works(_: *mut INIT_ONCE, _: *mut c_void, _: *mut *mut c_void) -> i32 {
    BEGUN.fetch_add(1, SeqCst);
    1
}
unsafe extern "system" fn raises(_: *mut INIT_ONCE, _: *mut c_void, _: *mut *mut c_void) -> i32 {
    BEGUN.fetch_add(1, SeqCst);
    RaiseException(0xe000_0001, 0, 0, null());
    1
}
/// What the work says of itself, and what it returns.
static SAYS: AtomicU32 = AtomicU32::new(0);
static RETURNS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn says_it_itself(
    its: *mut INIT_ONCE,
    _: *mut c_void,
    _: *mut *mut c_void,
) -> i32 {
    SetLastError(BEFORE);
    let done = InitOnceComplete(its, SAYS.load(SeqCst), null());
    say!("  it says so itself: {} error {}", done, GetLastError());
    RETURNS.load(SeqCst) as i32
}
unsafe extern "system" fn begins_and_says_so() {
    SetLastError(BEFORE);
    let done = InitOnceExecuteOnce(ONCE.0.get(), Some(says_it_itself), null_mut(), null_mut());
    say!("  then the call says {} error {}", done, GetLastError());
}
unsafe fn says_so(question: &str, flags: u32, returns: u32) {
    say!("{question}");
    SAYS.store(flags, SeqCst);
    RETURNS.store(returns, SeqCst);
    below(begins_and_says_so as *const () as usize, 0);
    say!("  the frame below goes on at place {}", WHERE.load(SeqCst));
    another_one_wants_it()
}
/// What the other thread's call said, and its error.
static OTHERS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
unsafe extern "system" fn works_too(_: *mut c_void) -> u32 {
    SetLastError(BEFORE);
    let done = InitOnceExecuteOnce(ONCE.0.get(), Some(works), null_mut(), null_mut());
    OTHERS[1].store(GetLastError(), SeqCst);
    OTHERS[0].store(done as u32, SeqCst);
    0
}
unsafe extern "system" fn begins_and_fails() {
    InitOnceExecuteOnce(ONCE.0.get(), Some(raises), null_mut(), null_mut());
}
unsafe fn leaves() {
    say!("an exception leaves the work");
    below(begins_and_fails as *const () as usize, 0);
    say!("  the frame below goes on at place {}", WHERE.load(SeqCst));
    another_one_wants_it()
}
/// If it waits, this thread says that the work has failed.
unsafe fn another_one_wants_it() {
    let another = starts(works_too);
    if WaitForSingleObject(another, A_WHILE) != 0 {
        say!("  another thread wants it, and still waits");
        /// `INIT_ONCE_INIT_FAILED`.
        const FAILED: u32 = 4;
        SetLastError(BEFORE);
        let done = InitOnceComplete(ONCE.0.get(), FAILED, null());
        let error = GetLastError();
        ends(another);
        say!("  this one says that the work has failed: {done} error {error}")
    }
    let [said, error] = &OTHERS;
    say!(
        "  another thread's call says {} error {}, and the work was begun {} times",
        said.load(SeqCst),
        error.load(SeqCst),
        BEGUN.load(SeqCst)
    )
}

/// Whether the function that hears of the end uses the condition.
static USES_IT: AtomicU32 = AtomicU32::new(0);
unsafe fn ends_while_one_sleeps() -> ! {
    a_sleeper();
    say!("a thread sleeps for the condition, and the program ends");
    USES_IT.store(1, SeqCst);
    ExitProcess(7)
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    // `DLL_PROCESS_DETACH`.
    if reason != 0 || USES_IT.swap(0, SeqCst) == 0 {
        return;
    }
    say!("  a function of the program hears of the end");
    WakeConditionVariable(CONDITION.0.get());
    say!("  it wakes one");
    WakeAllConditionVariable(CONDITION.0.get());
    say!("  it wakes all, and {} came out", WOKEN.load(SeqCst));
    AcquireSRWLockExclusive(LOCK.0.get());
    say!("  it has the lock");
    SetLastError(BEFORE);
    let done = SleepConditionVariableSRW(CONDITION.0.get(), LOCK.0.get(), 50, 0);
    say!(
        "  it sleeps itself for 50 ms: {} error {}",
        done,
        GetLastError()
    );
    ReleaseSRWLockExclusive(LOCK.0.get())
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
/// The first letter of the program's word, or 0.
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
        HAS_LOCK.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst);
        match word() {
            b'l' => leaves(),
            b'e' => ends_while_one_sleeps(),
            // `INIT_ONCE_INIT_FAILED` is 4.
            b'f' => says_so(
                "the work says that it has failed, and returns that it's done",
                4,
                1,
            ),
            b'd' => says_so(
                "the work says that it's done, and returns that it has failed",
                0,
                0,
            ),
            _ => says_so("the work says that it's done, and returns that too", 0, 1),
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

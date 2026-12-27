//! Clean-room x86_64 Windows console fixture asking how one thread controls
//! another: suspend, resume, registers, asynchronous procedure calls (APCs) and
//! termination.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! A line that depends on another thread being in its wait already gives that
//! thread `SETTLE` milliseconds after it has said that it's about to wait,
//! because Windows has no documented way to ask.
//! Record the program several times: a line that differs between two recordings
//! is no rule and does not belong into a test.
//!
//! The program ends while one of its threads is still suspended. Its exit code 0
//! is the answer to whether that keeps a process alive.
//!
//! No wait is without a limit. If something doesn't come in `LIMIT`
//! milliseconds, the last line says what, and the exit code is 3. A thread of
//! its own watches for calls that don't come back at all.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use windows_sys::Wdk::System::Threading::NtWaitForSingleObject;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    GetThreadContext, SetThreadContext, CONTEXT, CONTEXT_ALL_AMD64,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, CreateThread, ExitProcess, GetCurrentProcess, GetCurrentThread,
    GetExitCodeThread, QueueUserAPC, ResumeThread, SetEvent, Sleep, SleepEx, SuspendThread,
    TerminateProcess, TerminateThread, WaitForSingleObject, WaitForSingleObjectEx,
    CREATE_SUSPENDED,
};

/// How long another thread gets to reach its wait.
const SETTLE: u32 = 200;
/// How long a wait that may never end is watched.
const WATCH: u32 = 500;
/// How long anything may take that has to come. No question lasts that long.
const LIMIT: u32 = 10_000;
/// How long the whole program may take. Whoever records it waits longer.
const ALL: u32 = 40_000;
/// A wait that hasn't returned.
const STILL: u32 = 0xdead_0000;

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

type Run = unsafe extern "system" fn(*mut c_void) -> u32;

unsafe fn start(run: Run, with: *const c_void, flags: u32) -> HANDLE {
    CreateThread(null(), 0, Some(run), with, flags, null_mut())
}

unsafe fn auto(set: bool) -> HANDLE {
    CreateEventW(null(), 0, set.into(), null())
}

/// What happened, in order: APCs and threads write a number each.
static CAME: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn came(what: u32) {
    let place = NEXT.fetch_add(1, SeqCst);
    if let Some(slot) = CAME.get(place) {
        slot.store(what, SeqCst);
    }
}

/// Says what came since the last time and forgets it.
unsafe fn say_came(question: &str) {
    let mut seen = [0u32; 8];
    for (seen, slot) in seen.iter_mut().zip(&CAME) {
        *seen = slot.swap(0, SeqCst);
    }
    let count = NEXT.swap(0, SeqCst).min(8);
    say!("{}: {:?}", question, &seen[..count]);
}

/// Says what didn't come, and ends the program without asking its other threads.
unsafe fn give_up(what: &str) -> ! {
    say!("no end: {}", what);
    TerminateProcess(GetCurrentProcess(), 3);
    loop {
        Sleep(LIMIT);
    }
}

/// Ends the program if a call doesn't come back. The line before says where.
unsafe extern "system" fn watches(_: *mut c_void) -> u32 {
    Sleep(ALL);
    give_up("the call after the last line")
}

/// Waits until another thread has said that it's there.
unsafe fn until(said: &AtomicU32) {
    let from = GetTickCount64();
    while said.load(SeqCst) == 0 {
        if GetTickCount64() - from > LIMIT.into() {
            give_up("a thread doesn't say that it runs");
        }
        Sleep(1);
    }
}

/// Waits until another thread has ended.
unsafe fn ended(thread: HANDLE, whose: &str) {
    if WaitForSingleObject(thread, LIMIT) != WAIT_OBJECT_0 {
        give_up(whose);
    }
}

/// Suspends a thread, and comes back when it has stopped. `SuspendThread` alone
/// may come back earlier. Asking for the registers waits for that.
unsafe fn stop(thread: HANDLE) -> u32 {
    let before = SuspendThread(thread);
    let it = &mut *core::ptr::addr_of_mut!(REGISTERS);
    it.0.ContextFlags = CONTEXT_ALL_AMD64;
    GetThreadContext(thread, &mut it.0);
    before
}

/// One wait of another thread for one auto event.
struct Waiter {
    event: HANDLE,
    millis: u32,
    alertable: bool,
    begins: AtomicU32,
    returned: AtomicU32,
}

unsafe extern "system" fn waiter(with: *mut c_void) -> u32 {
    let it = &*(with as *const Waiter);
    it.begins.store(1, SeqCst);
    it.returned.store(
        WaitForSingleObjectEx(it.event, it.millis, it.alertable.into()),
        SeqCst,
    );
    0
}

impl Waiter {
    unsafe fn new(millis: u32, alertable: bool) -> Self {
        Self {
            event: auto(false),
            millis,
            alertable,
            begins: AtomicU32::new(0),
            returned: AtomicU32::new(STILL),
        }
    }

    unsafe fn begin(&self) -> HANDLE {
        let thread = start(waiter, self as *const Self as *const c_void, 0);
        until(&self.begins);
        Sleep(SETTLE);
        thread
    }

    unsafe fn watched(&self, thread: HANDLE) -> u32 {
        WaitForSingleObject(thread, WATCH);
        self.returned.load(SeqCst)
    }

    /// The thread still has the address of `self`, so this must not move it.
    unsafe fn finish(&self, thread: HANDLE) {
        let from = GetTickCount64();
        while self.returned.load(SeqCst) == STILL {
            if GetTickCount64() - from > LIMIT.into() {
                give_up("a wait whose event is set");
            }
            SetEvent(self.event);
            WaitForSingleObject(thread, 10);
        }
        ended(thread, "a thread whose wait has returned");
        CloseHandle(thread);
        CloseHandle(self.event);
    }
}

/// Whether a suspended thread's wait goes on without it.
unsafe fn suspended_waits() {
    let it = Waiter::new(LIMIT, false);
    let thread = it.begin();
    say!("suspend: {} {}", stop(thread), stop(thread));
    SetEvent(it.event);
    Sleep(SETTLE);
    say!(
        "event set while its waiter is suspended: {:#x}",
        WaitForSingleObject(it.event, 0)
    );
    say!("  resume: {}", ResumeThread(thread));
    say!("  after the first resume: {:#x}", it.watched(thread));
    say!("  resume: {}", ResumeThread(thread));
    say!("  after the second resume: {:#x}", it.watched(thread));
    say!("  resume of a running thread: {}", ResumeThread(thread));
    // Somebody else has taken the event above. So does the wait still end with one
    // that comes only now?
    SetEvent(it.event);
    say!("  after another event: {:#x}", it.watched(thread));
    it.finish(thread);

    let it = Waiter::new(LIMIT, false);
    let thread = it.begin();
    stop(thread);
    SetEvent(it.event);
    ResumeThread(thread);
    say!(
        "event set while suspended, nobody else asks: {:#x}",
        it.watched(thread)
    );
    it.finish(thread);

    // Its time is up while it's suspended, and not a moment before that.
    let it = Waiter::new(5 * SETTLE, false);
    let thread = it.begin();
    stop(thread);
    Sleep(6 * SETTLE);
    SetEvent(it.event);
    ResumeThread(thread);
    say!(
        "event set after the time of a suspended wait: {:#x}",
        it.watched(thread)
    );
    say!("  then the event: {:#x}", WaitForSingleObject(it.event, 0));
    it.finish(thread);
}

unsafe extern "system" fn suspends_itself(begins: *mut c_void) -> u32 {
    (*(begins as *const AtomicU32)).store(1, SeqCst);
    SuspendThread(GetCurrentThread())
}

unsafe fn suspend_counts() {
    let begins = AtomicU32::new(0);
    let thread = start(suspends_itself, begins.as_ptr() as *const c_void, 0);
    until(&begins);
    Sleep(SETTLE);
    say!(
        "resume of a thread that suspended itself: {}",
        ResumeThread(thread)
    );
    ended(thread, "a thread that suspended itself, after its resume");
    let mut code = STILL;
    GetExitCodeThread(thread, &mut code);
    say!("  its own suspend returned: {}", code);
    let gone = SuspendThread(thread);
    say!(
        "suspend of an ended thread: {:#x} error {}",
        gone,
        GetLastError()
    );
    CloseHandle(thread);

    let thread = start(
        suspends_itself,
        begins.as_ptr() as *const c_void,
        CREATE_SUSPENDED,
    );
    let mut last = 0;
    let mut times = 0u32;
    while times < 300 {
        let before = SuspendThread(thread);
        if before == u32::MAX {
            break;
        }
        last = before;
        times += 1;
    }
    say!(
        "suspends until refused: {} last {} error {}",
        times,
        last,
        GetLastError()
    );
    // This thread stays suspended until the process ends.
    CloseHandle(thread);
}

/// The registers of another thread. Windows wants them aligned to 16 bytes.
#[repr(C, align(16))]
struct Registers(CONTEXT);

static mut REGISTERS: Registers = Registers(unsafe { core::mem::zeroed() });

global_asm!(
    ".globl spin",
    "spin:",
    "mov r10, 0x1122334455667788",
    "xor eax, eax",
    "mov dword ptr [rcx], 1",
    "spin_from:",
    "cmp eax, 0",
    "je spin_from",
    ".globl spin_to",
    "spin_to:",
    "ret",
);

extern "system" {
    /// Says 1 through its argument, then spins until somebody changes `rax`,
    /// and returns that.
    fn spin(running: *mut c_void) -> u32;
    fn spin_to();
}

unsafe fn registers() {
    let running = AtomicU32::new(0);
    let thread = start(spin, running.as_ptr() as *const c_void, 0);
    until(&running);
    SuspendThread(thread);
    let it = &mut *core::ptr::addr_of_mut!(REGISTERS);
    it.0.ContextFlags = CONTEXT_ALL_AMD64;
    say!(
        "registers of a spinning thread: {}",
        GetThreadContext(thread, &mut it.0)
    );
    let (from, to) = (spin as *const () as u64, spin_to as *const () as u64);
    say!("  rip inside the loop: {}", (from..=to).contains(&it.0.Rip));
    say!(
        "  rax {:#x} r10 {:#x} eflags {:#x}",
        it.0.Rax,
        it.0.R10,
        it.0.EFlags
    );
    say!(
        "  cs {:#x} ss {:#x} ds {:#x} es {:#x} fs {:#x} gs {:#x}",
        it.0.SegCs,
        it.0.SegSs,
        it.0.SegDs,
        it.0.SegEs,
        it.0.SegFs,
        it.0.SegGs
    );
    say!("  mxcsr {:#x} flags {:#x}", it.0.MxCsr, it.0.ContextFlags);
    it.0.Rax = 0x2a;
    say!("  set: {}", SetThreadContext(thread, &it.0));
    say!("  resume: {}", ResumeThread(thread));
    say!("  ended: {:#x}", WaitForSingleObject(thread, WATCH));
    let mut code = 0u32;
    GetExitCodeThread(thread, &mut code);
    say!("  exit code: {:#x}", code);
    CloseHandle(thread);
}

/// What `waits` is told, and what it found.
#[repr(C)]
struct Kept {
    event: HANDLE,
    wait: unsafe extern "system" fn(HANDLE, u8, *mut i64) -> i32,
    begins: AtomicU32,
    returned: AtomicU32,
    stack: AtomicU64,
    rbx: AtomicU64,
    r12: AtomicU64,
    /// Counted from now, in steps of 100 ns, because it's less than nothing.
    limit: i64,
}

// Waits with the call that is nearest to the kernel, so nobody has moved these
// two registers elsewhere before it.
global_asm!(
    ".globl waits",
    "waits:",
    "push rbx",
    "push r12",
    "push rdi",
    "sub rsp, 32",
    "mov rdi, rcx",
    "mov [rdi + 24], rsp",
    "mov rbx, 0x1122334455667788",
    "mov r12, 0x0102030405060708",
    "mov rcx, [rdi]",
    "xor edx, edx",
    "lea r8, [rdi + 48]",
    "mov dword ptr [rdi + 16], 1",
    "call qword ptr [rdi + 8]",
    "mov [rdi + 20], eax",
    "mov [rdi + 32], rbx",
    "mov [rdi + 40], r12",
    "add rsp, 32",
    "pop rdi",
    "pop r12",
    "pop rbx",
    "xor eax, eax",
    "ret",
);
const _: () = {
    assert!(core::mem::offset_of!(Kept, wait) == 8);
    assert!(core::mem::offset_of!(Kept, begins) == 16);
    assert!(core::mem::offset_of!(Kept, returned) == 20);
    assert!(core::mem::offset_of!(Kept, stack) == 24);
    assert!(core::mem::offset_of!(Kept, rbx) == 32);
    assert!(core::mem::offset_of!(Kept, r12) == 40);
    assert!(core::mem::offset_of!(Kept, limit) == 48);
};
extern "system" {
    fn waits(with: *mut c_void) -> u32;
}

/// Asks for the registers of a thread that is in a wait, changes one, and lets
/// the wait end.
unsafe fn waiting_registers() {
    let it = Kept {
        event: auto(false),
        wait: NtWaitForSingleObject,
        begins: AtomicU32::new(0),
        returned: AtomicU32::new(STILL),
        stack: AtomicU64::new(0),
        rbx: AtomicU64::new(0),
        r12: AtomicU64::new(0),
        limit: -10_000 * i64::from(LIMIT),
    };
    let thread = start(waits, &it as *const Kept as *const c_void, 0);
    until(&it.begins);
    Sleep(SETTLE);
    SuspendThread(thread);
    let seen = &mut *core::ptr::addr_of_mut!(REGISTERS);
    seen.0.ContextFlags = CONTEXT_ALL_AMD64;
    say!(
        "registers of a waiting thread: {}",
        GetThreadContext(thread, &mut seen.0)
    );
    say!("  rbx {:#x} r12 {:#x}", seen.0.Rbx, seen.0.R12);
    say!(
        "  stack pointer, below the caller's: {:#x}",
        it.stack.load(SeqCst).wrapping_sub(seen.0.Rsp)
    );
    // The other registers belong to the call. A name says what one of them has.
    let name = |value: u64| match value {
        0 => "0",
        _ if value == seen.0.Rip => "rip",
        _ if value == it.event as u64 => "the handle",
        _ if value == &it.limit as *const i64 as u64 => "the limit's address",
        _ if value == seen.0.EFlags.into() => "eflags",
        _ => "something else",
    };
    say!(
        "  rax {} rcx {} rdx {} r8 {}",
        name(seen.0.Rax),
        name(seen.0.Rcx),
        name(seen.0.Rdx),
        name(seen.0.R8)
    );
    say!(
        "  r9 {} r10 {} r11 {}",
        name(seen.0.R9),
        name(seen.0.R10),
        name(seen.0.R11)
    );
    seen.0.R12 = 0x2a;
    say!("  set: {}", SetThreadContext(thread, &seen.0));
    SetEvent(it.event);
    say!("  resume: {}", ResumeThread(thread));
    say!("  ended: {:#x}", WaitForSingleObject(thread, WATCH));
    say!(
        "  its wait returned {:#x} with rbx {:#x} r12 {:#x}",
        it.returned.load(SeqCst),
        it.rbx.load(SeqCst),
        it.r12.load(SeqCst)
    );
    ended(thread, "a thread whose registers were changed in its wait");
    CloseHandle(thread);
    CloseHandle(it.event);
}

unsafe extern "system" fn apc(what: usize) {
    came(what as u32);
}

/// Queues another APC to its own thread.
unsafe extern "system" fn apc_queues(what: usize) {
    came(what as u32);
    QueueUserAPC(Some(apc), GetCurrentThread(), what + 1);
}

unsafe extern "system" fn says_ten(_: *mut c_void) -> u32 {
    came(10);
    SleepEx(0, 1)
}

unsafe fn apcs() {
    let me = GetCurrentThread();
    for what in 1..=3 {
        QueueUserAPC(Some(apc), me, what);
    }
    say!("sleep that isn't alertable: {:#x}", SleepEx(1, 0));
    say_came("  came");
    say!("alertable sleep: {:#x}", SleepEx(0, 1));
    say_came("  came");
    say!("alertable sleep without an APC: {:#x}", SleepEx(1, 1));

    QueueUserAPC(Some(apc_queues), me, 1);
    say!("an APC that queues another: {:#x}", SleepEx(0, 1));
    say_came("  came");
    say!("  next alertable sleep: {:#x}", SleepEx(0, 1));
    say_came("  came");

    let event = auto(true);
    QueueUserAPC(Some(apc), me, 1);
    say!(
        "alertable wait, APC and event ready: {:#x}",
        WaitForSingleObjectEx(event, 0, 1)
    );
    say_came("  came");
    say!("  then the event: {:#x}", WaitForSingleObject(event, 0));
    say!("  then a sleep: {:#x}", SleepEx(0, 1));
    say_came("  came");
    CloseHandle(event);

    let thread = start(says_ten, null(), CREATE_SUSPENDED);
    QueueUserAPC(Some(apc), thread, 1);
    QueueUserAPC(Some(apc), thread, 2);
    ResumeThread(thread);
    ended(thread, "a thread with two APCs");
    say_came("APCs queued before the thread ran");
    let mut code = STILL;
    GetExitCodeThread(thread, &mut code);
    say!("  its alertable sleep: {:#x}", code);
    let late = QueueUserAPC(Some(apc), thread, 3);
    say!("APC for an ended thread: {} error {}", late, GetLastError());
    CloseHandle(thread);

    let it = Waiter::new(LIMIT, true);
    let thread = it.begin();
    QueueUserAPC(Some(apc), thread, 1);
    say!("APC for an alertable waiter: {:#x}", it.watched(thread));
    say_came("  came");
    it.finish(thread);

    let it = Waiter::new(LIMIT, false);
    let thread = it.begin();
    QueueUserAPC(Some(apc), thread, 1);
    say!(
        "APC for a waiter that isn't alertable: {:#x}",
        it.watched(thread)
    );
    say_came("  came");
    it.finish(thread);
    say_came("  came at its end");

    let it = Waiter::new(LIMIT, true);
    let thread = it.begin();
    stop(thread);
    SetEvent(it.event);
    QueueUserAPC(Some(apc), thread, 1);
    ResumeThread(thread);
    say!(
        "suspended, event set, then an APC: {:#x}",
        it.watched(thread)
    );
    say!("  then the event: {:#x}", WaitForSingleObject(it.event, 0));
    it.finish(thread);
    say_came("  came");

    let it = Waiter::new(LIMIT, true);
    let thread = it.begin();
    stop(thread);
    QueueUserAPC(Some(apc), thread, 1);
    SetEvent(it.event);
    ResumeThread(thread);
    say!(
        "suspended, an APC, then the event set: {:#x}",
        it.watched(thread)
    );
    say!("  then the event: {:#x}", WaitForSingleObject(it.event, 0));
    it.finish(thread);
    say_came("  came");
}

static TAKEN: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn takes_and_stays(with: *mut c_void) -> u32 {
    WaitForSingleObject(with as HANDLE, LIMIT);
    TAKEN.store(1, SeqCst);
    Sleep(LIMIT);
    0
}

unsafe fn termination() {
    let mutex = CreateMutexW(null(), 0, null());
    let thread = start(takes_and_stays, mutex as *const c_void, 0);
    until(&TAKEN);
    let mut code = 0u32;
    GetExitCodeThread(thread, &mut code);
    say!("exit code of a living thread: {}", code);
    say!(
        "mutex of a living thread: {:#x}",
        WaitForSingleObject(mutex, 0)
    );
    say!("terminate: {}", TerminateThread(thread, 9));
    say!("  its end: {:#x}", WaitForSingleObject(thread, WATCH));
    GetExitCodeThread(thread, &mut code);
    say!("  its exit code: {}", code);
    say!("  its mutex: {:#x}", WaitForSingleObject(mutex, 0));
    CloseHandle(thread);
    CloseHandle(mutex);

    let it = Waiter::new(LIMIT, false);
    let thread = it.begin();
    stop(thread);
    say!(
        "terminate a suspended thread: {}",
        TerminateThread(thread, 8)
    );
    say!("  its end: {:#x}", WaitForSingleObject(thread, WATCH));
    GetExitCodeThread(thread, &mut code);
    say!("  its exit code: {}", code);
    CloseHandle(thread);
    CloseHandle(it.event);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        CloseHandle(start(watches, null(), 0));
        suspended_waits();
        suspend_counts();
        registers();
        waiting_registers();
        apcs();
        termination();
        say!("the end, with a thread that is still suspended");
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

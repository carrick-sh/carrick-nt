//! Clean-room x86_64 Windows console fixture asking what a thread leaves behind: its values in slots
//! that have a function, a small lock, work that is done once, and a place in a queue.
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
//! With no word it asks about slots with a function (`FlsAlloc`). With other words:
//! - `values`: the program ends with `ExitProcess(7)`, and three threads have a value: this one, one that waits, and one that was ended.
//! - `back`: a slot is given back, and its function gives it back too.
//! - `returns`: the only thread ends itself, and has a value.
//! - `lock`, `once`, `address`: another thread has a small lock, or has begun the work that is done once, or nobody will ever write to an address. The program
//!   ends with `ExitProcess(7)`, and a function of the program that hears of that wants it too, for as long as it takes.
//! - `watch` and one of these three: the program starts itself with that word, and says whether it ends within ten seconds. If not, it's ended from outside.
//! - `stops`: two threads sleep in the same place, and the first is suspended. Is the wake for one of them for the other? That a thread sleeps, Windows says
//!   ("NtQuerySystemInformation function"). **"Nobody" is an answer only for two seconds here:** nobody can see that something never comes.

#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{
    GetLastError, SetHandleInformation, SetLastError, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    AcquireSRWLockExclusive, CreateEventW, CreateProcessW, CreateThread, ExitProcess, ExitThread,
    FlsAlloc, FlsFree, FlsGetValue, FlsSetValue, GetCurrentProcessId, GetCurrentThreadId,
    GetExitCodeProcess, InitOnceBeginInitialize, ReleaseSRWLockExclusive, ResumeThread, SetEvent,
    Sleep, SleepConditionVariableSRW, SuspendThread, TerminateProcess, TerminateThread,
    TryAcquireSRWLockExclusive, WaitForSingleObject, WaitOnAddress, WakeAllConditionVariable,
    WakeConditionVariable, CONDITION_VARIABLE, INFINITE, INIT_ONCE, PROCESS_INFORMATION, SRWLOCK,
    STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::WindowsProgramming::{
    SYSTEM_PROCESS_INFORMATION, SYSTEM_THREAD_INFORMATION,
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

/// How a thread is, as Windows says it: its state, and what it waits for.
type Is = (u32, u32);
/// `ThreadState.Wait`.
const WAITS: u32 = 5;
/// `FreePage`, `PageIn`, `SystemAllocation`, `VirtualMemory` and `PageOut`: it waits for memory, and may be anywhere.
const FOR_MEMORY: [u32; 5] = [1, 2, 3, 11, 12];
/// Room for what Windows says of all programs.
static mut ALL: [u64; 1 << 19] = [0; 1 << 19];
/// How that thread of this program is.
unsafe fn how_is(thread: u32) -> Is {
    let all = addr_of_mut!(ALL).cast::<u8>();
    let mut len = 0;
    let status = NtQuerySystemInformation(SystemProcessInformation, all.cast(), 1 << 22, &mut len);
    if status != 0 {
        say!("nobody says how the threads are: {:#x}", status as u32);
        ExitProcess(GIVEN_UP)
    }
    let mut at = all;
    loop {
        let its = &*(at as *const SYSTEM_PROCESS_INFORMATION);
        if its.UniqueProcessId as usize as u32 == GetCurrentProcessId() {
            let threads = at.add(size_of::<SYSTEM_PROCESS_INFORMATION>());
            let threads = threads as *const SYSTEM_THREAD_INFORMATION;
            for nth in 0..its.NumberOfThreads as usize {
                let one = &*threads.add(nth);
                if one.ClientId.UniqueThread as usize as u32 == thread {
                    return (one.ThreadState, one.WaitReason);
                }
            }
            return (BEFORE, BEFORE);
        }
        if its.NextEntryOffset == 0 {
            return (BEFORE, BEFORE);
        }
        at = at.add(its.NextEntryOffset as usize)
    }
}

/// Once this thread sleeps. Whoever asks has seen that it has come to its call. It has to be so in three looks, one after the
/// other.
unsafe fn sleeps(thread: u32) {
    let mut looks = 0;
    for _ in 0..LIMIT {
        let is = how_is(thread);
        let it_sleeps = is.0 == WAITS && !FOR_MEMORY.contains(&is.1);
        looks = if it_sleeps { looks + 1 } else { 0 };
        if looks == 3 {
            return;
        }
        Sleep(1)
    }
    gives_up("a thread never sleeps")
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long somebody may take that has to come, in milliseconds.
const LIMIT: u32 = 10_000;
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;
unsafe fn gives_up(why: &str) -> ! {
    say!("{}", why);
    ExitProcess(GIVEN_UP)
}

unsafe fn event(of: &AtomicUsize) -> HANDLE {
    of.load(SeqCst) as HANDLE
}
/// It sets itself back when one has waited for it.
unsafe fn makes_event(of: &AtomicUsize) {
    of.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
}
unsafe fn comes(of: &AtomicUsize) {
    if WaitForSingleObject(event(of), LIMIT) != 0 {
        gives_up("a thread never comes so far")
    }
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs, with: usize) -> HANDLE {
    CreateThread(null(), 0, Some(what), with as *const c_void, 0, null_mut())
}
unsafe fn ends(thread: HANDLE) {
    if WaitForSingleObject(thread, LIMIT) != 0 {
        gives_up("a thread doesn't end")
    }
}
/// A thread has done what it's here for, and it may go on.
static IS_THERE: AtomicUsize = AtomicUsize::new(0);
static GOES_ON: AtomicUsize = AtomicUsize::new(0);

/// Two slots, each with a function.
static SLOTS: [AtomicU32; 2] = [const { AtomicU32::new(u32::MAX) }; 2];
fn slot(nth: usize) -> u32 {
    SLOTS[nth].load(SeqCst)
}
/// How often the first one's function sets its value again.
static AGAIN: AtomicU32 = AtomicU32::new(0);
/// Whether the first one's function gives its slot back.
static GIVES_BACK: AtomicU32 = AtomicU32::new(0);
static MAIN: AtomicU32 = AtomicU32::new(0);
unsafe fn who() -> &'static str {
    if GetCurrentThreadId() == MAIN.load(SeqCst) {
        "the first thread"
    } else {
        "another thread"
    }
}
unsafe extern "system" fn first(value: *const c_void) {
    say!(
        "    the first slot's function hears {} on {}, both slots say {} {}",
        value as usize,
        who(),
        FlsGetValue(slot(0)) as usize,
        FlsGetValue(slot(1)) as usize
    );
    if AGAIN.load(SeqCst) != 0 {
        AGAIN.fetch_sub(1, SeqCst);
        let done = FlsSetValue(slot(0), (value as usize + 1) as *const c_void);
        say!("      it sets it again: {}", done)
    }
    if GIVES_BACK.swap(0, SeqCst) != 0 {
        SetLastError(BEFORE);
        let done = FlsFree(slot(0));
        say!(
            "      it gives the slot back: {} error {}",
            done,
            GetLastError()
        )
    }
}
unsafe extern "system" fn second(value: *const c_void) {
    say!(
        "    the second slot's function hears {} on {}, both slots say {} {}",
        value as usize,
        who(),
        FlsGetValue(slot(0)) as usize,
        FlsGetValue(slot(1)) as usize
    )
}
unsafe fn makes_slots() {
    MAIN.store(GetCurrentThreadId(), SeqCst);
    SLOTS[0].store(FlsAlloc(Some(first)), SeqCst);
    SLOTS[1].store(FlsAlloc(Some(second)), SeqCst)
}
/// The second one first.
unsafe fn sets_both(value: usize) {
    FlsSetValue(slot(1), (value + 100) as *const c_void);
    FlsSetValue(slot(0), value as *const c_void);
}
unsafe extern "system" fn sets_and_returns(value: *mut c_void) -> u32 {
    sets_both(value as usize);
    0
}
unsafe extern "system" fn sets_and_exits(value: *mut c_void) -> u32 {
    sets_both(value as usize);
    ExitThread(0)
}
unsafe extern "system" fn sets_and_waits(value: *mut c_void) -> u32 {
    sets_both(value as usize);
    SetEvent(event(&IS_THERE));
    WaitForSingleObject(event(&GOES_ON), INFINITE);
    0
}
unsafe fn slots() {
    let plain = FlsAlloc(None);
    say!("the lowest slot: {}", plain);
    for number in [0, 1, 2, 3, 4, 127, 128, 4_079, 4_080, 4_095, 4_096] {
        SetLastError(BEFORE);
        let its = FlsGetValue(number);
        say!(
            "  slot {}: null {} error {}",
            number,
            its.is_null(),
            GetLastError()
        )
    }
    FlsFree(plain);

    makes_slots();
    say!("the second slot has a higher number: {}", slot(1) > slot(0));
    LISTENS.store(1, SeqCst);
    say!("a thread returns, and both slots have a value");
    ends(starts(sets_and_returns, 11));
    say!("a thread calls ExitThread");
    ends(starts(sets_and_exits, 12));
    say!("a thread ends, and the function sets the value again, three times");
    AGAIN.store(3, SeqCst);
    ends(starts(sets_and_returns, 13));
    say!("  so many times are left: {}", AGAIN.swap(0, SeqCst));
    LISTENS.store(0, SeqCst);

    say!("a thread is ended with TerminateThread");
    let ended = starts(sets_and_waits, 20);
    comes(&IS_THERE);
    TerminateThread(ended, 0);
    ends(ended);
    let mut threads = [null_mut(); 2];
    for (nth, thread) in threads.iter_mut().enumerate() {
        *thread = starts(sets_and_waits, 21 + nth);
        comes(&IS_THERE)
    }
    say!("two more have a value and wait, and then this one sets its own");
    sets_both(23);
    say!("the first slot is given back");
    SetLastError(BEFORE);
    let done = FlsFree(slot(0));
    say!("  given back: {} error {}", done, GetLastError());
    say!("both threads go on");
    for thread in threads {
        SetEvent(event(&GOES_ON));
        ends(thread)
    }
    say!("the second slot is given back, and only this thread has a value there");
    SetLastError(BEFORE);
    let done = FlsFree(slot(1));
    say!("  given back: {} error {}", done, GetLastError());
}
unsafe fn back_twice() {
    makes_slots();
    sets_both(51);
    say!("the first slot is given back, and its function does that too");
    GIVES_BACK.store(1, SeqCst);
    SetLastError(BEFORE);
    let done = FlsFree(slot(0));
    say!("  given back: {} error {}", done, GetLastError())
}
unsafe fn values() -> ! {
    makes_slots();
    let ended = starts(sets_and_waits, 31);
    comes(&IS_THERE);
    TerminateThread(ended, 0);
    ends(ended);
    starts(sets_and_waits, 32);
    comes(&IS_THERE);
    sets_both(33);
    say!("three threads have a value: one is gone, one waits, and this one ends the program");
    LISTENS.store(1, SeqCst);
    ExitProcess(7)
}
unsafe fn returns() -> ! {
    makes_slots();
    sets_both(41);
    say!("the only thread ends itself");
    LISTENS.store(1, SeqCst);
    ExitThread(7)
}

struct Shared<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Shared<T> {}
static LOCK: Shared<SRWLOCK> = Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static CONDITION: Shared<CONDITION_VARIABLE> =
    Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static ONCE: Shared<INIT_ONCE> = Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static PLACE: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn keeps_the_lock(_: *mut c_void) -> u32 {
    AcquireSRWLockExclusive(LOCK.0.get());
    SetEvent(event(&IS_THERE));
    WaitForSingleObject(event(&GOES_ON), INFINITE);
    0
}
unsafe extern "system" fn begins_the_work(_: *mut c_void) -> u32 {
    let mut pending = 0;
    InitOnceBeginInitialize(ONCE.0.get(), 0, &mut pending, null_mut());
    say!("another thread has begun: pending {}", pending);
    SetEvent(event(&IS_THERE));
    WaitForSingleObject(event(&GOES_ON), INFINITE);
    0
}
/// What the program's function wants at its end.
static WANTS: AtomicU32 = AtomicU32::new(0);
unsafe fn wants(what: u8) -> ! {
    match what {
        b'l' => {
            starts(keeps_the_lock, 0);
            comes(&IS_THERE);
            say!("another thread has the lock")
        }
        b'o' => {
            starts(begins_the_work, 0);
            comes(&IS_THERE)
        }
        _ => say!("nobody writes to the address"),
    }
    WANTS.store(what.into(), SeqCst);
    ExitProcess(7)
}
unsafe fn wants_it_now() {
    let what = WANTS.swap(0, SeqCst);
    if what == b'l'.into() {
        say!("the program ends, and wants the lock");
        let has = TryAcquireSRWLockExclusive(LOCK.0.get());
        say!("  it tries: {}", has);
        AcquireSRWLockExclusive(LOCK.0.get());
        say!("  it has it")
    } else if what == b'o'.into() {
        say!("the program ends, and wants the work done");
        let mut pending = 7;
        SetLastError(BEFORE);
        let done = InitOnceBeginInitialize(ONCE.0.get(), 0, &mut pending, null_mut());
        say!("  {} pending {} error {}", done, pending, GetLastError())
    } else if what == b'a'.into() {
        say!("the program ends, and waits for the address");
        SetLastError(BEFORE);
        let done = WaitOnAddress(PLACE.as_ptr().cast(), (&raw const ZERO).cast(), 4, INFINITE);
        say!("  {} error {}", done, GetLastError())
    }
}
static ZERO: u32 = 0;

/// The numbers of two threads that sleep, and which of them was the last to come out, from 1 on.
static IDS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static WHO: AtomicUsize = AtomicUsize::new(0);
/// Set when one has come out.
static IS_OUT: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn sleeps_for_a_condition(nth: *mut c_void) -> u32 {
    AcquireSRWLockExclusive(LOCK.0.get());
    IDS[nth as usize].store(GetCurrentThreadId(), SeqCst);
    let done = SleepConditionVariableSRW(CONDITION.0.get(), LOCK.0.get(), INFINITE, 0);
    WHO.store(nth as usize + 1, SeqCst);
    ReleaseSRWLockExclusive(LOCK.0.get());
    SetEvent(event(&IS_OUT));
    done as u32
}
unsafe extern "system" fn sleeps_for_the_lock(nth: *mut c_void) -> u32 {
    IDS[nth as usize].store(GetCurrentThreadId(), SeqCst);
    AcquireSRWLockExclusive(LOCK.0.get());
    WHO.store(nth as usize + 1, SeqCst);
    ReleaseSRWLockExclusive(LOCK.0.get());
    SetEvent(event(&IS_OUT));
    0
}
/// Two of them, and the first one sleeps before the second one comes.
unsafe fn two(what: Runs) -> [HANDLE; 2] {
    let mut threads = [null_mut(); 2];
    for (nth, thread) in threads.iter_mut().enumerate() {
        IDS[nth].store(0, SeqCst);
        *thread = starts(what, nth);
        while IDS[nth].load(SeqCst) == 0 {
            Sleep(1)
        }
        sleeps(IDS[nth].load(SeqCst))
    }
    threads
}
unsafe fn who_is_out(question: &str) -> bool {
    let is_out = WaitForSingleObject(event(&IS_OUT), 2_000) == 0;
    if is_out {
        say!("  {}: thread {} comes out", question, WHO.load(SeqCst))
    } else {
        say!("  {}: nobody comes out", question)
    }
    is_out
}
unsafe fn stops() {
    makes_event(&IS_OUT);
    say!("two threads sleep for a condition, and the first is suspended");
    let threads = two(sleeps_for_a_condition);
    // Whoever says its number has the lock then, and gives it back only as it falls asleep.
    AcquireSRWLockExclusive(LOCK.0.get());
    ReleaseSRWLockExclusive(LOCK.0.get());
    say!("  suspended before: {}", SuspendThread(threads[0]));
    WakeConditionVariable(CONDITION.0.get());
    let mut out = u32::from(who_is_out("one is woken"));
    say!("  suspended until now: {}", ResumeThread(threads[0]));
    out += u32::from(who_is_out("it goes on"));
    if out < 2 {
        WakeAllConditionVariable(CONDITION.0.get());
        who_is_out("all are woken");
    }
    for thread in threads {
        ends(thread)
    }
    say!("two threads want a small lock, and the first is suspended");
    AcquireSRWLockExclusive(LOCK.0.get());
    let threads = two(sleeps_for_the_lock);
    say!("  suspended before: {}", SuspendThread(threads[0]));
    ReleaseSRWLockExclusive(LOCK.0.get());
    who_is_out("it's given back");
    let has = TryAcquireSRWLockExclusive(LOCK.0.get());
    say!("  the first thread tries: {}", has);
    if has != 0 {
        ReleaseSRWLockExclusive(LOCK.0.get())
    }
    say!("  suspended until now: {}", ResumeThread(threads[0]));
    for thread in threads {
        ends(thread)
    }
    say!("  the last to come out: thread {}", WHO.load(SeqCst))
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
/// Whether the function in the program's list says what it hears.
static LISTENS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    /// `DLL_PROCESS_DETACH` and `DLL_THREAD_DETACH`.
    const PROGRAM_ENDS: u32 = 0;
    const THREAD_ENDS: u32 = 3;
    let what = match reason {
        PROGRAM_ENDS => "the program ends",
        THREAD_ENDS => "a thread ends",
        _ => return,
    };
    if LISTENS.load(SeqCst) != 0 {
        say!(
            "    the program's list hears that {}, on {}, both slots say {} {}",
            what,
            who(),
            FlsGetValue(slot(0)) as usize,
            FlsGetValue(slot(1)) as usize
        )
    }
    if reason == PROGRAM_ENDS {
        wants_it_now()
    }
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
        makes_event(&IS_THERE);
        makes_event(&GOES_ON);
        match words() {
            [b'v', _] => values(),
            [b'r', _] => returns(),
            [b'b', _] => back_twice(),
            [b's', _] => stops(),
            [b'w', word] => watches(word),
            [what @ (b'l' | b'o' | b'a'), _] => wants(what),
            _ => slots(),
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

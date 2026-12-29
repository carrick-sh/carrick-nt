//! Clean-room x86_64 Windows console fixture asking what a critical section does while several threads
//! want it, and as the program ends.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - winnt.h names the fields of `CRITICAL_SECTION`, and "Displaying a Critical Section" (Microsoft Learn) says how many wait by them.
//! - "PE Format", "The .tls Section", describes the functions that hear of the program's end.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! No thread waits for a time and hopes that another one sleeps by then. The section's own fields say when one more thread waits. If they never
//! do, the program says so after ten seconds and ends.
//!
//! With the word `ends` another thread has the section as the program ends with `ExitProcess(7)`, and a function of the program that hears of
//! that wants to enter it.
//!
//! With the word `stops` two threads sleep because they want the section, and one of them is suspended before the section is free. Does the other one get it?
//! **"Nobody" is an answer only for two seconds here:** nobody can see that something never comes. That a thread sleeps, Windows says
//! ("NtQuerySystemInformation function").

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
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, DeleteCriticalSection, EnterCriticalSection, ExitProcess,
    GetCurrentProcessId, GetCurrentThreadId, InitializeCriticalSection, LeaveCriticalSection,
    ResumeThread, SetEvent, Sleep, SuspendThread, TryEnterCriticalSection, WaitForSingleObject,
    CRITICAL_SECTION, INFINITE,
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

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long somebody may take that has to come, in milliseconds.
const LIMIT: u32 = 10_000;
const WAITERS: usize = 3;
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;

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

/// Once this thread sleeps. Whoever asks has seen by the fields that it wants the section, so it sleeps for that. It has to be so in three looks, one after the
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

struct Section(UnsafeCell<CRITICAL_SECTION>);
unsafe impl Sync for Section {}
static SECTION: Section = Section(UnsafeCell::new(unsafe { core::mem::zeroed() }));
fn its() -> *mut CRITICAL_SECTION {
    SECTION.0.get()
}
unsafe fn count() -> i32 {
    (&raw const (*its()).LockCount).read_volatile()
}
/// Its fields. The numbers of threads and handles are never the same, so it says only whether they are there.
unsafe fn says(question: &str) {
    let owner = (&raw const (*its()).OwningThread).read_volatile() as usize as u32;
    let whose = match IDS.iter().position(|id| id.load(SeqCst) == owner) {
        _ if owner == 0 => "nobody",
        Some(0) => "thread 1",
        Some(1) => "thread 2",
        Some(2) => "thread 3",
        Some(3) => "the first thread",
        _ => "another",
    };
    say!(
        "{}: count {} times {} owner {}, no semaphore {}",
        question,
        count(),
        (&raw const (*its()).RecursionCount).read_volatile(),
        whose,
        (&raw const (*its()).LockSemaphore)
            .read_volatile()
            .is_null()
    )
}

/// The numbers of the threads that wait, and behind them the first thread's.
static IDS: [AtomicU32; WAITERS + 1] = [const { AtomicU32::new(0) }; WAITERS + 1];
/// The last error of each after it has entered, and after it has left.
static ERRORS: [[AtomicU32; 2]; WAITERS] = [const { [const { AtomicU32::new(0) }; 2] }; WAITERS];
/// Set whenever one of them has entered, and whenever it may leave.
static ENTERED: AtomicUsize = AtomicUsize::new(0);
static MAY_LEAVE: AtomicUsize = AtomicUsize::new(0);
/// Who has it, from 1 on.
static WHO: AtomicUsize = AtomicUsize::new(0);

unsafe fn event(of: &AtomicUsize) -> HANDLE {
    of.load(SeqCst) as HANDLE
}
/// It sets itself back when one has waited for it.
unsafe fn makes_event(of: &AtomicUsize) {
    of.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
}
unsafe extern "system" fn waits(nth: *mut c_void) -> u32 {
    let nth = nth as usize;
    IDS[nth].store(GetCurrentThreadId(), SeqCst);
    SetLastError(BEFORE);
    EnterCriticalSection(its());
    ERRORS[nth][0].store(GetLastError(), SeqCst);
    WHO.store(nth + 1, SeqCst);
    SetEvent(event(&ENTERED));
    WaitForSingleObject(event(&MAY_LEAVE), INFINITE);
    SetLastError(BEFORE);
    LeaveCriticalSection(its());
    ERRORS[nth][1].store(GetLastError(), SeqCst);
    0
}
unsafe fn starts(what: unsafe extern "system" fn(*mut c_void) -> u32, with: *mut c_void) -> HANDLE {
    CreateThread(null(), 0, Some(what), with, 0, null_mut())
}
/// Until the fields say something else than before.
unsafe fn changes(before: i32) {
    for _ in 0..LIMIT {
        if count() != before {
            return;
        }
        Sleep(1)
    }
    gives_up("the fields never change")
}
unsafe fn gives_up(why: &str) -> ! {
    says(why);
    ExitProcess(GIVEN_UP)
}
unsafe fn several_wait() {
    IDS[WAITERS].store(GetCurrentThreadId(), SeqCst);
    makes_event(&ENTERED);
    makes_event(&MAY_LEAVE);
    EnterCriticalSection(its());
    EnterCriticalSection(its());
    says("the first thread has entered twice");
    let mut threads = [null_mut(); WAITERS];
    for (nth, thread) in threads.iter_mut().enumerate() {
        let before = count();
        *thread = starts(waits, nth as *mut c_void);
        changes(before);
        says("  one more wants it");
    }
    LeaveCriticalSection(its());
    says("it has left once");
    say!("  it enters again: {}", TryEnterCriticalSection(its()));
    LeaveCriticalSection(its());
    SetLastError(BEFORE);
    LeaveCriticalSection(its());
    say!("it has left for good: error {}", GetLastError());
    for _ in 0..WAITERS {
        if WaitForSingleObject(event(&ENTERED), LIMIT) != 0 {
            gives_up("nobody enters")
        }
        // Whoever has it waits until this thread says so, and all others sleep.
        let who = WHO.load(SeqCst);
        say!("  thread {} has it", who);
        says("    the fields");
        say!("    another one tries: {}", TryEnterCriticalSection(its()));
        SetEvent(event(&MAY_LEAVE));
    }
    for (nth, thread) in threads.into_iter().enumerate() {
        if WaitForSingleObject(thread, LIMIT) != 0 {
            gives_up("a thread doesn't end")
        }
        let [entered, left] = &ERRORS[nth];
        say!(
            "  thread {}: error {} after it has entered, {} after it has left",
            nth + 1,
            entered.load(SeqCst),
            left.load(SeqCst)
        );
    }
    says("all have left");
    EnterCriticalSection(its());
    says("the first thread enters once more");
    LeaveCriticalSection(its());
    DeleteCriticalSection(its());
    says("it's deleted");
}

/// Who has it within two seconds. Then that thread leaves again, and has ended when this returns.
unsafe fn comes(question: &str, threads: &[HANDLE; 2]) -> usize {
    if WaitForSingleObject(event(&ENTERED), 2_000) != 0 {
        say!("{}: nobody has it", question);
        says("    the fields");
        return 0;
    }
    let who = WHO.load(SeqCst);
    say!("{}: thread {} has it", question, who);
    says("    the fields");
    SetEvent(event(&MAY_LEAVE));
    if WaitForSingleObject(threads[who - 1], LIMIT) != 0 {
        gives_up("a thread doesn't end")
    }
    1
}
/// Two threads sleep, and this one of them is suspended.
unsafe fn one_is_suspended(which: usize) {
    say!("thread {} of two is suspended while it sleeps", which + 1);
    EnterCriticalSection(its());
    let mut threads = [null_mut(); 2];
    for (nth, thread) in threads.iter_mut().enumerate() {
        let before = count();
        IDS[nth].store(0, SeqCst);
        *thread = starts(waits, nth as *mut c_void);
        changes(before);
        sleeps(IDS[nth].load(SeqCst));
    }
    say!("  suspended before: {}", SuspendThread(threads[which]));
    LeaveCriticalSection(its());
    let mut done = comes("  the first thread has left", &threads);
    let has_it = TryEnterCriticalSection(its());
    say!("  the first thread tries: {}", has_it);
    if has_it != 0 {
        LeaveCriticalSection(its());
        done += comes("  it has left once more", &threads)
    }
    say!("  suspended until now: {}", ResumeThread(threads[which]));
    while done < 2 {
        let more = comes("  it goes on", &threads);
        if more == 0 {
            gives_up("nobody enters")
        }
        done += more
    }
    says("  all have left")
}
unsafe fn stops() -> ! {
    IDS[WAITERS].store(GetCurrentThreadId(), SeqCst);
    makes_event(&ENTERED);
    makes_event(&MAY_LEAVE);
    one_is_suspended(0);
    one_is_suspended(1);
    ExitProcess(0)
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
static ENDS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    /// `DLL_PROCESS_DETACH`.
    const ENDS_ALL: u32 = 0;
    if reason != ENDS_ALL || ENDS.load(SeqCst) == 0 {
        return;
    }
    says("the program ends: the fields");
    say!("  it tries: {}", TryEnterCriticalSection(its()));
    say!("  it enters");
    EnterCriticalSection(its());
    says("  it has entered")
}
unsafe extern "system" fn keeps_it(_: *mut c_void) -> u32 {
    IDS[0].store(GetCurrentThreadId(), SeqCst);
    EnterCriticalSection(its());
    SetEvent(event(&ENTERED));
    WaitForSingleObject(event(&MAY_LEAVE), INFINITE);
    0
}
unsafe fn ends() -> ! {
    makes_event(&ENTERED);
    makes_event(&MAY_LEAVE);
    starts(keeps_it, null_mut());
    if WaitForSingleObject(event(&ENTERED), LIMIT) != 0 {
        gives_up("nobody enters")
    }
    says("another thread has it");
    ENDS.store(1, SeqCst);
    ExitProcess(7)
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
        InitializeCriticalSection(its());
        match u8::try_from(word()) {
            Ok(b'e') => ends(),
            Ok(b's') => stops(),
            _ => several_wait(),
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

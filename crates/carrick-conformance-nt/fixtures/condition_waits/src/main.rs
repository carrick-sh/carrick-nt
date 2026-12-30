//! Clean-room x86_64 Windows console fixture asking how a thread waits for a condition with a critical section, and with a small lock that it shares.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - winnt.h names the fields of `CRITICAL_SECTION`.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! No thread waits for a time and hopes that another one sleeps by then. Whoever wakes has had the lock after the sleeper, and the sleeper gives that back only as it falls
//! asleep. If something never comes, the program says so after ten seconds and ends.

#![no_std]
#![no_main]

use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{
    AcquireSRWLockExclusive, AcquireSRWLockShared, CreateThread, EnterCriticalSection, ExitProcess,
    InitializeCriticalSection, LeaveCriticalSection, ReleaseSRWLockExclusive, ReleaseSRWLockShared,
    Sleep, SleepConditionVariableCS, SleepConditionVariableSRW, TryAcquireSRWLockExclusive,
    TryAcquireSRWLockShared, TryEnterCriticalSection, WaitForSingleObject,
    WakeAllConditionVariable, WakeConditionVariable, CONDITION_VARIABLE, CRITICAL_SECTION,
    INFINITE, SRWLOCK,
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
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}

struct Shared<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Shared<T> {}
static SECTION: Shared<CRITICAL_SECTION> = Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static LOCK: Shared<SRWLOCK> = Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
static CONDITION: Shared<CONDITION_VARIABLE> =
    Shared(UnsafeCell::new(unsafe { core::mem::zeroed() }));
unsafe fn word() -> usize {
    AtomicUsize::from_ptr(CONDITION.0.get().cast()).load(SeqCst)
}
/// How often its owner has entered the section.
unsafe fn times() -> i32 {
    (&raw const (*SECTION.0.get()).RecursionCount).read_volatile()
}
unsafe fn until(what: &str, is: impl Fn() -> bool) {
    for _ in 0..LIMIT {
        if is() {
            return;
        }
        Sleep(1)
    }
    say!("this never comes: {}", what);
    ExitProcess(GIVEN_UP)
}
type Runs = unsafe extern "system" fn(*mut c_void) -> u32;
unsafe fn starts(what: Runs, with: usize) -> HANDLE {
    CreateThread(null(), 0, Some(what), with as *const c_void, 0, null_mut())
}
unsafe fn ends(thread: HANDLE) {
    if WaitForSingleObject(thread, LIMIT) != 0 {
        say!("a thread doesn't end");
        ExitProcess(GIVEN_UP)
    }
}
/// How many threads have come to their sleep, or are just before it. They have the lock then.
static SLEEPERS: AtomicU32 = AtomicU32::new(0);
/// How many of them have come out, and the answers of the first three.
static OUT: AtomicU32 = AtomicU32::new(0);
unsafe fn has_come_out(done: i32, error: u32, more: i32) {
    let nth = OUT.load(SeqCst);
    say!(
        "    number {} comes out: {} error {}, {}",
        nth + 1,
        done,
        error,
        more
    );
    OUT.store(nth + 1, SeqCst)
}

/// It enters so many times and sleeps.
unsafe extern "system" fn sleeps_in_the_section(entered: *mut c_void) -> u32 {
    for _ in 0..entered as usize {
        EnterCriticalSection(SECTION.0.get())
    }
    SLEEPERS.fetch_add(1, SeqCst);
    let sleeps = || SleepConditionVariableCS(CONDITION.0.get(), SECTION.0.get(), INFINITE);
    let (done, error) = after!(sleeps());
    has_come_out(done, error, times());
    for _ in 0..entered as usize {
        LeaveCriticalSection(SECTION.0.get())
    }
    0
}
unsafe fn with_a_section() {
    let its = CONDITION.0.get();
    InitializeCriticalSection(SECTION.0.get());
    EnterCriticalSection(SECTION.0.get());
    for time in [0, 20] {
        let (done, error) = after!(SleepConditionVariableCS(its, SECTION.0.get(), time));
        say!(
            "a section, and it waits {} ms: {} error {}, entered {}",
            time,
            done,
            error,
            times()
        )
    }
    LeaveCriticalSection(SECTION.0.get());
    say!("two threads wait, each with one entry");
    SLEEPERS.store(0, SeqCst);
    OUT.store(0, SeqCst);
    let two = [1, 1].map(|entered| starts(sleeps_in_the_section, entered));
    // Whoever has the section now, and both have counted, has it after both sleep.
    until("two sleepers", || {
        EnterCriticalSection(SECTION.0.get());
        let count = SLEEPERS.load(SeqCst);
        LeaveCriticalSection(SECTION.0.get());
        count == 2
    });
    say!("  the condition is zero: {}", word() == 0);
    let (_, error) = after!(WakeConditionVariable(its));
    until("one that comes out", || OUT.load(SeqCst) == 1);
    say!("  one was woken: error {}", error);
    let (_, error) = after!(WakeAllConditionVariable(its));
    two.map(|its| ends(its));
    say!("  all were woken: error {}", error);
    say!("  at the end the condition is zero: {}", word() == 0);

    say!("a thread waits, and has entered twice");
    OUT.store(0, SeqCst);
    let one = starts(sleeps_in_the_section, 2);
    until("a sleeper with one entry left", || {
        word() != 0 && times() == 1
    });
    say!(
        "  another one tries: {}",
        TryEnterCriticalSection(SECTION.0.get())
    );
    WakeAllConditionVariable(its);
    ends(one)
}

/// It shares the lock and sleeps.
unsafe extern "system" fn sleeps_and_shares(_: *mut c_void) -> u32 {
    /// `CONDITION_VARIABLE_LOCKMODE_SHARED`.
    const SHARED: u32 = 1;
    AcquireSRWLockShared(LOCK.0.get());
    SLEEPERS.fetch_add(1, SeqCst);
    let sleeps = || SleepConditionVariableSRW(CONDITION.0.get(), LOCK.0.get(), INFINITE, SHARED);
    let (done, error) = after!(sleeps());
    // While it shares the lock, others can share it and nobody can have it alone.
    let [alone, shared] = [
        TryAcquireSRWLockExclusive(LOCK.0.get()),
        TryAcquireSRWLockShared(LOCK.0.get()),
    ];
    has_come_out(done, error, i32::from(alone) * 10 + i32::from(shared));
    if shared != 0 {
        ReleaseSRWLockShared(LOCK.0.get())
    }
    ReleaseSRWLockShared(LOCK.0.get());
    0
}
unsafe fn with_a_shared_lock() {
    let its = CONDITION.0.get();
    AcquireSRWLockShared(LOCK.0.get());
    let (done, error) = after!(SleepConditionVariableSRW(its, LOCK.0.get(), 0, 1));
    say!(
        "a lock that it shares, and it waits 0 ms: {} error {}",
        done,
        error
    );
    let alone = TryAcquireSRWLockExclusive(LOCK.0.get());
    say!("  it still shares it: {}", alone == 0);
    ReleaseSRWLockShared(LOCK.0.get());
    let alone = TryAcquireSRWLockExclusive(LOCK.0.get());
    say!("  nobody has it afterwards: {}", alone != 0);
    ReleaseSRWLockExclusive(LOCK.0.get());
    say!("one thread shares it and waits: 10 would be alone, 1 is shared");
    SLEEPERS.store(0, SeqCst);
    OUT.store(0, SeqCst);
    let one = starts(sleeps_and_shares, 0);
    until("a sleeper", || {
        AcquireSRWLockExclusive(LOCK.0.get());
        let count = SLEEPERS.load(SeqCst);
        ReleaseSRWLockExclusive(LOCK.0.get());
        count == 1
    });
    WakeConditionVariable(its);
    ends(one);
    say!("  at the end the condition is zero: {}", word() == 0)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        with_a_section();
        with_a_shared_lock();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

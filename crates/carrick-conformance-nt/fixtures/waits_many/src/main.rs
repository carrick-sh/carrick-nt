//! Clean-room x86_64 Windows console fixture asking how waits for several
//! objects behave.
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

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{CloseHandle, DuplicateHandle, GetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, CreateSemaphoreW, CreateThread, ExitProcess, GetCurrentProcess,
    GetExitCodeThread, PulseEvent, ReleaseMutex, ReleaseSemaphore, ResetEvent, SetEvent, Sleep,
    WaitForMultipleObjects, WaitForSingleObject, INFINITE,
};

/// How long another thread gets to reach its wait.
const SETTLE: u32 = 200;
/// How long a wait that may never end is watched.
const WATCH: u32 = 500;
/// "Modify the state", without the right to wait (`EVENT_MODIFY_STATE`).
const MODIFY_ONLY: u32 = 0x0002;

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

unsafe fn auto(set: bool) -> HANDLE {
    CreateEventW(null(), 0, set.into(), null())
}

unsafe fn manual(set: bool) -> HANDLE {
    CreateEventW(null(), 1, set.into(), null())
}

/// Whether `object` is signaled. An object that a wait changes is taken.
unsafe fn take(object: HANDLE) -> u32 {
    WaitForSingleObject(object, 0)
}

unsafe fn wait(objects: &[HANDLE], all: bool, millis: u32) -> u32 {
    WaitForMultipleObjects(objects.len() as u32, objects.as_ptr(), all.into(), millis)
}

unsafe fn start(run: unsafe extern "system" fn(*mut c_void) -> u32, with: *const c_void) -> HANDLE {
    CreateThread(null(), 0, Some(run), with, 0, null_mut())
}

/// Waits until other threads have counted so far.
unsafe fn until(counter: &AtomicU32, count: u32) {
    while counter.load(SeqCst) < count {
        Sleep(1);
    }
}

/// A wait that another thread makes.
struct Waiter {
    objects: [HANDLE; 2],
    all: bool,
    begins: AtomicU32,
    /// What the wait returned; `STILL` while it lasts.
    returned: AtomicU32,
}

const STILL: u32 = 0xdead_0000;

unsafe extern "system" fn waiter(with: *mut c_void) -> u32 {
    let it = &*(with as *const Waiter);
    it.begins.store(1, SeqCst);
    it.returned
        .store(wait(&it.objects, it.all, INFINITE), SeqCst);
    0
}

impl Waiter {
    fn new(first: HANDLE, second: HANDLE, all: bool) -> Self {
        Self {
            objects: [first, second],
            all,
            begins: AtomicU32::new(0),
            returned: AtomicU32::new(STILL),
        }
    }

    /// Starts the wait and gives it time to begin.
    unsafe fn begin(&self) -> HANDLE {
        let thread = start(waiter, self as *const Self as *const c_void);
        until(&self.begins, 1);
        Sleep(SETTLE);
        thread
    }

    /// Whether the wait came back within `WATCH`, and with what.
    unsafe fn watched(&self, thread: HANDLE) -> u32 {
        WaitForSingleObject(thread, WATCH);
        self.returned.load(SeqCst)
    }

    /// Ends the wait, however it stands.
    unsafe fn finish(&self, thread: HANDLE) {
        while self.returned.load(SeqCst) == STILL {
            SetEvent(self.objects[0]);
            SetEvent(self.objects[1]);
            WaitForSingleObject(thread, 10);
        }
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
    }
}

unsafe fn any_and_all() {
    let (a, b) = (auto(true), auto(true));
    say!("any, both set: {:#x}", wait(&[a, b], false, 0));
    say!("  then a, b: {:#x} {:#x}", take(a), take(b));
    SetEvent(a);
    SetEvent(b);
    say!("any, both set, b first: {:#x}", wait(&[b, a], false, 0));
    say!("  then a, b: {:#x} {:#x}", take(a), take(b));

    SetEvent(a);
    say!("all, only a set: {:#x}", wait(&[a, b], true, 0));
    say!("  then a, b: {:#x} {:#x}", take(a), take(b));
    SetEvent(a);
    SetEvent(b);
    say!("all, both set: {:#x}", wait(&[a, b], true, 0));
    say!("  then a, b: {:#x} {:#x}", take(a), take(b));

    SetEvent(a);
    let same = wait(&[a, a], true, 0);
    say!(
        "all, one handle twice: {:#x} error {}",
        same,
        GetLastError()
    );
    SetEvent(a);
    let same = wait(&[a, a], false, 0);
    say!("any, one handle twice: {:#x}", same);
    if same == u32::MAX {
        say!("  error {}", GetLastError());
    }

    let mut other: HANDLE = null_mut();
    let me = GetCurrentProcess();
    // DUPLICATE_SAME_ACCESS is 2.
    DuplicateHandle(me, a, me, &mut other, 0, 0, 2);
    SetEvent(a);
    let two = wait(&[a, other], true, 0);
    say!("all, two handles of one auto event: {:#x}", two);
    if two == u32::MAX {
        say!("  error {}", GetLastError());
    }
    say!("  then a: {:#x}", take(a));
    CloseHandle(other);

    let mut deaf: HANDLE = null_mut();
    DuplicateHandle(me, a, me, &mut deaf, MODIFY_ONLY, 0, 0);
    SetEvent(b);
    let refused = wait(&[b, deaf], false, 0);
    say!(
        "any, second handle may not wait: {:#x} error {}",
        refused,
        GetLastError()
    );
    say!("  then b: {:#x}", take(b));
    CloseHandle(deaf);
    SetEvent(b);
    let gone = wait(&[b, deaf], false, 0);
    say!(
        "any, second handle closed: {:#x} error {}",
        gone,
        GetLastError()
    );
    say!("  then b: {:#x}", take(b));
    CloseHandle(a);
    CloseHandle(b);
}

unsafe fn limits() {
    let mut many: [HANDLE; 65] = [null_mut(); 65];
    for one in many.iter_mut() {
        *one = manual(true);
    }
    say!("all of 64: {:#x}", wait(&many[..64], true, 0));
    let over = wait(&many, true, 0);
    say!("all of 65: {:#x} error {}", over, GetLastError());
    let none = wait(&many[..0], true, 0);
    say!("all of none: {:#x} error {}", none, GetLastError());
    ResetEvent(many[0]);
    say!(
        "any of 64, first not set: {:#x}",
        wait(&many[..64], false, 0)
    );
    for one in many {
        CloseHandle(one);
    }
}

unsafe extern "system" fn takes_and_ends(with: *mut c_void) -> u32 {
    WaitForSingleObject(with as HANDLE, INFINITE);
    7
}

/// A mutex whose owner has ended.
unsafe fn abandoned() -> HANDLE {
    let mutex = CreateMutexW(null(), 0, null());
    let thread = start(takes_and_ends, mutex as *const c_void);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    mutex
}

unsafe extern "system" fn releases(with: *mut c_void) -> u32 {
    if ReleaseMutex(with as HANDLE) != 0 {
        0
    } else {
        GetLastError()
    }
}

unsafe fn mutants() {
    let mutex = abandoned();
    say!("abandoned mutex, first wait: {:#x}", take(mutex));
    say!("  second wait by the owner: {:#x}", take(mutex));
    say!(
        "  releases: {} {}",
        ReleaseMutex(mutex),
        ReleaseMutex(mutex)
    );
    let extra = ReleaseMutex(mutex);
    say!("  one release too many: {} error {}", extra, GetLastError());
    say!("  wait after that: {:#x}", take(mutex));
    let thread = start(releases, mutex as *const c_void);
    WaitForSingleObject(thread, INFINITE);
    let mut code = 0u32;
    GetExitCodeThread(thread, &mut code);
    say!("release by a thread that is no owner: error {}", code);
    CloseHandle(thread);
    CloseHandle(mutex);

    let (set, left) = (manual(true), abandoned());
    say!(
        "any, abandoned mutex second: {:#x}",
        wait(&[set, left], false, 0)
    );
    say!(
        "all, abandoned mutex second: {:#x}",
        wait(&[set, left], true, 0)
    );
    CloseHandle(left);
    let (first, second) = (abandoned(), abandoned());
    say!(
        "all, two abandoned mutexes: {:#x}",
        wait(&[first, second], true, 0)
    );
    CloseHandle(first);
    CloseHandle(second);
    CloseHandle(set);

    let semaphore = CreateSemaphoreW(null(), 1, 2, null());
    let mut before = -1i32;
    let over = ReleaseSemaphore(semaphore, 2, &mut before);
    say!(
        "semaphore over its limit: {} error {} count {}",
        over,
        GetLastError(),
        before
    );
    let within = ReleaseSemaphore(semaphore, 1, &mut before);
    say!("semaphore within its limit: {} count {}", within, before);
    say!(
        "semaphore taken: {:#x} {:#x} {:#x}",
        take(semaphore),
        take(semaphore),
        take(semaphore)
    );
    CloseHandle(semaphore);
}

/// What a waiter sees of a state that lasts only a moment.
unsafe fn moments() {
    let (a, never) = (manual(false), manual(false));
    let one = Waiter::new(a, never, false);
    let thread = one.begin();
    SetEvent(a);
    ResetEvent(a);
    say!("set and reset, waiter for any: {:#x}", one.watched(thread));
    one.finish(thread);
    CloseHandle(a);
    CloseHandle(never);

    let (a, b) = (manual(false), manual(false));
    let both = Waiter::new(a, b, true);
    let thread = both.begin();
    SetEvent(a);
    ResetEvent(a);
    SetEvent(b);
    say!(
        "a set and reset, then b set, waiter for all: {:#x}",
        both.watched(thread)
    );
    // Setting `a` and resetting it again at once isn't asked here, now that `b` is
    // set. Windows Server 2025 let the waiter go in 12 of 20 runs, and in 8 it went
    // on waiting. So a moment in which everything is set may be missed, and no
    // program can rely on either.
    both.finish(thread);
    CloseHandle(a);
    CloseHandle(b);

    let (a, b) = (manual(false), manual(true));
    let both = Waiter::new(a, b, true);
    let thread = both.begin();
    PulseEvent(a);
    say!(
        "pulse, waiter for all, other set: {:#x}",
        both.watched(thread)
    );
    say!("  then a: {:#x}", take(a));
    both.finish(thread);
    CloseHandle(a);
    CloseHandle(b);

    let (a, b) = (manual(false), manual(false));
    let both = Waiter::new(a, b, true);
    let thread = both.begin();
    PulseEvent(a);
    SetEvent(b);
    say!(
        "pulse, waiter for all, other not set: {:#x}",
        both.watched(thread)
    );
    both.finish(thread);
    CloseHandle(a);
    CloseHandle(b);

    let a = auto(false);
    PulseEvent(a);
    say!("pulse of an auto event without a waiter: {:#x}", take(a));
    CloseHandle(a);
}

/// Who gets an auto event for which one waits alone and one for "all".
unsafe fn rivals() {
    let (a, b, never) = (auto(false), auto(false), manual(false));
    let both = Waiter::new(a, b, true);
    let first = both.begin();
    let single = Waiter::new(a, never, false);
    let second = single.begin();
    SetEvent(a);
    say!(
        "a set, alone after all: alone {:#x}",
        single.watched(second)
    );
    say!("  all {:#x}", both.returned.load(SeqCst));
    SetEvent(b);
    say!("  b set: all {:#x}", both.watched(first));
    SetEvent(a);
    say!("  a set again: all {:#x}", both.watched(first));
    say!("  then a, b: {:#x} {:#x}", take(a), take(b));
    both.finish(first);
    single.finish(second);
    CloseHandle(a);
    CloseHandle(b);
    CloseHandle(never);
}

static DOOR: AtomicUsize = AtomicUsize::new(0);
static CAME: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
static BEGIN: AtomicU32 = AtomicU32::new(0);
static NEXT: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn queues(with: *mut c_void) -> u32 {
    BEGIN.fetch_add(1, SeqCst);
    WaitForSingleObject(DOOR.load(SeqCst) as HANDLE, INFINITE);
    CAME[NEXT.load(SeqCst) as usize].store(with as usize as u32, SeqCst);
    NEXT.fetch_add(1, SeqCst);
    0
}

/// In which order an auto event lets its waiters go.
unsafe fn order() {
    let door = auto(false);
    DOOR.store(door as usize, SeqCst);
    let mut threads: [HANDLE; 4] = [null_mut(); 4];
    for (index, thread) in threads.iter_mut().enumerate() {
        *thread = start(queues, (index + 1) as *const c_void);
        until(&BEGIN, index as u32 + 1);
        Sleep(SETTLE);
    }
    // Only one at a time is on its way out.
    for out in 1..=4 {
        SetEvent(door);
        until(&NEXT, out);
    }
    wait(&threads, true, INFINITE);
    say!(
        "four waiters came out as: {} {} {} {}",
        CAME[0].load(SeqCst),
        CAME[1].load(SeqCst),
        CAME[2].load(SeqCst),
        CAME[3].load(SeqCst)
    );
    for thread in threads {
        CloseHandle(thread);
    }
    CloseHandle(door);
}

/// A thread is an object too, and stays signaled.
unsafe fn ended_thread() {
    let mutex = CreateMutexW(null(), 0, null());
    let thread = start(takes_and_ends, mutex as *const c_void);
    say!("ended thread: {:#x}", WaitForSingleObject(thread, INFINITE));
    say!("ended thread, again: {:#x}", take(thread));
    let mut code = 0u32;
    GetExitCodeThread(thread, &mut code);
    say!("its exit code: {}", code);
    say!(
        "all, ended thread and its mutex: {:#x}",
        wait(&[thread, mutex], true, 0)
    );
    CloseHandle(thread);
    CloseHandle(mutex);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        any_and_all();
        limits();
        mutants();
        moments();
        rivals();
        order();
        ended_thread();
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

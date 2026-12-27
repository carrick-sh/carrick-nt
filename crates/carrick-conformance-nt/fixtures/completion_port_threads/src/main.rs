//! Clean-room x86_64 Windows console fixture asking about threads at a completion
//! port: who gets which packet, what a thread hears whose port is closed, and how many
//! the port lets run.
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
//! A thread says that it's about to wait, and the main thread gives it 200 ms to fall
//! asleep. Windows has no documented way to see that it has. If a port is closed before
//! its thread sleeps, the thread hears of a bad handle instead, so whoever records this
//! has to see the same answer each time.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut, without_provenance_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, Sleep, WaitForSingleObject, INFINITE,
};
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetQueuedCompletionStatus, GetQueuedCompletionStatusEx,
    PostQueuedCompletionStatus, OVERLAPPED, OVERLAPPED_ENTRY,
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

/// What nobody writes, and an error that no call here has.
const OLD: u32 = 0xa1a1_a1a1;
const OLD_PLACE: usize = 0xc3c3_c3c0;
const OLD_ERROR: u32 = 0xd4;
const THREADS: usize = 4;

static PORT: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// How many threads are about to wait.
static WAITING: AtomicU32 = AtomicU32::new(0);
/// What each thread was told: yes or no, the error, how many bytes, and where.
#[derive(Clone, Copy)]
struct Told {
    yes: i32,
    error: u32,
    bytes: u32,
    is_old_place: bool,
}
static mut TOLD: [Told; THREADS] = [Told {
    yes: -1,
    error: 0,
    bytes: 0,
    is_old_place: false,
}; THREADS];
/// Which thread was the first to come back, and the next.
static BACK: [AtomicU32; THREADS] = [const { AtomicU32::new(u32::MAX) }; THREADS];
static CAME: AtomicU32 = AtomicU32::new(0);

/// It waits for one packet.
unsafe extern "system" fn takes_one(me: *mut c_void) -> u32 {
    let me = me.addr();
    let (mut bytes, mut key, mut at) = (OLD, 0, without_provenance_mut(OLD_PLACE));
    let port = PORT.load(SeqCst);
    SetLastError(OLD_ERROR);
    WAITING.fetch_add(1, SeqCst);
    let yes = GetQueuedCompletionStatus(port, &mut bytes, &mut key, &mut at, INFINITE);
    let error = GetLastError();
    back(me, yes, error, bytes, at);
    0
}
/// It waits for as many as there are, up to four.
unsafe extern "system" fn takes_several(me: *mut c_void) -> u32 {
    let mut entries: [OVERLAPPED_ENTRY; 4] = core::mem::zeroed();
    entries[0].lpOverlapped = without_provenance_mut(OLD_PLACE);
    let mut count = OLD;
    let port = PORT.load(SeqCst);
    SetLastError(OLD_ERROR);
    WAITING.fetch_add(1, SeqCst);
    let yes = GetQueuedCompletionStatusEx(port, entries.as_mut_ptr(), 4, &mut count, INFINITE, 0);
    let error = GetLastError();
    back(me.addr(), yes, error, count, entries[0].lpOverlapped);
    0
}
unsafe fn back(me: usize, yes: i32, error: u32, bytes: u32, at: *mut OVERLAPPED) {
    TOLD[me] = Told {
        yes,
        error,
        bytes,
        is_old_place: at.addr() == OLD_PLACE,
    };
    BACK[CAME.fetch_add(1, SeqCst) as usize].store(me as u32, SeqCst);
}

type Thread = unsafe extern "system" fn(*mut c_void) -> u32;
/// So many threads that wait at a new port, the first one longest. `then` is done while they wait.
unsafe fn ask(question: &str, limit: u32, threads: usize, takes: Thread, then: unsafe fn()) {
    say!("{}", question);
    PORT.store(
        CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, limit),
        SeqCst,
    );
    WAITING.store(0, SeqCst);
    CAME.store(0, SeqCst);
    let mut handles = [null_mut(); THREADS];
    for (me, handle) in handles.iter_mut().enumerate().take(threads) {
        *handle = CreateThread(
            null(),
            0,
            Some(takes),
            without_provenance_mut(me),
            0,
            null_mut(),
        );
        while WAITING.load(SeqCst) as usize <= me {
            Sleep(1);
        }
        Sleep(200);
    }
    then();
    for handle in &handles[..threads] {
        WaitForSingleObject(*handle, INFINITE);
        CloseHandle(*handle);
    }
    let told = &raw const TOLD;
    for me in 0..threads {
        let its = (*told)[me];
        say!(
            "  thread {}: {} error {:#x} bytes {:#x}, the place as before: {}",
            me,
            its.yes,
            its.error,
            its.bytes,
            its.is_old_place
        );
    }
    CloseHandle(PORT.load(SeqCst));
}
unsafe fn post(bytes: u32) {
    PostQueuedCompletionStatus(PORT.load(SeqCst), bytes, 0, null_mut());
}

unsafe fn posts_one() {
    post(1);
}
/// Each waits until the one before has come back, so that they come one after the other.
unsafe fn posts_four() {
    for number in 0..THREADS as u32 {
        post(number);
        while CAME.load(SeqCst) <= number {
            Sleep(1);
        }
    }
}
unsafe fn closes() {
    CloseHandle(PORT.load(SeqCst));
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        ask("one thread, one packet", 0, 1, takes_one, posts_one);
        ask(
            "several at once, and one comes",
            0,
            1,
            takes_several,
            posts_one,
        );
        ask("the port is closed", 0, 2, takes_one, closes);
        ask(
            "the port is closed, for several",
            0,
            2,
            takes_several,
            closes,
        );
        ask(
            "four threads, four packets",
            4,
            THREADS,
            takes_one,
            posts_four,
        );
        say!(
            "  they came back in this order: {} {} {} {}",
            BACK[0].load(SeqCst),
            BACK[1].load(SeqCst),
            BACK[2].load(SeqCst),
            BACK[3].load(SeqCst)
        );
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

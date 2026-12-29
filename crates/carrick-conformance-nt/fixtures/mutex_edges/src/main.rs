//! Clean-room x86_64 Windows console fixture asking about the edges of a mutex: names, an owner that ends or closes every handle, and
//! who gets it when several wait. `rust_names` asks the first questions.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It waits often, and takes some seconds.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexA, CreateMutexW, CreateThread, ExitProcess, ReleaseMutex,
    ResumeThread, Sleep, SuspendThread, WaitForMultipleObjects, WaitForSingleObject, INFINITE,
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
/// So long that another thread waits by then.
const A_WHILE: u32 = 300;

unsafe fn makes(question: &str, owned: i32, name: *const u16) -> HANDLE {
    SetLastError(BEFORE);
    let its = CreateMutexW(null(), owned, name);
    let error = GetLastError();
    say!("{}: there {} error {}", question, !its.is_null(), error);
    its
}
unsafe fn lets_go(question: &str, its: HANDLE) {
    SetLastError(BEFORE);
    let done = ReleaseMutex(its);
    say!("{}: {} error {}", question, done, GetLastError());
}
unsafe fn takes(question: &str, its: HANDLE) {
    SetLastError(BEFORE);
    let end = WaitForSingleObject(its, 0);
    say!("{}: {:#x} error {}", question, end, GetLastError());
}
unsafe fn takes_of(question: &str, these: &[HANDLE], all: i32) {
    SetLastError(BEFORE);
    let end = WaitForMultipleObjects(these.len() as u32, these.as_ptr(), all, 0);
    say!("{}: {:#x} error {}", question, end, GetLastError());
}
unsafe fn begins(what: unsafe extern "system" fn(*mut c_void) -> u32, with: HANDLE) -> HANDLE {
    CreateThread(null(), 0, Some(what), with, 0, null_mut())
}
unsafe fn ends(thread: HANDLE) {
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}
/// Takes it and ends.
unsafe extern "system" fn leaves(its: *mut c_void) -> u32 {
    WaitForSingleObject(its, INFINITE);
    0
}
unsafe extern "system" fn looks(its: *mut c_void) -> u32 {
    takes("  another thread takes it", its);
    0
}
unsafe fn left_behind(its: HANDLE) {
    ends(begins(leaves, its));
}

unsafe fn names() {
    let name = w!("carrick_mutex_edges");
    let first = makes("a name without a place", 0, name);
    CloseHandle(makes(
        "  with Local before it",
        0,
        w!("Local\\carrick_mutex_edges"),
    ));
    CloseHandle(makes(
        "  with Global before it",
        0,
        w!("Global\\carrick_mutex_edges"),
    ));
    CloseHandle(makes(
        "  with local in small letters",
        0,
        w!("local\\carrick_mutex_edges"),
    ));
    CloseHandle(makes("  in large letters", 0, w!("CARRICK_MUTEX_EDGES")));
    SetLastError(BEFORE);
    let event = CreateEventW(null(), 0, 0, name);
    say!(
        "  an event with this name: there {} error {}",
        !event.is_null(),
        GetLastError()
    );
    CloseHandle(first);
    let its = makes("one that its maker has", 1, name);
    CloseHandle(its);
    let again = makes("  every handle is closed, and the name again", 0, name);
    ends(begins(looks, again));
    takes("  its first maker takes it", again);
    lets_go("  and lets it go", again);
    lets_go("  and again", again);
    CloseHandle(again);

    let one = makes("a name without a letter", 0, w!(""));
    let two = makes("  the same once more", 0, w!(""));
    takes("  take the first", one);
    ends(begins(looks, two));
    lets_go("  let it go", one);
    CloseHandle(one);
    CloseHandle(two);
    for (question, name) in [
        ("only Local and a backslash", w!("Local\\")),
        ("only Global and a backslash", w!("Global\\")),
        ("only Local", w!("Local")),
        ("a backslash first", w!("\\carrick_mutex_edges")),
        ("a backslash last", w!("carrick_mutex_edges\\")),
        (
            "a place that nobody knows",
            w!("Nowhere\\carrick_mutex_edges"),
        ),
        ("a slash", w!("carrick/mutex_edges")),
        ("Local, a slash", w!("Local/carrick_mutex_edges")),
        ("a space", w!(" ")),
    ] {
        CloseHandle(makes(question, 0, name));
    }
}
static mut LONG: [u16; 40_001] = [0; 40_001];
unsafe fn lengths() {
    let long = (&raw mut LONG).cast::<u16>();
    for nth in 0..40_000 {
        // One after the other, because a fill would need a function that nobody links.
        long.add(nth).write_volatile(u16::from(b'n'));
    }
    for (question, len) in [
        ("a name of 259 letters", 259),
        ("  of 260", 260),
        ("  of 261", 261),
        ("  of 1000", 1000),
        ("  of 32700", 32_700),
        ("  of 32767", 32_767),
        ("  of 40000", 40_000),
    ] {
        *long.add(len) = 0;
        let its = makes(question, 0, long);
        *long.add(len) = u16::from(b'n');
        CloseHandle(its);
    }
    for (at, unit) in "Local\\".encode_utf16().enumerate() {
        *long.add(at) = unit;
    }
    for (question, len) in [
        ("Local, a backslash and 259 letters", 265),
        ("  and 260", 266),
    ] {
        *long.add(len) = 0;
        let its = makes(question, 0, long);
        *long.add(len) = u16::from(b'n');
        CloseHandle(its);
    }
    let mut bytes = [b'n'; 301];
    for (question, len) in [
        ("a name of 259 bytes", 259),
        ("  of 260", 260),
        ("  of 300", 300),
    ] {
        bytes[len] = 0;
        SetLastError(BEFORE);
        let its = CreateMutexA(null(), 0, bytes.as_ptr());
        bytes[len] = b'n';
        say!(
            "{}: there {} error {}",
            question,
            !its.is_null(),
            GetLastError()
        );
        CloseHandle(its);
    }
}

unsafe fn left() {
    let its = CreateMutexW(null(), 0, null());
    let other = CreateMutexW(null(), 0, null());
    let never = CreateEventW(null(), 1, 0, null());
    let always = CreateEventW(null(), 1, 1, null());
    say!("a thread ends and has the mutex");
    left_behind(its);
    takes_of("  one of an event and it", &[never, its], 0);
    takes("  take it again", its);
    lets_go("  let it go", its);
    lets_go("  and again", its);
    lets_go("  and once more", its);
    left_behind(its);
    takes_of("  one of a ready event and it", &[always, its], 0);
    takes_of("  both, and the event isn't ready", &[never, its], 1);
    takes_of("  both, and the event is ready", &[always, its], 1);
    takes_of("  both once more", &[always, its], 1);
    lets_go("  let it go", its);
    lets_go("  and again", its);
    left_behind(its);
    left_behind(other);
    takes_of("  one of two that were left", &[its, other], 0);
    takes_of("  both of them", &[its, other], 1);
    takes_of("  both once more", &[its, other], 1);
    let ours = [its, other];
    for _ in 0..3 {
        ReleaseMutex(ours[0]);
        ReleaseMutex(ours[1]);
    }
    left_behind(other);
    takes_of("  both, and only the second was left", &ours, 1);
    ReleaseMutex(its);
    ReleaseMutex(other);
    left_behind(its);
    left_behind(its);
    takes("  two threads after each other left it", its);
    lets_go("  let it go", its);
    takes_of("the same one twice, one of them", &[its, its], 0);
    lets_go("  let it go", its);
    takes_of("  both of them", &[its, its], 1);
    lets_go("  let it go", its);
}

/// Who got it, one digit each, the first one leftmost.
static ORDER: AtomicU32 = AtomicU32::new(0);
static WHO: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn waits(its: *mut c_void) -> u32 {
    let who = WHO.fetch_add(1, SeqCst) + 1;
    WaitForSingleObject(its, INFINITE);
    ORDER.store(ORDER.load(SeqCst) * 10 + who, SeqCst);
    ReleaseMutex(its);
    0
}
unsafe fn waiting(its: HANDLE) -> [HANDLE; 3] {
    ORDER.store(0, SeqCst);
    WHO.store(0, SeqCst);
    [(); 3].map(|()| {
        let thread = begins(waits, its);
        Sleep(A_WHILE);
        thread
    })
}
unsafe fn line() {
    let its = CreateMutexW(null(), 1, null());
    let threads = waiting(its);
    lets_go("three threads wait one after the other: let it go", its);
    threads.map(|thread| ends(thread));
    say!("  who got it: {}", ORDER.load(SeqCst));

    WaitForSingleObject(its, INFINITE);
    let threads = waiting(its);
    let before = SuspendThread(threads[0]);
    say!("the first of three is suspended: {}", before);
    Sleep(A_WHILE);
    lets_go("  let it go", its);
    Sleep(A_WHILE);
    say!("  who got it: {}", ORDER.load(SeqCst));
    takes("  take it", its);
    let before = ResumeThread(threads[0]);
    say!("  the first goes on: {}", before);
    Sleep(A_WHILE);
    say!("  who got it: {}", ORDER.load(SeqCst));
    ReleaseMutex(its);
    threads.map(|thread| ends(thread));
    say!("  and in the end: {}", ORDER.load(SeqCst));

    WaitForSingleObject(its, INFINITE);
    // With a thread that runs it would depend on who is faster: on real Windows the one that lets go got it back in 17 of 20 runs.
    let threads = waiting(its);
    threads.map(|thread| SuspendThread(thread));
    Sleep(A_WHILE);
    ReleaseMutex(its);
    takes(
        "three wait and are suspended: let it go and take it at once",
        its,
    );
    ReleaseMutex(its);
    threads.map(|thread| ResumeThread(thread));
    threads.map(|thread| ends(thread));
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        names();
        lengths();
        left();
        line();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

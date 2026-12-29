//! Clean-room x86_64 Windows console fixture asking about the handles of an anonymous pipe: who inherits them, how that is changed, what a write of
//! no bytes does at a full pipe, and which of two reads by one handle gets a byte.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `pipe_edges.exe` has the same questions, but Windows ends it before it comes to them: it asks for a pipe without a place for the second handle, and
//! that ends with 0xc0000005 (`pipe_edges.json`).
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Whatever may never end is done on a
//! thread of its own. If it hasn't ended after a while, the program says that it still waits.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, GetLastError, SetHandleInformation,
    SetLastError, DUPLICATE_SAME_ACCESS, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, Sleep, WaitForSingleObject,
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
/// Whatever can go on has done so by then, in milliseconds.
const A_WHILE: u32 = 300;

struct Pipe {
    reads: HANDLE,
    writes: HANDLE,
}
unsafe fn pipe(size: u32) -> Pipe {
    let (mut reads, mut writes) = (null_mut(), null_mut());
    if CreatePipe(&mut reads, &mut writes, null(), size) == 0 {
        say!("no pipe with a size of {}: error {}", size, GetLastError());
        ExitProcess(1)
    }
    Pipe { reads, writes }
}

/// A read or a write on a thread of its own.
struct Job {
    of: HANDLE,
    bytes: *mut u8,
    len: u32,
    writes: bool,
    done: AtomicU32,
    error: AtomicU32,
    count: AtomicU32,
}
impl Job {
    fn new(of: HANDLE, bytes: *mut u8, len: u32, writes: bool) -> Job {
        Job {
            of,
            bytes,
            len,
            writes,
            done: AtomicU32::new(BEFORE),
            error: AtomicU32::new(BEFORE),
            count: AtomicU32::new(BEFORE),
        }
    }
    unsafe fn begins(&self) -> HANDLE {
        let its = self as *const Job as *const c_void;
        CreateThread(null(), 0, Some(works), its, 0, null_mut())
    }
    unsafe fn says(&self, question: &str, thread: HANDLE) -> bool {
        let still = WaitForSingleObject(thread, A_WHILE) != 0;
        if still {
            say!("{}: it still waits", question)
        } else {
            say!(
                "{}: {} error {} count {}",
                question,
                self.done.load(SeqCst),
                self.error.load(SeqCst),
                self.count.load(SeqCst)
            )
        }
        still
    }
}
unsafe extern "system" fn works(job: *mut c_void) -> u32 {
    let job = &*(job as *const Job);
    let mut count = BEFORE;
    SetLastError(BEFORE);
    let done = if job.writes {
        WriteFile(job.of, job.bytes, job.len, &mut count, null_mut())
    } else {
        ReadFile(job.of, job.bytes, job.len, &mut count, null_mut())
    };
    job.error.store(GetLastError(), SeqCst);
    job.count.store(count, SeqCst);
    job.done.store(done as u32, SeqCst);
    0
}

/// One question after the other uses them.
const LONG: usize = 64;
static mut FROM: [u8; LONG] = [0; LONG];
static mut TO: [u8; LONG] = [0; LONG];
unsafe fn from() -> *mut u8 {
    (&raw mut FROM).cast()
}
unsafe fn to() -> *mut u8 {
    (&raw mut TO).cast()
}
/// Reads until so many have come.
unsafe fn take(pipe: &Pipe, len: u32) {
    let mut left = len;
    while left > 0 {
        let mut count = 0;
        let place = to().add((len - left) as usize);
        if ReadFile(pipe.reads, place, left, &mut count, null_mut()) == 0 {
            say!("a read fails: {}", GetLastError());
            ExitProcess(2)
        }
        left -= count;
    }
}

/// Closing a handle on which somebody waits may wait too. So the other end goes first, and that ends the waits.
unsafe fn close_with_writers(pipe: Pipe, copy: HANDLE) {
    CloseHandle(pipe.reads);
    Sleep(A_WHILE);
    if copy != pipe.writes {
        CloseHandle(copy);
    }
    CloseHandle(pipe.writes);
}
/// The same, and there is no copy.
unsafe fn close(pipe: Pipe) {
    let same = pipe.writes;
    close_with_writers(pipe, same)
}
unsafe fn close_with_readers(pipe: Pipe, copy: HANDLE) {
    CloseHandle(pipe.writes);
    Sleep(A_WHILE);
    if copy != pipe.reads {
        CloseHandle(copy);
    }
    CloseHandle(pipe.reads);
}

unsafe fn no_bytes() {
    let its = pipe(4);
    let mut count = BEFORE;
    WriteFile(its.writes, from(), 4, &mut count, null_mut());
    let job = Job::new(its.writes, from(), 0, true);
    let thread = job.begins();
    if job.says("no bytes are written, and it's full", thread) {
        take(&its, 4);
        job.says("  and all are read", thread);
    }
    CloseHandle(thread);
    CloseHandle(its.reads);
    let job = Job::new(its.writes, from(), 0, true);
    let thread = job.begins();
    job.says("  and nobody reads any more", thread);
    CloseHandle(thread);
    CloseHandle(its.writes);
}

unsafe fn flags(question: &str, handle: HANDLE) {
    let mut flags = BEFORE;
    SetLastError(BEFORE);
    let done = GetHandleInformation(handle, &mut flags);
    say!(
        "{}: {} error {} flags {:#x}",
        question,
        done,
        GetLastError(),
        flags
    );
}
unsafe fn inherited() {
    let len = size_of::<SECURITY_ATTRIBUTES>() as u32;
    for (question, len, inherits) in [
        ("a pipe that nobody inherits", len, 0),
        ("one that a child inherits", len, 1),
        ("one with another number for yes", len, 2),
        ("one whose record has no length", 0, 1),
    ] {
        let asks = SECURITY_ATTRIBUTES {
            nLength: len,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: inherits,
        };
        let (mut reads, mut writes) = (null_mut(), null_mut());
        SetLastError(BEFORE);
        let done = CreatePipe(&mut reads, &mut writes, &asks, 0);
        say!("{}: {} error {}", question, done, GetLastError());
        if done == 0 {
            continue;
        }
        flags("  the reading end", reads);
        flags("  the writing end", writes);
        for (question, mask, to) in [
            ("  it's changed to no", HANDLE_FLAG_INHERIT, 0),
            ("  and to yes", HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT),
            ("  a flag that isn't in the mask", 0, HANDLE_FLAG_INHERIT),
            ("  a flag that nobody has", 0x10, 0x10),
        ] {
            SetLastError(BEFORE);
            let done = SetHandleInformation(reads, mask, to);
            say!("{}: {} error {}", question, done, GetLastError());
            flags("    the reading end", reads);
        }
        let me = GetCurrentProcess();
        for inherits in [0, 1] {
            let mut copy = null_mut();
            DuplicateHandle(
                me,
                writes,
                me,
                &mut copy,
                0,
                inherits,
                DUPLICATE_SAME_ACCESS,
            );
            flags("  a copy of the writing end", copy);
            CloseHandle(copy);
        }
        close(Pipe { reads, writes });
    }
    flags("null", null_mut());
    flags("my output", GetStdHandle(STD_OUTPUT_HANDLE));
}

/// Two threads read by the same handle.
unsafe fn one_handle() {
    let its = pipe(0);
    let jobs = [0, 1].map(|nth| Job::new(its.reads, to().add(nth * 8), 8, false));
    let first = jobs[0].begins();
    WaitForSingleObject(first, A_WHILE);
    let second = jobs[1].begins();
    WaitForSingleObject(second, A_WHILE);
    let mut count = 0;
    for question in ["1 byte comes", "another one"] {
        WriteFile(its.writes, from(), 1, &mut count, null_mut());
        say!("two read by one handle, and {}", question);
        jobs[0].says("  the first", first);
        jobs[1].says("  the second", second);
    }
    CloseHandle(first);
    CloseHandle(second);
    let same = its.reads;
    close_with_readers(its, same);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        no_bytes();
        inherited();
        one_handle();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking what `CancelIoEx` does to the calls that wait at an anonymous pipe, when it's given the handle
//! alone. Go's `Close` does that (`internal/poll/fd_windows.go` in Go 1.26.0, BSD licence).
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `pipe_edges.exe cancelled` asks the same about `CancelSynchronousIo`, which names a thread and not a handle.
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
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, WaitForSingleObject, INFINITE,
};
use windows_sys::Win32::System::IO::CancelIoEx;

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

#[derive(Clone, Copy)]
enum Does {
    Writes,
    Reads,
    Cancels,
    Closes,
}
/// One call on a thread of its own.
struct Job {
    of: HANDLE,
    bytes: *mut u8,
    len: u32,
    does: Does,
    done: AtomicU32,
    error: AtomicU32,
    count: AtomicU32,
}
impl Job {
    fn new(of: HANDLE, bytes: *mut u8, len: u32, does: Does) -> Job {
        Job {
            of,
            bytes,
            len,
            does,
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
    let done = match job.does {
        Does::Writes => WriteFile(job.of, job.bytes, job.len, &mut count, null_mut()),
        Does::Reads => ReadFile(job.of, job.bytes, job.len, &mut count, null_mut()),
        Does::Cancels => CancelIoEx(job.of, null()),
        Does::Closes => CloseHandle(job.of),
    };
    job.error.store(GetLastError(), SeqCst);
    job.count.store(count, SeqCst);
    job.done.store(done as u32, SeqCst);
    0
}

unsafe fn close(pipe: Pipe) {
    CloseHandle(pipe.reads);
    CloseHandle(pipe.writes);
}
static mut FROM: [u8; 1000] = [b'a'; 1000];
static mut TO: [u8; 1000] = [0; 1000];
unsafe fn from() -> *mut u8 {
    (&raw mut FROM).cast()
}
unsafe fn to() -> *mut u8 {
    (&raw mut TO).cast()
}
/// How much could be read now. No call may wait at the reading end: this could wait for it then.
unsafe fn there(pipe: &Pipe) -> u32 {
    let mut count = BEFORE;
    PeekNamedPipe(
        pipe.reads,
        null_mut(),
        0,
        null_mut(),
        &mut count,
        null_mut(),
    );
    count
}
/// One call that should come back. If it doesn't, the program can't go on with this pipe.
unsafe fn does(question: &str, of: HANDLE, len: u32, what: Does) {
    let job = Job::new(of, to(), len, what);
    let thread = job.begins();
    if job.says(question, thread) {
        ExitProcess(3)
    }
    CloseHandle(thread);
}

/// Somebody writes 1,000 bytes into a pipe with room for 100, and so many are read before it's cancelled.
unsafe fn a_write(read: u32, by_a_copy: bool, closes: bool) {
    let its = pipe(100);
    say!(
        "a write of 1000 bytes, with room for 100, and {} are read",
        read
    );
    let job = Job::new(its.writes, from(), 1000, Does::Writes);
    let thread = job.begins();
    job.says("  the write", thread);
    if read > 0 {
        does("  the read", its.reads, read, Does::Reads)
    }
    let me = GetCurrentProcess();
    let mut other = its.writes;
    if by_a_copy {
        DuplicateHandle(me, its.writes, me, &mut other, 0, 0, DUPLICATE_SAME_ACCESS);
    }
    say!("  by a copy of the handle: {}", by_a_copy);
    does("  CancelIoEx", other, 0, Does::Cancels);
    if by_a_copy {
        CloseHandle(other);
    }
    job.says("  the write", thread);
    if closes {
        does("  the writing end is closed", its.writes, 0, Does::Closes);
        does("  the next read", its.reads, 1000, Does::Reads);
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(its.reads);
    } else {
        say!("  and {} can be read", there(&its));
        does("  one more byte is written", its.writes, 1, Does::Writes);
        say!("  and {} can be read", there(&its));
        close(its);
        WaitForSingleObject(thread, INFINITE);
    }
    CloseHandle(thread);
}
/// Two threads read by one handle. With a length of 0 the first one only waits until something is there.
unsafe fn two_reads(len: u32) {
    let its = pipe(100);
    say!("two reads by one handle, the first of {} bytes", len);
    let jobs = [len, 8].map(|len| Job::new(its.reads, to(), len, Does::Reads));
    let first = jobs[0].begins();
    jobs[0].says("  the first", first);
    let second = jobs[1].begins();
    jobs[1].says("  the second", second);
    does("  CancelIoEx", its.reads, 0, Does::Cancels);
    jobs[0].says("  the first", first);
    // The second one reads as soon as the first is over, and the same call may still find it there. So whether one call ends both isn't the same each
    // time: Windows said yes in 4 of 20 runs. Here it's cancelled until it's over.
    let mut times = 0;
    while WaitForSingleObject(second, 10) != 0 && times < 1000 {
        CancelIoEx(its.reads, null());
        times += 1;
    }
    jobs[1].says("  cancelled until it's over, the second", second);
    does("  a byte is written", its.writes, 1, Does::Writes);
    say!("  and {} can be read", there(&its));
    // This ends whoever still waits.
    CloseHandle(its.writes);
    for thread in [first, second] {
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
    }
    CloseHandle(its.reads);
}
/// Nobody waits.
unsafe fn nothing() {
    let its = pipe(100);
    does("nobody waits, the reading end", its.reads, 0, Does::Cancels);
    does(
        "nobody waits, the writing end",
        its.writes,
        0,
        Does::Cancels,
    );
    does("  5 bytes are written", its.writes, 5, Does::Writes);
    does("  and again the writing end", its.writes, 0, Does::Cancels);
    say!("  and {} can be read", there(&its));
    close(its)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        nothing();
        for read in [0, 500, 950] {
            a_write(read, false, false);
            a_write(read, true, false);
            a_write(read, false, true);
        }
        two_reads(8);
        two_reads(0);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

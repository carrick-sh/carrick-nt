//! Clean-room x86_64 Windows console fixture asking how an anonymous pipe fills up, and what a write hears that has to wait.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! Whatever may never end is done on a thread of its own. If it hasn't ended after a while, the program says
//! that it still waits. With the word `close` it closes the handle on which a thread waits, and that may never
//! end either. With the word `suspended` it suspends a thread in the middle of a long write, and another thread
//! writes to the same pipe.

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
use windows_sys::Win32::Storage::FileSystem::{GetFileType, ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, ResumeThread, Sleep, SuspendThread,
    WaitForSingleObject,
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

/// Too long for the stack. One question after the other uses them.
const LONG: usize = 1 << 18;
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

static WENT_IN: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn one_by_one(to: *mut c_void) -> u32 {
    let mut count = 0;
    while WENT_IN.load(SeqCst) < LONG as u32
        && WriteFile(to, from(), 1, &mut count, null_mut()) != 0
    {
        WENT_IN.fetch_add(1, SeqCst);
    }
    0
}
/// How much there is room for while nobody reads.
unsafe fn room(size: u32) {
    let its = pipe(size);
    WENT_IN.store(0, SeqCst);
    let thread = CreateThread(null(), 0, Some(one_by_one), its.writes, 0, null_mut());
    let mut before = u32::MAX;
    loop {
        Sleep(A_WHILE);
        let now = WENT_IN.load(SeqCst);
        if now == before {
            break;
        }
        before = now
    }
    say!(
        "a pipe with a size of {}: {} go in one by one",
        size,
        before
    );
    // Nobody reads any more, so the thread ends.
    CloseHandle(its.reads);
    WaitForSingleObject(thread, 10_000);
    CloseHandle(thread);
    CloseHandle(its.writes);
    if before as usize >= LONG {
        return;
    }
    for (question, len) in [("  as many at once", before), ("  one more", before + 1)] {
        let its = pipe(size);
        let job = Job::new(its.writes, from(), len, true);
        let thread = job.begins();
        if job.says(question, thread) {
            take(&its, len);
            job.says("    and all are read", thread);
        }
        CloseHandle(thread);
        CloseHandle(its.reads);
        CloseHandle(its.writes);
    }
}

/// A write that is longer than the room.
unsafe fn long_write() {
    let its = pipe(100);
    let job = Job::new(its.writes, from(), 10_000, true);
    let thread = job.begins();
    job.says("10,000 bytes, and room for 100", thread);
    let mut read = 0;
    for until in [1u32, 5_000, 5_904, 5_905, 9_899, 9_900, 9_999, 10_000] {
        take(&its, until - read);
        read = until;
        let still = WaitForSingleObject(thread, A_WHILE) != 0;
        say!("  {} of them are read: it still waits {}", until, still);
    }
    job.says("  at the end", thread);
    CloseHandle(thread);
    CloseHandle(its.reads);
    CloseHandle(its.writes);

    for (question, read) in [
        ("the reader goes, and has read nothing", 0),
        ("  it has read 1 byte", 1),
        ("  it has read 5,000", 5_000),
        ("  it has read 9,950", 9_950),
    ] {
        let its = pipe(100);
        let job = Job::new(its.writes, from(), 10_000, true);
        let thread = job.begins();
        // It's in the middle of its write.
        WaitForSingleObject(thread, A_WHILE);
        take(&its, read);
        WaitForSingleObject(thread, A_WHILE);
        CloseHandle(its.reads);
        job.says(question, thread);
        CloseHandle(thread);
        CloseHandle(its.writes);
    }
}

/// Two long writes at once.
unsafe fn two_writers() {
    let half = LONG / 4;
    for nth in 0..half {
        *from().add(nth) = b'a';
        *from().add(half + nth) = b'b';
    }
    let its = pipe(100);
    let first = Job::new(its.writes, from(), half as u32, true);
    let second = Job::new(its.writes, from().add(half), half as u32, true);
    let threads = [first.begins(), {
        Sleep(A_WHILE);
        second.begins()
    }];
    Sleep(A_WHILE);
    take(&its, 2 * half as u32);
    for thread in threads {
        WaitForSingleObject(thread, 10_000);
        CloseHandle(thread);
    }
    let bytes = core::slice::from_raw_parts(to(), 2 * half);
    let changes = bytes.windows(2).filter(|two| two[0] != two[1]).count();
    say!(
        "two long writes, one after the other: their bytes mix {}",
        changes != 1
    );
    say!("  the first one's come first {}", bytes[0] == b'a');
    CloseHandle(its.reads);
    CloseHandle(its.writes);
}

unsafe fn put(pipe: &Pipe, bytes: &[u8]) {
    let mut count = 0;
    let len = bytes.len() as u32;
    WriteFile(pipe.writes, bytes.as_ptr(), len, &mut count, null_mut());
}
/// Two threads read, and one has come first.
unsafe fn two_readers() {
    let its = pipe(0);
    let first = Job::new(its.reads, to(), 8, false);
    let second = Job::new(its.reads, to().add(8), 8, false);
    let one = first.begins();
    Sleep(A_WHILE);
    let other = second.begins();
    Sleep(A_WHILE);
    put(&its, b"x");
    first.says("two readers wait, and 1 byte comes: the first", one);
    second.says("  the second", other);
    put(&its, b"yz");
    first.says("  2 more: the first", one);
    second.says("  the second", other);
    CloseHandle(one);
    CloseHandle(other);

    let first = Job::new(its.reads, to(), 1, false);
    let second = Job::new(its.reads, to().add(8), 1, false);
    let one = first.begins();
    Sleep(A_WHILE);
    let other = second.begins();
    Sleep(A_WHILE);
    put(&its, b"xy");
    first.says("each wants 1 byte, and 2 come at once: the first", one);
    second.says("  the second", other);
    say!("  the first one's comes first {}", *to() == b'x');
    CloseHandle(its.writes);
    CloseHandle(its.reads);
}

unsafe fn copy(of: HANDLE) -> HANDLE {
    let mut copy = null_mut();
    let me = GetCurrentProcess();
    DuplicateHandle(me, of, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS);
    copy
}
/// An end with two handles.
unsafe fn copies() {
    let its = pipe(0);
    say!(
        "what is it: reading {} writing {}",
        GetFileType(its.reads),
        GetFileType(its.writes)
    );
    let other = copy(its.writes);
    say!("the writing end has a second handle: {}", !other.is_null());
    let job = Job::new(its.reads, to(), 8, false);
    let thread = job.begins();
    Sleep(A_WHILE);
    CloseHandle(its.writes);
    job.says("  the first one is closed: a read", thread);
    CloseHandle(other);
    job.says("  the second one too", thread);
    CloseHandle(its.reads);

    let its = pipe(0);
    let other = copy(its.reads);
    CloseHandle(its.reads);
    let job = Job::new(its.writes, from(), 1, true);
    job.says(
        "the reading end has a second handle, the first one is closed: a write",
        job.begins(),
    );
    CloseHandle(other);
    let job = Job::new(its.writes, from(), 1, true);
    job.says("  the second one too", job.begins());
    CloseHandle(its.writes);
}

unsafe extern "system" fn closes(handle: *mut c_void) -> u32 {
    CloseHandle(handle) as u32
}
/// Somebody closes the handle on which a thread waits. Each part may go on for ever.
unsafe fn close_under_a_read() {
    let its = pipe(0);
    let job = Job::new(its.reads, to(), 8, false);
    let reads = job.begins();
    Sleep(A_WHILE);
    let closer = CreateThread(null(), 0, Some(closes), its.reads, 0, null_mut());
    let still = WaitForSingleObject(closer, 1_000) != 0;
    say!(
        "the handle of a waiting read is closed: that waits too {}",
        still
    );
    job.says("  the read", reads);
    put(&its, b"ab");
    job.says("  2 bytes come: the read", reads);
    let still = WaitForSingleObject(closer, 1_000) != 0;
    say!("  the close still waits {}", still);
}

/// How many bytes the reading thread has.
static HAVE: AtomicU32 = AtomicU32::new(0);
/// How many it may have. It takes no byte behind that.
static MAY: AtomicU32 = AtomicU32::new(0);
/// Reads as many as it may, and ends when nobody writes any more.
unsafe extern "system" fn reads_on(of: *mut c_void) -> u32 {
    loop {
        let have = HAVE.load(SeqCst);
        let left = MAY.load(SeqCst) - have;
        if left == 0 {
            Sleep(1);
            continue;
        }
        let mut count = 0;
        if ReadFile(of, to().add(have as usize), left, &mut count, null_mut()) == 0 {
            return 0;
        }
        HAVE.fetch_add(count, SeqCst);
    }
}
/// What has come so far: whose bytes, and how often one writer's follow the other's.
unsafe fn what_came(question: &str, may: u32) {
    MAY.store(may, SeqCst);
    Sleep(A_WHILE);
    let bytes = core::slice::from_raw_parts(to(), HAVE.load(SeqCst) as usize);
    let first = bytes.iter().filter(|its| **its == b'a').count();
    let changes = bytes.windows(2).filter(|two| two[0] != two[1]).count();
    say!(
        "{}: {} came, {} of the first writer's, and the writer changes {} times",
        question,
        bytes.len(),
        first,
        changes
    );
}
/// A thread is suspended in the middle of a long write, and another one writes `second` bytes. The first one's have been read
/// up to `before` by then.
unsafe fn one_stands_still(before: u32, second: u32) {
    const FIRST: u32 = 10_000;
    for nth in 0..FIRST as usize {
        *from().add(nth) = b'a';
        *from().add(FIRST as usize + nth) = b'b';
    }
    say!(
        "10,000 bytes, room for 100, {} are read, and the writer is suspended. Another one writes {}",
        before,
        second
    );
    let its = pipe(100);
    HAVE.store(0, SeqCst);
    MAY.store(0, SeqCst);
    let reader = CreateThread(null(), 0, Some(reads_on), its.reads, 0, null_mut());
    let first = Job::new(its.writes, from(), FIRST, true);
    let one = first.begins();
    Sleep(A_WHILE);
    what_came("  before", before);
    say!("  suspended: it was so {} times before", SuspendThread(one));
    Sleep(A_WHILE);
    let job = Job::new(its.writes, from().add(FIRST as usize), second, true);
    let other = job.begins();
    job.says("  the second writer, and nobody reads", other);
    what_came("  5,000 may be read", 5_000);
    job.says("    the second writer", other);
    what_came("  all may be read", LONG as u32);
    job.says("    the second writer", other);
    first.says("    the first one, still suspended", one);
    say!("  it goes on: it was suspended {} times", ResumeThread(one));
    first.says("    the first writer", one);
    job.says("    the second writer", other);
    what_came("  at the end", LONG as u32);
    CloseHandle(its.writes);
    say!(
        "  the reader ends {}",
        WaitForSingleObject(reader, 10_000) == 0
    );
    CloseHandle(its.reads);
    for thread in [one, other, reader] {
        CloseHandle(thread);
    }
}

/// The first letter of the word that somebody has given.
unsafe fn word() -> Option<u8> {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 {
            for letter in [b'c', b's'] {
                if *line.add(at + 1) == letter as u16 {
                    return Some(letter);
                }
            }
        }
        at += 1
    }
    None
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match word() {
            Some(b'c') => {
                close_under_a_read();
                ExitProcess(0)
            }
            Some(_) => {
                for (before, second) in [(0, 10_000), (3_000, 10_000), (3_000, 50)] {
                    one_stands_still(before, second)
                }
                ExitProcess(0)
            }
            None => {}
        }
        for size in [0, 1, 100, 4_096, 5_000, 65_536, 100_000] {
            room(size)
        }
        long_write();
        two_writers();
        two_readers();
        copies();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

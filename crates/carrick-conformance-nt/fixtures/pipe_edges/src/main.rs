//! Clean-room x86_64 Windows console fixture asking about the edges of an anonymous pipe: whose bytes a waiting write
//! has, which sizes a pipe can have, who inherits its handles, and what happens if a waiting read or write is cancelled.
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
//! that it still waits. With the word `freed` a waiting write's memory goes away, with `cancelled` its thread is
//! told to stop waiting (`CancelSynchronousIo`), and with `terminated` its thread is ended, and a reader's too. With
//! `readers` two threads read, and the first one stands still. With `writers` one write waits behind another, a handle
//! is closed beside a read, and long reads and writes meet.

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
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, ResumeThread, Sleep, SuspendThread,
    TerminateThread, WaitForSingleObject,
};
use windows_sys::Win32::System::IO::CancelSynchronousIo;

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
const LONG: usize = 4 << 20;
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

/// How much could be read now. Nobody may wait at the reading end: this could wait for them then, and it runs on the first thread.
unsafe fn there(pipe: &Pipe) -> u32 {
    let mut count = BEFORE;
    if PeekNamedPipe(
        pipe.reads,
        null_mut(),
        0,
        null_mut(),
        &mut count,
        null_mut(),
    ) == 0
    {
        say!("nobody can look into it: error {}", GetLastError());
    }
    count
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
/// Reads all that is there, and no more. How many bytes were `a`, and how many weren't.
unsafe fn letters(pipe: &Pipe) -> (u32, u32) {
    let (mut its, mut others) = (0, 0);
    loop {
        let len = there(pipe).min(LONG as u32);
        if len == 0 || len == BEFORE {
            return (its, others);
        }
        take(pipe, len);
        for nth in 0..len as usize {
            if *to().add(nth) == b'a' {
                its += 1
            } else {
                others += 1
            }
        }
        // A write that waits may bring more now.
        Sleep(20);
    }
}
unsafe fn fill(at: *mut u8, len: usize, letter: u8) {
    for nth in 0..len {
        at.add(nth).write_volatile(letter)
    }
}

/// A write of 1,000 bytes waits, and its bytes change.
unsafe fn changed() {
    for (question, room, len) in [
        ("a write of 1,000 bytes, and room for 100", 100, 1_000),
        ("a write of 100,000 bytes, and room for 100", 100, 100_000),
        ("a write of 4 MiB, and room for 100", 100, LONG as u32),
    ] {
        fill(from(), len as usize, b'a');
        let its = pipe(room);
        let job = Job::new(its.writes, from(), len, true);
        let thread = job.begins();
        job.says(question, thread);
        say!("  so many can be read: {}", there(&its));
        fill(from(), len as usize, b'b');
        let (old, new) = letters(&its);
        say!(
            "  its bytes change: {} old ones come, and {} new ones",
            old,
            new
        );
        job.says("  the write", thread);
        CloseHandle(thread);
        close(its);
    }
}
/// The same, and its thread stands still.
unsafe fn suspended() {
    for len in [1_000u32, 1_000_000, LONG as u32] {
        fill(from(), len as usize, b'a');
        let its = pipe(100);
        let job = Job::new(its.writes, from(), len, true);
        let thread = job.begins();
        WaitForSingleObject(thread, A_WHILE);
        SuspendThread(thread);
        let (come, _) = letters(&its);
        say!("{} bytes, and the writer is suspended: {} come", len, come);
        ResumeThread(thread);
        let (more, _) = letters(&its);
        job.says("  it goes on", thread);
        say!("  and {} more come", more);
        CloseHandle(thread);
        close(its);
    }
}
unsafe fn freed() {
    for len in [1_000u32, 1_000_000] {
        let bytes = VirtualAlloc(
            null(),
            len as usize,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        );
        fill(bytes.cast(), len as usize, b'a');
        let its = pipe(100);
        let job = Job::new(its.writes, bytes.cast(), len, true);
        let thread = job.begins();
        job.says("a write waits", thread);
        SetLastError(BEFORE);
        let done = VirtualFree(bytes, 0, MEM_RELEASE);
        say!(
            "  its {} bytes are freed: {} error {}",
            len,
            done,
            GetLastError()
        );
        let (come, others) = letters(&its);
        say!("  {} come, and {} others", come, others);
        job.says("  the write", thread);
        CloseHandle(thread);
        close(its);
    }
}
unsafe fn sizes() {
    for size in [1u32 << 20, 1 << 24, 1 << 30, 0x7fff_ffff, u32::MAX] {
        let (mut reads, mut writes) = (null_mut(), null_mut());
        SetLastError(BEFORE);
        let done = CreatePipe(&mut reads, &mut writes, null(), size);
        say!("a size of {:#x}: {} error {}", size, done, GetLastError());
        if done == 0 {
            continue;
        }
        let its = Pipe { reads, writes };
        let job = Job::new(its.writes, from(), LONG as u32, true);
        let thread = job.begins();
        if job.says("  a write of 4 MiB", thread) {
            take(&its, LONG as u32);
            WaitForSingleObject(thread, A_WHILE);
        }
        CloseHandle(thread);
        close(its);
    }
    SetLastError(BEFORE);
    let mut one = null_mut();
    let done = CreatePipe(&mut one, null_mut(), null(), 0);
    say!(
        "no place for the second handle: {} error {}",
        done,
        GetLastError()
    );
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

unsafe fn what_is_left(pipe: &Pipe, still_waits: [bool; 2]) {
    if still_waits == [false; 2] {
        say!("  and {} more can be read", there(pipe))
    }
}
/// Two threads read, and the first one stands still while bytes come.
unsafe fn stopped_reader() {
    for (question, copies) in [
        ("two read by one handle", false),
        ("two read by a handle and its copy", true),
    ] {
        let its = pipe(0);
        let me = GetCurrentProcess();
        let mut other = its.reads;
        if copies {
            DuplicateHandle(me, its.reads, me, &mut other, 0, 0, DUPLICATE_SAME_ACCESS);
        }
        let jobs = [
            Job::new(its.reads, to(), 1, false),
            Job::new(other, to().add(8), 1, false),
        ];
        let first = jobs[0].begins();
        WaitForSingleObject(first, A_WHILE);
        let second = jobs[1].begins();
        WaitForSingleObject(second, A_WHILE);
        let before = SuspendThread(first);
        say!(
            "{}, and the first is suspended: it was so {} times before",
            question,
            before
        );
        let mut count = 0;
        for (letter, question) in [
            (b'x', "  `x` comes: the second"),
            (b'y', "  `y` comes: the second"),
        ] {
            *from() = letter;
            WriteFile(its.writes, from(), 1, &mut count, null_mut());
            jobs[1].says(question, second);
        }
        ResumeThread(first);
        let waits = [
            jobs[0].says("  the first goes on", first),
            jobs[1].says("  the second", second),
        ];
        say!(
            "  they have `{}` and `{}`",
            *to() as char,
            *to().add(8) as char
        );
        what_is_left(&its, waits);
        *to() = b'-';
        *to().add(8) = b'-';
        CloseHandle(first);
        CloseHandle(second);
        close_with_readers(its, other);
    }
}

unsafe fn copy_of(handle: HANDLE) -> HANDLE {
    let (me, mut copy) = (GetCurrentProcess(), null_mut());
    if DuplicateHandle(me, handle, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS) == 0 {
        say!("no copy of a handle: error {}", GetLastError());
        ExitProcess(3)
    }
    copy
}
/// A write that can't wait: there is room for it.
unsafe fn put(to: HANDLE, bytes: &[u8]) {
    let mut count = 0;
    WriteFile(
        to,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut count,
        null_mut(),
    );
    if count as usize != bytes.len() {
        say!("a short write: {} bytes, error {}", count, GetLastError());
    }
}
/// What lies at a place, up to 8 bytes, with a `-` for each that never came.
struct Got([u8; 8]);
impl core::fmt::Display for Got {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in self.0 {
            to.write_char(byte as char)?
        }
        Ok(())
    }
}
unsafe fn got(at: *const u8) -> Got {
    let mut its = [0; 8];
    for (nth, byte) in its.iter_mut().enumerate() {
        *byte = at.add(nth).read_volatile()
    }
    Got(its)
}

/// The first reader waits for 8 bytes, and then it stands still or is ended. Only after that somebody writes, and a second one reads.
unsafe fn after_a_reader(ends: bool) {
    let what = if ends { "ended" } else { "suspended" };
    for copies in [false, true] {
        let its = pipe(0);
        let other = if copies {
            copy_of(its.reads)
        } else {
            its.reads
        };
        let by = if copies {
            "a copy of the handle"
        } else {
            "the same handle"
        };
        fill(to(), 16, b'-');
        let jobs = [
            Job::new(its.reads, to(), 8, false),
            Job::new(other, to().add(8), 8, false),
        ];
        let first = jobs[0].begins();
        WaitForSingleObject(first, A_WHILE);
        let mut is_there = false;
        if ends {
            TerminateThread(first, 5);
            is_there = WaitForSingleObject(first, A_WHILE) != 0;
            say!("a reader is {}, and has gone: {}", what, !is_there);
        } else {
            say!(
                "a reader is {}: it was so {} times before",
                what,
                SuspendThread(first)
            );
        }
        put(its.writes, b"abcd");
        say!("  `abcd` comes");
        let second = jobs[1].begins();
        let mut question = "  a second one reads";
        say!("  by {}", by);
        for more in [&b"ef"[..], b"gh"] {
            jobs[1].says(question, second);
            say!(
                "    it has `{}`, and the first one `{}`",
                got(to().add(8)),
                got(to())
            );
            put(its.writes, more);
            say!("  2 more come");
            question = "  the second one"
        }
        let mut waits = [is_there, jobs[1].says(question, second)];
        say!(
            "    it has `{}`, and the first one `{}`",
            got(to().add(8)),
            got(to())
        );
        if !ends {
            ResumeThread(first);
            waits[0] = jobs[0].says("  the first one goes on", first);
            say!("    it has `{}`", got(to()));
            waits[1] = jobs[1].says("  the second one", second);
            say!("    it has `{}`", got(to().add(8)));
        }
        what_is_left(&its, waits);
        CloseHandle(first);
        CloseHandle(second);
        close_with_readers(its, other);
    }
}
unsafe extern "system" fn writes_and_reads(its: *mut c_void) -> u32 {
    let its = &*(its as *const (HANDLE, Job));
    put(its.0, b"x");
    works((&raw const its.1).cast_mut().cast())
}
/// Somebody writes a byte while a reader waits, and reads at once.
unsafe fn its_own_byte() {
    for copies in [false, true] {
        let its = pipe(0);
        let other = if copies {
            copy_of(its.reads)
        } else {
            its.reads
        };
        fill(to(), 16, b'-');
        let first = Job::new(its.reads, to(), 8, false);
        let waits = first.begins();
        WaitForSingleObject(waits, A_WHILE);
        let both = (its.writes, Job::new(other, to().add(8), 8, false));
        let at = (&raw const both).cast();
        let thread = CreateThread(null(), 0, Some(writes_and_reads), at, 0, null_mut());
        say!(
            "a reader waits, and another thread writes `x` and reads, by a copy: {}",
            copies
        );
        for question in ["  the first", "  and once `y` has come: the first"] {
            first.says(question, waits);
            both.1.says("  the other thread", thread);
            say!("    they have `{}` and `{}`", got(to()), got(to().add(8)));
            put(its.writes, b"y")
        }
        WaitForSingleObject(waits, A_WHILE);
        WaitForSingleObject(thread, A_WHILE);
        CloseHandle(waits);
        CloseHandle(thread);
        close_with_readers(its, other);
    }
}
unsafe fn long_ones() {
    let its = pipe(100);
    let read = Job::new(its.reads, to(), 10_000, false);
    let reader = read.begins();
    WaitForSingleObject(reader, A_WHILE);
    let write = Job::new(its.writes, from(), 10_000, true);
    let writer = write.begins();
    write.says(
        "room for 100, one waits for 10,000, and 10,000 come: the write",
        writer,
    );
    let waits = read.says("  the read", reader);
    what_is_left(&its, [waits, false]);
    CloseHandle(reader);
    CloseHandle(writer);
    close(its);

    let its = pipe(100);
    let write = Job::new(its.writes, from(), 10_000, true);
    let writer = write.begins();
    write.says("room for 100, and 10,000 wait", writer);
    let read = Job::new(its.reads, to(), 5_000, false);
    let reader = read.begins();
    let waits = read.says("  one read wants 5,000", reader);
    what_is_left(&its, [waits, false]);
    write.says("  the write", writer);
    CloseHandle(reader);
    CloseHandle(writer);
    close(its);
}
unsafe extern "system" fn closes(handle: *mut c_void) -> u32 {
    CloseHandle(handle) as u32
}
/// A write waits, and there is another one.
unsafe fn behind_a_write() {
    for copies in [false, true] {
        for len in [0u32, 1, 50] {
            let its = pipe(100);
            let other = if copies {
                copy_of(its.writes)
            } else {
                its.writes
            };
            fill(from(), 1_000, b'a');
            fill(from().add(1_000), 50, b'b');
            let long = Job::new(its.writes, from(), 1_000, true);
            let first = long.begins();
            long.says("1,000 bytes wait, with room for 100", first);
            let next = Job::new(other, from().add(1_000), len, true);
            let second = next.begins();
            say!(
                "  another write of {}, by a copy of the handle: {}",
                len,
                copies
            );
            next.says("  it", second);
            for read in [500, 400] {
                take(&its, read);
                say!(
                    "  {} are read, and the last one is `{}`",
                    read,
                    *to().add(read as usize - 1) as char
                );
                long.says("    the first", first);
                next.says("    the second", second);
            }
            let (its_own, others) = letters(&its);
            say!(
                "  the rest: {} of the first, and {} of the second",
                its_own,
                others
            );
            next.says("    the second", second);
            CloseHandle(first);
            CloseHandle(second);
            close_with_writers(its, other);
        }
    }
}
/// A read waits, and the other handle for its end is closed.
unsafe fn close_beside_a_read() {
    for closes_the_copy in [true, false] {
        let its = pipe(0);
        let copy = copy_of(its.reads);
        let (reads, goes) = if closes_the_copy {
            (its.reads, copy)
        } else {
            (copy, its.reads)
        };
        let job = Job::new(reads, to(), 1, false);
        let reader = job.begins();
        WaitForSingleObject(reader, A_WHILE);
        let closer = CreateThread(null(), 0, Some(closes), goes, 0, null_mut());
        let still = WaitForSingleObject(closer, A_WHILE) != 0;
        say!(
            "a read waits, and another handle for its end is closed: that waits too {}",
            still
        );
        put(its.writes, b"z");
        job.says("  1 byte comes: the read", reader);
        let still = WaitForSingleObject(closer, A_WHILE) != 0;
        say!("  the close still waits {}", still);
        CloseHandle(reader);
        CloseHandle(closer);
        CloseHandle(reads);
        CloseHandle(its.writes);
    }
}

unsafe fn cancel(question: &str, thread: HANDLE) {
    SetLastError(BEFORE);
    let done = CancelSynchronousIo(thread);
    say!("{}: {} error {}", question, done, GetLastError());
}
unsafe fn cancelled() {
    let its = pipe(0);
    let jobs = [0, 1].map(|nth| Job::new(its.reads, to().add(nth * 8), 8, false));
    let first = jobs[0].begins();
    WaitForSingleObject(first, A_WHILE);
    let second = jobs[1].begins();
    WaitForSingleObject(second, A_WHILE);
    cancel(
        "two read by one handle, and the second is cancelled",
        second,
    );
    jobs[0].says("  the first", first);
    jobs[1].says("  the second", second);
    cancel("  and the first", first);
    jobs[0].says("  the first", first);
    jobs[1].says("  the second", second);
    let mut count = 0;
    WriteFile(its.writes, from(), 1, &mut count, null_mut());
    say!("  1 byte comes");
    let waits = [
        jobs[0].says("  the first", first),
        jobs[1].says("  the second", second),
    ];
    what_is_left(&its, waits);
    CloseHandle(its.writes);
    WaitForSingleObject(second, A_WHILE);
    cancel("a thread that has ended", first);
    CloseHandle(first);
    CloseHandle(second);
    CloseHandle(its.reads);

    for read in [0, 500, 950] {
        fill(from(), 1_000, b'a');
        let its = pipe(100);
        let job = Job::new(its.writes, from(), 1_000, true);
        let thread = job.begins();
        WaitForSingleObject(thread, A_WHILE);
        take(&its, read);
        WaitForSingleObject(thread, A_WHILE);
        cancel("a write of 1,000 bytes, with room for 100", thread);
        say!("  {} of them have been read before", read);
        job.says("  the write", thread);
        let (come, _) = letters(&its);
        say!("  then {} more come", come);
        CloseHandle(thread);
        close(its);
    }
}
unsafe fn terminated() {
    for read in [0, 500] {
        fill(from(), 1_000, b'a');
        let its = pipe(100);
        let job = Job::new(its.writes, from(), 1_000, true);
        let thread = job.begins();
        WaitForSingleObject(thread, A_WHILE);
        take(&its, read);
        let done = TerminateThread(thread, 5);
        say!(
            "a writer is ended, and {} of 1,000 were read: {}",
            read,
            done
        );
        say!(
            "  it has gone: {}",
            WaitForSingleObject(thread, A_WHILE) == 0
        );
        let (come, _) = letters(&its);
        say!("  then {} more come", come);
        CloseHandle(thread);
        let next = Job::new(its.writes, from(), 1, true);
        let thread = next.begins();
        next.says("  somebody else writes 1 byte", thread);
        CloseHandle(thread);
        close(its);
    }
}

/// The first letter of the only word that it can get.
unsafe fn word() -> u16 {
    let line = GetCommandLineW();
    let mut at = 0;
    let mut last = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 {
            last = *line.add(at + 1)
        }
        at += 1
    }
    last
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match u8::try_from(word()) {
            Ok(b'f') => freed(),
            Ok(b'c') => cancelled(),
            Ok(b't') => {
                terminated();
                after_a_reader(true)
            }
            Ok(b'r') => {
                stopped_reader();
                after_a_reader(false);
                its_own_byte()
            }
            Ok(b'w') => {
                long_ones();
                behind_a_write();
                close_beside_a_read()
            }
            _ => {
                changed();
                suspended();
                sizes();
                no_bytes();
                inherited();
                one_handle()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking about operations at a pipe with a name that go on after their call: when one is over at once and when it
//! waits, who hears of its end and how, what a cancel does, and what becomes of it if its handle, its thread, the other side or its program goes.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1 (`deps/uv/src/win/pipe.c`): every pipe of `child_process` and `net`. libuv begins a read of 0 bytes, hears at its port that
//! something is there, and then reads with an event whose lowest bit is set. If that waits, it cancels it and waits for its end. It writes with a record, and hears of
//! the end at its port. When it has written the last byte, it waits in `FlushFileBuffers` until all is read. It closes a pipe while something waits there.
//! `CancelIo` and `SetFileCompletionNotificationModes` it calls only for sockets and other files.
//!
//! `pipe_edges`, `pipe_cancels` and `pipe_stops` ask the same of calls that wait at a pipe without a name.
//!
//! With a letter behind its name (`pipe_operations r`) it asks only the questions of one part. The recording is of all of them. The names have the program's own
//! number in them, and it never prints one.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Nothing hangs on who is faster: whatever has to
//! happen first has happened. Whether something still waits is looked at after half a second. All records and bytes stay where they are up to the program's end.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, GENERIC_READ,
    GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, SetFileCompletionNotificationModes, WriteFile,
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    WRITE_DAC,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{GetThreadContext, CONTEXT};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::{
    CreateNamedPipeW, PeekNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess,
    GetCurrentProcessId, GetExitCodeProcess, ResetEvent, ResumeThread, SetEvent, SuspendThread,
    TerminateProcess, WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, INFINITE,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::{
    CancelIo, CancelIoEx, CreateIoCompletionPort, GetOverlappedResult, GetQueuedCompletionStatus,
    GetQueuedCompletionStatusEx, OVERLAPPED, OVERLAPPED_ENTRY,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 320],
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
#[inline(never)]
unsafe fn writes_line(text: core::fmt::Arguments<'_>) {
    let mut line = Line {
        bytes: [0; 320],
        len: 0,
    };
    let _ = line.write_fmt(text);
    let _ = line.write_str("\r\n");
    let mut written = 0u32;
    WriteFile(
        GetStdHandle(STD_OUTPUT_HANDLE),
        line.bytes.as_ptr(),
        line.len as u32,
        &mut written,
        null_mut(),
    );
}
macro_rules! say {
    ($($text:tt)*) => { writes_line(format_args!($($text)*)) };
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Whatever can go on has done so by then, in milliseconds.
const A_WHILE: u32 = 500;
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 30_000;
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        ExitProcess(9)
    }
}

unsafe fn event(is_set: i32) -> HANDLE {
    let its = CreateEventW(null(), 1, is_set, null());
    needs("an event", !its.is_null());
    its
}

/// How much a pipe holds, as libuv asks for it.
const ROOM: u32 = 65_536;
/// More than that. As much again fits in.
const LONG: u32 = 100_000;

/// Both sides of a new pipe, as `net` makes them.
struct Pair {
    server: HANDLE,
    client: HANDLE,
}
#[inline(never)]
unsafe fn pair() -> Pair {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let mut name = [0u16; 64];
    let mut len = 0;
    for its in br"\\.\pipe\carrick-" {
        name[len] = u16::from(*its);
        len += 1
    }
    for mut number in [
        GetCurrentProcessId() as usize,
        COUNT.fetch_add(1, SeqCst) + 1,
    ] {
        while number > 0 {
            name[len] = u16::from(b'0') + (number % 10) as u16;
            len += 1;
            number /= 10
        }
        name[len] = u16::from(b'-');
        len += 1
    }
    let server = CreateNamedPipeW(
        name.as_ptr(),
        PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | WRITE_DAC | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
        PIPE_UNLIMITED_INSTANCES,
        ROOM,
        ROOM,
        0,
        null(),
    );
    needs("a pipe", server != INVALID_HANDLE_VALUE);
    // A child may have it.
    let goes_along = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let client = CreateFileW(
        name.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        0,
        &goes_along,
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        null_mut(),
    );
    needs("its other side", client != INVALID_HANDLE_VALUE);
    Pair { server, client }
}
impl Pair {
    unsafe fn closes(self) {
        closes(&[self.server, self.client])
    }
}
unsafe fn closes(all: &[HANDLE]) {
    for its in all {
        CloseHandle(*its);
    }
}

const RECORDS: usize = 2_400;
static mut ALL: [OVERLAPPED; RECORDS] = [const { unsafe { zeroed() } }; RECORDS];
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// Where a read writes to: 32 bytes for each record.
const FOR_EACH: usize = 32;
static mut SHORT: [u8; RECORDS * FOR_EACH] = [0; RECORDS * FOR_EACH];

/// How the end of an operation is told.
#[derive(Clone, Copy)]
enum Tells {
    /// By an event.
    Event,
    /// By an event whose lowest bit is set. Then a port hears nothing.
    Quietly,
    /// There is no event.
    Handle,
}
/// One operation.
#[derive(Clone, Copy)]
struct Op {
    of: HANDLE,
    nth: usize,
    event: HANDLE,
}
impl Op {
    unsafe fn new(of: HANDLE, tells: Tells) -> Op {
        let nth = NEXT.fetch_add(1, SeqCst);
        needs("a place for a record", nth < RECORDS);
        let event = match tells {
            Tells::Handle => null_mut(),
            // It's set already, and the call has to take that back.
            _ => event(1),
        };
        let its = Op { of, nth, event };
        (*its.record()).hEvent = match tells {
            Tells::Quietly => (event as usize | 1) as HANDLE,
            _ => event,
        };
        its
    }
    fn record(&self) -> *mut OVERLAPPED {
        (&raw mut ALL).cast::<OVERLAPPED>().wrapping_add(self.nth)
    }
    fn bytes(&self) -> *mut u8 {
        (&raw mut SHORT)
            .cast::<u8>()
            .wrapping_add(self.nth * FOR_EACH)
    }
    unsafe fn is_set(&self) -> bool {
        !self.event.is_null() && WaitForSingleObject(self.event, 0) == 0
    }
    /// The status in its record.
    unsafe fn status(&self) -> usize {
        (&raw const (*self.record()).Internal).read_volatile()
    }
    unsafe fn count(&self) -> usize {
        (&raw const (*self.record()).InternalHigh).read_volatile()
    }
    /// What a call says that begins it.
    unsafe fn begun(self, question: &str, (said, error): (i32, u32), count: u32) -> Op {
        say!("{question}: {said} error {error} count {count}");
        self
    }
    /// What has become of it after half a second at most.
    #[inline(never)]
    unsafe fn now(&self, question: &str) {
        let is_over = if self.event.is_null() {
            WaitForSingleObject(self.of, A_WHILE) == 0
        } else {
            WaitForSingleObject(self.event, A_WHILE) == 0
        };
        self.looks(question, is_over)
    }
    #[inline(never)]
    unsafe fn looks(&self, question: &str, is_over: bool) {
        let mut count = BEFORE;
        let (said, error) = after!(GetOverlappedResult(self.of, self.record(), &mut count, 0));
        say!(
            "{question}: told {is_over}, {said} error {error} count {count}, status {:#x} {}",
            self.status(),
            self.count()
        )
    }
    /// The first bytes that it has read.
    unsafe fn has(&self, question: &str) {
        let mut text = [0u8; 8];
        for (at, to) in text.iter_mut().enumerate() {
            let its = self.bytes().add(at).read_volatile();
            *to = if its == 0 { b'-' } else { its }
        }
        say!("{question} `{}`", core::str::from_utf8(&text).unwrap_or(""))
    }
}
/// Begins to read so many bytes, 32 at most.
#[inline(never)]
unsafe fn reads(question: &str, of: HANDLE, len: u32, tells: Tells) -> Op {
    let its = Op::new(of, tells);
    let mut count = BEFORE;
    let said = after!(ReadFile(of, its.bytes(), len, &mut count, its.record()));
    its.begun(question, said, count)
}
/// Begins to write these bytes, which stay where they are.
#[inline(never)]
unsafe fn writes(question: &str, of: HANDLE, what: *const u8, len: u32, tells: Tells) -> Op {
    let its = Op::new(of, tells);
    let mut count = BEFORE;
    let said = after!(WriteFile(of, what, len, &mut count, its.record()));
    its.begun(question, said, count)
}
/// `LONG` bytes, all the same letter.
#[inline(never)]
fn long(letter: u8) -> *mut u8 {
    static mut LETTERS: [[u8; LONG as usize]; 3] = [[0; LONG as usize]; 3];
    let its = (&raw mut LETTERS)
        .cast::<u8>()
        .wrapping_add(usize::from(letter - b'a') * LONG as usize);
    for at in 0..LONG as usize {
        // SAFETY: there are as many.
        unsafe { its.add(at).write_volatile(letter) }
    }
    its
}
/// Reads up to so many bytes with an operation of its own, and says which letters came first and last.
#[inline(never)]
unsafe fn takes(question: &str, of: HANDLE, len: u32) {
    static mut TO: [u8; 2 * LONG as usize] = [0; 2 * LONG as usize];
    let to = (&raw mut TO).cast::<u8>();
    let its = Op::new(of, Tells::Quietly);
    ResetEvent(its.event);
    let (said, error) = after!(ReadFile(of, to, len, null_mut(), its.record()));
    if said == 0 && error != 997 {
        say!("{question}: 0 error {error}");
        return;
    }
    let is_over = WaitForSingleObject(its.event, A_WHILE) == 0;
    if !is_over {
        CancelIoEx(of, its.record());
    }
    let mut count = 0;
    let (good, last) = after!(GetOverlappedResult(of, its.record(), &mut count, 1));
    if !is_over {
        say!("{question}: it waits, and was cancelled");
        return;
    }
    let at = |nth: u32| char::from(to.add(nth as usize).read_volatile());
    if count == 0 {
        say!("{question}: {said} error {error}, then {good} error {last} count 0")
    } else {
        say!(
            "{question}: {said} error {error}, then {good} error {last} count {count}, from `{}` to `{}`",
            at(0),
            at(count - 1)
        )
    }
}
/// How many bytes can be read.
#[inline(never)]
unsafe fn there(question: &str, of: HANDLE) {
    let mut count = BEFORE;
    let (said, error) = after!(PeekNamedPipe(
        of,
        null_mut(),
        0,
        null_mut(),
        &mut count,
        null_mut()
    ));
    say!("{question}: {said} error {error}, {count}")
}
#[inline(never)]
unsafe fn cancels(question: &str, of: HANDLE, which: *const OVERLAPPED) {
    let (said, error) = after!(CancelIoEx(of, which));
    say!("{question}: {said} error {error}")
}
/// A second handle for the same thing.
unsafe fn copy(of: HANDLE) -> HANDLE {
    let mut its = null_mut();
    let own = GetCurrentProcess();
    let said = DuplicateHandle(own, of, own, &mut its, 0, 0, DUPLICATE_SAME_ACCESS);
    needs("a copy", said != 0);
    its
}

/// Does this on a thread of its own. Whoever calls it waits for the end of that before it lets go of what the thread uses.
unsafe fn elsewhere<F: FnMut()>(does: &mut F) -> HANDLE {
    unsafe extern "system" fn begins<F: FnMut()>(does: *mut c_void) -> u32 {
        (*does.cast::<F>())();
        0
    }
    let does = (does as *mut F).cast();
    let its = CreateThread(null(), 0, Some(begins::<F>), does, 0, null_mut());
    needs("a thread", !its.is_null());
    its
}
unsafe fn has_gone(thread: HANDLE) {
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}

/// Reads: at once or later, with 0 bytes, and several in line.
unsafe fn reading() {
    use Tells::*;
    let five = b"hello".as_ptr();
    let its = pair();
    writes(
        "5 bytes are written, and they fit in",
        its.server,
        five,
        5,
        Event,
    )
    .now("  the write");
    reads("  a read of 0 bytes, and 5 are there", its.client, 0, Event).now("    then");
    let one = reads("  a read of 10 bytes", its.client, 10, Event);
    one.now("    then");
    one.has("    it has");
    let one = reads(
        "a read of 10 bytes, and nothing is there",
        its.client,
        10,
        Event,
    );
    say!("  its event is still set: {}", one.is_set());
    one.now("  a while later");
    writes("  0 bytes come", its.server, five, 0, Event);
    one.now("    the read");
    writes("  5 bytes come", its.server, five, 5, Event);
    one.now("    the read");
    one.has("    it has");
    let one = reads(
        "a read of 0 bytes, and nothing is there",
        its.client,
        0,
        Event,
    );
    one.now("  a while later");
    writes("  0 bytes come", its.server, five, 0, Event);
    one.now("    the read");
    writes("  5 bytes come", its.server, five, 5, Event);
    one.now("    the read");
    there("    so many can be read", its.client);
    takes("    and they are read", its.client, 10);

    let first = reads(
        "two reads of 10 bytes in line, the first",
        its.client,
        10,
        Event,
    );
    let second = reads("  the second", its.client, 10, Event);
    writes("  5 bytes come", its.server, five, 5, Event);
    first.now("    the first");
    second.now("    the second");
    writes("  5 more", its.server, b"world".as_ptr(), 5, Event);
    second.now("    the second");
    first.has("    the first has");
    second.has("    the second has");
    let first = reads("two reads of 4 bytes, the first", its.client, 4, Event);
    let second = reads("  the second", its.client, 4, Event);
    writes(
        "  10 bytes come at once",
        its.server,
        b"abcdefghij".as_ptr(),
        10,
        Event,
    );
    first.now("    the first");
    second.now("    the second");
    first.has("    the first has");
    second.has("    the second has");
    takes("    the rest", its.client, 10);
    let first = reads(
        "a read of 0 bytes, and one of 10 behind it, the first",
        its.client,
        0,
        Event,
    );
    let second = reads("  the second", its.client, 10, Event);
    writes("  5 bytes come", its.server, five, 5, Event);
    first.now("    the first");
    second.now("    the second");
    let first = reads(
        "the other way round, the first of 10 bytes",
        its.client,
        10,
        Event,
    );
    let second = reads("  the second of 0", its.client, 0, Event);
    writes("  5 bytes come", its.server, five, 5, Event);
    first.now("    the first");
    second.now("    the second");
    writes("  5 more", its.server, five, 5, Event);
    second.now("    the second");
    takes("    they are read", its.client, 10);

    let one = reads("a read without an event", its.client, 10, Handle);
    one.now("  the handle");
    writes("  5 bytes come", its.server, five, 5, Event);
    one.now("  the handle");
    for (question, tells) in [
        ("a read, and a thread waits for its end", Event),
        ("the same with the lowest bit", Quietly),
        ("the same without an event", Handle),
    ] {
        let one = reads(question, its.client, 10, tells);
        let mut count = BEFORE;
        let mut said = (0, 0);
        let begins = event(0);
        let mut waits = || {
            SetEvent(begins);
            said = after!(GetOverlappedResult(one.of, one.record(), &mut count, 1))
        };
        let thread = elsewhere(&mut waits);
        WaitForSingleObject(begins, INFINITE);
        let still = WaitForSingleObject(thread, A_WHILE) != 0;
        writes("  5 bytes come", its.server, five, 5, Event);
        has_gone(thread);
        CloseHandle(begins);
        say!(
            "  it waited {still}: {} error {} count {count}",
            said.0,
            said.1
        )
    }
    its.closes();

    // More than anybody has in line. Each wants one byte.
    const MANY: usize = 1_000;
    let its = pair();
    let mut waits = 0;
    let from = NEXT.load(SeqCst);
    let begins = |count: &mut usize| {
        for _ in 0..MANY {
            let one = Op::new(its.client, Handle);
            let (said, error) = after!(ReadFile(one.of, one.bytes(), 1, null_mut(), one.record()));
            *count += usize::from(said == 0 && error == 997)
        }
    };
    begins(&mut waits);
    say!("1000 reads in line: so many wait {waits}");
    static mut IN_LINE: [u8; MANY] = [0; MANY];
    let bytes = (&raw mut IN_LINE).cast::<u8>();
    for nth in 0..MANY {
        bytes.add(nth).write_volatile((nth % 251) as u8)
    }
    let one = writes("  1000 bytes come at once", its.server, bytes, 1_000, Event);
    one.now("    the write");
    let (mut over, mut right) = (0, 0);
    for nth in 0..MANY {
        let one = Op {
            of: its.client,
            nth: from + nth,
            event: null_mut(),
        };
        over += usize::from(one.status() == 0 && one.count() == 1);
        right += usize::from(one.bytes().read_volatile() == (nth % 251) as u8)
    }
    say!("    so many reads are over {over}, and have the byte of their place {right}");
    its.closes()
}

/// Writes: how much fits in, what a long one waits for, and what comes behind it.
unsafe fn writing() {
    use Tells::*;
    let its = pair();
    writes(
        "a write of 65536 bytes",
        its.server,
        long(b'a'),
        ROOM,
        Event,
    )
    .now("  then");
    let one = writes("  one byte more", its.server, long(b'b'), 1, Event);
    one.now("    a while later");
    takes("  one byte is read", its.client, 1);
    one.now("    the second write");
    takes("  the rest is read", its.client, 2 * LONG);

    let one = writes(
        "a write of 100000 bytes",
        its.server,
        long(b'a'),
        LONG,
        Event,
    );
    there("  so many can be read", its.client);
    takes("  34463 are read", its.client, 34_463);
    one.now("    the write");
    takes("  one more", its.client, 1);
    one.now("    the write");
    there("  so many can be read", its.client);
    takes("  the rest", its.client, 2 * LONG);

    let what = long(b'a');
    let one = writes("a write of 100000 bytes", its.server, what, LONG, Event);
    let two = writes("  5 more behind it", its.server, long(b'b'), 5, Event);
    two.now("    a while later");
    for at in 0..LONG as usize {
        what.add(at).write_volatile(b'z')
    }
    takes(
        "  its bytes are other ones now, and 50000 are read",
        its.client,
        50_000,
    );
    takes("  the next 50000", its.client, 50_000);
    one.now("    the first write");
    two.now("    the second write");
    takes("  the rest", its.client, 2 * LONG);

    for (question, len) in [
        ("a write of 100000 bytes, and nothing is read", 0),
        ("a write of 100000 bytes, and 30000 are read", 30_000),
        ("a write of 100000 bytes, and 60000 are read", 60_000),
    ] {
        let one = writes(question, its.server, long(b'a'), LONG, Event);
        let two = writes("  5 more behind it", its.server, long(b'b'), 5, Event);
        if len > 0 {
            takes("  they are read", its.client, len)
        }
        cancels("  the first write is cancelled", its.server, one.record());
        one.now("    the first");
        two.now("    the second");
        there("    so many can be read", its.client);
        takes("    they are read", its.client, 2 * LONG);
        two.now("    the second")
    }

    let one = reads("a read of 10 bytes waits", its.client, 10, Event);
    let two = writes(
        "  65546 bytes are written",
        its.server,
        long(b'a'),
        ROOM + 10,
        Event,
    );
    one.now("    the read");
    two.now("    the write");
    takes("    the rest", its.client, 2 * LONG);
    writes(
        "a write of 0 bytes, and nobody reads",
        its.server,
        long(b'a'),
        0,
        Event,
    )
    .now("  then");
    there("  so many can be read", its.client);
    let one = writes(
        "a write of 100000 bytes",
        its.server,
        long(b'a'),
        LONG,
        Event,
    );
    let two = writes(
        "  a write of 0 bytes behind it",
        its.server,
        long(b'a'),
        0,
        Event,
    );
    two.now("    a while later");
    takes("  all are read", its.client, 2 * LONG);
    one.now("    the first write");
    two.now("    the second write");
    its.closes()
}

/// Cancels: which operations they reach, and who may do it.
unsafe fn cancelling() {
    use Tells::*;
    let five = b"hello".as_ptr();
    let its = pair();
    cancels("nothing waits, and all are cancelled", its.client, null());
    let one = reads("a read waits", its.client, 10, Event);
    let other = Op::new(its.client, Event);
    cancels("  a record that nobody uses", its.client, other.record());
    cancels("  by the other side", its.server, one.record());
    cancels("  all of the other side", its.server, null());
    one.now("    the read");
    cancels("  by its record", its.client, one.record());
    one.now("    the read");
    cancels("  and again", its.client, one.record());
    writes("  5 bytes come", its.server, five, 5, Event);
    takes("    the next read", its.client, 10);
    let one = reads("a read of 0 bytes waits", its.client, 0, Event);
    cancels("  by its record", its.client, one.record());
    one.now("    the read");
    let one = reads("a read waits", its.client, 10, Event);
    writes("  5 bytes come", its.server, five, 5, Event);
    cancels("  and then it's cancelled", its.client, one.record());
    one.now("    the read");
    one.has("    it has");

    let first = reads("two reads in line, the first", its.client, 10, Event);
    let second = reads("  the second", its.client, 10, Event);
    cancels("  the first is cancelled", its.client, first.record());
    first.now("    the first");
    second.now("    the second");
    writes("  5 bytes come", its.server, five, 5, Event);
    second.now("    the second");
    let first = reads("a read waits", its.client, 10, Event);
    let second = writes("  and a long write", its.client, long(b'a'), LONG, Event);
    let third = reads(
        "  and a read by the other side can't wait",
        its.server,
        5,
        Event,
    );
    third.now("    then");
    cancels("  all are cancelled", its.client, null());
    first.now("    the read");
    second.now("    the write");
    takes("    the other side reads", its.server, 2 * LONG);

    let one = reads("a read waits", its.client, 10, Event);
    let copied = copy(its.client);
    cancels("  by a copy of the handle", copied, one.record());
    one.now("    the read");
    CloseHandle(copied);
    for (question, by_record) in [
        ("a read waits, and another thread cancels it", true),
        ("a read waits, and another thread cancels all", false),
    ] {
        let one = reads(question, its.client, 10, Event);
        let mut does = || {
            let which = if by_record { one.record() } else { null_mut() };
            cancels("  that thread", its.client, which)
        };
        has_gone(elsewhere(&mut does));
        one.now("    the read")
    }

    let old = |question: &str| {
        let (said, error) = after!(CancelIo(its.client));
        say!("{question}: {said} error {error}")
    };
    old("nothing waits, `CancelIo`");
    let one = reads("a read waits", its.client, 10, Event);
    let mut does = || {
        let its = reads("  another thread reads too", its.client, 10, Event);
        old("  that thread calls `CancelIo`");
        one.now("    the first read");
        its.now("    its own")
    };
    has_gone(elsewhere(&mut does));
    old("  the first thread calls it");
    one.now("    the first read");

    // As libuv reads: if nothing is there, it takes the read back and waits for its end.
    for comes in [false, true] {
        let one = reads("a read as libuv does it", its.client, 10, Quietly);
        if comes {
            writes("  5 bytes come", its.server, five, 5, Event);
        }
        cancels("  it's cancelled", its.client, one.record());
        let mut count = BEFORE;
        let (said, error) = after!(GetOverlappedResult(one.of, one.record(), &mut count, 1));
        say!("  its end: {said} error {error} count {count}")
    }
    its.closes()
}

/// `GetThreadContext` wants an address that 16 divides.
#[repr(C, align(16))]
struct Place(CONTEXT);
/// What becomes of an operation if somebody goes.
unsafe fn going() {
    use Tells::*;
    let five = b"hello".as_ptr();
    let its = pair();
    let one = reads("a read waits", its.client, 10, Event);
    let zero = reads("  and one of 0 bytes", its.client, 0, Event);
    let write = writes("  and a long write", its.client, long(b'a'), LONG, Event);
    CloseHandle(its.server);
    say!("  the other side goes");
    one.now("    the first read");
    zero.now("    the second read");
    write.now("    the write");
    CloseHandle(its.client);
    let its = pair();
    let one = writes("a long write waits", its.client, long(b'a'), LONG, Event);
    takes("  30000 are read", its.server, 30_000);
    CloseHandle(its.server);
    say!("  the other side goes");
    one.now("    the write");
    CloseHandle(its.client);

    for copied in [false, true] {
        let its = pair();
        let one = reads("a read waits", its.client, 10, Event);
        let zero = reads("  and one of 0 bytes", its.client, 0, Event);
        let write = writes("  and a long write", its.client, long(b'a'), LONG, Event);
        let end = reads("  and a read by the other side", its.server, 10, Event);
        end.now("    then");
        let second = copied.then(|| copy(its.client));
        CloseHandle(its.client);
        say!("  its handle is closed, and there is a copy: {copied}");
        one.now("    the first read");
        zero.now("    the second read");
        write.now("    the write");
        if let Some(second) = second {
            writes("    5 bytes come", its.server, five, 5, Event);
            one.now("    the first read");
            CloseHandle(second);
            say!("  the copy is closed too");
            zero.now("    the second read");
            write.now("    the write")
        }
        there("    so many can the other side read", its.server);
        takes("    it reads", its.server, 2 * LONG);
        takes("    and again", its.server, 10);
        writes("    it writes", its.server, five, 5, Event);
        CloseHandle(its.server);
    }
    let its = pair();
    let one = writes("a long write waits", its.client, long(b'a'), LONG, Event);
    takes("  30000 are read", its.server, 30_000);
    CloseHandle(its.client);
    say!("  its handle is closed");
    one.now("    the write");
    takes("    the other side reads", its.server, 2 * LONG);
    takes("    and again", its.server, 10);
    CloseHandle(its.server);

    for with_port in [false, true] {
        let its = pair();
        let port = with_port.then(|| port(&[(its.client, 7)]));
        let mut ops = None;
        let mut does = || {
            ops = Some([
                reads("a thread begins a read", its.client, 10, Event),
                writes("  and a long write", its.client, long(b'a'), LONG, Event),
            ])
        };
        has_gone(elsewhere(&mut does));
        let Some([read, write]) = ops else { return };
        say!("  the thread has ended, and the handle has a port: {with_port}");
        read.now("    the read");
        write.now("    the write");
        writes("    5 bytes come", its.server, five, 5, Event);
        read.now("    the read");
        takes("    the other side reads", its.server, 2 * LONG);
        write.now("    the write");
        if let Some(port) = port {
            packet("    a packet", port, &[read, write]);
            packet("    a second one", port, &[read, write]);
            CloseHandle(port);
        }
        its.closes()
    }

    for with_port in [false, true] {
        let its = pair();
        let port = with_port.then(|| port(&[(its.client, 7)]));
        let mut op = None;
        let [begun, goes_on] = [event(0), event(0)];
        let mut does = || {
            op = Some(reads("a thread begins a read", its.client, 10, Event));
            SetEvent(begun);
            WaitForSingleObject(goes_on, INFINITE);
        };
        let thread = elsewhere(&mut does);
        WaitForSingleObject(begun, INFINITE);
        SuspendThread(thread);
        // After this one it really stands still.
        let mut place: Place = zeroed();
        // "CONTEXT_CONTROL".
        place.0.ContextFlags = 0x10_0001;
        let stands = GetThreadContext(thread, &mut place.0) != 0;
        let Some(read) = op else { return };
        say!("  the thread is suspended {stands}, and the handle has a port: {with_port}");
        writes("    5 bytes come", its.server, five, 5, Event);
        read.now("    the read");
        read.has("    it has");
        if let Some(port) = port {
            packet("    a packet", port, &[read])
        }
        ResumeThread(thread);
        read.now("    the thread goes on: the read");
        read.has("    it has");
        SetEvent(goes_on);
        has_gone(thread);
        closes(&[begun, goes_on]);
        if let Some(port) = port {
            packet("    a packet", port, &[read]);
            CloseHandle(port);
        }
        its.closes()
    }
}

unsafe fn port(all: &[(HANDLE, usize)]) -> HANDLE {
    let its = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1);
    needs("a port", !its.is_null());
    for (handle, key) in all {
        let same = CreateIoCompletionPort(*handle, its, *key, 0) == its;
        needs("a handle at a port", same)
    }
    its
}
/// The next packet of a port, after half a second at most.
#[inline(never)]
unsafe fn packet(question: &str, port: HANDLE, all: &[Op]) {
    let (mut count, mut key, mut at) = (BEFORE, 0, null_mut());
    let (said, error) = after!(GetQueuedCompletionStatus(
        port, &mut count, &mut key, &mut at, A_WHILE
    ));
    if at.is_null() {
        say!("{question}: none, {said} error {error}");
        return;
    }
    match all.iter().position(|its| core::ptr::eq(its.record(), at)) {
        Some(nth) => say!(
            "{question}: {said} error {error} count {count} key {key}, the record of number {}, status {:#x} {}",
            nth + 1,
            all[nth].status(),
            all[nth].count()
        ),
        None => say!("{question}: {said} error {error} count {count} key {key}, an unknown record"),
    }
}
/// All packets at once, as libuv takes them.
#[inline(never)]
unsafe fn packets(question: &str, port: HANDLE, all: &[Op]) {
    let mut to: [OVERLAPPED_ENTRY; 8] = zeroed();
    let mut count = BEFORE;
    let (said, error) = after!(GetQueuedCompletionStatusEx(
        port,
        to.as_mut_ptr(),
        8,
        &mut count,
        A_WHILE,
        0
    ));
    say!("{question}: {said} error {error}, so many {count}");
    if said == 0 {
        return;
    }
    for its in to.iter().take(count as usize) {
        let which = all
            .iter()
            .position(|op| core::ptr::eq(op.record(), its.lpOverlapped));
        say!(
            "    the record of number {}, count {} key {} status {:#x}",
            which.map_or(0, |nth| nth + 1),
            its.dwNumberOfBytesTransferred,
            its.lpCompletionKey,
            its.Internal
        )
    }
}
/// What a port hears.
unsafe fn hearing() {
    use Tells::*;
    let five = b"hello".as_ptr();
    let its = pair();
    let port_of = port(&[(its.server, 1), (its.client, 2)]);
    let (again, error) = after!(CreateIoCompletionPort(its.server, port_of, 3, 0));
    say!("a handle a second time: {} error {error}", !again.is_null());
    let write = writes("a write that fits in", its.server, five, 5, Handle);
    packet("  the packet", port_of, &[write]);
    packet("  one more", port_of, &[write]);
    let read = reads("a read, and 5 bytes are there", its.client, 10, Handle);
    packet("  the packet", port_of, &[read]);
    let read = reads(
        "a read of 0 bytes, and nothing is there",
        its.client,
        0,
        Handle,
    );
    packet("  the packet", port_of, &[read]);
    let write = writes("  5 bytes come", its.server, five, 5, Quietly);
    packet("  the packet", port_of, &[read, write]);
    packet(
        "  one more, and the write told only its event",
        port_of,
        &[read, write],
    );
    let read = reads(
        "  a read of 0 bytes, and they are there",
        its.client,
        0,
        Handle,
    );
    packet("  the packet", port_of, &[read]);
    let read = reads(
        "  a read with the lowest bit, and they are there",
        its.client,
        10,
        Quietly,
    );
    read.now("    then");
    packet("    the packet", port_of, &[read]);
    let read = reads(
        "a read with an event, and nothing is there",
        its.client,
        10,
        Event,
    );
    writes("  5 bytes come", its.server, five, 5, Quietly);
    read.now("    the read");
    packet("    the packet", port_of, &[read]);
    let read = reads(
        "a read with the lowest bit, and nothing is there",
        its.client,
        10,
        Quietly,
    );
    writes("  5 bytes come", its.server, five, 5, Quietly);
    read.now("    the read");
    packet("    the packet", port_of, &[read]);
    let read = reads("a read waits", its.client, 10, Handle);
    cancels("  it's cancelled", its.client, read.record());
    packet("    the packet", port_of, &[read]);
    let write = writes("a long write waits", its.server, long(b'a'), LONG, Handle);
    takes("  30000 are read", its.client, 30_000);
    packet("    the packet", port_of, &[write]);
    takes("  the rest", its.client, LONG);
    packet("    the packet", port_of, &[write]);
    let copied = copy(its.client);
    let read = reads("a read by a copy of the handle", copied, 10, Handle);
    writes("  5 bytes come", its.server, five, 5, Quietly);
    packet("    the packet", port_of, &[read]);
    CloseHandle(copied);

    let all = [
        reads(
            "three reads in line, the first of 4 bytes",
            its.client,
            4,
            Handle,
        ),
        reads("  the second of 0", its.client, 0, Handle),
        reads("  the third of 4", its.client, 4, Handle),
    ];
    let write = writes(
        "  8 bytes come at once",
        its.server,
        b"abcdefgh".as_ptr(),
        8,
        Handle,
    );
    // The last of them is there by then.
    say!("  the third is over: {}", {
        let mut left = 100;
        while all[2].status() == 0x103 && left > 0 {
            WaitForSingleObject(its_never(), 10);
            left -= 1
        }
        left > 0
    });
    packets("  all packets", port_of, &[all[0], all[1], all[2], write]);
    let read = reads("a read waits", its.client, 10, Handle);
    CloseHandle(its.server);
    say!("  the other side goes");
    packet("    the packet", port_of, &[read]);
    let read = reads("  the next read", its.client, 10, Handle);
    packet("    the packet", port_of, &[read]);
    CloseHandle(its.client);
    CloseHandle(port_of);

    let its = pair();
    let port_of = port(&[(its.client, 2)]);
    let read = reads("a read waits", its.client, 0, Handle);
    let write = writes("  and a long write", its.client, long(b'a'), LONG, Handle);
    CloseHandle(its.client);
    say!("  its handle is closed");
    packets("    all packets", port_of, &[read, write]);
    packets("    and again", port_of, &[read, write]);
    closes(&[its.server, port_of]);

    let sets = |question: &str, handle: HANDLE, modes: u8| {
        let (said, error) = after!(SetFileCompletionNotificationModes(handle, modes));
        say!("{question}: {said} error {error}")
    };
    // 1: "FILE_SKIP_COMPLETION_PORT_ON_SUCCESS". 2: "FILE_SKIP_SET_EVENT_ON_HANDLE".
    for modes in [0, 1, 2, 3] {
        let its = pair();
        let port_of = port(&[(its.client, 2)]);
        say!("with the modes {modes}");
        sets("  they are set", its.client, modes);
        writes("  5 bytes come", its.server, five, 5, Quietly);
        let read = reads("  a read is over at once", its.client, 10, Handle);
        packet("    the packet", port_of, &[read]);
        let is_set = WaitForSingleObject(its.client, 0) == 0;
        say!("    the handle is told {is_set}");
        let read = reads("  a read waits", its.client, 10, Handle);
        let is_set = WaitForSingleObject(its.client, 0) == 0;
        say!("    the handle is told {is_set}");
        writes("  5 bytes come", its.server, five, 5, Quietly);
        packet("    the packet", port_of, &[read]);
        let is_set = WaitForSingleObject(its.client, 0) == 0;
        say!("    the handle is told {is_set}");
        if modes == 1 {
            sets("  no modes", its.client, 0);
            writes("  5 bytes come", its.server, five, 5, Quietly);
            let read = reads("  a read is over at once", its.client, 10, Handle);
            packet("    the packet", port_of, &[read])
        }
        closes(&[port_of]);
        its.closes()
    }
    let its = pair();
    sets("a handle without a port, and the modes 3", its.client, 3);
    sets("modes that nobody has", its.client, 0x80);
    its.closes()
}
/// Nobody ever sets it.
unsafe fn its_never() -> HANDLE {
    static NEVER: AtomicUsize = AtomicUsize::new(0);
    if NEVER.load(SeqCst) == 0 {
        NEVER.store(event(0) as usize, SeqCst)
    }
    NEVER.load(SeqCst) as HANDLE
}

/// `FlushFileBuffers`: who writes the last byte waits until it's read.
unsafe fn flushing() {
    use Tells::*;
    let five = b"hello".as_ptr();
    for goes in [false, true] {
        let its = pair();
        let (said, error) = after!(FlushFileBuffers(its.server));
        say!("nothing is there, and it's flushed: {said} error {error}");
        writes("  5 bytes are written", its.server, five, 5, Event);
        let mut said = (0, 0);
        let begins = event(0);
        let mut does = || {
            SetEvent(begins);
            said = after!(FlushFileBuffers(its.server))
        };
        let thread = elsewhere(&mut does);
        WaitForSingleObject(begins, INFINITE);
        let waits = || WaitForSingleObject(thread, A_WHILE) != 0;
        say!("  a flush waits {}", waits());
        takes("  2 are read", its.client, 2);
        say!("    it waits {}", waits());
        if goes {
            CloseHandle(its.client);
            say!("  the other side goes")
        } else {
            takes("  the rest is read", its.client, 10)
        }
        say!("    it waits {}", waits());
        if waits() {
            // So that it ends in any case.
            CloseHandle(its.client);
        }
        has_gone(thread);
        say!("    it said {} error {}", said.0, said.1);
        closes(&[begins, its.server]);
        if !goes {
            CloseHandle(its.client);
        }
    }
}

/// The program ends, and something of its own waits.
unsafe fn ending() {
    use Tells::*;
    for (question, by_itself) in [("it ends by itself", true), ("it's ended", false)] {
        let its = pair();
        let child = starts(its.client);
        CloseHandle(its.client);
        // It begins its read first and then the write.
        for part in [1, 2] {
            let one = Op::new(its.server, Event);
            let mut count = BEFORE;
            let what = long(b'c');
            let (said, error) =
                after!(ReadFile(its.server, what, 10_000, null_mut(), one.record()));
            needs("something of the child", said != 0 || error == 997);
            let in_time = WaitForSingleObject(one.event, TOO_LONG) == 0;
            needs("something of the child in time", in_time);
            let (said, error) = after!(GetOverlappedResult(one.of, one.record(), &mut count, 0));
            say!("a child reads and writes 100000, part {part} of them is read: {said} error {error} count {count}")
        }
        say!("  {question}");
        if by_itself {
            // That is what it waits for.
            writes("  it hears 1 byte", its.server, b"x".as_ptr(), 1, Event);
        } else {
            TerminateProcess(child, 7);
        }
        let mut code = BEFORE;
        needs("its end", WaitForSingleObject(child, TOO_LONG) == 0);
        GetExitCodeProcess(child, &mut code);
        say!("  it ended with {code}");
        there("  so many can be read", its.server);
        takes("  a read", its.server, 2 * LONG);
        takes("  and again", its.server, 10);
        writes("  a write", its.server, b"x".as_ptr(), 1, Event);
        closes(&[child, its.server])
    }
}
/// The program itself, with `C` behind its name and this for its input.
unsafe fn starts(side: HANDLE) -> HANDLE {
    let mut path = [0u16; 400];
    needs(
        "the program's path",
        GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 400) > 0,
    );
    let mut line = [b'p', b' ', b'C', 0].map(u16::from);
    let mut its: STARTUPINFOW = zeroed();
    its.cb = size_of::<STARTUPINFOW>() as u32;
    its.dwFlags = STARTF_USESTDHANDLES;
    its.hStdInput = side;
    its.hStdOutput = side;
    its.hStdError = side;
    let mut new: PROCESS_INFORMATION = zeroed();
    let said = CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        CREATE_UNICODE_ENVIRONMENT,
        null(),
        null(),
        &its,
        &mut new,
    );
    needs("a child", said != 0);
    CloseHandle(new.hThread);
    new.hProcess
}
/// It says nothing, for its output is the pipe. 8 and 9 say that it couldn't begin.
unsafe fn child() -> u32 {
    let side = GetStdHandle(STD_INPUT_HANDLE);
    let read = Op::new(side, Tells::Event);
    let said = after!(ReadFile(side, read.bytes(), 1, null_mut(), read.record()));
    if said != (0, 997) {
        return 8;
    }
    let write = Op::new(side, Tells::Event);
    let said = after!(WriteFile(
        side,
        long(b'a'),
        LONG,
        null_mut(),
        write.record()
    ));
    if said != (0, 997) {
        return 9;
    }
    WaitForSingleObject(read.event, INFINITE);
    5
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        if only == Some(b'C') {
            ExitProcess(child())
        }
        for (letter, part) in [
            (b'r', reading as unsafe fn()),
            (b'w', writing),
            (b'c', cancelling),
            (b'g', going),
            (b'p', hearing),
            (b'e', ending),
            // The last one, for a flush that never ends would take all others with it.
            (b'f', flushing),
        ] {
            if only.is_none_or(|its| its == letter) {
                part()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

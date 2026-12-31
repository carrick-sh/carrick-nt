//! Clean-room x86_64 Windows console fixture asking about pipes with a name: who may make one and who may open it, how the two sides meet, what the calls
//! say about each side, which names are good, and what a child has of them.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1 (`deps/uv/src/win/pipe.c`, `process-stdio.c`, `process.c` and `fs.c`), and each call here has the flags that it has there:
//! - `child_process` with `'pipe'`, `'overlapped'` and `'ipc'`: a pipe of one instance that must be the first of its name, its other side for the child, and
//!   `ConnectNamedPipe` without a record. The child finds its handles in the start information too.
//! - `net` with a path: four instances of one name that wait for somebody, `CreateFileW` with fewer and fewer rights, and `WaitNamedPipeW` if all are taken.
//! - The end of a stream asks how much of what was written has been read (`FilePipeLocalInformation`), and `address()` for the name (`FileNameInformation`).
//! - `fs.readdir` of the folder of all pipes.
//!
//! `DisconnectNamedPipe` is the only one that Node doesn't call.
//!
//! **What it never prints:** its own number, which is in each name, and so no name, and neither what other pipes there are. Of a number of a process it says
//! only whether it's the one expected.
//!
//! With a letter behind its name (`named_pipes c`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Nothing hangs on who is faster: whatever has to
//! happen first has happened. Something that should wait is looked at after a while that is long enough for anything that can go on.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Wdk::Storage::FileSystem::{
    FileAccessInformation, FileDirectoryInformation, FileModeInformation, FileNameInformation,
    FilePipeLocalInformation, NtQueryDirectoryFile, NtQueryInformationFile,
    FILE_PIPE_LOCAL_INFORMATION,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, GetLastError, SetLastError,
    DUPLICATE_SAME_ACCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileA, CreateFileW, GetFileType, ReadFile, WriteFile, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND, SYNCHRONIZE, WRITE_DAC,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeA, CreateNamedPipeW, DisconnectNamedPipe,
    GetNamedPipeClientProcessId, GetNamedPipeHandleStateW, GetNamedPipeServerProcessId,
    PeekNamedPipe, SetNamedPipeHandleState, WaitNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcessId,
    GetExitCodeProcess, GetStartupInfoW, SetEvent, WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT,
    INFINITE, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetOverlappedResult, GetQueuedCompletionStatus,
    IO_STATUS_BLOCK, OVERLAPPED,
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
const A_WHILE: u32 = 1_000;
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 30_000;
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        ExitProcess(9)
    }
}

/// The longest name, with its zero.
const ROOM: usize = 320;
/// A name of a pipe, with zeros behind it.
struct Name {
    wide: [u16; ROOM],
    len: usize,
}
impl Name {
    /// This text, the program's own number, so that no other run has the same name, and this text.
    #[inline(never)]
    unsafe fn new(begins: &str, rest: Option<&str>) -> Name {
        let mut its = Name {
            wide: [0; ROOM],
            len: 0,
        };
        its.adds(begins);
        if let Some(rest) = rest {
            let mut number = GetCurrentProcessId();
            while number > 0 {
                its.wide[its.len] = u16::from(b'0') + (number % 10) as u16;
                its.len += 1;
                number /= 10
            }
            its.adds("-");
            its.adds(rest)
        }
        its
    }
    fn adds(&mut self, text: &str) {
        for its in text.chars() {
            self.wide[self.len] = its as u16;
            self.len += 1
        }
    }
    fn w(&self) -> *const u16 {
        self.wide.as_ptr()
    }
    /// All of ours that somebody asks for in bytes are ASCII.
    fn bytes(&self) -> [u8; ROOM] {
        self.wide.map(|its| its as u8)
    }
}
const DOT: &str = r"\\.\pipe\";
const MARK: &str = r"\\?\pipe\";
unsafe fn name(begins: &str, rest: &str) -> Name {
    Name::new(begins, Some(rest))
}

const BYTES: u32 = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT;
const SIZE: u32 = 65_536;
/// How `net` makes each of its pipes, and the first one has one flag more.
const OF_NET: u32 = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | WRITE_DAC;
const FIRST: u32 = FILE_FLAG_FIRST_PIPE_INSTANCE;
unsafe fn makes(name: &Name, how: u32, most: u32) -> HANDLE {
    CreateNamedPipeW(name.w(), how, BYTES, most, SIZE, SIZE, 0, null())
}
/// How `child_process` makes one.
#[inline(never)]
unsafe fn makes_for_child(name: &Name, how: u32) -> HANDLE {
    let how = how | FILE_FLAG_OVERLAPPED | WRITE_DAC | FIRST;
    CreateNamedPipeA(name.bytes().as_ptr(), how, BYTES, 1, SIZE, SIZE, 0, null())
}
/// How `net` opens one, first with both rights.
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;
const ONLY_READS: u32 = GENERIC_READ | FILE_WRITE_ATTRIBUTES;
const ONLY_WRITES: u32 = GENERIC_WRITE | FILE_READ_ATTRIBUTES;
unsafe fn opens(name: &Name, rights: u32) -> HANDLE {
    CreateFileW(
        name.w(),
        rights,
        0,
        null(),
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        null_mut(),
    )
}
fn is(handle: HANDLE) -> bool {
    handle != INVALID_HANDLE_VALUE
}
/// Says whether there is a handle, and gives it back.
unsafe fn says(question: &str, (handle, error): (HANDLE, u32)) -> HANDLE {
    say!("{question}: {} error {error}", is(handle));
    handle
}
unsafe fn closes(all: &[HANDLE]) {
    for its in all {
        if is(*its) {
            CloseHandle(*its);
        }
    }
}
unsafe fn event() -> HANDLE {
    let its = CreateEventW(null(), 1, 0, null());
    needs("an event", !its.is_null());
    its
}
unsafe fn record(event: HANDLE) -> OVERLAPPED {
    let mut its: OVERLAPPED = zeroed();
    its.hEvent = event;
    its
}

/// What became of an operation that goes on after its call.
enum Became {
    Refused(u32),
    Over { at_once: bool, count: u32 },
    Failed(u32),
    Waits,
}
impl core::fmt::Display for Became {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Became::Refused(error) => write!(to, "0 error {error}"),
            Became::Over {
                at_once: true,
                count,
            } => write!(to, "1 count {count}"),
            Became::Over { count, .. } => write!(to, "0 error 997, later 1 count {count}"),
            Became::Failed(error) => write!(to, "0 error 997, later 0 error {error}"),
            Became::Waits => write!(to, "0 error 997, and it waits"),
        }
    }
}
/// What became of it in the end. Between two programs nobody knows whether it was over at once, for that hangs on who was faster.
struct InTheEnd(Became);
impl core::fmt::Display for InTheEnd {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Became::Over { count, .. } => write!(to, "in the end 1 count {count}"),
            Became::Refused(error) | Became::Failed(error) => {
                write!(to, "in the end 0 error {error}")
            }
            Became::Waits => write!(to, "it has no end"),
        }
    }
}
/// Waits so long for an operation of a handle that was made for such ones, and then takes it back.
#[inline(never)]
unsafe fn does(handle: HANDLE, limit: u32, call: impl FnOnce(*mut OVERLAPPED) -> i32) -> Became {
    let done = event();
    let mut its = record(done);
    let (good, error) = after!(call(&mut its));
    let mut count = 0;
    let became = if good == 0 && error != 997 {
        Became::Refused(error)
    } else if WaitForSingleObject(done, limit) != 0 {
        CancelIoEx(handle, &its);
        GetOverlappedResult(handle, &its, &mut count, 1);
        Became::Waits
    } else if GetOverlappedResult(handle, &its, &mut count, 0) != 0 {
        Became::Over {
            at_once: good != 0,
            count,
        }
    } else {
        Became::Failed(GetLastError())
    };
    CloseHandle(done);
    became
}
#[inline(never)]
unsafe fn reads(handle: HANDLE, to: &mut [u8], limit: u32) -> Became {
    does(handle, limit, |its| {
        ReadFile(handle, to.as_mut_ptr(), to.len() as u32, null_mut(), its)
    })
}
#[inline(never)]
unsafe fn writes(handle: HANDLE, what: &[u8]) -> Became {
    does(handle, A_WHILE, |its| {
        WriteFile(handle, what.as_ptr(), what.len() as u32, null_mut(), its)
    })
}

/// Who may have which name.
unsafe fn making() {
    let own = name(MARK, "pair");
    let one = says(
        "a pipe for a child, the only one of its name",
        after!(makes_for_child(&own, PIPE_ACCESS_INBOUND)),
    );
    CloseHandle(one);
    let one = says(
        "  closed, and the same again",
        after!(makes_for_child(&own, PIPE_ACCESS_INBOUND)),
    );
    let two = after!(makes_for_child(&own, PIPE_ACCESS_INBOUND));
    closes(&[says("  the name a second time", two)]);
    let two = after!(makes(
        &own,
        PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED | WRITE_DAC,
        1
    ));
    closes(&[says("  and without the flag that it's the first", two)]);
    let two = after!(makes(&own, OF_NET | FIRST, PIPE_UNLIMITED_INSTANCES));
    closes(&[says("  as `net` makes it", two)]);
    let client = says("  its other side", after!(opens(&own, ONLY_WRITES)));
    let two = after!(makes_for_child(&own, PIPE_ACCESS_INBOUND));
    closes(&[says("  the name a second time then", two)]);
    CloseHandle(one);
    let two = after!(makes_for_child(&own, PIPE_ACCESS_INBOUND));
    let two = says("  its server has gone, and the other side is open", two);
    closes(&[client, two]);

    let own = name(DOT, "many");
    let all = PIPE_UNLIMITED_INSTANCES;
    let one = says("a pipe of `net`", after!(makes(&own, OF_NET | FIRST, all)));
    let two = says("  a second one", after!(makes(&own, OF_NET, all)));
    let three = after!(makes(&own, OF_NET | FIRST, all));
    closes(&[says("  one more that must be the first", three)]);
    let three = after!(makes(&own, PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED, all));
    closes(&[says("  one more that only reads", three)]);
    let three = after!(makes(&own, OF_NET, 2));
    closes(&[says("  one more, and it says that there may be two", three)]);
    CloseHandle(one);
    let three = after!(makes(&own, OF_NET | FIRST, all));
    closes(&[says(
        "  the first one has gone, and the next must be the first",
        three,
    )]);
    CloseHandle(two);
    let three = after!(makes(&own, OF_NET, all));
    let three = says(
        "  all have gone, and the next one needn't be the first",
        three,
    );
    closes(&[three]);
    let three = after!(makes(&own, OF_NET | FIRST, all));
    closes(&[says(
        "  all have gone, and the next one must be the first",
        three,
    )]);
}

/// A thread in `WaitNamedPipeW`.
struct Waiter {
    name: *const u16,
    begins: HANDLE,
    said: AtomicU32,
    error: AtomicU32,
}
unsafe extern "system" fn waits(its: *mut c_void) -> u32 {
    let its = &*(its as *const Waiter);
    SetEvent(its.begins);
    let (said, error) = after!(WaitNamedPipeW(its.name, TOO_LONG));
    its.said.store(said as u32, SeqCst);
    its.error.store(error, SeqCst);
    0
}
#[inline(never)]
unsafe fn waits_until(question: &str, name: &Name, then: impl FnOnce()) {
    let its = Waiter {
        name: name.w(),
        begins: event(),
        said: AtomicU32::new(BEFORE),
        error: AtomicU32::new(BEFORE),
    };
    let place = &raw const its as *const c_void;
    let thread = CreateThread(null(), 0, Some(waits), place, 0, null_mut());
    needs("a thread", !thread.is_null());
    WaitForSingleObject(its.begins, INFINITE);
    let still = WaitForSingleObject(thread, A_WHILE) != 0;
    then();
    let ended = WaitForSingleObject(thread, A_WHILE) == 0;
    // It has a limit of its own, so this ends in any case.
    WaitForSingleObject(thread, INFINITE);
    say!(
        "{question}: it waited {still}, and ended then {ended}: {} error {}",
        its.said.load(SeqCst),
        its.error.load(SeqCst)
    );
    closes(&[thread, its.begins])
}
#[inline(never)]
unsafe fn is_free(question: &str, name: &Name) {
    let (said, error) = after!(WaitNamedPipeW(name.w(), 100));
    say!("{question}: {said} error {error}")
}

/// What somebody hears who comes to a pipe.
unsafe fn coming() {
    let own = name(DOT, "comes");
    let all = PIPE_UNLIMITED_INSTANCES;
    says("nobody has made it", after!(opens(&own, BOTH)));
    is_free("  a wait for it", &own);
    let one = makes(&own, OF_NET | FIRST, all);
    needs("a pipe", is(one));
    is_free(
        "one is there, and its server doesn't wait yet: a wait for it",
        &own,
    );
    let first = says("  somebody comes", after!(opens(&own, BOTH)));
    let second = says("  a second one comes", after!(opens(&own, BOTH)));
    closes(&[second]);
    is_free("  a wait for it, of 100 ms", &own);
    let mut two = INVALID_HANDLE_VALUE;
    waits_until("  a long wait, and then a new pipe comes", &own, || {
        two = makes(&own, OF_NET, all)
    });
    let second = says("  a second one comes to that", after!(opens(&own, BOTH)));
    closes(&[first]);
    let third = after!(opens(&own, BOTH));
    closes(&[says(
        "  the first has gone, its server hasn't, and a third comes",
        third,
    )]);
    is_free("  a wait for it", &own);
    closes(&[one]);
    let third = after!(opens(&own, BOTH));
    closes(&[says("  that server has gone too", third)]);
    waits_until("  a long wait, and then the last server goes", &own, || {
        CloseHandle(two);
    });
    let third = after!(opens(&own, BOTH));
    closes(&[says(
        "  no server is left, and the second one is still there",
        third,
    )]);
    is_free("  a wait for it", &own);
    closes(&[second]);

    for (question, how) in [
        ("a server that only reads", PIPE_ACCESS_INBOUND),
        ("a server that only writes", PIPE_ACCESS_OUTBOUND),
        ("a server that does both", PIPE_ACCESS_DUPLEX),
    ] {
        say!("{question}");
        for (who, rights) in [
            ("reads and writes", BOTH),
            ("only reads", ONLY_READS),
            ("only writes", ONLY_WRITES),
        ] {
            let own = name(MARK, "rights");
            let server = makes_for_child(&own, how);
            needs("a pipe", is(server));
            let client = after!(opens(&own, rights | WRITE_DAC));
            say!(
                "  somebody comes who {who}: {} error {}",
                is(client.0),
                client.1
            );
            if !is(client.0) {
                is_free("    the pipe is still free", &own)
            }
            closes(&[client.0, server])
        }
    }

    let own = name(DOT, "gone");
    let mut to = [0u8; 16];
    let pair = || {
        let server = makes(&own, OF_NET | FIRST, all);
        let client = opens(&own, BOTH);
        needs("a pair", is(server) && is(client));
        (server, client)
    };
    for bytes in [0, 5] {
        let (server, client) = pair();
        if bytes > 0 {
            say!("the server writes: {}", writes(server, b"hello"))
        }
        CloseHandle(server);
        say!("the server has gone, and {bytes} bytes are left");
        say!("  a read: {}", reads(client, &mut to, A_WHILE));
        say!("  once more: {}", reads(client, &mut to, A_WHILE));
        say!(
            "  a read of 0 bytes: {}",
            reads(client, &mut to[..0], A_WHILE)
        );
        say!("  a write: {}", writes(client, b"x"));
        state("  its state", client);
        CloseHandle(client);
        let (server, client) = pair();
        if bytes > 0 {
            say!("the other side writes: {}", writes(client, b"hello"))
        }
        CloseHandle(client);
        say!("the other side has gone, and {bytes} bytes are left");
        say!("  a read: {}", reads(server, &mut to, A_WHILE));
        say!("  once more: {}", reads(server, &mut to, A_WHILE));
        say!(
            "  a read of 0 bytes: {}",
            reads(server, &mut to[..0], A_WHILE)
        );
        say!("  a write: {}", writes(server, b"x"));
        state("  its state", server);
        CloseHandle(server);
    }
}

/// One `ConnectNamedPipe` with a record.
struct Meets {
    its: OVERLAPPED,
    server: HANDLE,
}
impl Meets {
    unsafe fn begins(&mut self, question: &str) {
        let (said, error) = after!(ConnectNamedPipe(self.server, &mut self.its));
        say!("{question}: {said} error {error}")
    }
    unsafe fn became(&self, question: &str) {
        let mut count = BEFORE;
        let is_set = WaitForSingleObject(self.its.hEvent, A_WHILE) == 0;
        let (said, error) = after!(GetOverlappedResult(self.server, &self.its, &mut count, 0));
        say!("{question}: its event is set {is_set}, {said} error {error} count {count}")
    }
}
/// What Windows has written there by now.
unsafe fn status(its: *const OVERLAPPED) -> usize {
    (&raw const (*its).Internal).read_volatile()
}
/// The next packet of a port.
#[inline(never)]
unsafe fn packet(question: &str, port: HANDLE, records: &[OVERLAPPED]) {
    let (mut count, mut key, mut at) = (BEFORE, 0, null_mut());
    let (said, error) = after!(GetQueuedCompletionStatus(
        port, &mut count, &mut key, &mut at, A_WHILE
    ));
    if at.is_null() {
        say!("{question}: no packet, {said} error {error}");
        return;
    }
    let which = records.iter().position(|its| core::ptr::eq(its, at));
    match which {
        Some(which) => say!(
            "{question}: {said} error {error} count {count} key {key}, the record of number {}, its status {:#x}",
            which + 1,
            status(at)
        ),
        None => say!("{question}: {said} error {error} count {count} key {key}, an unknown record"),
    }
}
/// How the two sides meet.
unsafe fn meeting() {
    let own = name(DOT, "meets");
    let all = PIPE_UNLIMITED_INSTANCES;
    let server = makes(&own, OF_NET | FIRST, all);
    needs("a pipe", is(server));
    let mut its = Meets {
        its: record(event()),
        server,
    };
    its.begins("the server waits, and nobody has come");
    let mut other = Meets {
        its: record(event()),
        server,
    };
    other.begins("  it waits a second time");
    let mut count = BEFORE;
    let (said, error) = after!(GetOverlappedResult(server, &its.its, &mut count, 0));
    say!("  is it over: {said} error {error}");
    let client = says("  somebody comes", after!(opens(&own, BOTH)));
    its.became("  then");
    other.became("  and the second time");
    other.begins("  the server waits once more");
    let (said, error) = after!(ConnectNamedPipe(server, null_mut()));
    say!("  and without a record: {said} error {error}");
    say!("  the other side writes: {}", writes(client, b"hello"));
    let (said, error) = after!(DisconnectNamedPipe(server));
    say!("  the server sends it away: {said} error {error}");
    let mut to = [0u8; 16];
    say!("    the server reads: {}", reads(server, &mut to, A_WHILE));
    say!("    the server writes: {}", writes(server, b"x"));
    say!(
        "    the other side reads: {}",
        reads(client, &mut to, A_WHILE)
    );
    say!("    the other side writes: {}", writes(client, b"x"));
    state("    the state of the server", server);
    state("    the state of the other side", client);
    let (said, error) = after!(DisconnectNamedPipe(server));
    say!("    and again: {said} error {error}");
    closes(&[says(
        "  somebody comes, and nobody waits",
        after!(opens(&own, BOTH)),
    )]);
    its.begins("  the server waits again");
    let second = says("  somebody comes", after!(opens(&own, BOTH)));
    its.became("  then");
    closes(&[client, second, server]);

    let server = makes(&own, OF_NET | FIRST, all);
    let client = opens(&own, BOTH);
    needs("a pair", is(server) && is(client));
    let mut its = Meets {
        its: record(event()),
        server,
    };
    its.begins("somebody has come, and then the server waits");
    let is_set = WaitForSingleObject(its.its.hEvent, 0) == 0;
    say!(
        "  its event is set {is_set}, its status {:#x}",
        status(&its.its)
    );
    CloseHandle(client);
    its.begins("  and has gone, and then the server waits");
    CloseHandle(server);
    let server = makes(&own, OF_NET | FIRST, all);
    let client = opens(&own, BOTH);
    needs("a pair", is(server) && is(client));
    let (said, error) = after!(ConnectNamedPipe(server, null_mut()));
    say!("the same without a record: {said} error {error}");
    closes(&[client, server]);
    let server = makes_for_child(&own, PIPE_ACCESS_OUTBOUND);
    let client = opens(&own, ONLY_READS);
    needs("a pair", is(server) && is(client));
    let (said, error) = after!(ConnectNamedPipe(server, null_mut()));
    say!("  and the server only writes: {said} error {error}");
    closes(&[client, server]);

    // As `net` does it: four that wait, with a port and no event.
    let port = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1);
    needs("a port", !port.is_null());
    let mut servers = [INVALID_HANDLE_VALUE; 5];
    let mut records: [OVERLAPPED; 5] = zeroed();
    for nth in 0..4 {
        let first = if nth == 0 { FIRST } else { 0 };
        servers[nth] = makes(&own, OF_NET | first, all);
        needs("a pipe", is(servers[nth]));
        let (its, error) = after!(CreateIoCompletionPort(servers[nth], port, nth + 1, 0));
        let same = its == port;
        let (said, begins) = after!(ConnectNamedPipe(servers[nth], &mut records[nth]));
        say!(
            "number {} of four: a port {same} error {error}, it waits: {said} error {begins}",
            nth + 1
        )
    }
    let mut clients = [INVALID_HANDLE_VALUE; 5];
    clients[0] = says("  somebody comes", after!(opens(&own, BOTH)));
    packet("    the packet", port, &records);
    clients[1] = says("  a second one comes", after!(opens(&own, BOTH)));
    packet("    the packet", port, &records);
    servers[4] = makes(&own, OF_NET, all);
    needs("a pipe", is(servers[4]));
    CreateIoCompletionPort(servers[4], port, 5, 0);
    clients[2] = says(
        "  number 5 doesn't wait, and a third one comes",
        after!(opens(&own, BOTH)),
    );
    packet("    the packet", port, &records);
    clients[3] = says("  a fourth one comes", after!(opens(&own, BOTH)));
    packet("    the packet", port, &records);
    clients[4] = says("  a fifth one comes", after!(opens(&own, BOTH)));
    packet("    the packet", port, &records);
    let (said, error) = after!(ConnectNamedPipe(servers[4], &mut records[4]));
    say!("  now number 5 waits: {said} error {error}");
    packet("    the packet", port, &records);
    closes(&clients);
    closes(&servers);
    servers[0] = makes(&own, OF_NET | FIRST, all);
    needs("a pipe", is(servers[0]));
    CreateIoCompletionPort(servers[0], port, 6, 0);
    let (said, error) = after!(ConnectNamedPipe(servers[0], &mut records[0]));
    say!("one waits: {said} error {error}");
    CloseHandle(servers[0]);
    packet("  and is closed: the packet", port, &records);
    CloseHandle(port);
}

/// What `GetNamedPipeHandleState` says.
#[inline(never)]
unsafe fn state(question: &str, handle: HANDLE) {
    let (mut mode, mut count) = (BEFORE, BEFORE);
    let (said, error) = after!(GetNamedPipeHandleStateW(
        handle,
        &mut mode,
        &mut count,
        null_mut(),
        null_mut(),
        null_mut(),
        0
    ));
    say!("{question}: {said} error {error}, mode {mode:#x}, so many of its name {count}")
}
#[inline(never)]
unsafe fn sets(question: &str, handle: HANDLE) {
    let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
    let (said, error) = after!(SetNamedPipeHandleState(handle, &mode, null(), null()));
    say!("{question}: {said} error {error}")
}
/// Whose numbers a side has.
#[inline(never)]
unsafe fn belongs(question: &str, handle: HANDLE, expected: u32) {
    let (mut client, mut server) = (BEFORE, BEFORE);
    let (one, one_error) = after!(GetNamedPipeClientProcessId(handle, &mut client));
    let (two, two_error) = after!(GetNamedPipeServerProcessId(handle, &mut server));
    say!(
        "{question}: the client's {one} error {one_error}, it's the expected one {}; the server's {two} error {two_error}, it's the expected one {}",
        client == expected,
        server == expected
    )
}
/// The local information that the end of a stream asks for.
#[inline(never)]
unsafe fn local(question: &str, handle: HANDLE) {
    let mut block: IO_STATUS_BLOCK = zeroed();
    let mut its: FILE_PIPE_LOCAL_INFORMATION = zeroed();
    let status = NtQueryInformationFile(
        handle,
        &mut block,
        (&raw mut its).cast(),
        size_of::<FILE_PIPE_LOCAL_INFORMATION>() as u32,
        FilePipeLocalInformation,
    );
    say!(
        "{question}: {status:#x}, {} bytes, type {} configuration {} most {:#x} now {}",
        block.Information,
        its.NamedPipeType,
        its.NamedPipeConfiguration,
        its.MaximumInstances,
        its.CurrentInstances
    );
    say!(
        "    in: room {} there {}, out: room {} left {}, state {} end {}",
        its.InboundQuota,
        its.ReadDataAvailable,
        its.OutboundQuota,
        its.WriteQuotaAvailable,
        its.NamedPipeState,
        its.NamedPipeEnd
    )
}
/// Its rights, its mode and its kind.
#[inline(never)]
unsafe fn what(question: &str, handle: HANDLE) {
    let mut block: IO_STATUS_BLOCK = zeroed();
    let (mut rights, mut mode) = (BEFORE, BEFORE);
    let one = NtQueryInformationFile(
        handle,
        &mut block,
        (&raw mut rights).cast(),
        4,
        FileAccessInformation,
    );
    let two = NtQueryInformationFile(
        handle,
        &mut block,
        (&raw mut mode).cast(),
        4,
        FileModeInformation,
    );
    say!(
        "{question}: rights {one:#x} {rights:#x}, mode {two:#x} {mode:#x}, kind {}",
        GetFileType(handle)
    )
}
/// `FileNameInformation`: a length in bytes, and the name behind it.
#[inline(never)]
unsafe fn called(question: &str, handle: HANDLE, own: &Name) {
    #[repr(C, align(8))]
    struct Called {
        len: u32,
        name: [u16; ROOM],
    }
    let mut block: IO_STATUS_BLOCK = zeroed();
    let mut its = Called {
        len: BEFORE,
        name: [0; ROOM],
    };
    let room = size_of::<Called>() as u32;
    let mut asks = |room| {
        NtQueryInformationFile(
            handle,
            &mut block,
            (&raw mut its).cast(),
            room,
            FileNameInformation,
        )
    };
    let little = asks(8);
    let status = asks(room);
    // Behind `\\.\pipe`.
    let given = &own.wide[8..own.len];
    let count = its.len as usize / 2;
    let is_like = |turned: bool| {
        let slash = u16::from(b'/');
        let mut all = its.name[..count.min(ROOM)].iter().zip(given);
        count == given.len()
            && all.all(|(one, other)| match *other {
                its if turned && its == slash => *one == u16::from(b'\\'),
                its => *one == its,
            })
    };
    say!(
        r"{question}: with room for two letters {little:#x}, with more {status:#x}, it's as it was given {}, with each `/` as `\` {}",
        is_like(false),
        is_like(true)
    )
}
/// What the calls say about each side.
unsafe fn looking() {
    let own = name(DOT, "looks");
    let all = PIPE_UNLIMITED_INSTANCES;
    let server = makes(&own, OF_NET | FIRST, all);
    needs("a pipe", is(server));
    let me = GetCurrentProcessId();
    say!("a server, and nobody has come");
    state("  its state", server);
    belongs("  the numbers", server, me);
    local("  more", server);
    called("  its name", server, &own);
    sets("  its mode is set", server);
    let more = makes(&own, OF_NET, all);
    state("  a second one of its name is there: its state", server);
    CloseHandle(more);
    let client = opens(&own, BOTH);
    needs("a client", is(client));
    say!("somebody has come");
    for (who, side) in [("  the server", server), ("  the other side", client)] {
        what(who, side);
        state("    its state", side);
        belongs("    the numbers", side, me);
        local("    more", side);
        called("    its name", side, &own);
        sets("    its mode is set", side);
    }
    say!("the server writes 5 bytes: {}", writes(server, b"hello"));
    local("  the server", server);
    local("  the other side", client);
    let mut there = BEFORE;
    let (said, error) = after!(PeekNamedPipe(
        client,
        null_mut(),
        0,
        null_mut(),
        &mut there,
        null_mut()
    ));
    say!("  how many there are: {said} error {error}, {there}");
    let mut to = [0u8; 16];
    say!(
        "  the other side reads 2: {}",
        reads(client, &mut to[..2], A_WHILE)
    );
    local("  the server", server);
    say!("  and the rest: {}", reads(client, &mut to, A_WHILE));
    local("  the server", server);
    for (question, len) in [("0 bytes", 0), ("10 bytes", 10)] {
        let mut its = record(event());
        let (said, error) = after!(ReadFile(client, to.as_mut_ptr(), len, null_mut(), &mut its));
        say!("the other side waits for {question}: {said} error {error}");
        local("  the server", server);
        CancelIoEx(client, &its);
        let mut count = 0;
        GetOverlappedResult(client, &its, &mut count, 1);
        CloseHandle(its.hEvent);
    }
    closes(&[client, server]);

    say!("as for a child that reads");
    let own = name(MARK, "in");
    let server = makes_for_child(&own, PIPE_ACCESS_DUPLEX);
    let client = for_child(&own, ONLY_READS, 0);
    needs("a pair", is(server) && is(client));
    let other = [("  its server", server), ("  its side", client)];
    for (who, side) in other {
        what(who, side);
        sets("    its mode is set", side)
    }
    closes(&[client, server]);
    say!("as for a child that writes");
    let own = name(MARK, "out");
    let server = makes_for_child(&own, PIPE_ACCESS_INBOUND);
    let client = for_child(&own, ONLY_WRITES, 0);
    needs("a pair", is(server) && is(client));
    let other = [("  its server", server), ("  its side", client)];
    for (who, side) in other {
        what(who, side);
        sets("    its mode is set", side)
    }
    closes(&[client]);
    let client = opens(&own, GENERIC_WRITE);
    say!("  a second one comes after the first: {}", is(client));
    closes(&[client, server]);
    let server = makes_for_child(&own, PIPE_ACCESS_OUTBOUND);
    let client = opens(&own, GENERIC_READ);
    needs("a pair", is(server) && is(client));
    what("a side with the right to read and no more", client);
    sets("  its mode is set", client);
    state("  its state", client);
    closes(&[client, server]);
}

/// One name that somebody else has made as `NAME`.
#[inline(never)]
unsafe fn is_the_same(question: &str, begins: &str, rest: &str) {
    let server = makes(&name(DOT, "Name"), OF_NET | FIRST, PIPE_UNLIMITED_INSTANCES);
    needs("a pipe", is(server));
    let client = says(question, after!(opens(&name(begins, rest), BOTH)));
    closes(&[client, server])
}
/// One name for a new pipe, and whether it can be opened by it.
#[inline(never)]
unsafe fn is_good(question: &str, name: &Name) {
    let server = after!(makes(name, OF_NET | FIRST, PIPE_UNLIMITED_INSTANCES));
    let server = says(question, server);
    if is(server) {
        called("  what it's called", server, name)
    }
    let client = says("  it's opened", after!(opens(name, BOTH)));
    closes(&[client, server])
}
/// Which names are good.
unsafe fn names() {
    let all = PIPE_UNLIMITED_INSTANCES;
    let server = makes(&name(DOT, "Name"), OF_NET | FIRST, all);
    needs("a pipe", is(server));
    let again = after!(makes(&name(DOT, "nAME"), OF_NET | FIRST, all));
    let again = says(
        "the same name in other letters, and it must be the first",
        again,
    );
    closes(&[again, server]);
    for (question, begins, rest) in [
        ("it's opened in other letters", DOT, "nAME"),
        (r"  by `\\?\pipe\`", MARK, "Name"),
        (r"  by `\\.\PIPE\`", r"\\.\PIPE\", "Name"),
        ("  by `//./pipe/`", "//./pipe/", "Name"),
        (r"  by `\\.\pipe/`", r"\\.\pipe/", "Name"),
        (r"  by `\\.\pipe\\`", r"\\.\pipe\\", "Name"),
        (r"  by `\\?\pipe/`", r"\\?\pipe/", "Name"),
        (r"  with a `\` behind it", DOT, r"Name\"),
        ("  with a point behind it", DOT, "Name."),
    ] {
        is_the_same(question, begins, rest)
    }
    for (question, begins, rest) in [
        (r"a name with `\` in it", DOT, r"a\b"),
        (r"  behind `\\?\pipe\`", MARK, r"a\b"),
        ("a name with `/` in it", DOT, "a/b"),
        ("a name with `//./pipe/` before it", "//./pipe/", "a"),
        ("a name with a point behind it", DOT, "a."),
        ("a name with a letter that isn't ASCII", DOT, "\u{e4}"),
        ("no such beginning", "", "a.sock"),
        ("  and a folder", "/tmp/", "a.sock"),
        ("  and a drive", r"C:\", "a.sock"),
        (r"  and `\\.\`", r"\\.\", "a"),
    ] {
        is_good(question, &name(begins, rest))
    }
    is_good(r"only `\\.\pipe\`", &Name::new(DOT, None));
    is_good(r"only `\\.\pipe`", &Name::new(r"\\.\pipe", None));
    for (begins, prefix) in [(DOT, "."), (MARK, "?")] {
        for len in [255, 256, 257, 265, 300] {
            let mut long = name(begins, "");
            while long.len < len {
                long.adds("x")
            }
            say!(r"{len} letters in all, behind `\\{prefix}\pipe\`");
            is_good("  it's made", &long)
        }
    }

    // As `fs.readdir` does it.
    let own = name(DOT, "listed");
    let server = makes(&own, OF_NET | FIRST, all);
    needs("a pipe", is(server));
    for (question, folder) in [
        (r"the folder `\\.\pipe\`", Name::new(DOT, None)),
        (r"the folder `\\.\pipe`", Name::new(r"\\.\pipe", None)),
    ] {
        let folder = after!(CreateFileW(
            folder.w(),
            FILE_LIST_DIRECTORY | SYNCHRONIZE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        ));
        let folder = says(question, folder);
        if is(folder) {
            lists(folder, &own);
            CloseHandle(folder);
        }
    }
    CloseHandle(server);
}
/// Whether this pipe is in the list of all, and what the list says of it. Others there may be, so it never says how many.
#[inline(never)]
unsafe fn lists(folder: HANDLE, own: &Name) {
    // `FILE_DIRECTORY_INFORMATION`: where the next one begins, its attributes, the length of its name in bytes, and the name.
    const ATTRIBUTES: usize = 56;
    const LEN: usize = 60;
    const NAME: usize = 64;
    #[repr(C, align(8))]
    struct Room([u8; 8192]);
    static mut LIST: Room = Room([0; 8192]);
    let room = (&raw mut LIST).cast::<u8>();
    let mut block: IO_STATUS_BLOCK = zeroed();
    let mut found = None;
    let mut first = true;
    let own = &own.wide[DOT.len()..own.len];
    let status = loop {
        let status = NtQueryDirectoryFile(
            folder,
            null_mut(),
            None,
            null(),
            &mut block,
            room.cast(),
            8192,
            FileDirectoryInformation,
            0,
            null(),
            u8::from(first),
        );
        if first {
            say!("  the first part of the list: {status:#x}");
            first = false
        }
        if status < 0 || block.Information == 0 {
            break status;
        }
        let mut at = room;
        loop {
            let word = |place: usize| at.add(place).cast::<u32>().read_unaligned();
            let count = word(LEN) as usize / 2;
            let unit = |nth: usize| at.add(NAME + 2 * nth).cast::<u16>().read_unaligned();
            if count == own.len() && (0..count).all(|nth| unit(nth) == own[nth]) {
                found = Some(word(ATTRIBUTES))
            }
            if word(0) == 0 {
                break;
            }
            at = at.add(word(0) as usize)
        }
    };
    say!("  at its end: {status:#x}");
    match found {
        Some(attributes) => say!("  my pipe is in it, with the attributes {attributes:#x}"),
        None => say!("  my pipe isn't in it"),
    }
}

/// The side of a pipe that a child gets.
#[inline(never)]
unsafe fn for_child(name: &Name, rights: u32, flags: u32) -> HANDLE {
    let goes_along = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    CreateFileA(
        name.bytes().as_ptr(),
        rights | WRITE_DAC,
        0,
        &goes_along,
        OPEN_EXISTING,
        flags,
        null_mut(),
    )
}
/// As C's libraries hand over open files: how many, a byte for each, and a handle for each. `FOPEN | FPIPE` is 9.
const FILES: usize = 4;
type Files = [u8; 4 + FILES + 8 * FILES];
fn file_of(all: &Files, nth: usize) -> HANDLE {
    let mut bytes = [0; 8];
    for (at, to) in bytes.iter_mut().enumerate() {
        *to = all[4 + FILES + 8 * nth + at]
    }
    usize::from_ne_bytes(bytes) as HANDLE
}
/// The program itself, with this letter behind its name.
#[inline(never)]
unsafe fn starts(letter: u8, sides: [HANDLE; FILES]) -> HANDLE {
    let mut files: Files = [0; 4 + FILES + 8 * FILES];
    files[0] = FILES as u8;
    for (nth, side) in sides.iter().enumerate() {
        files[4 + nth] = 9;
        for (at, byte) in (*side as usize).to_ne_bytes().iter().enumerate() {
            files[4 + FILES + 8 * nth + at] = *byte
        }
    }
    let mut path = [0u16; 400];
    needs(
        "the program's path",
        GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 400) > 0,
    );
    let mut line = [u16::from(b'p'), u16::from(b' '), u16::from(letter), 0];
    let mut its: STARTUPINFOW = zeroed();
    its.cb = size_of::<STARTUPINFOW>() as u32;
    its.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
    its.cbReserved2 = files.len() as u16;
    its.lpReserved2 = files.as_mut_ptr();
    // "SW_SHOWDEFAULT".
    its.wShowWindow = 10;
    its.hStdInput = sides[0];
    its.hStdOutput = sides[1];
    its.hStdError = sides[2];
    let mut new: PROCESS_INFORMATION = zeroed();
    let (said, error) = after!(CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        CREATE_UNICODE_ENVIRONMENT,
        null(),
        null(),
        &its,
        &mut new
    ));
    say!("a child starts: {said} error {error}");
    needs("a child", said != 0);
    CloseHandle(new.hThread);
    new.hProcess
}
/// Hands on what a child says, up to the end of its output, and says how that came.
#[inline(never)]
unsafe fn hands_on(from: HANDLE) {
    let mut to = [0u8; 256];
    loop {
        match reads(from, &mut to, TOO_LONG) {
            Became::Over { count, .. } => {
                let mut written = 0;
                WriteFile(
                    GetStdHandle(STD_OUTPUT_HANDLE),
                    to.as_ptr(),
                    count,
                    &mut written,
                    null_mut(),
                );
            }
            Became::Refused(error) | Became::Failed(error) => {
                say!("  the end of its output: error {error}");
                break;
            }
            Became::Waits => {
                say!("  its output has no end");
                break;
            }
        }
    }
}
/// What a child has of them.
unsafe fn children() {
    let all = ["0", "1", "2", "3"].map(|its| name(MARK, its));
    // Its input, its output, its errors and its messages.
    let servers = [
        makes_for_child(&all[0], PIPE_ACCESS_DUPLEX),
        makes_for_child(&all[1], PIPE_ACCESS_INBOUND),
        makes_for_child(&all[2], PIPE_ACCESS_INBOUND),
        makes_for_child(&all[3], PIPE_ACCESS_DUPLEX),
    ];
    let sides = [
        for_child(&all[0], ONLY_READS, 0),
        for_child(&all[1], ONLY_WRITES, 0),
        for_child(&all[2], ONLY_WRITES, 0),
        for_child(&all[3], BOTH, FILE_FLAG_OVERLAPPED),
    ];
    needs(
        "four pairs",
        servers.iter().chain(&sides).all(|its| is(*its)),
    );
    let child = starts(b'C', sides);
    closes(&sides);
    // It hears the end of its input, and says so in its errors. If it had the other side too, that would never come.
    say!("  its input gets 5 bytes: {}", writes(servers[0], b"hello"));
    let mut to = [0u8; 16];
    let read = InTheEnd(reads(servers[2], &mut to[..1], TOO_LONG));
    say!(
        "  it has read them, and says so: {read} `{}`",
        char::from(to[0])
    );
    CloseHandle(servers[0]);
    say!(
        "  its messages get 4 bytes: {}",
        writes(servers[3], b"ping")
    );
    say!(
        "  and it answers: {}",
        InTheEnd(reads(servers[3], &mut to[..4], TOO_LONG))
    );
    hands_on(servers[1]);
    // A program that ends closes one handle after the other. Only when it has ended are all of them closed.
    ends("  it ended with", child);
    say!(
        "  its errors at the end: {}",
        reads(servers[2], &mut to, TOO_LONG)
    );
    say!(
        "  its messages at the end: {}",
        reads(servers[3], &mut to, TOO_LONG)
    );
    closes(&servers[1..]);

    // The same, and somebody here has the other side of its output too.
    let servers = [
        makes_for_child(&all[0], PIPE_ACCESS_DUPLEX),
        makes_for_child(&all[1], PIPE_ACCESS_INBOUND),
    ];
    let sides = [
        for_child(&all[0], ONLY_READS, 0),
        for_child(&all[1], ONLY_WRITES, 0),
    ];
    needs(
        "two pairs",
        servers.iter().chain(&sides).all(|its| is(*its)),
    );
    let child = starts(b'D', [sides[0], sides[1], sides[1], sides[1]]);
    ends("  it says nothing, and ended with", child);
    say!(
        "  its output, and I still have its side: {}",
        reads(servers[1], &mut to, A_WHILE)
    );
    CloseHandle(sides[1]);
    say!(
        "  and now I haven't: {}",
        reads(servers[1], &mut to, A_WHILE)
    );
    say!(
        "  its input, and I still have its side: {}",
        writes(servers[0], b"x")
    );
    CloseHandle(sides[0]);
    say!("  and now I haven't: {}", writes(servers[0], b"x"));
    closes(&servers);
}
#[inline(never)]
unsafe fn ends(question: &str, child: HANDLE) {
    let mut code = BEFORE;
    needs("the child's end", WaitForSingleObject(child, TOO_LONG) == 0);
    GetExitCodeProcess(child, &mut code);
    say!("{question} {code}");
    CloseHandle(child);
}
/// The child: its output goes into a pipe, and the first one hands it on.
unsafe fn child() {
    let mut started: STARTUPINFOW = zeroed();
    GetStartupInfoW(&mut started);
    say!(
        "  the child: so many bytes of files {}, flags {:#x}",
        started.cbReserved2,
        started.dwFlags
    );
    needs(
        "the list of files",
        started.cbReserved2 as usize == size_of::<Files>() && !started.lpReserved2.is_null(),
    );
    let mut files: Files = [0; 4 + FILES + 8 * FILES];
    for (at, to) in files.iter_mut().enumerate() {
        *to = started.lpReserved2.add(at).read()
    }
    say!(
        "    so many files {}, each is an open pipe {}",
        files[0],
        files[4..4 + FILES].iter().all(|its| *its == 9)
    );
    for (nth, (who, which)) in [
        ("its input", STD_INPUT_HANDLE),
        ("its output", STD_OUTPUT_HANDLE),
        ("its errors", STD_ERROR_HANDLE),
    ]
    .into_iter()
    .enumerate()
    {
        say!(
            "    {who} is the one of the list: {}",
            GetStdHandle(which) == file_of(&files, nth)
        )
    }
    let mut maker = 0;
    let messages = file_of(&files, 3);
    GetNamedPipeServerProcessId(messages, &mut maker);
    say!(
        "    the server of its messages is itself: {}",
        maker == GetCurrentProcessId()
    );
    for (nth, who) in ["its input", "its output", "its errors", "its messages"]
        .into_iter()
        .enumerate()
    {
        let side = file_of(&files, nth);
        let mut flags = BEFORE;
        let (said, error) = after!(GetHandleInformation(side, &mut flags));
        say!("    {who}: {said} error {error}, flags {flags:#x}");
        what("      it", side);
        state("      its state", side);
        belongs("      the numbers, and its maker is expected", side, maker);
        sets("      its mode is set", side)
    }
    let mut copy = null_mut();
    let itself = -1isize as HANDLE;
    let input = GetStdHandle(STD_INPUT_HANDLE);
    let (said, error) = after!(DuplicateHandle(
        itself,
        input,
        itself,
        &mut copy,
        0,
        0,
        DUPLICATE_SAME_ACCESS
    ));
    say!("    a copy of its input: {said} error {error}");
    let mut to = [0u8; 16];
    let mut count = BEFORE;
    let (said, error) = after!(ReadFile(copy, to.as_mut_ptr(), 16, &mut count, null_mut()));
    say!("    it reads from the copy: {said} error {error} count {count}");
    WriteFile(
        GetStdHandle(STD_ERROR_HANDLE),
        b"r".as_ptr(),
        1,
        &mut count,
        null_mut(),
    );
    count = BEFORE;
    let (said, error) = after!(ReadFile(copy, to.as_mut_ptr(), 16, &mut count, null_mut()));
    say!("    the input's other side has gone: {said} error {error} count {count}");
    say!(
        "    its messages: {}",
        InTheEnd(reads(messages, &mut to[..4], TOO_LONG))
    );
    say!("    it answers: {}", writes(messages, b"pong"));
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        match only {
            Some(b'C') => {
                child();
                ExitProcess(5)
            }
            Some(b'D') => ExitProcess(6),
            _ => {}
        }
        for (letter, part) in [
            (b'm', making as unsafe fn()),
            (b'c', coming),
            (b'w', meeting),
            (b's', looking),
            (b'n', names),
            (b'h', children),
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

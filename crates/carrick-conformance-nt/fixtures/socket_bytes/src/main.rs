//! Clean-room x86_64 Windows console fixture asking how bytes go between two TCP sockets on 127.0.0.1: when a read or a send is over at once and when it waits,
//! how much a send takes if nobody reads, what the other side hears of a shutdown, a close and a program's end, what a cancel does, and who is told by a packet.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1 (`deps/uv/src/win/tcp.c`, only its line is named) and Go 1.27.5 (`src/...`, where `fd_windows.go` is the one in
//! `internal/poll`).
//! - `WSARecv` with a record and 0 bytes: 573, and Go's `RawRead`, `fd_windows.go` 1301. With a real buffer: Go's `Read`, 635. Without a record, until 10035 says
//!   that nothing is left: 1110.
//! - `WSASend` with a record: 973, and Go's 886. Several pieces in one call: the same line of libuv, and Go's `Writev`, 1007. Without a record, as long as no other
//!   waits: 1025. A send of 0 bytes comes from both, if a program writes nothing. Several sends in line: libuv, for each write of a program.
//! - `WSAGetOverlappedResult`: Go's 315. libuv reads the status in the record instead, so each line has that too.
//! - `shutdown`: of the sending side, 293 and Go's `CloseWrite`; of the receiving side, only Go's `CloseRead`.
//! - `closesocket`: 1546. Before it `CancelIoEx` for the read, 1472, and `CancelIo` for all sends, 1474. `SO_LINGER` with {1, 0}: 613, and Go's `SetLinger(0)`,
//!   `net/sockopt_posix.go` 72.
//! - `CancelIoEx` with a record, by any thread: Go at each deadline and close, `fd_windows.go` 241.
//! - `SO_RCVBUF`: Go's `SetReadBuffer`, `net/sockopt_posix.go` 46. One case has it, so that a send is certainly half in when it's cancelled.
//! - A copy: `WSADuplicateSocketW` and `WSASocketW`, 1326 and 1347, and Go's `net/file_windows.go` 17. `DuplicateHandle`: Go for a file that a child gets,
//!   `syscall/exec_windows.go` 378, and that file may be a socket.
//! - The flags of `SetFileCompletionNotificationModes`: libuv sets both, 194, and Go both or only the second one, `fd_windows.go` 498. An event whose lowest bit is
//!   set: 569 and 969 for a socket whose port is somebody else's, and Go's 298 for one without a port. 0 and 1 are here to see what each flag does.
//!
//! Three things are here only to make sure of something, and nobody on our way needs them: `FIONREAD` and `WSAPoll` wait until bytes have arrived, and
//! `CancelIoEx` without a record is the wider one of the two ways to cancel all. Go has that for pipes, `fd_windows.go` 571.
//!
//! **It talks only to itself, on 127.0.0.1.** Nobody ever listens or connects anywhere else, no name is looked up, and no line has a port. How two sockets come
//! together is the question of `socket_meets`; here that only has to go well.
//!
//! With a letter behind its name (`socket_bytes r`) it asks only the questions of one part. The recording is of all of them. A child of its own is started four
//! times, with a port and a letter behind its name.
//!
//! The lines are like those of `pipe_operations`, so that the two can be laid side by side. Each is `question: what the call says`, where 1 is one that went
//! well, though a socket's own functions say 0 for that. Then comes what has become of it after a second: whether a packet came or its event was set ("told"),
//! what `WSAGetOverlappedResult` says, and the status and the count in the record.
//!
//! **How much fits in hangs on the machine.** So a number of a long send is never said: only 0, "a part" or "all", and of all that fits in only whether it's
//! less than a bound.
//!
//! Nothing hangs on who is faster: bytes that have to be there are waited for. What may never come is looked at after a second. If it can't ask something, it
//! says what, and ends with 9. Then it's no recording.
//!
//! Each part has a case whose answer is known: `r` a read of 10 bytes with 3 there, which has 3, `w` a send of 1 byte, which is over at once, `s` a read of 0
//! bytes after `shutdown`, `c` 1168 if nothing waits, `g` a second port for a socket that has one, which is refused, and a read that was over before its thread
//! ended, `p` a packet for a read that is over at once, without any flag, and `e` the 5 bytes that a child has sent before its end.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetHandleInformation, SetLastError,
    DUPLICATE_SAME_ACCESS, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Networking::WinSock::{
    bind, closesocket, getsockname, ioctlsocket, listen, setsockopt, shutdown, socket,
    WSADuplicateSocketW, WSAGetOverlappedResult, WSAIoctl, WSAPoll, WSARecv, WSASend, WSASocketW,
    WSAStartup, AF_INET, FIONBIO, FIONREAD, INVALID_SOCKET, LINGER, LPFN_ACCEPTEX, LPFN_CONNECTEX,
    POLLRDNORM, SD_RECEIVE, SD_SEND, SIO_GET_EXTENSION_FUNCTION_POINTER, SOCKADDR, SOCKADDR_IN,
    SOCKET, SOCK_STREAM, SOL_SOCKET, SO_LINGER, SO_RCVBUF, SO_UPDATE_ACCEPT_CONTEXT,
    SO_UPDATE_CONNECT_CONTEXT, WSABUF, WSADATA, WSAID_ACCEPTEX, WSAID_CONNECTEX, WSAPOLLFD,
    WSAPROTOCOL_INFOW, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
};
use windows_sys::Win32::Storage::FileSystem::{SetFileCompletionNotificationModes, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess,
    GetCurrentProcessId, GetExitCodeProcess, SetEvent, Sleep, TerminateProcess,
    WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, INFINITE, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::{
    CancelIo, CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatusEx, OVERLAPPED,
    OVERLAPPED_ENTRY,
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
/// What a call says, and the last error after it. The errors of sockets lie in the same place.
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
const TOO_LONG: u32 = 60_000;
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        ExitProcess(9)
    }
}
/// Lets everything arrive that is on its way.
unsafe fn pauses() {
    Sleep(A_WHILE)
}

/// A long send, in bytes.
const LONG: u32 = 1 << 20;
/// No machine takes so many of them if nobody reads.
const MOST: usize = 64;
/// A count of a long operation hangs on the machine, so only a short one is said as it is.
struct Count {
    its: usize,
    of: u32,
}
impl core::fmt::Display for Count {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.of < 1_000 || self.its == 0 || self.its == BEFORE as usize {
            write!(to, "{}", self.its)
        } else if self.its == self.of as usize {
            to.write_str("all")
        } else {
            to.write_str("a part")
        }
    }
}

const RECORDS: usize = 4_000;
/// Records and bytes stay where they are until the program's end, whoever still writes there.
static mut ALL: [OVERLAPPED; RECORDS] = [const { unsafe { zeroed() } }; RECORDS];
static NEXT: AtomicUsize = AtomicUsize::new(0);
/// How many packets of `HOME` each record has had.
static TOLD: [AtomicUsize; RECORDS] = [const { AtomicUsize::new(0) }; RECORDS];
/// Where a read writes to: 32 bytes for each record.
const FOR_EACH: usize = 32;
static mut SHORT: [u8; RECORDS * FOR_EACH] = [0; RECORDS * FOR_EACH];
/// The port of every socket that has no other.
static HOME: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// How the end of an operation is told.
#[derive(Clone, Copy, PartialEq)]
enum Tells {
    /// By an event.
    Event,
    /// By an event whose lowest bit is set. Then a port hears nothing.
    Quietly,
    /// By a packet alone.
    Port,
}
#[derive(Clone, Copy, PartialEq)]
enum Began {
    /// It was over at once.
    Over,
    Waits,
    /// The call refused it.
    Never,
}
/// One operation.
#[derive(Clone, Copy)]
struct Op {
    of: SOCKET,
    nth: usize,
    event: HANDLE,
    len: u32,
    began: Began,
}
fn record(nth: usize) -> *mut OVERLAPPED {
    (&raw mut ALL).cast::<OVERLAPPED>().wrapping_add(nth)
}
impl Op {
    unsafe fn new(of: SOCKET, len: u32, tells: Tells) -> Op {
        let nth = NEXT.fetch_add(1, SeqCst);
        needs("a place for a record", nth < RECORDS);
        let event = if tells == Tells::Port {
            null_mut()
        } else {
            event(false)
        };
        (*record(nth)).hEvent = match tells {
            Tells::Quietly => (event as usize | 1) as HANDLE,
            _ => event,
        };
        Op {
            of,
            nth,
            event,
            len,
            began: Began::Never,
        }
    }
    fn record(&self) -> *mut OVERLAPPED {
        record(self.nth)
    }
    fn bytes(&self) -> *mut u8 {
        (&raw mut SHORT)
            .cast::<u8>()
            .wrapping_add(self.nth * FOR_EACH)
    }
    /// The status in its record.
    unsafe fn status(&self) -> usize {
        (&raw const (*self.record()).Internal).read_volatile()
    }
    unsafe fn count(&self) -> usize {
        (&raw const (*self.record()).InternalHigh).read_volatile()
    }
    fn counted(&self, its: usize) -> Count {
        Count { its, of: self.len }
    }
    unsafe fn begun(&mut self, (said, error): (i32, u32)) {
        self.began = if said == 0 {
            Began::Over
        } else if error == 997 {
            Began::Waits
        } else {
            Began::Never
        }
    }
    /// What a call says that begins it.
    unsafe fn says(&self, question: &str, error: u32, count: u32) {
        say!(
            "{question}: {} error {error} count {}",
            u8::from(self.began == Began::Over),
            self.counted(count as usize)
        )
    }
    /// Whether its end has been told, or is within that time.
    unsafe fn is_told(&self, limit: u32) -> bool {
        if !self.event.is_null() {
            return WaitForSingleObject(self.event, limit) == 0;
        }
        while TOLD[self.nth].load(SeqCst) == 0 {
            let Some(one) = next(HOME.load(SeqCst), limit) else {
                return false;
            };
            let its = (0..RECORDS).find(|nth| core::ptr::eq(record(*nth), one.lpOverlapped));
            needs("the record of a packet", its.is_some());
            TOLD[its.unwrap_or(0)].fetch_add(1, SeqCst);
        }
        true
    }
    /// What has become of it after a second at most.
    #[inline(never)]
    unsafe fn now(&self, question: &str) {
        let is_told = match self.began {
            Began::Never => {
                say!("{question}: it never began");
                return;
            }
            // A packet for this one is there already, or never comes.
            Began::Over => self.is_told(0),
            Began::Waits => self.is_told(A_WHILE),
        };
        let (mut count, mut flags) = (BEFORE, 0);
        let (said, error) = after!(WSAGetOverlappedResult(
            self.of,
            self.record(),
            &mut count,
            0,
            &mut flags
        ));
        say!(
            "{question}: told {is_told}, {} error {error} count {}, status {:#x} {}",
            u8::from(said != 0),
            self.counted(count as usize),
            self.status(),
            self.counted(self.count())
        )
    }
    /// The first bytes that it has read.
    unsafe fn has(&self, question: &str) {
        say!("{question} `{}`", Text::at(self.bytes()))
    }
}
/// Up to 10 bytes, with `-` where there is none.
struct Text([u8; 10]);
impl Text {
    unsafe fn at(from: *const u8) -> Self {
        let mut its = [0u8; 10];
        for (nth, to) in its.iter_mut().enumerate() {
            let byte = from.add(nth).read_volatile();
            *to = if byte.is_ascii_graphic() { byte } else { b'-' }
        }
        Self(its)
    }
}
impl core::fmt::Display for Text {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        to.write_str(core::str::from_utf8(&self.0).unwrap_or(""))
    }
}

unsafe fn event(goes_along: bool) -> HANDLE {
    let its = CreateEventW(null(), 1, 0, null());
    needs("an event", !its.is_null());
    if goes_along {
        let said = SetHandleInformation(its, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        needs("an event for a child", said != 0)
    }
    its
}
const KEY: usize = 7;
unsafe fn new_port() -> HANDLE {
    let its = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 0);
    needs("a port", !its.is_null());
    its
}
unsafe fn next(port: HANDLE, limit: u32) -> Option<OVERLAPPED_ENTRY> {
    let mut one: OVERLAPPED_ENTRY = zeroed();
    let mut count = 0;
    let said = GetQueuedCompletionStatusEx(port, &mut one, 1, &mut count, limit, 0);
    (said != 0 && count == 1).then_some(one)
}

/// Begins to read so many bytes, 32 at most, and says nothing.
unsafe fn begins_read(of: SOCKET, len: u32, tells: Tells) -> (Op, u32, u32) {
    let mut its = Op::new(of, len, tells);
    let buffer = WSABUF {
        len,
        buf: its.bytes(),
    };
    let (mut count, mut flags) = (BEFORE, 0);
    let said = after!(WSARecv(
        of,
        &buffer,
        1,
        &mut count,
        &mut flags,
        its.record(),
        None
    ));
    its.begun(said);
    (its, said.1, count)
}
/// Begins to send these pieces, and says nothing. The bytes stay where they are.
unsafe fn begins_send(of: SOCKET, what: &[(*mut u8, u32)], tells: Tells) -> (Op, u32, u32) {
    let mut pieces = [const {
        WSABUF {
            len: 0,
            buf: null_mut(),
        }
    }; 4];
    let mut len = 0;
    for (piece, (at, its)) in pieces.iter_mut().zip(what) {
        piece.len = *its;
        piece.buf = *at;
        len += its
    }
    let mut its = Op::new(of, len, tells);
    let mut count = BEFORE;
    let said = after!(WSASend(
        of,
        pieces.as_ptr(),
        what.len() as u32,
        &mut count,
        0,
        its.record(),
        None
    ));
    its.begun(said);
    (its, said.1, count)
}
#[inline(never)]
unsafe fn reads_by(question: &str, of: SOCKET, len: u32, tells: Tells) -> Op {
    let (its, error, count) = begins_read(of, len, tells);
    its.says(question, error, count);
    its
}
unsafe fn reads(question: &str, of: SOCKET, len: u32) -> Op {
    reads_by(question, of, len, Tells::Port)
}
#[inline(never)]
unsafe fn sends_at(question: &str, of: SOCKET, what: *mut u8, len: u32) -> Op {
    let (its, error, count) = begins_send(of, &[(what, len)], Tells::Port);
    its.says(question, error, count);
    its
}
/// Begins to send a short text. The call only reads it.
unsafe fn sends(question: &str, of: SOCKET, what: &'static [u8]) -> Op {
    sends_at(question, of, what.as_ptr().cast_mut(), what.len() as u32)
}
/// Sends a short text, and waits until it's there. Nobody else reads meanwhile.
unsafe fn gives(question: &str, from: SOCKET, to: SOCKET, what: &'static [u8]) {
    let one = sends(question, from, what);
    needs("a short send", one.began != Began::Never);
    arrives(to, what.len() as u32)
}
/// Waits until so many bytes can be read.
unsafe fn arrives(at: SOCKET, len: u32) {
    let mut left = TOO_LONG / 10;
    let mut there = 0;
    while left > 0 {
        let said = ioctlsocket(at, FIONREAD, &mut there);
        needs("how much is there", said == 0);
        if there >= len {
            return;
        }
        Sleep(10);
        left -= 1
    }
    needs("bytes that were sent", false)
}
/// Reads without a record, as libuv does it after a read of 0 bytes. 10035 says that nothing is there.
#[inline(never)]
unsafe fn tries(question: &str, of: SOCKET) {
    let mut to = [0u8; 10];
    let (said, error, count) = read_now(of, to.as_mut_ptr(), 10);
    if said {
        let text = Text::at(to.as_ptr());
        say!("{question}: 1 error {error} count {count}, it has `{text}`")
    } else {
        say!("{question}: 0 error {error}")
    }
}
unsafe fn read_now(of: SOCKET, to: *mut u8, len: u32) -> (bool, u32, u32) {
    let buffer = WSABUF { len, buf: to };
    let (mut count, mut flags) = (0, 0);
    let (said, error) = after!(WSARecv(
        of,
        &buffer,
        1,
        &mut count,
        &mut flags,
        null_mut(),
        None
    ));
    (said == 0, error, count)
}
unsafe fn send_now(of: SOCKET, what: *mut u8, len: u32) -> (bool, u32, u32) {
    let buffer = WSABUF { len, buf: what };
    let mut count = 0;
    let (said, error) = after!(WSASend(of, &buffer, 1, &mut count, 0, null_mut(), None));
    (said == 0, error, count)
}

/// `LONG` bytes, all `a`.
unsafe fn long() -> *mut u8 {
    static mut LETTERS: [u8; LONG as usize] = [0; LONG as usize];
    let its = (&raw mut LETTERS).cast::<u8>();
    if its.read_volatile() == 0 {
        for at in (0..LONG as usize).rev() {
            its.add(at).write_volatile(b'a')
        }
    }
    its
}
/// Begins long sends until one still waits after a second. That one, and how many bytes went before it.
#[inline(never)]
unsafe fn stuck(of: SOCKET, tells: Tells) -> (Op, usize) {
    let mut before = 0;
    for _ in 0..MOST {
        let (one, ..) = begins_send(of, &[(long(), LONG)], tells);
        needs("a long send", one.began != Began::Never);
        if one.began == Began::Waits && !one.is_told(A_WHILE) {
            return (one, before);
        }
        needs("a long send that went well", one.status() == 0);
        before += LONG as usize
    }
    needs("a send that waits", false);
    ExitProcess(9)
}
unsafe fn says_stuck(question: &str, of: SOCKET) -> (Op, usize) {
    let its = stuck(of, Tells::Port);
    say!("{question}: it waits, and nobody reads");
    its
}

/// All that somebody has read, and why there is no more: 10035 if nothing came for a second, 0 at the end, or an error.
struct Drained {
    total: usize,
    /// How many of them were `b`, and whether an `a` came behind one.
    others: usize,
    mixed: bool,
    end: u32,
}
/// Reads on as libuv does it.
#[inline(never)]
unsafe fn drains(of: SOCKET) -> Drained {
    static mut TO: [u8; 65_536] = [0; 65_536];
    let to = (&raw mut TO).cast::<u8>();
    let mut its = Drained {
        total: 0,
        others: 0,
        mixed: false,
        end: 0,
    };
    // As often as somebody could be called for nothing.
    let mut left = 10_000;
    loop {
        let (said, error, count) = read_now(of, to, 65_536);
        if said {
            if count == 0 {
                return its;
            }
            its.total += count as usize;
            for nth in 0..count as usize {
                if to.add(nth).read_volatile() == b'b' {
                    its.others += 1
                } else if its.others > 0 {
                    its.mixed = true
                }
            }
            continue;
        }
        its.end = error;
        if error != 10_035 || !hears(of, A_WHILE) {
            return its;
        }
        left -= 1;
        needs("bytes after a call", left > 0)
    }
}
/// Reads so many bytes, which have to come.
unsafe fn reads_exactly(of: SOCKET, mut left: usize) {
    static mut TO: [u8; 65_536] = [0; 65_536];
    while left > 0 {
        let most = left.min(65_536) as u32;
        let (said, error, count) = read_now(of, (&raw mut TO).cast(), most);
        needs(
            "bytes that were sent",
            if said { count > 0 } else { error == 10_035 },
        );
        left -= count as usize;
        if !said {
            needs("bytes in time", hears(of, TOO_LONG))
        }
    }
}
/// Whether something can be read within that time, or an end.
unsafe fn hears(at: SOCKET, limit: u32) -> bool {
    let mut one = WSAPOLLFD {
        fd: at,
        events: POLLRDNORM,
        revents: 0,
    };
    WSAPoll(&mut one, 1, limit as i32) == 1
}
impl Drained {
    /// `before` is what the calls before had taken, and `more` what the ones that waited had besides.
    #[inline(never)]
    unsafe fn says(&self, question: &str, before: usize, more: usize) {
        let how_much = if self.total == before + more {
            "all"
        } else if self.total > before + more {
            "more than there was"
        } else if self.total > before {
            "all that was taken, and a part of what waited"
        } else if self.total == before {
            "all that was taken, and nothing of what waited"
        } else if self.total > 0 {
            "a part of what was taken"
        } else {
            "nothing"
        };
        match self.end {
            0 => say!("{question}: {how_much}, then the end"),
            10_035 => say!("{question}: {how_much}, then nothing more"),
            error => say!("{question}: {how_much}, then error {error}"),
        }
    }
}

/// The functions that aren't in the library's own list.
unsafe fn finds(of: SOCKET, which: &GUID) -> *mut c_void {
    let mut its = null_mut::<c_void>();
    let mut count = 0;
    let said = WSAIoctl(
        of,
        SIO_GET_EXTENSION_FUNCTION_POINTER,
        (which as *const GUID).cast(),
        size_of::<GUID>() as u32,
        (&raw mut its).cast(),
        size_of::<*mut c_void>() as u32,
        &mut count,
        null_mut(),
        None,
    );
    needs("a function", said == 0 && !its.is_null());
    its
}
unsafe fn new_socket() -> SOCKET {
    let its = socket(AF_INET.into(), SOCK_STREAM, 0);
    needs("a socket", its != INVALID_SOCKET);
    let mut yes = 1;
    let said = ioctlsocket(its, FIONBIO, &mut yes);
    needs("one that never waits", said == 0);
    let said = SetHandleInformation(its as HANDLE, HANDLE_FLAG_INHERIT, 0);
    needs("one that nobody inherits", said != 0);
    its
}
/// 127.0.0.1. There is no other address here.
unsafe fn home(port: u16) -> SOCKADDR_IN {
    let mut its: SOCKADDR_IN = zeroed();
    its.sin_family = AF_INET;
    its.sin_port = port.to_be();
    its.sin_addr.S_un.S_addr = u32::from_ne_bytes([127, 0, 0, 1]);
    its
}
unsafe fn bound() -> SOCKET {
    let its = new_socket();
    let at = home(0);
    let said = bind(its, (&raw const at).cast(), size_of::<SOCKADDR_IN>() as i32);
    needs("an address", said == 0);
    its
}
unsafe fn port_of(its: SOCKET) -> u16 {
    let mut at = home(0);
    let mut len = size_of::<SOCKADDR_IN>() as i32;
    let said = getsockname(its, (&raw mut at).cast::<SOCKADDR>(), &mut len);
    needs("its address", said == 0 && at.sin_port != 0);
    u16::from_be(at.sin_port)
}
/// Waits for something that has to go well.
unsafe fn went_well(what: &str, one: &Op) {
    let (mut count, mut flags) = (0, 0);
    needs(what, one.began != Began::Never && one.is_told(TOO_LONG));
    let said = WSAGetOverlappedResult(one.of, one.record(), &mut count, 0, &mut flags);
    needs(what, said != 0)
}
/// One that listens, and an accept that waits there.
struct Awaits {
    listener: SOCKET,
    socket: SOCKET,
    op: Op,
    port: u16,
}
unsafe fn awaits() -> Awaits {
    let listener = bound();
    needs("one that listens", listen(listener, 511) == 0);
    let socket = new_socket();
    let accepts: LPFN_ACCEPTEX = transmute(finds(listener, &WSAID_ACCEPTEX));
    // For two addresses. Nobody looks at them.
    static mut ROOM: [u8; 256] = [0; 256];
    let mut op = Op::new(listener, 0, Tells::Quietly);
    let mut count = 0;
    if let Some(accepts) = accepts {
        let (said, error) = after!(accepts(
            listener,
            socket,
            (&raw mut ROOM).cast(),
            0,
            128,
            128,
            &mut count,
            op.record()
        ));
        op.begun((i32::from(said == 0), error))
    }
    Awaits {
        listener,
        socket,
        op,
        port: port_of(listener),
    }
}
impl Awaits {
    /// The accepted one. The listener goes, so nobody else can come.
    unsafe fn takes(self) -> SOCKET {
        went_well("an accept", &self.op);
        let said = setsockopt(
            self.socket,
            SOL_SOCKET,
            SO_UPDATE_ACCEPT_CONTEXT,
            (&raw const self.listener).cast(),
            size_of::<SOCKET>() as i32,
        );
        needs("its update", said == 0);
        closesocket(self.listener);
        self.socket
    }
}
/// One that has connected to that port.
unsafe fn comes(port: u16) -> SOCKET {
    let its = bound();
    let connects: LPFN_CONNECTEX = transmute(finds(its, &WSAID_CONNECTEX));
    let to = home(port);
    let mut op = Op::new(its, 0, Tells::Quietly);
    let mut count = 0;
    if let Some(connects) = connects {
        let (said, error) = after!(connects(
            its,
            (&raw const to).cast(),
            size_of::<SOCKADDR_IN>() as i32,
            null(),
            0,
            &mut count,
            op.record()
        ));
        op.begun((i32::from(said == 0), error))
    }
    went_well("a connection", &op);
    let said = setsockopt(its, SOL_SOCKET, SO_UPDATE_CONNECT_CONTEXT, null(), 0);
    needs("its update", said == 0);
    its
}
/// A port and both flags, as libuv and Go have it.
unsafe fn joins(its: SOCKET, port: HANDLE, modes: u8) {
    let same = CreateIoCompletionPort(its as HANDLE, port, KEY, 0) == port;
    needs("a socket at a port", same);
    if modes != 0 {
        let said = SetFileCompletionNotificationModes(its as HANDLE, modes);
        needs("its flags", said != 0)
    }
}
/// Two that are connected: the one that is asked about, and the other side.
struct Pair {
    here: SOCKET,
    other: SOCKET,
}
/// Only the other side has a port.
unsafe fn half_pair() -> Pair {
    let waits = awaits();
    let here = comes(waits.port);
    let other = waits.takes();
    joins(other, HOME.load(SeqCst), 3);
    Pair { here, other }
}
unsafe fn pair() -> Pair {
    let its = half_pair();
    joins(its.here, HOME.load(SeqCst), 3);
    its
}
impl Pair {
    unsafe fn closes(self) {
        closesocket(self.here);
        closesocket(self.other);
    }
}

#[inline(never)]
unsafe fn cancels(question: &str, of: SOCKET, which: *const OVERLAPPED) {
    let (said, error) = after!(CancelIoEx(of as HANDLE, which));
    say!("{question}: {said} error {error}")
}
#[inline(never)]
unsafe fn cancels_all(question: &str, of: SOCKET) {
    let (said, error) = after!(CancelIo(of as HANDLE));
    say!("{question}: {said} error {error}")
}
#[inline(never)]
unsafe fn shuts(question: &str, of: SOCKET, which: i32) {
    let (said, error) = after!(shutdown(of, which));
    say!("{question}: {} error {error}", u8::from(said == 0))
}
#[inline(never)]
unsafe fn goes(question: &str, of: SOCKET) {
    let (said, error) = after!(closesocket(of));
    say!("{question}: {} error {error}", u8::from(said == 0))
}
/// Its close breaks the connection off.
unsafe fn breaks_off(of: SOCKET) {
    let how = LINGER {
        l_onoff: 1,
        l_linger: 0,
    };
    let said = setsockopt(
        of,
        SOL_SOCKET,
        SO_LINGER,
        (&raw const how).cast(),
        size_of::<LINGER>() as i32,
    );
    needs("its linger", said == 0)
}

/// Does this on a thread of its own. Whoever calls it waits for the end of that before it lets go of what the thread uses.
unsafe fn elsewhere<F: FnMut()>(does: &mut F) {
    unsafe extern "system" fn begins<F: FnMut()>(does: *mut c_void) -> u32 {
        (*does.cast::<F>())();
        0
    }
    let does = (does as *mut F).cast();
    let its = CreateThread(null(), 0, Some(begins::<F>), does, 0, null_mut());
    needs("a thread", !its.is_null());
    WaitForSingleObject(its, INFINITE);
    CloseHandle(its);
}

const FIVE: &[u8] = b"hello";
/// Reads: at once or later, with 0 bytes, and without a record.
unsafe fn reading() {
    let its = pair();
    gives("3 bytes come", its.other, its.here, b"abc");
    let one = reads("  a read of 10 bytes, and 3 are there", its.here, 10);
    one.now("    then");
    one.has("    it has");
    gives("5 bytes come", its.other, its.here, FIVE);
    reads("  a read of 0 bytes, and 5 are there", its.here, 0).now("    then");
    tries("    a read without a record", its.here);
    tries("    and again, and nothing is there", its.here);
    gives("10 bytes come", its.other, its.here, b"abcdefghij");
    reads("  a read of 4 bytes", its.here, 4).has("    it has");
    tries("    a read without a record", its.here);

    for len in [10, 0] {
        let one = if len > 0 {
            reads("a read of 10 bytes, and nothing is there", its.here, len)
        } else {
            reads("a read of 0 bytes, and nothing is there", its.here, len)
        };
        one.now("  a while later");
        sends("  0 bytes come", its.other, b"");
        one.now("    the read");
        sends("  5 bytes come", its.other, FIVE);
        one.now("    the read");
        if len > 0 {
            one.has("    it has")
        }
        tries("    a read without a record", its.here)
    }
    its.closes()
}

/// Sends without a record until nothing more fits in.
#[inline(never)]
unsafe fn fills(its: &Pair, piece: u32) -> usize {
    let (mut total, mut in_parts, mut end) = (0usize, false, 0);
    let mut first = None;
    // Once more after a second: what has gone on to the other side makes room.
    let mut again = false;
    while total < MOST * LONG as usize {
        let (said, error, count) = send_now(its.here, long(), piece);
        first.get_or_insert(count);
        if !said {
            end = error;
            if again || error != 10_035 {
                break;
            }
            again = true;
            pauses();
            continue;
        }
        again = false;
        total += count as usize;
        in_parts |= count < piece
    }
    say!(
        "sends of {piece} bytes without a record, and nobody reads: the first takes {}, one took only a part {in_parts}, then error {end}",
        Count {
            its: first.unwrap_or(0) as usize,
            of: piece
        }
    );
    say!(
        "  together they took at least 65536 {}, less than 16777216 {}",
        total >= 65_536,
        total < 16_777_216
    );
    total
}
/// Sends: how much fits in, what a long one waits for, and what comes behind it.
unsafe fn writing() {
    let its = pair();
    sends("a send of 1 byte", its.here, b"x").now("  then");
    arrives(its.other, 1);
    tries("  the other side reads", its.other);
    sends("a send of 0 bytes", its.here, b"").now("  then");
    let piece = |its: &'static [u8]| (its.as_ptr().cast_mut(), its.len() as u32);
    let (one, error, count) = begins_send(
        its.here,
        &[piece(b"ab"), piece(b""), piece(b"cde")],
        Tells::Port,
    );
    one.says("a send of 2, 0 and 3 bytes in one call", error, count);
    one.now("  then");
    arrives(its.other, 5);
    tries("  the other side reads", its.other);
    its.closes();

    for piece in [65_536, LONG] {
        let its = pair();
        let total = fills(&its, piece);
        let one = sends("  a send of 1 byte with a record", its.here, b"b");
        one.now("    a while later");
        let all = drains(its.other);
        all.says("  the other side reads", total, 1);
        say!("    in their order {}", all.others == 1 && !all.mixed);
        one.now("    the send");
        let (said, error, count) = send_now(its.here, long(), 1);
        say!(
            "  a send of 1 byte without a record: {} error {error} count {count}",
            u8::from(said)
        );
        its.closes()
    }

    let its = pair();
    let one = sends_at(
        "a send of 1048576 bytes with a record, and nobody reads",
        its.here,
        long(),
        LONG,
    );
    one.now("  a while later");
    drains(its.other).says("  the other side reads", 0, LONG as usize);
    one.now("    the send");
    let (one, before) = says_stuck("one long send after the other", its.here);
    let two = sends("  5 bytes more behind it", its.here, b"bbbbb");
    two.now("    a while later");
    one.now("    the long one");
    let all = drains(its.other);
    all.says("  the other side reads", before, LONG as usize + 5);
    say!("    in their order {}", all.others == 5 && !all.mixed);
    one.now("    the long one");
    two.now("    the one behind it");
    its.closes()
}

/// What the other side hears of a shutdown and of a close.
unsafe fn leaving() {
    // Only the direction of the one that shuts it is over.
    let its = pair();
    let one = reads("a read waits", its.here, 10);
    shuts("  the other side shuts its sending", its.other, SD_SEND);
    one.now("    the read");
    reads("    the next read", its.here, 10).now("      then");
    reads("    a read of 0 bytes", its.here, 0).now("      then");
    tries("    a read without a record", its.here);
    gives("  5 bytes go the other way", its.here, its.other, FIVE);
    tries("    they are read", its.other);
    sends("  the one that shut it sends", its.other, FIVE);
    shuts("  it shuts it again", its.other, SD_SEND);
    let one = reads("  its read waits", its.other, 10);
    shuts("  this side does the same", its.here, SD_SEND);
    one.now("    the read");
    its.closes();

    let its = pair();
    let one = reads("a read of 0 bytes waits", its.here, 0);
    shuts("  the other side shuts its sending", its.other, SD_SEND);
    one.now("    the read");
    tries("    a read without a record", its.here);
    its.closes();

    let its = pair();
    gives("5 bytes come", its.other, its.here, FIVE);
    shuts("  the other side shuts its sending", its.other, SD_SEND);
    goes("  and closes", its.other);
    pauses();
    let one = reads("  a read", its.here, 10);
    one.now("    then");
    one.has("    it has");
    reads("  the next read", its.here, 10).now("    then");
    closesocket(its.here);

    // Go's `CloseRead`.
    let its = pair();
    let one = reads("a read waits", its.here, 10);
    shuts("  its own side shuts its receiving", its.here, SD_RECEIVE);
    one.now("    the read");
    let two = reads("    the next read", its.here, 10);
    two.now("      then");
    sends("  the other side sends", its.other, FIVE);
    one.now("    the first read");
    two.now("    the second read");
    pauses();
    sends("  and once more", its.other, FIVE);
    pauses();
    reads("  the other side reads", its.other, 10).now("    then");
    its.closes();

    for (question, unread, breaks) in [
        ("the other side closes", false, false),
        ("the other side closes, and has 5 bytes unread", true, false),
        ("the other side closes with the linger {1, 0}", false, true),
    ] {
        let its = pair();
        let one = reads("a read waits", its.here, 10);
        if unread {
            gives("  5 bytes go to the other side", its.here, its.other, FIVE)
        }
        if breaks {
            breaks_off(its.other)
        }
        say!("  {question}");
        goes("    its close", its.other);
        one.now("    the read");
        reads("    the next read", its.here, 10).now("      then");
        reads("    a read of 0 bytes", its.here, 0).now("      then");
        tries("    a read without a record", its.here);
        sends("    a send", its.here, FIVE).now("      then");
        pauses();
        sends("    the next send", its.here, FIVE).now("      then");
        reads("    a read after that", its.here, 10).now("      then");
        shuts("    a shutdown of the sending", its.here, SD_SEND);
        closesocket(its.here);
    }

    let its = pair();
    gives("5 bytes come, and nobody reads", its.other, its.here, FIVE);
    breaks_off(its.other);
    goes("  the other side closes with the linger {1, 0}", its.other);
    pauses();
    reads("  a read", its.here, 10).now("    then");
    reads("  the next read", its.here, 10).now("    then");
    closesocket(its.here);

    // Whoever has read nothing has much unread.
    let its = pair();
    let one = reads("a read waits", its.here, 10);
    let (two, _) = says_stuck("  and a long send", its.here);
    goes("  the other side closes", its.other);
    one.now("    the read");
    two.now("    the send");
    sends("    the next send", its.here, FIVE).now("      then");
    closesocket(its.here);

    // Its own operations wait.
    for (question, cancelled, breaks) in [
        ("  its socket is closed", false, false),
        ("  both are cancelled first, as libuv does it", true, false),
        ("  its socket is closed with the linger {1, 0}", false, true),
    ] {
        let its = pair();
        let one = reads("a read waits", its.here, 10);
        let (two, before) = says_stuck("  and a long send", its.here);
        say!("{question}");
        if cancelled {
            cancels("    the read is cancelled", its.here, one.record());
            cancels_all("    and all sends", its.here)
        }
        if breaks {
            breaks_off(its.here)
        }
        goes("    its close", its.here);
        one.now("    the read");
        two.now("    the send");
        pauses();
        drains(its.other).says("  the other side reads", before, LONG as usize);
        closesocket(its.other);
    }
}

/// Cancels: which operations they reach, and what is left of a connection.
unsafe fn cancelling() {
    let its = pair();
    cancels("nothing waits, and all are cancelled", its.here, null());
    cancels_all("  `CancelIo`", its.here);
    for len in [10, 0] {
        let one = if len > 0 {
            reads("a read waits", its.here, len)
        } else {
            reads("a read of 0 bytes waits", its.here, len)
        };
        cancels("  by its record", its.here, one.record());
        one.now("    the read");
        cancels("  and again", its.here, one.record());
        gives("  5 bytes come", its.other, its.here, FIVE);
        tries("    the next read", its.here)
    }
    let one = reads("a read waits", its.here, 10);
    sends("  5 bytes come", its.other, FIVE);
    one.now("    the read");
    cancels("  and then it's cancelled", its.here, one.record());
    one.has("    it has");
    let one = reads("a read waits, and another thread cancels it", its.here, 10);
    let mut does = || cancels("  that thread", its.here, one.record());
    elsewhere(&mut does);
    one.now("    the read");
    its.closes();

    for half in [false, true] {
        let its = pair();
        if half {
            // As Go's `SetReadBuffer`. Then what is read makes little room, and most of the send still waits.
            let to = 65_536i32;
            let said = setsockopt(its.other, SOL_SOCKET, SO_RCVBUF, (&raw const to).cast(), 4);
            needs("room of that size", said == 0)
        }
        let (one, before) = says_stuck("a long send", its.here);
        let mut taken = 0;
        if half {
            // So the first of its own bytes have arrived.
            taken = before + 10;
            reads_exactly(its.other, taken);
            one.now("  10 bytes of it are read")
        }
        cancels("  by its record", its.here, one.record());
        one.now("    the send");
        let two = sends("  a send of 5 bytes after it", its.here, b"bbbbb");
        let all = drains(its.other);
        let long = taken + all.total - all.others;
        say!("  the other side reads what was taken: {}", long >= before);
        say!(
            "    and as much of the long send as its record says: {}",
            long == before + one.count()
        );
        say!(
            "    and the 5 bytes behind it: {}, then {}",
            all.others == 5 && !all.mixed,
            all.end
        );
        two.now("  the send after it");
        sends("  5 bytes go the other way", its.other, FIVE);
        reads("    they are read", its.here, 10).now("      then");
        its.closes()
    }

    for old in [true, false] {
        let its = pair();
        let one = reads("a read waits", its.here, 10);
        let (two, before) = says_stuck("  and a long send", its.here);
        let three = sends("  and 5 bytes behind it", its.here, b"bbbbb");
        if old {
            cancels_all("  `CancelIo`", its.here)
        } else {
            cancels("  `CancelIoEx` for all", its.here, null())
        }
        one.now("    the read");
        two.now("    the long send");
        three.now("    the one behind it");
        let all = drains(its.other);
        say!(
            "  the other side reads as much as the records say: {}, then {}",
            all.total == before + two.count() + three.count(),
            all.end
        );
        its.closes()
    }
}

/// A second handle for the same socket.
#[derive(Clone, Copy)]
enum Copied {
    Handle,
    /// By the record that Winsock makes for it.
    Record,
}
unsafe fn copy(of: SOCKET, how: Copied) -> SOCKET {
    match how {
        Copied::Handle => {
            let mut its = null_mut();
            let own = GetCurrentProcess();
            let from = of as HANDLE;
            let said = DuplicateHandle(own, from, own, &mut its, 0, 0, DUPLICATE_SAME_ACCESS);
            needs("a copy", said != 0);
            its as SOCKET
        }
        Copied::Record => {
            let mut its: WSAPROTOCOL_INFOW = zeroed();
            let said = WSADuplicateSocketW(of, GetCurrentProcessId(), &mut its);
            needs("a record for a copy", said == 0);
            let flags = WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT;
            let its = WSASocketW(-1, -1, -1, &its, 0, flags);
            needs("a copy", its != INVALID_SOCKET);
            its
        }
    }
}
/// What becomes of an operation if a handle or its thread goes.
unsafe fn going() {
    let second = new_port();
    let joins_second = |question: &str, its: SOCKET| {
        let (port, error) = after!(CreateIoCompletionPort(its as HANDLE, second, KEY, 0));
        say!("{question}: {} error {error}", u8::from(!port.is_null()))
    };
    for (question, how) in [
        ("a copy by `DuplicateHandle`", Copied::Handle),
        ("a copy by `WSADuplicateSocketW`", Copied::Record),
    ] {
        let its = pair();
        joins_second("a second port for a socket that has one", its.here);
        let copied = copy(its.here, how);
        say!("{question}");
        joins_second("  a second port for the copy", copied);
        let one = reads("  a read by the copy", copied, 10);
        sends("    5 bytes come", its.other, FIVE);
        one.now("    the read");
        gives("  5 bytes come", its.other, its.here, FIVE);
        reads("  a read by the copy", copied, 10).now("    then");
        let end = reads("  the other side reads", its.other, 10);
        let one = reads("  a read by the first one waits", its.here, 10);
        goes("  the first one is closed", its.here);
        one.now("    its read");
        end.now("    the other side's read");
        sends("  5 bytes come", its.other, FIVE);
        one.now("    the first one's read");
        let two = reads("  a read by the copy", copied, 10);
        two.now("    then");
        goes("  the copy is closed too", copied);
        two.now("    its read");
        end.now("    the other side's read");
        closesocket(its.other);
    }

    for with_port in [true, false] {
        let its = half_pair();
        let tells = if with_port {
            joins(its.here, HOME.load(SeqCst), 3);
            Tells::Port
        } else {
            Tells::Quietly
        };
        say!("a thread begins what follows, and the socket has a port: {with_port}");
        let mut op = None;
        let mut does = || {
            let one = reads_by("  a read", its.here, 10, tells);
            sends("    5 bytes come", its.other, FIVE);
            let mut left = TOO_LONG / 10;
            while one.status() == 0x103 && left > 0 {
                Sleep(10);
                left -= 1
            }
            op = Some(one)
        };
        elsewhere(&mut does);
        let Some(one) = op else { return };
        one.now("    the read is over, and then the thread ends");
        let mut ops = None;
        let mut does = || {
            let one = reads_by("  a read waits", its.here, 10, tells);
            ops = Some((one, stuck(its.here, tells)))
        };
        elsewhere(&mut does);
        let Some((one, (two, before))) = ops else {
            return;
        };
        say!("  and a long send, and the thread ends");
        one.now("    the read");
        two.now("    the send");
        sends("  5 bytes come", its.other, FIVE);
        one.now("    the read");
        let all = drains(its.other);
        all.says("  the other side reads", before, LONG as usize);
        two.now("    the send");
        its.closes()
    }
    CloseHandle(second);
}

/// The next packet of a port, after a second at most.
#[inline(never)]
unsafe fn packet(question: &str, port: HANDLE, of: &Op) {
    let Some(one) = next(port, A_WHILE) else {
        say!("{question}: none");
        return;
    };
    say!(
        "{question}: count {} key {}, its record {}, status {:#x}",
        one.dwNumberOfBytesTransferred,
        one.lpCompletionKey,
        core::ptr::eq(one.lpOverlapped, of.record()),
        of.status()
    )
}
/// What a port hears.
unsafe fn hearing() {
    // 1: "FILE_SKIP_COMPLETION_PORT_ON_SUCCESS". 2: "FILE_SKIP_SET_EVENT_ON_HANDLE".
    for modes in [0, 1, 2, 3] {
        let its = half_pair();
        let port = new_port();
        joins(its.here, port, modes);
        say!("with the flags {modes}");
        gives("  5 bytes come", its.other, its.here, FIVE);
        let one = reads("  a read is over at once", its.here, 10);
        packet("    the packet", port, &one);
        let one = reads("  a read waits", its.here, 10);
        sends("  5 bytes come", its.other, FIVE);
        packet("    the packet", port, &one);
        let one = sends("  a send is over at once", its.here, FIVE);
        packet("    the packet", port, &one);
        let one = reads("  a read waits", its.here, 10);
        cancels("  it's cancelled", its.here, one.record());
        packet("    the packet", port, &one);
        if modes == 0 || modes == 3 {
            for (question, tells) in [
                ("  with an event", Tells::Event),
                ("  with an event and its lowest bit", Tells::Quietly),
            ] {
                say!("{question}");
                gives("    5 bytes come", its.other, its.here, FIVE);
                let one = reads_by("    a read is over at once", its.here, 10, tells);
                say!("      the event is set {}", one.is_told(0));
                packet("      the packet", port, &one);
                let one = reads_by("    a read waits", its.here, 10, tells);
                say!("      the event is set {}", one.is_told(0));
                sends("    5 bytes come", its.other, FIVE);
                say!("      the event is set {}", one.is_told(A_WHILE));
                packet("      the packet", port, &one)
            }
            shuts("  its sending is shut", its.here, SD_SEND);
            let one = sends("  a send is refused", its.here, FIVE);
            packet("    the packet", port, &one)
        }
        its.closes();
        CloseHandle(port);
    }
}

/// What a child does before its end.
const CALM: u8 = b'C';
const BUSY: u8 = b'B';
/// The program ends, and its socket is still open.
unsafe fn ending() {
    for (what, by_itself) in [(CALM, true), (CALM, false), (BUSY, true), (BUSY, false)] {
        let waits = awaits();
        let [ready, go] = [event(true), event(true)];
        let child = starts(waits.port, what, ready, go);
        let other = waits.takes();
        joins(other, HOME.load(SeqCst), 3);
        let mut one = None;
        if what == CALM {
            say!("a child sends 5 bytes, and a read of its own waits");
            arrives(other, 5);
            tries("  they are read", other);
            one = Some(reads("  the next read waits", other, 10))
        } else {
            sends("a child gets 5 bytes and doesn't read them", other, FIVE);
            say!("  one long send of it after the other, until one waits")
        }
        needs("a child that is ready", {
            WaitForSingleObject(ready, TOO_LONG) == 0
        });
        if by_itself {
            say!("  it ends by itself");
            SetEvent(go);
        } else {
            say!("  it's ended");
            needs("its end", TerminateProcess(child, ENDED) != 0);
        }
        needs("its end", WaitForSingleObject(child, TOO_LONG) == 0);
        let mut code = BEFORE;
        GetExitCodeProcess(child, &mut code);
        let is_right = if by_itself {
            (BY_ITSELF..=BY_ITSELF + MOST as u32).contains(&code)
        } else {
            code == ENDED
        };
        needs("a child that has done its part", is_right);
        if let Some(one) = one {
            one.now("    the read")
        } else {
            pauses();
            let all = drains(other);
            if by_itself {
                // Its code says how many were over.
                let before = (code - BY_ITSELF) as usize * LONG as usize;
                all.says("    the other side reads", before, LONG as usize)
            } else {
                say!(
                    "    the other side reads something {}, then {}",
                    all.total > 0,
                    all.end
                )
            }
        }
        reads("    one more read", other, 10).now("      then");
        sends("    a send", other, FIVE).now("      then");
        closesocket(other);
        for its in [child, ready, go] {
            CloseHandle(its);
        }
    }
}
const ENDED: u32 = 7;
/// And as many more as long sends were over.
const BY_ITSELF: u32 = 100;
/// The program itself, with a port and a letter behind its name. Its input and output are these two events.
unsafe fn starts(port: u16, what: u8, ready: HANDLE, go: HANDLE) -> HANDLE {
    let mut path = [0u16; 400];
    let len = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 400);
    needs("the program's path", len > 0 && len < 400);
    let mut line = [0u16; 16];
    line[0] = b'p'.into();
    line[1] = b' '.into();
    let mut rest = port;
    for at in (2..7).rev() {
        line[at] = u16::from(b'0') + rest % 10;
        rest /= 10
    }
    line[7] = b' '.into();
    line[8] = what.into();
    let mut its: STARTUPINFOW = zeroed();
    its.cb = size_of::<STARTUPINFOW>() as u32;
    its.dwFlags = STARTF_USESTDHANDLES;
    its.hStdInput = ready;
    its.hStdOutput = go;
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
/// It says nothing, for its output is an event. 9 says that it couldn't do its part, and 8 that nobody ended it.
unsafe fn child(port: u16, what: u8) -> u32 {
    let its = comes(port);
    joins(its, HOME.load(SeqCst), 3);
    let mut code = BY_ITSELF;
    if what == CALM {
        let (one, ..) = begins_read(its, 10, Tells::Port);
        needs("a read that waits", one.began == Began::Waits);
        let (one, ..) = begins_send(its, &[(FIVE.as_ptr().cast_mut(), 5)], Tells::Port);
        needs("a short send", one.began == Began::Over)
    } else {
        arrives(its, 5);
        let (_, before) = stuck(its, Tells::Port);
        code += (before / LONG as usize) as u32
    }
    SetEvent(GetStdHandle(STD_INPUT_HANDLE));
    if WaitForSingleObject(GetStdHandle(STD_OUTPUT_HANDLE), TOO_LONG) == 0 {
        code
    } else {
        8
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        let mut data: WSADATA = zeroed();
        needs("the beginning", WSAStartup(0x0202, &mut data) == 0);
        HOME.store(new_port(), SeqCst);
        if let Some(what @ (CALM | BUSY)) = only {
            let digits = (2..7).map(|at| u32::from(*line.add(at)).wrapping_sub(48));
            let port = digits.fold(0u32, |all, its| all.wrapping_mul(10).wrapping_add(its));
            needs("a port", len == 9 && port > 0 && port < 65_536);
            ExitProcess(child(port as u16, what))
        }
        for (letter, part) in [
            (b'r', reading as unsafe fn()),
            (b'w', writing),
            (b's', leaving),
            (b'c', cancelling),
            (b'g', going),
            (b'p', hearing),
            (b'e', ending),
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

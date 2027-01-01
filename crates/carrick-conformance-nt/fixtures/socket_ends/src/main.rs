//! Clean-room x86_64 Windows console fixture asking how TCP sockets on 127.0.0.1 end: a `ConnectEx` that is cancelled or whose socket is closed while it waits, what the other side hears of a
//! program's end and of a close with something that waits, and whether the port can be had again at once.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `socket_meets` and `socket_bytes` have asked about the rest, and the calls are made as there, in the way of libuv and of Go. What is new here:
//! - `CancelIoEx` for a `ConnectEx`: Go at each deadline of a `Dial`. `closesocket` while it waits: libuv, if a program destroys a socket that still connects.
//! - `SO_REUSEADDR` and `SO_EXCLUSIVEADDRUSE` before `bind`: servers that begin again at their port.
//!
//! **It talks only to itself, on 127.0.0.1.** Nobody ever listens or connects anywhere else, no name is looked up, and no line has a port.
//!
//! **What makes a `ConnectEx` wait for certain:** it goes to a port that a socket of this program has and at which it doesn't listen. Windows tries several times before it gives up, and that takes
//! longer than a second. The first case of that part says so: it isn't cancelled, still waits after a while, and ends with 10061 (`socket_meets.json`). Before each cancel and each close the record
//! has to say that it waits. If it doesn't, the program ends with 9.
//!
//! With a letter behind its name (`socket_ends n`) it asks only the questions of one part. The recording is of all of them. A child of its own is started eight times, with a port and a letter behind
//! its name. Whatever this program can't do, no child is left: it's ended and waited for first.
//!
//! The lines are like those of `socket_bytes`. Each is `question: what the call says`, where 1 is one that went well, though a socket's own functions say 0 for that. Then comes what has become of it
//! after a second: whether a packet came ("told"), what `WSAGetOverlappedResult` says, and the status and the count in the record.
//!
//! Nothing hangs on who is faster: bytes that have to be there are waited for. What may never come is looked at after a second. A port is asked for twice, at once and after a second. If it can't ask
//! something, it says what, and ends with 9. Then it's no recording.
//!
//! Each part begins with a case whose answer is known: `n` a `ConnectEx` that nobody cancels, `e` a program that ends while its read waits, where the other side hears 10054, `c` a close with nothing
//! that waits, where the other side's read has 0 bytes, and `b` a port that another socket has, which is refused with 10048.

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
    bind, closesocket, getsockname, ioctlsocket, listen, setsockopt, socket,
    WSAGetOverlappedResult, WSAIoctl, WSAPoll, WSARecv, WSASend, WSAStartup, AF_INET, FIONBIO,
    FIONREAD, INVALID_SOCKET, LINGER, LPFN_ACCEPTEX, LPFN_CONNECTEX, POLLRDNORM,
    SIO_GET_EXTENSION_FUNCTION_POINTER, SOCKADDR, SOCKADDR_IN, SOCKET, SOCK_STREAM, SOL_SOCKET,
    SO_EXCLUSIVEADDRUSE, SO_LINGER, SO_REUSEADDR, SO_UPDATE_ACCEPT_CONTEXT,
    SO_UPDATE_CONNECT_CONTEXT, WSABUF, WSADATA, WSAID_ACCEPTEX, WSAID_CONNECTEX, WSAPOLLFD,
};
use windows_sys::Win32::Storage::FileSystem::{SetFileCompletionNotificationModes, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetCurrentProcess, GetExitCodeProcess, SetEvent,
    Sleep, TerminateProcess, WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatusEx, OVERLAPPED, OVERLAPPED_ENTRY,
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
/// A child that still runs.
static CHILD: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        let child = CHILD.swap(null_mut(), SeqCst);
        if !child.is_null() {
            TerminateProcess(child, ENDED);
            WaitForSingleObject(child, TOO_LONG);
        }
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
    /// Nobody has come, or nobody wants it.
    unsafe fn goes(self) {
        closesocket(self.listener);
        closesocket(self.socket);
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

const FIVE: &[u8] = b"hello";

/// `ConnectEx` for a socket that is bound and has its port.
unsafe fn connects(question: &str, its: SOCKET, port: u16) -> Op {
    let call: LPFN_CONNECTEX = transmute(finds(its, &WSAID_CONNECTEX));
    let to = home(port);
    let mut op = Op::new(its, 0, Tells::Port);
    let mut count = BEFORE;
    if let Some(call) = call {
        let (said, error) = after!(call(
            its,
            (&raw const to).cast(),
            size_of::<SOCKADDR_IN>() as i32,
            null(),
            0,
            &mut count,
            op.record()
        ));
        op.begun((i32::from(said == 0), error));
        op.says(question, error, count)
    }
    op
}
/// It has to wait now. Otherwise the question isn't the one that stands here.
unsafe fn waits(what: &str, one: &Op) {
    needs(what, one.began == Began::Waits && one.status() == 0x103)
}
/// A `ConnectEx` that is cancelled, or whose socket is closed.
unsafe fn connecting() {
    // Nobody else can listen at this port, and nobody does.
    let silent = bound();
    let nowhere = port_of(silent);

    let its = bound();
    joins(its, HOME.load(SeqCst), 3);
    let one = connects("it connects, and nobody listens there", its, nowhere);
    Sleep(300);
    say!("  a while later it waits: {}", one.status() == 0x103);
    needs("an end by itself", one.is_told(TOO_LONG));
    one.now("  in the end");
    closesocket(its);

    for modes in [3, 0] {
        say!("with the flags {modes}");
        for how in [Ends::Record, Ends::All] {
            let its = bound();
            joins(its, HOME.load(SeqCst), modes);
            let one = connects("  it connects, and nobody listens there", its, nowhere);
            waits("a connect that waits", &one);
            match how {
                Ends::Record => cancels("    it's cancelled by its record", its, one.record()),
                Ends::All => cancels("    all are cancelled", its, null()),
            }
            one.now("      it");
            cancels("    and again", its, one.record());
            more("    another packet", &one);
            let one = connects(
                "    the same socket once more, and nobody listens",
                its,
                nowhere,
            );
            if one.began == Began::Waits {
                waits("a connect that waits", &one);
                cancels("      it's cancelled", its, one.record())
            }
            one.now("      it");
            let to = awaits();
            let one = connects("    the same socket, and somebody listens", its, to.port);
            in_the_end("      it", &one);
            if one.began != Began::Never && one.status() == 0 {
                let (said, error) = after!(setsockopt(
                    its,
                    SOL_SOCKET,
                    SO_UPDATE_CONNECT_CONTEXT,
                    null(),
                    0
                ));
                say!("      its update: {} error {error}", u8::from(said == 0));
                let other = to.takes();
                joins(other, HOME.load(SeqCst), 3);
                gives("      5 bytes go there", its, other, FIVE);
                tries("        they are read", other);
                closesocket(other);
            } else {
                to.goes()
            }
            goes("    its close", its)
        }
        let its = bound();
        let port = port_of(its);
        joins(its, HOME.load(SeqCst), modes);
        let one = connects("  it connects, and nobody listens there", its, nowhere);
        waits("a connect that waits", &one);
        goes("    its socket is closed", its);
        one.now("      it");
        more("    another packet", &one);
        asks_for("    its own port", port, Wish::Nothing);
        pair().closes()
    }
    closesocket(silent);
}
#[derive(Clone, Copy)]
enum Ends {
    Record,
    All,
}
/// The same as `now`, for something that may take longer, or never comes to an end. Nobody knows that of a socket whose first connection was cancelled.
unsafe fn in_the_end(question: &str, one: &Op) {
    if one.began == Began::Waits {
        one.is_told(10 * A_WHILE);
    }
    one.now(question)
}
/// Whether this record gets one more packet within a second.
unsafe fn more(question: &str, one: &Op) {
    let before = TOLD[one.nth].load(SeqCst);
    while let Some(other) = next(HOME.load(SeqCst), A_WHILE) {
        let its = (0..RECORDS).find(|nth| core::ptr::eq(record(*nth), other.lpOverlapped));
        needs("the record of a packet", its.is_some());
        TOLD[its.unwrap_or(0)].fetch_add(1, SeqCst);
    }
    say!("{question}: {}", TOLD[one.nth].load(SeqCst) > before)
}

/// What a child has done before its end.
const READS: u8 = b'R';
const NOTHING: u8 = b'N';
const UNREAD: u8 = b'U';
const SENT: u8 = b'S';
/// The program ends, and its socket is still open.
unsafe fn ending() {
    for (what, question) in [
        (READS, "a child's read waits"),
        (NOTHING, "nothing of a child waits, and nothing is unread"),
        (UNREAD, "a child has 5 bytes unread"),
        (SENT, "a child has sent 5 bytes, and nobody has read them"),
    ] {
        for by_itself in [true, false] {
            let waits = awaits();
            let [ready, go] = [event(true), event(true)];
            let child = starts(waits.port, what, ready, go);
            CHILD.store(child, SeqCst);
            let other = waits.takes();
            joins(other, HOME.load(SeqCst), 3);
            say!("{question}");
            if what == UNREAD {
                let one = sends("  they are sent", other, FIVE);
                needs("a short send", one.began == Began::Over)
            }
            let one = (what != SENT).then(|| reads("  the other side reads", other, 10));
            needs("a child that is ready", {
                WaitForSingleObject(ready, TOO_LONG) == 0
            });
            if let Some(one) = &one {
                self::waits("a read that waits", one)
            }
            let code = if by_itself {
                say!("  the child ends by itself");
                SetEvent(go);
                BY_ITSELF
            } else {
                say!("  the child is ended");
                needs("its end", TerminateProcess(child, ENDED) != 0);
                ENDED
            };
            needs("its end", WaitForSingleObject(child, TOO_LONG) == 0);
            CHILD.store(null_mut(), SeqCst);
            let mut its = BEFORE;
            GetExitCodeProcess(child, &mut its);
            needs("a child that has done its part", its == code);
            if let Some(one) = one {
                one.now("    that read")
            } else {
                pauses()
            }
            for _ in 0..2 {
                let one = reads("    one more read", other, 10);
                one.now("      then");
                if one.began != Began::Never {
                    one.has("      it has")
                }
            }
            for _ in 0..2 {
                sends("    a send", other, FIVE).now("      then");
                // So that an answer to it is there.
                pauses()
            }
            closesocket(other);
            for its in [child, ready, go] {
                CloseHandle(its);
            }
        }
    }
}
const ENDED: u32 = 7;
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
    match what {
        READS => {
            let (one, ..) = begins_read(its, 10, Tells::Port);
            waits("a read that waits", &one)
        }
        UNREAD => arrives(its, 5),
        SENT => {
            let (one, ..) = begins_send(its, &[(FIVE.as_ptr().cast_mut(), 5)], Tells::Port);
            needs("a short send", one.began == Began::Over)
        }
        _ => {}
    }
    SetEvent(GetStdHandle(STD_INPUT_HANDLE));
    if WaitForSingleObject(GetStdHandle(STD_OUTPUT_HANDLE), TOO_LONG) == 0 {
        BY_ITSELF
    } else {
        8
    }
}

/// A second handle for the same socket.
unsafe fn copy(of: SOCKET) -> SOCKET {
    let mut its = null_mut();
    let own = GetCurrentProcess();
    let from = of as HANDLE;
    let said = DuplicateHandle(own, from, own, &mut its, 0, 0, DUPLICATE_SAME_ACCESS);
    needs("a copy", said != 0);
    its as SOCKET
}
/// All that the other side still hears: what is there, and then one more read and one more send.
unsafe fn hears_all(other: SOCKET, before: usize, more: usize) {
    pauses();
    drains(other).says("  the other side reads", before, more);
    reads("  one more read of it", other, 10).now("    then");
    sends("  a send of it", other, FIVE).now("    then");
}
/// A close, and something still waits.
unsafe fn closing() {
    let its = pair();
    say!("nothing waits");
    let one = reads("  the other side reads", its.other, 10);
    waits("a read that waits", &one);
    goes("  its socket is closed", its.here);
    one.now("    the other side's read");
    sends("  a send of the other side", its.other, FIVE).now("    then");
    closesocket(its.other);

    let its = pair();
    say!("a long send, and nobody reads");
    let (one, ..) = begins_send(its.here, &[(long(), LONG)], Tells::Port);
    needs("a long send that is over at once", one.began == Began::Over);
    say!("  it's over at once");
    goes("  its socket is closed", its.here);
    one.now("    the send");
    hears_all(its.other, LONG as usize, 0);
    closesocket(its.other);

    for (question, copies) in [
        ("without a copy", Copies::None),
        ("with a copy that stays", Copies::Stays),
        ("with a copy that is closed too", Copies::GoesToo),
    ] {
        let its = pair();
        say!("a send waits, and its socket is closed, {question}");
        let (one, before) = says_stuck("  a long send", its.here);
        let copied = match copies {
            Copies::None => None,
            Copies::Stays | Copies::GoesToo => Some(copy(its.here)),
        };
        waits("a send that waits", &one);
        goes("  its socket is closed", its.here);
        one.now("    the send");
        if let (Copies::GoesToo, Some(copied)) = (copies, copied) {
            goes("  the copy is closed", copied);
            one.now("    the send")
        }
        hears_all(its.other, before, LONG as usize);
        one.now("    the send");
        if let (Copies::Stays, Some(copied)) = (copies, copied) {
            sends("  the copy sends", copied, FIVE).now("    then");
            goes("  the copy is closed", copied);
            pauses();
            reads("  the other side reads", its.other, 10).now("    then");
            reads("  and again", its.other, 10).now("    then")
        }
        closesocket(its.other);
    }

    for (question, copies) in [
        ("without a copy", Copies::None),
        ("with a copy that stays", Copies::Stays),
        ("with a copy that is closed too", Copies::GoesToo),
    ] {
        let its = pair();
        say!("a read of 0 bytes waits, and its socket is closed, {question}");
        let end = reads("  the other side reads", its.other, 10);
        let one = reads("  a read of 0 bytes", its.here, 0);
        let copied = match copies {
            Copies::None => None,
            Copies::Stays | Copies::GoesToo => Some(copy(its.here)),
        };
        waits("a read of 0 bytes that waits", &one);
        waits("a read that waits", &end);
        goes("  its socket is closed", its.here);
        one.now("    the read of 0 bytes");
        end.now("    the other side's read");
        if let (Copies::GoesToo, Some(copied)) = (copies, copied) {
            goes("  the copy is closed", copied);
            one.now("    the read of 0 bytes");
            end.now("    the other side's read")
        }
        sends("  the other side sends", its.other, FIVE).now("    then");
        one.now("    the read of 0 bytes");
        if let (Copies::Stays, Some(copied)) = (copies, copied) {
            arrives(copied, 5);
            tries("  the copy reads", copied);
            goes("  the copy is closed", copied);
            end.now("    the other side's read")
        }
        pauses();
        reads("  one more read of the other side", its.other, 10).now("    then");
        closesocket(its.other);
    }
}
#[derive(Clone, Copy)]
enum Copies {
    None,
    Stays,
    GoesToo,
}

/// What a socket asks for before it's bound.
#[derive(Clone, Copy)]
enum Wish {
    Nothing,
    /// `SO_REUSEADDR`.
    Shares,
    /// `SO_EXCLUSIVEADDRUSE`.
    Alone,
}
impl Wish {
    const ALL: [Wish; 3] = [Wish::Nothing, Wish::Shares, Wish::Alone];
    fn name(self) -> &'static str {
        match self {
            Wish::Nothing => "without a wish",
            Wish::Shares => "with `SO_REUSEADDR`",
            Wish::Alone => "with `SO_EXCLUSIVEADDRUSE`",
        }
    }
}
/// One socket that wants this port, and whether it may listen there. It goes at once.
unsafe fn wants(port: u16, wish: Wish) -> (u32, u32) {
    let its = new_socket();
    let yes: i32 = 1;
    let which = match wish {
        Wish::Nothing => None,
        Wish::Shares => Some(SO_REUSEADDR),
        Wish::Alone => Some(SO_EXCLUSIVEADDRUSE),
    };
    if let Some(which) = which {
        let len = size_of::<i32>() as i32;
        let said = setsockopt(its, SOL_SOCKET, which, (&raw const yes).cast(), len);
        needs("its wish", said == 0)
    }
    let at = home(port);
    let len = size_of::<SOCKADDR_IN>() as i32;
    let (said, error) = after!(bind(its, (&raw const at).cast(), len));
    let bound = if said == 0 { 0 } else { error };
    let listens = if said == 0 {
        let (said, error) = after!(listen(its, 1));
        if said == 0 {
            0
        } else {
            error
        }
    } else {
        BEFORE
    };
    closesocket(its);
    (bound, listens)
}
/// 0 is a yes, and 777 for the second one says that it wasn't asked.
#[inline(never)]
unsafe fn asks_for(question: &str, port: u16, wish: Wish) {
    let (bound, listens) = wants(port, wish);
    say!(
        "{question}, {}: bound {bound}, listens {listens}",
        wish.name()
    )
}
/// Who closes first. The other one hears that, and then closes too.
#[derive(Clone, Copy)]
enum First {
    Came,
    Accepted,
    /// The one that came, with the linger {1, 0}.
    BreaksOff,
}
/// Whether a port can be had again.
unsafe fn binding() {
    say!("another socket has the port, and doesn't listen");
    let other = bound();
    for wish in Wish::ALL {
        asks_for("  a second one", port_of(other), wish)
    }
    needs("one that listens", listen(other, 1) == 0);
    say!("and now it listens");
    for wish in Wish::ALL {
        asks_for("  a second one", port_of(other), wish)
    }
    closesocket(other);

    say!("two are connected, and the listener is closed");
    for wish in Wish::ALL {
        let its = pair();
        asks_for("  the port of the one that came", port_of(its.here), wish);
        asks_for("  the port of the listener", port_of(its.other), wish);
        its.closes()
    }
    for (question, first) in [
        ("the one that came closes first", First::Came),
        ("the accepted one closes first", First::Accepted),
        ("the one that came breaks it off", First::BreaksOff),
    ] {
        say!("{question}, and then the other one closes");
        for wish in Wish::ALL {
            let its = pair();
            let ports = [port_of(its.here), port_of(its.other)];
            let (one, two) = match first {
                First::Came | First::BreaksOff => (its.here, its.other),
                First::Accepted => (its.other, its.here),
            };
            if matches!(first, First::BreaksOff) {
                breaks_off(one)
            }
            closesocket(one);
            needs("an end that is heard", hears(two, TOO_LONG));
            closesocket(two);
            asks_for("  the port of the one that came, at once", ports[0], wish);
            asks_for("  the port of the listener, at once", ports[1], wish);
            pauses();
            asks_for(
                "  the port of the one that came, a second later",
                ports[0],
                wish,
            );
            asks_for("  the port of the listener, a second later", ports[1], wish)
        }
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
        if let Some(what @ (READS | NOTHING | UNREAD | SENT)) = only {
            let digits = (2..7).map(|at| u32::from(*line.add(at)).wrapping_sub(48));
            let port = digits.fold(0u32, |all, its| all.wrapping_mul(10).wrapping_add(its));
            needs("a port", len == 9 && port > 0 && port < 65_536);
            ExitProcess(child(port as u16, what))
        }
        for (letter, part) in [
            (b'n', connecting as unsafe fn()),
            (b'e', ending),
            (b'c', closing),
            (b'b', binding),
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

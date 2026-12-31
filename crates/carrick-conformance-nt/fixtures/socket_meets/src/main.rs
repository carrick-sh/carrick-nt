//! Clean-room x86_64 Windows console fixture asking how two TCP sockets come together on 127.0.0.1 and ::1: what is there, who waits and who doesn't, how many
//! can stand in the queue, what one hears where nobody listens, what a close does to those who wait, and which addresses go beside each other.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls, in this order and with these options: libuv in Node v26.15.1 (`deps/uv/src/win/tcp.c` and `winsock.c`) and Go 1.27.5 (`src/...`).
//! - Start: libuv asks a socket of each family for `SO_PROTOCOL_INFOW`, `winsock.c` lines 108 and 124.
//! - A new socket, Node: `socket` 380, `FIONBIO` 164, `SetHandleInformation` 169, `CreateIoCompletionPort` 174, `SetFileCompletionNotificationModes` with both
//!   flags 194, `IPV6_V6ONLY` 401, `bind` 409. Go: `WSASocketW` in `net/sock_windows.go` 21, `IPV6_V6ONLY` in `net/sockopt_windows.go` 17, then the port in
//!   `runtime/netpoll_windows.go` 115 and the same two flags in `internal/poll/fd_windows.go` 502. A listener is bound and listens before that, in
//!   `net/sock_posix.go` 164 and 167.
//! - `AcceptEx` and `ConnectEx`: Node finds both by `SIO_GET_EXTENSION_FUNCTION_POINTER`, `winsock.c` 46. Go finds `ConnectEx` in the same way,
//!   `syscall/syscall_windows.go` 1107, and `AcceptEx` and `GetAcceptExSockaddrs` by their names in `mswsock.dll`.
//! - `AcceptEx`: 507, and Go's `internal/poll/fd_windows.go` 1134. Then `SO_UPDATE_ACCEPT_CONTEXT`: 1237, and Go's 1144.
//! - `SIO_TCP_INITIAL_RTO`, `ConnectEx` and `SO_UPDATE_CONNECT_CONTEXT`: 874, 900 and 1284, and Go's `net/fd_windows.go` 164, 168 and 180.
//! - `getsockname`, `getpeername`: 925 and 937, and Go's `net/sock_posix.go` 136, 139 and 173.
//! - `closesocket`: libuv closes the sockets that wait to be accepted first, 1523, and then the listener, 1546. Go closes the listener.
//!
//! Two calls are here only to make sure of something, and nobody needs them: `WSAPoll` waits until a connection has arrived at a listener, and
//! `WSAGetOverlappedResult`, which Go calls and libuv doesn't, says the error that belongs to a status.
//!
//! **It talks only to itself, on 127.0.0.1 and ::1.** 0.0.0.0 and `::` are only bound, and nobody ever listens or connects there. Before `ConnectEx` a socket is
//! bound to its own loopback address, where Node and Go bind it to any. No name is looked up, and no line has a port.
//!
//! With a letter behind its name (`socket_meets m`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Nothing hangs on who is faster. Where nobody knows
//! whether a call was over at once, the line says only what became of it in the end. What has to wait is looked at after a second. Known already are an accept
//! with nobody there, which waits, a port where nobody listens, 10061, and the same address twice, 10048.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::{s, w, GUID};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, SetLastError, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Networking::WinSock::{
    bind, closesocket, getpeername, getsockname, getsockopt, ioctlsocket, listen, setsockopt,
    socket, WSAGetOverlappedResult, WSAIoctl, WSAPoll, WSARecv, WSASend, WSASocketW, WSAStartup,
    AF_INET, AF_INET6, FIONBIO, INVALID_SOCKET, IPPROTO_IPV6, IPPROTO_TCP, IPV6_V6ONLY,
    LPFN_ACCEPTEX, LPFN_CONNECTEX, LPFN_GETACCEPTEXSOCKADDRS, POLLRDNORM,
    SIO_GET_EXTENSION_FUNCTION_POINTER, SIO_TCP_INITIAL_RTO, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
    SOCKADDR_STORAGE, SOCKET, SOCK_STREAM, SOL_SOCKET, SO_KEEPALIVE, SO_PROTOCOL_INFOW,
    SO_UPDATE_ACCEPT_CONTEXT, SO_UPDATE_CONNECT_CONTEXT, TCP_INITIAL_RTO_PARAMETERS, TCP_KEEPCNT,
    TCP_KEEPIDLE, TCP_KEEPINTVL, TCP_NODELAY, WSABUF, WSADATA, WSAID_ACCEPTEX, WSAID_CONNECTEX,
    WSAPOLLFD, WSAPROTOCOL_INFOW, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
};
use windows_sys::Win32::Storage::FileSystem::{SetFileCompletionNotificationModes, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::ExitProcess;
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetQueuedCompletionStatusEx, OVERLAPPED, OVERLAPPED_ENTRY,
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

#[derive(Clone, Copy, PartialEq)]
enum Family {
    Four,
    Six,
}
impl Family {
    fn number(self) -> i32 {
        match self {
            Self::Four => AF_INET.into(),
            Self::Six => AF_INET6.into(),
        }
    }
    fn home(self) -> Place {
        match self {
            Self::Four => Place::Home4,
            Self::Six => Place::Home6,
        }
    }
}
/// Whose calls these are.
#[derive(Clone, Copy, PartialEq)]
enum Like {
    Node,
    Go,
}
impl core::fmt::Display for Like {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        to.write_str(match self {
            Self::Node => "as Node does it",
            Self::Go => "as Go does it",
        })
    }
}
/// All addresses that it ever says.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Home4,
    Any4,
    Home6,
    Any6,
    /// 127.0.0.1, written for the other family.
    Mapped,
    Else,
}
impl core::fmt::Display for Place {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        to.write_str(match self {
            Self::Home4 => "127.0.0.1",
            Self::Any4 => "0.0.0.0",
            Self::Home6 => "::1",
            Self::Any6 => "::",
            Self::Mapped => "::ffff:127.0.0.1",
            Self::Else => "another address",
        })
    }
}
const MAPPED: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1];
#[derive(Clone, Copy)]
struct Address {
    its: SOCKADDR_STORAGE,
    len: i32,
}
impl Address {
    const LEN4: i32 = size_of::<SOCKADDR_IN>() as i32;
    const LEN6: i32 = size_of::<SOCKADDR_IN6>() as i32;
    fn new(place: Place, port: u16) -> Self {
        // SAFETY: zeros are a good address, and the storage has room for each kind.
        unsafe {
            let mut all = Self {
                its: zeroed(),
                len: Self::LEN4,
            };
            let four = (&raw mut all.its).cast::<SOCKADDR_IN>();
            let six = (&raw mut all.its).cast::<SOCKADDR_IN6>();
            let mut bytes = [0u8; 16];
            match place {
                Place::Home4 | Place::Any4 | Place::Else => {
                    (*four).sin_family = AF_INET;
                    (*four).sin_port = port.to_be();
                    let its = if place == Place::Any4 {
                        [0; 4]
                    } else {
                        [127, 0, 0, 1]
                    };
                    (*four).sin_addr.S_un.S_addr = u32::from_ne_bytes(its);
                    return all;
                }
                Place::Home6 => bytes[15] = 1,
                Place::Any6 => {}
                Place::Mapped => bytes = MAPPED,
            }
            (*six).sin6_family = AF_INET6;
            (*six).sin6_port = port.to_be();
            (*six).sin6_addr.u.Byte = bytes;
            all.len = Self::LEN6;
            all
        }
    }
    fn at(&self) -> *const SOCKADDR {
        (&raw const self.its).cast()
    }
    /// It lies in the same place for both families.
    fn port(&self) -> u16 {
        // SAFETY: the storage has room for it.
        u16::from_be(unsafe { (*self.at().cast::<SOCKADDR_IN>()).sin_port })
    }
    fn place(&self) -> Place {
        // SAFETY: the family says which one it is.
        unsafe {
            if self.its.ss_family == AF_INET {
                let its = (*self.at().cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                return match u32::from_be(its) {
                    0x7f00_0001 => Place::Home4,
                    0 => Place::Any4,
                    _ => Place::Else,
                };
            }
            if self.its.ss_family != AF_INET6 {
                return Place::Else;
            }
            let bytes = (*self.at().cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte;
            let is = |other: &[u8; 16]| bytes.iter().zip(other).all(|(one, other)| one == other);
            if is(&MAPPED) {
                Place::Mapped
            } else if bytes[..15].iter().any(|its| *its != 0) || bytes[15] > 1 {
                Place::Else
            } else if bytes[15] == 1 {
                Place::Home6
            } else {
                Place::Any6
            }
        }
    }
    fn is(&self, other: &Self) -> bool {
        self.place() == other.place() && self.port() == other.port()
    }
}

/// A socket, closed when it goes.
struct Socket(SOCKET);
impl Socket {
    /// Closes it where it is, for a record that still waits mustn't move.
    unsafe fn closes(&mut self) -> (i32, u32) {
        let its = core::mem::replace(&mut self.0, INVALID_SOCKET);
        after!(closesocket(its))
    }
}
impl Drop for Socket {
    fn drop(&mut self) {
        if self.0 != INVALID_SOCKET {
            // SAFETY: nobody else closes it.
            unsafe {
                closesocket(self.0);
            }
        }
    }
}
/// A port for what goes on after its call. It has to stay longer than each socket that tells it something.
struct Port(HANDLE);
impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
/// The key that every socket has at its port.
const KEY: usize = 5;
impl Port {
    unsafe fn new() -> Self {
        let its = CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 0);
        needs("a port", !its.is_null());
        Self(its)
    }
    /// The next packet, if there is one in that time.
    unsafe fn next(&self, limit: u32) -> Option<OVERLAPPED_ENTRY> {
        let mut one: OVERLAPPED_ENTRY = zeroed();
        let mut count = 0;
        let said = GetQueuedCompletionStatusEx(self.0, &mut one, 1, &mut count, limit, 0);
        if said != 0 && count == 1 {
            needs("the key of a socket", one.lpCompletionKey == KEY);
            Some(one)
        } else {
            None
        }
    }
}

/// One operation that goes on after its call. From when it begins until its end it stays where it is.
struct Op {
    its: OVERLAPPED,
    good: bool,
    error: u32,
}
impl Op {
    fn new() -> Self {
        Self {
            // SAFETY: zeros are a good record.
            its: unsafe { zeroed() },
            good: false,
            error: BEFORE,
        }
    }
    fn record(&mut self) -> *mut OVERLAPPED {
        &raw mut self.its
    }
    fn begun(&mut self, (good, error): (bool, u32)) {
        self.good = good;
        self.error = error
    }
    fn waits(&self) -> bool {
        !self.good && self.error == 997
    }
    /// What Windows has written there by now.
    unsafe fn status(&self) -> usize {
        (&raw const self.its.Internal).read_volatile()
    }
    unsafe fn result(&self, of: &Socket) -> (i32, u32, u32) {
        let (mut count, mut flags) = (BEFORE, 0);
        let (said, error) = after!(WSAGetOverlappedResult(
            of.0, &self.its, &mut count, 0, &mut flags
        ));
        (said, error, count)
    }
    /// Waits for its end, if it has one to come. Whatever else comes to this port meanwhile is a mistake of this program.
    unsafe fn ends(&self, port: &Port) {
        if self.waits() {
            let one = port.next(TOO_LONG);
            needs(
                "the end of this one",
                one.is_some_and(|one| core::ptr::eq(one.lpOverlapped, &self.its)),
            )
        }
    }
    /// The error in the end, or 0.
    unsafe fn error_at_the_end(&self, port: &Port, of: &Socket) -> u32 {
        self.ends(port);
        if !self.good && !self.waits() {
            return self.error;
        }
        let (said, error, _) = self.result(of);
        if said != 0 {
            0
        } else {
            error
        }
    }
    /// What the call itself says. Only for one where it's sure who comes first.
    unsafe fn at_its_call(&self, question: &str) {
        if self.good {
            say!("{question}: over at once, status {:#x}", self.status())
        } else if self.waits() {
            say!("{question}: 0 error 997, it goes on")
        } else {
            say!(
                "{question}: 0 error {}, status {:#x}",
                self.error,
                self.status()
            )
        }
    }
    #[inline(never)]
    unsafe fn in_the_end(&self, question: &str, port: &Port, of: &Socket) {
        self.ends(port);
        if !self.good && !self.waits() {
            say!(
                "{question}: in the end 0 error {}, status {:#x}",
                self.error,
                self.status()
            );
            return;
        }
        let (said, error, count) = self.result(of);
        say!(
            "{question}: in the end {said} error {error} count {count}, status {:#x}",
            self.status()
        )
    }
    /// The same if the socket that began it is closed already.
    unsafe fn status_in_the_end(&self, question: &str, port: &Port) {
        self.ends(port);
        say!("{question}: in the end the status {:#x}", self.status())
    }
    #[inline(never)]
    unsafe fn still_waits(&self, question: &str, port: &Port, of: &Socket) {
        let is_over = port.next(A_WHILE).is_some();
        let (said, error, _) = self.result(of);
        say!(
            "{question}: a packet after a second {is_over}, {said} error {error}, status {:#x}",
            self.status()
        );
        needs("one that still waits", !is_over)
    }
}

/// The functions that aren't in the library's own list, for Node and for Go.
static ACCEPTS: [AtomicPtr<c_void>; 2] = [const { AtomicPtr::new(null_mut()) }; 2];
static CONNECTS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static ADDRESSES: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
unsafe fn finds(of: &Socket, which: &GUID) -> (i32, u32, u32, *mut c_void) {
    let mut its = null_mut::<c_void>();
    let mut count = BEFORE;
    let (said, error) = after!(WSAIoctl(
        of.0,
        SIO_GET_EXTENSION_FUNCTION_POINTER,
        (which as *const GUID).cast(),
        size_of::<GUID>() as u32,
        (&raw mut its).cast(),
        size_of::<*mut c_void>() as u32,
        &mut count,
        null_mut(),
        None
    ));
    (said, error, count, its)
}
unsafe fn begins() {
    let mut data: WSADATA = zeroed();
    needs("the beginning", WSAStartup(0x0202, &mut data) == 0);
    let its = Socket(socket(AF_INET.into(), SOCK_STREAM, 0));
    needs("a socket", its.0 != INVALID_SOCKET);
    ACCEPTS[0].store(finds(&its, &WSAID_ACCEPTEX).3, SeqCst);
    CONNECTS.store(finds(&its, &WSAID_CONNECTEX).3, SeqCst);
    let library = LoadLibraryExW(w!("mswsock.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    needs("mswsock.dll", !library.is_null());
    let named = |name| match GetProcAddress(library, name) {
        Some(its) => its as *mut c_void,
        None => null_mut(),
    };
    ACCEPTS[1].store(named(s!("AcceptEx")), SeqCst);
    ADDRESSES.store(named(s!("GetAcceptExSockaddrs")), SeqCst);
    for its in [&ACCEPTS[0], &ACCEPTS[1], &CONNECTS, &ADDRESSES] {
        needs("a function", !its.load(SeqCst).is_null())
    }
}

/// Says how a step went, or makes sure that it went well.
unsafe fn step(tells: bool, what: &str, (is_good, error): (bool, u32)) {
    if tells {
        say!("  {what}: {is_good} error {error}")
    } else {
        SetLastError(error);
        needs(what, is_good)
    }
}
unsafe fn new_socket(like: Like, family: Family) -> Socket {
    let its = match like {
        Like::Node => socket(family.number(), SOCK_STREAM, 0),
        Like::Go => {
            let flags = WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT;
            WSASocketW(family.number(), SOCK_STREAM, IPPROTO_TCP, null(), 0, flags)
        }
    };
    needs("a socket", its != INVALID_SOCKET);
    Socket(its)
}
unsafe fn sets(of: &Socket, level: i32, option: i32, to: i32) -> (bool, u32) {
    let its = (&raw const to).cast();
    let (said, error) = after!(setsockopt(of.0, level, option, its, 4));
    (said == 0, error)
}
unsafe fn sets_v6_only(of: &Socket, to: bool) -> (bool, u32) {
    sets(of, IPPROTO_IPV6, IPV6_V6ONLY, to.into())
}
/// All that both do with a new socket so that a port hears of it.
unsafe fn joins(tells: bool, like: Like, its: &Socket, port: &Port) {
    let handle = its.0 as HANDLE;
    if like == Like::Node {
        let mut yes = 1;
        let (said, error) = after!(ioctlsocket(its.0, FIONBIO, &mut yes));
        step(tells, "it never waits", (said == 0, error));
        let (said, error) = after!(SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0));
        step(tells, "nobody inherits it", (said != 0, error));
    }
    let (same, error) = after!(CreateIoCompletionPort(handle, port.0, KEY, 0));
    step(tells, "it gets a port", (same == port.0, error));
    // `FILE_SKIP_COMPLETION_PORT_ON_SUCCESS` and `FILE_SKIP_SET_EVENT_ON_HANDLE`.
    let (said, error) = after!(SetFileCompletionNotificationModes(handle, 3));
    step(tells, "its two flags", (said != 0, error));
}
unsafe fn binds(its: &Socket, to: &Address) -> (bool, u32) {
    let (said, error) = after!(bind(its.0, to.at(), to.len));
    (said == 0, error)
}
type Asks = unsafe extern "system" fn(SOCKET, *mut SOCKADDR, *mut i32) -> i32;
unsafe fn asks(which: Asks, of: &Socket) -> (i32, u32, Address) {
    let mut its = Address {
        its: zeroed(),
        len: size_of::<SOCKADDR_STORAGE>() as i32,
    };
    let (said, error) = after!(which(of.0, (&raw mut its.its).cast(), &mut its.len));
    (said, error, its)
}
/// Where it is. Only for one that is bound.
unsafe fn own(of: &Socket) -> Address {
    let (said, _, its) = asks(getsockname, of);
    needs("its address", said == 0 && its.port() != 0);
    its
}
/// A socket that listens on its loopback address, and never on any other.
#[inline(never)]
unsafe fn listens(tells: bool, like: Like, family: Family, port: &Port, most: i32) -> Socket {
    let its = new_socket(like, family);
    if like == Like::Node {
        joins(tells, like, &its, port)
    }
    if family == Family::Six {
        step(tells, "it's for both families", sets_v6_only(&its, false))
    }
    if tells {
        says_name(
            "  before it's bound, its own address",
            asks(getsockname, &its),
        );
    }
    let home = Address::new(family.home(), 0);
    step(tells, "it's bound", binds(&its, &home));
    let (said, error) = after!(listen(its.0, most));
    step(tells, "it listens", (said == 0, error));
    if like == Like::Go {
        joins(tells, like, &its, port)
    }
    if tells {
        says_name("  its own address", asks(getsockname, &its));
        says_name("  the other's address", asks(getpeername, &its));
    }
    needs("a loopback address", own(&its).place() == family.home());
    its
}
unsafe fn says_name(question: &str, (said, error, its): (i32, u32, Address)) {
    if said == 0 {
        say!(
            "{question}: 0 error {error}, {} length {}, it has a port {}",
            its.place(),
            its.len,
            its.port() != 0
        )
    } else {
        say!("{question}: {said} error {error}")
    }
}

/// Which wish somebody has who comes: how often to ask.
#[derive(Clone, Copy, PartialEq)]
enum Again {
    /// As often as Windows does it by itself.
    Often,
    /// Only once, as Node and Go say it.
    Never(Like),
}
unsafe fn wishes(tells: bool, its: &Socket, again: Again) {
    let Again::Never(like) = again else {
        return;
    };
    let what = TCP_INITIAL_RTO_PARAMETERS {
        Rtt: if like == Like::Node { 0xfe } else { 0xffff },
        MaxSynRetransmissions: 0xfe,
    };
    let mut count = BEFORE;
    let (said, error) = after!(WSAIoctl(
        its.0,
        SIO_TCP_INITIAL_RTO,
        (&raw const what).cast(),
        size_of::<TCP_INITIAL_RTO_PARAMETERS>() as u32,
        null_mut(),
        0,
        &mut count,
        null_mut(),
        None
    ));
    step(tells, "the wish to ask only once", (said == 0, error))
}
/// A socket that can connect.
unsafe fn comes(like: Like, family: Family, port: &Port, again: Again) -> Socket {
    let its = new_socket(like, family);
    if like == Like::Go && family == Family::Six {
        step(false, "both families", sets_v6_only(&its, false))
    }
    joins(false, like, &its, port);
    if like == Like::Node && family == Family::Six {
        step(false, "both families", sets_v6_only(&its, false))
    }
    let home = Address::new(family.home(), 0);
    step(false, "an address", binds(&its, &home));
    wishes(false, &its, again);
    its
}
unsafe fn connects(op: &mut Op, like: Like, its: &Socket, to: &Address) {
    needs(
        "a loopback address",
        matches!(to.place(), Place::Home4 | Place::Home6),
    );
    let function: LPFN_CONNECTEX = transmute(CONNECTS.load(SeqCst));
    let Some(function) = function else { return };
    let mut count = 0;
    let count = match like {
        Like::Node => &raw mut count,
        Like::Go => null_mut(),
    };
    let (said, error) = after!(function(
        its.0,
        to.at(),
        to.len,
        null(),
        0,
        count,
        op.record()
    ));
    op.begun((said != 0, error))
}

/// The place for the two addresses of an accept.
#[repr(C, align(8))]
struct Room([u8; 256]);
/// One accept, with the socket that it fills.
struct Accept {
    op: Op,
    socket: Socket,
    room: Room,
    like: Like,
}
impl Accept {
    unsafe fn new(like: Like, family: Family) -> Self {
        let socket = new_socket(like, family);
        if like == Like::Node {
            let said = SetHandleInformation(socket.0 as HANDLE, HANDLE_FLAG_INHERIT, 0);
            needs("a socket for one that comes", said != 0)
        }
        Self {
            op: Op::new(),
            socket,
            room: Room([0; 256]),
            like,
        }
    }
    /// How much each address may take: `sockaddr_storage` for Node, `RawSockaddrAny` for Go.
    fn each(&self) -> u32 {
        match self.like {
            Like::Node => 128,
            Like::Go => 116,
        }
    }
    unsafe fn begins(&mut self, listener: &Socket) {
        let which = usize::from(self.like == Like::Go);
        let function: LPFN_ACCEPTEX = transmute(ACCEPTS[which].load(SeqCst));
        let Some(function) = function else { return };
        let mut count = 0;
        let (said, error) = after!(function(
            listener.0,
            self.socket.0,
            self.room.0.as_mut_ptr().cast(),
            0,
            self.each(),
            self.each(),
            &mut count,
            self.op.record()
        ));
        self.op.begun((said != 0, error))
    }
    unsafe fn updates(&self, listener: &Socket) -> (bool, u32) {
        let (said, error) = after!(setsockopt(
            self.socket.0,
            SOL_SOCKET,
            SO_UPDATE_ACCEPT_CONTEXT,
            (&raw const listener.0).cast(),
            size_of::<SOCKET>() as i32
        ));
        (said == 0, error)
    }
    /// Takes one that has come, and it has come for sure.
    unsafe fn takes(&mut self, listener: &Socket, port: &Port) {
        arrives(listener);
        self.begins(listener);
        let error = self.op.error_at_the_end(port, listener);
        step(false, "an accept", (error == 0, error));
        step(false, "its update", self.updates(listener))
    }
    /// The two addresses in the room, as Go reads them.
    unsafe fn says_addresses(&self, listener: &Address, client: &Address) {
        let function: LPFN_GETACCEPTEXSOCKADDRS = transmute(ADDRESSES.load(SeqCst));
        let Some(function) = function else { return };
        let (mut one, mut other) = (null_mut(), null_mut());
        let (mut one_len, mut other_len) = (-1, -1);
        let room = self.room.0.as_ptr().cast();
        function(
            room,
            0,
            self.each(),
            self.each(),
            &mut one,
            &mut one_len,
            &mut other,
            &mut other_len,
        );
        let is = |at: *const SOCKADDR, len: i32, expected: &Address| {
            if at.is_null() || !(0..=116).contains(&len) {
                return false;
            }
            let mut its = Address { its: zeroed(), len };
            let to = (&raw mut its.its).cast::<u8>();
            for nth in 0..len as usize {
                to.add(nth).write(at.cast::<u8>().add(nth).read())
            }
            its.is(expected)
        };
        say!(
            "  the addresses beside the accept: the listener's {} length {one_len}, the other's {} length {other_len}",
            is(one, one_len, listener),
            is(other, other_len, client)
        )
    }
}
/// Waits until somebody stands in the queue. Whoever connects may hear of it before that.
unsafe fn arrives(listener: &Socket) {
    let mut one = WSAPOLLFD {
        fd: listener.0,
        events: POLLRDNORM,
        revents: 0,
    };
    let said = WSAPoll(&mut one, 1, TOO_LONG as i32);
    needs(
        "somebody in the queue",
        said == 1 && one.revents & POLLRDNORM != 0,
    )
}
unsafe fn updates_client(like: Like, its: &Socket) -> (bool, u32) {
    let (at, len) = match like {
        Like::Node => (null(), 0),
        Like::Go => ((&raw const its.0).cast(), size_of::<SOCKET>() as i32),
    };
    let (said, error) = after!(setsockopt(
        its.0,
        SOL_SOCKET,
        SO_UPDATE_CONNECT_CONTEXT,
        at,
        len
    ));
    (said == 0, error)
}
/// Its two addresses, and whether they are the expected ones.
#[inline(never)]
unsafe fn says_both(question: &str, of: &Socket, own: &Address, other: &Address) {
    let (one, one_error, its) = asks(getsockname, of);
    let (two, two_error, far) = asks(getpeername, of);
    say!(
        "{question}: its own address {one} error {one_error}, the expected one {}; the other's {two} error {two_error}, the expected one {}",
        one == 0 && its.is(own),
        two == 0 && far.is(other)
    )
}
#[inline(never)]
unsafe fn says_options(question: &str, of: &Socket) {
    let all = [
        (IPPROTO_TCP, TCP_NODELAY, 1),
        (SOL_SOCKET, SO_KEEPALIVE, 1),
        (IPPROTO_TCP, TCP_KEEPIDLE, 60),
        (IPPROTO_TCP, TCP_KEEPINTVL, 1),
        (IPPROTO_TCP, TCP_KEEPCNT, 10),
    ];
    let mut good = [false; 5];
    for (its, (level, option, to)) in good.iter_mut().zip(all) {
        *its = sets(of, level, option, to).0
    }
    say!(
        "{question}: no delay {}, keep alive {}, after 60 s {}, each second {}, 10 times {}",
        good[0],
        good[1],
        good[2],
        good[3],
        good[4]
    )
}
const FAMILIES: [Family; 2] = [Family::Four, Family::Six];
/// Go's `SOMAXCONN`.
const MANY: i32 = 0x7fff_ffff;
/// Node's number.
const NODES: i32 = 511;

/// What is there at all.
unsafe fn there() {
    let its = new_socket(Like::Node, Family::Four);
    for (name, which, same) in [
        ("AcceptEx", WSAID_ACCEPTEX, Some(&ACCEPTS[1])),
        ("ConnectEx", WSAID_CONNECTEX, None),
    ] {
        let (said, error, count, at) = finds(&its, &which);
        say!(
            "`{name}` by its number: {said} error {error}, {count} bytes, a function {}",
            !at.is_null()
        );
        if let Some(same) = same {
            say!(
                "  the same as by its name in mswsock.dll: {}",
                same.load(SeqCst) == at
            )
        }
    }
    drop(its);
    for family in FAMILIES {
        for like in [Like::Node, Like::Go] {
            let port = Port::new();
            say!("a listener on {}, {like}", family.home());
            drop(listens(
                true,
                like,
                family,
                &port,
                if like == Like::Go { MANY } else { NODES },
            ))
        }
        record(family)
    }
    // Go looks whether there is IPv6, and whether it takes IPv4 along.
    for (only, place) in [(true, Place::Home6), (false, Place::Mapped)] {
        let its = new_socket(Like::Go, Family::Six);
        let (is_set, error) = sets_v6_only(&its, only);
        say!("a socket for IPv6 only {only}: {is_set} error {error}");
        let (said, error) = binds(&its, &Address::new(place, 0));
        say!("  bound to {place}: {said} error {error}");
        says_name("  its own address", asks(getsockname, &its))
    }
}
/// The record that libuv reads at its start.
#[inline(never)]
unsafe fn record(family: Family) {
    let its = new_socket(Like::Node, family);
    let mut all: WSAPROTOCOL_INFOW = zeroed();
    let mut len = size_of::<WSAPROTOCOL_INFOW>() as i32;
    let (said, error) = after!(getsockopt(
        its.0,
        SOL_SOCKET,
        SO_PROTOCOL_INFOW,
        (&raw mut all).cast(),
        &mut len
    ));
    say!("the protocol's record: {said} error {error}, {len} bytes");
    say!(
        "  services {:#x} {:#x} {:#x} {:#x}, provider {:#x}, chain {}",
        all.dwServiceFlags1,
        all.dwServiceFlags2,
        all.dwServiceFlags3,
        all.dwServiceFlags4,
        all.dwProviderFlags,
        all.ProtocolChain.ChainLen
    );
    say!(
        "  version {} family {} addresses {} to {}, kind {} protocol {} to {}, order {} security {} message {:#x}",
        all.iVersion,
        all.iAddressFamily,
        all.iMinSockAddr,
        all.iMaxSockAddr,
        all.iSocketType,
        all.iProtocol,
        all.iProtocolMaxOffset,
        all.iNetworkByteOrder,
        all.iSecurityScheme,
        all.dwMessageSize
    )
}

/// The accept is there first, and then somebody comes.
#[inline(never)]
unsafe fn meets(like: Like, family: Family) {
    let (port, other_port) = (Port::new(), Port::new());
    let most = if like == Like::Go { MANY } else { NODES };
    let listener = listens(false, like, family, &port, most);
    let to = own(&listener);
    say!("on {}, {like}", family.home());
    let mut accept = Accept::new(like, family);
    accept.begins(&listener);
    accept.op.at_its_call("  an accept, and nobody is there");
    accept.op.still_waits("  it", &port, &listener);
    let client = comes(like, family, &other_port, Again::Never(like));
    let from = own(&client);
    let mut op = Op::new();
    connects(&mut op, like, &client, &to);
    op.in_the_end("  somebody comes", &other_port, &client);
    accept.op.in_the_end("  the accept", &port, &listener);
    says_both("  the accepted one", &accept.socket, &to, &from);
    let (said, error) = accept.updates(&listener);
    say!("    its update: {said} error {error}");
    says_both("    then", &accept.socket, &to, &from);
    says_both("  the one that came", &client, &from, &to);
    let (said, error) = updates_client(like, &client);
    say!("    its update: {said} error {error}");
    says_both("    then", &client, &from, &to);
    accept.says_addresses(&to, &from);
    let third = Port::new();
    joins(false, like, &accept.socket, &third);
    says_options("  the accepted one's options", &accept.socket);
    says_options("  the other one's options", &client);
    drop(accept);
    drop(client)
}
/// Somebody comes first, and then the accept.
#[inline(never)]
unsafe fn comes_first(like: Like, family: Family) {
    let (port, other_port) = (Port::new(), Port::new());
    let most = if like == Like::Go { MANY } else { NODES };
    let listener = listens(false, like, family, &port, most);
    let to = own(&listener);
    let client = comes(like, family, &other_port, Again::Never(like));
    let from = own(&client);
    let mut op = Op::new();
    connects(&mut op, like, &client, &to);
    op.in_the_end(
        "  somebody comes, and nobody has called accept",
        &other_port,
        &client,
    );
    let (said, error) = updates_client(like, &client);
    say!("    its update: {said} error {error}");
    says_both("    then", &client, &from, &to);
    arrives(&listener);
    let mut accept = Accept::new(like, family);
    accept.begins(&listener);
    accept
        .op
        .at_its_call("  an accept, and somebody stands in the queue");
    accept.op.in_the_end("    it", &port, &listener);
    let (said, error) = accept.updates(&listener);
    say!("    its update: {said} error {error}");
    says_both("    then", &accept.socket, &to, &from);
    drop(accept);
    drop(client)
}
/// Three stand in the queue, and three wait.
#[inline(never)]
unsafe fn in_turn(family: Family) {
    let like = Like::Node;
    let (port, other_port) = (Port::new(), Port::new());
    let listener = listens(false, like, family, &port, NODES);
    let to = own(&listener);
    let one = || comes(like, family, &other_port, Again::Never(like));
    let clients = [one(), one(), one()];
    let froms = clients.each_ref().map(|its| own(its));
    for its in &clients {
        let mut op = Op::new();
        connects(&mut op, like, its, &to);
        let error = op.error_at_the_end(&other_port, its);
        step(false, "a connection", (error == 0, error))
    }
    let mut order = [9usize; 3];
    for its in &mut order {
        let mut accept = Accept::new(like, family);
        accept.takes(&listener, &port);
        let (_, _, far) = asks(getpeername, &accept.socket);
        *its = froms
            .iter()
            .position(|from| from.is(&far))
            .map_or(0, |nth| nth + 1)
    }
    say!(
        "  three came one after the other, and three accepts get number {} {} {}",
        order[0],
        order[1],
        order[2]
    );
    drop(clients);

    let one = || Accept::new(like, family);
    let mut accepts = [one(), one(), one()];
    for its in &mut accepts {
        its.begins(&listener);
        needs("an accept that waits", its.op.waits())
    }
    for coming in ["first", "second"] {
        let client = comes(like, family, &other_port, Again::Never(like));
        let mut op = Op::new();
        connects(&mut op, like, &client, &to);
        let error = op.error_at_the_end(&other_port, &client);
        step(false, "a connection", (error == 0, error));
        let packet = port.next(TOO_LONG);
        let which = accepts
            .iter()
            .position(|its| packet.is_some_and(|one| core::ptr::eq(one.lpOverlapped, &its.op.its)));
        say!(
            "  three accepts wait, and the {coming} one that comes gets accept number {}",
            which.map_or(0, |nth| nth + 1)
        )
    }
    let more = port.next(A_WHILE).is_some();
    say!("  another packet after a second: {more}");
    needs("one that still waits", !more);
    // The record of the last one has to be over before it goes, and until then it stays where it is.
    for its in &mut accepts {
        its.socket.closes();
    }
    needs("the last one's end", port.next(TOO_LONG).is_some())
}
unsafe fn meeting() {
    for family in FAMILIES {
        for like in [Like::Node, Like::Go] {
            meets(like, family);
            comes_first(like, family)
        }
        in_turn(family)
    }
}

/// So many are tried at most.
const MOST: usize = 600;
static QUEUE: [AtomicUsize; MOST] = [const { AtomicUsize::new(INVALID_SOCKET) }; MOST];
/// How many can come before somebody accepts.
#[inline(never)]
unsafe fn queues(question: &str, most: i32) {
    let (like, family) = (Like::Node, Family::Four);
    let (port, other_port) = (Port::new(), Port::new());
    let listener = listens(false, like, family, &port, most);
    let to = own(&listener);
    let quick = Again::Never(like);
    let mut count = 0;
    let mut heard = 0;
    while count < MOST {
        let its = comes(like, family, &other_port, quick);
        let mut op = Op::new();
        connects(&mut op, like, &its, &to);
        heard = op.error_at_the_end(&other_port, &its);
        if heard != 0 {
            break;
        }
        QUEUE[count].store(its.0, SeqCst);
        // It's closed with the others.
        core::mem::forget(its);
        count += 1
    }
    if heard == 0 {
        say!("a queue for {question}: at least {count} can come")
    } else {
        say!("a queue for {question}: {count} can come, and the next one hears {heard}");
        let its = comes(like, family, &other_port, quick);
        let mut op = Op::new();
        connects(&mut op, like, &its, &to);
        op.in_the_end("  one more", &other_port, &its);
        drop(its);
        let its = comes(like, family, &other_port, Again::Often);
        let mut op = Op::new();
        connects(&mut op, like, &its, &to);
        op.in_the_end(
            "  one that asks as often as Windows does it",
            &other_port,
            &its,
        );
        drop(its);
        let mut accept = Accept::new(like, family);
        accept.takes(&listener, &port);
        let its = comes(like, family, &other_port, quick);
        let mut op = Op::new();
        connects(&mut op, like, &its, &to);
        op.in_the_end("  one is accepted, and one more comes", &other_port, &its);
        let next = comes(like, family, &other_port, quick);
        let mut op = Op::new();
        connects(&mut op, like, &next, &to);
        op.in_the_end("  and another one", &other_port, &next)
    }
    // The listener goes first and breaks off all that nobody took, so no address stays taken for a while.
    drop(listener);
    for its in &QUEUE[..count] {
        closesocket(its.swap(INVALID_SOCKET, SeqCst));
    }
}
unsafe fn queueing() {
    queues("1", 1);
    queues("4", 4);
    queues("511, Node's number", NODES);
    queues("as many as there can be, Go's number", MANY)
}

/// Somebody comes to a port that a socket has, but nobody listens there. So nobody else can listen there meanwhile.
#[inline(never)]
unsafe fn refused(family: Family, question: &str, again: Again) {
    let port = Port::new();
    let like = match again {
        Again::Often => Like::Node,
        Again::Never(like) => like,
    };
    let holder = new_socket(like, family);
    let home = Address::new(family.home(), 0);
    step(false, "an address", binds(&holder, &home));
    say!("nobody listens on {}, {question}", family.home());
    let its = comes(like, family, &port, Again::Often);
    wishes(true, &its, again);
    let mut op = Op::new();
    connects(&mut op, like, &its, &own(&holder));
    if again == Again::Often {
        // Windows asks three times then, with a pause between.
        op.at_its_call("  somebody comes")
    }
    op.in_the_end("  somebody comes", &port, &its)
}
unsafe fn refusing() {
    for family in FAMILIES {
        refused(family, "without a wish", Again::Often);
        refused(family, "as Node does it", Again::Never(Like::Node));
        refused(family, "as Go does it", Again::Never(Like::Go))
    }
}

unsafe fn receives(op: &mut Op, its: &Socket, to: &mut [u8]) {
    let buffer = WSABUF {
        len: to.len() as u32,
        buf: to.as_mut_ptr(),
    };
    let (mut count, mut flags) = (0, 0);
    let (said, error) = after!(WSARecv(
        its.0,
        &buffer,
        1,
        &mut count,
        &mut flags,
        op.record(),
        None
    ));
    op.begun((said == 0, error))
}
unsafe fn sends(op: &mut Op, its: &Socket, what: &mut [u8]) {
    let buffer = WSABUF {
        len: what.len() as u32,
        buf: what.as_mut_ptr(),
    };
    let mut count = 0;
    let (said, error) = after!(WSASend(its.0, &buffer, 1, &mut count, 0, op.record(), None));
    op.begun((said == 0, error))
}
/// Somebody closes the socket that waits to be accepted, or the one that listens.
#[inline(never)]
unsafe fn closes_waiting(like: Like, family: Family) {
    let (port, other_port) = (Port::new(), Port::new());
    let mut listener = listens(false, like, family, &port, NODES);
    let to = own(&listener);
    say!("on {}, {like}", family.home());
    let mut accept = Accept::new(like, family);
    accept.begins(&listener);
    accept.op.at_its_call("  an accept");
    let (said, error) = accept.socket.closes();
    say!("  the socket for it is closed: {said} error {error}");
    accept.op.in_the_end("    the accept", &port, &listener);
    let mut accept = Accept::new(like, family);
    accept.begins(&listener);
    accept.op.at_its_call("  another accept");
    let client = comes(like, family, &other_port, Again::Never(like));
    let mut op = Op::new();
    connects(&mut op, like, &client, &to);
    op.in_the_end("  somebody comes", &other_port, &client);
    accept.op.in_the_end("    the accept", &port, &listener);
    drop(client);

    let mut accept = Accept::new(like, family);
    accept.begins(&listener);
    accept.op.at_its_call("  another accept");
    let (said, error) = listener.closes();
    say!("  the listener is closed: {said} error {error}");
    accept.op.status_in_the_end("    the accept", &port);
    let (said, error) = accept.socket.closes();
    say!("    the socket for it is closed: {said} error {error}");
    needs("no more packets", port.next(0).is_none())
}
/// The listener goes, and two stand in the queue. A third one is accepted already.
#[inline(never)]
unsafe fn closes_queue(family: Family) {
    let like = Like::Node;
    let port = Port::new();
    let ports = [Port::new(), Port::new(), Port::new()];
    let own_port = Port::new();
    let listener = listens(false, like, family, &port, NODES);
    let to = own(&listener);
    let one = |nth: usize| comes(like, family, &ports[nth], Again::Never(like));
    let clients = [one(0), one(1), one(2)];
    let from = own(&clients[1]);
    let mut accept = Accept::new(like, family);
    for (nth, its) in clients.iter().enumerate() {
        let mut op = Op::new();
        connects(&mut op, like, its, &to);
        let error = op.error_at_the_end(&ports[nth], its);
        step(false, "a connection", (error == 0, error));
        step(false, "its update", updates_client(like, its));
        if nth == 0 {
            accept.takes(&listener, &port);
            joins(false, like, &accept.socket, &own_port)
        }
    }
    say!(
        "the listener goes on {}, one is accepted, two aren't",
        family.home()
    );
    // Each of the two reads already, as libuv does it: 0 bytes, only to hear of news.
    let mut reads = [Op::new(), Op::new()];
    let mut room = [0u8; 16];
    for (nth, op) in reads.iter_mut().enumerate() {
        receives(op, &clients[nth + 1], &mut room[..0]);
        op.at_its_call("  one that nobody has accepted reads")
    }
    drop(listener);
    for (nth, op) in reads.iter().enumerate() {
        op.in_the_end(
            "  closed, and that read",
            &ports[nth + 1],
            &clients[nth + 1],
        )
    }
    says_both("  the first of them", &clients[1], &from, &to);
    let mut byte = [b'x'];
    let mut op = Op::new();
    sends(&mut op, &clients[0], &mut byte);
    op.in_the_end(
        "  the accepted one's other side sends 1 byte",
        &ports[0],
        &clients[0],
    );
    let mut op = Op::new();
    receives(&mut op, &accept.socket, &mut room);
    op.in_the_end("    the accepted one reads", &own_port, &accept.socket);
    let new = new_socket(like, family);
    if family == Family::Six {
        step(false, "both families", sets_v6_only(&new, false))
    }
    let (said, error) = binds(&new, &to);
    say!("  a new socket for the same port: {said} error {error}");
    let next_port = Port::new();
    let next = comes(like, family, &next_port, Again::Never(like));
    let mut op = Op::new();
    connects(&mut op, like, &next, &to);
    op.in_the_end("  somebody comes to that port", &next_port, &next)
}
unsafe fn closing() {
    for family in FAMILIES {
        for like in [Like::Node, Like::Go] {
            closes_waiting(like, family)
        }
        closes_queue(family)
    }
}

/// A place for a new socket, and whether one for IPv6 takes no IPv4.
const KINDS: [(Place, bool); 6] = [
    (Place::Home4, false),
    (Place::Any4, false),
    (Place::Home6, false),
    (Place::Home6, true),
    (Place::Any6, false),
    (Place::Any6, true),
];
/// It's only bound. The error, or 0, and the socket.
unsafe fn bound((place, only): (Place, bool), port: u16) -> (Socket, u32) {
    let is_four = matches!(place, Place::Home4 | Place::Any4);
    let family = if is_four { Family::Four } else { Family::Six };
    let its = new_socket(Like::Node, family);
    if !is_four {
        step(false, "its families", sets_v6_only(&its, only))
    }
    let (said, error) = binds(&its, &Address::new(place, port));
    (its, if said { 0 } else { error })
}
/// A port that nobody has at any of these addresses.
unsafe fn free_port() -> u16 {
    for _ in 0..100 {
        let (its, error) = bound(KINDS[0], 0);
        needs("an address", error == 0);
        let port = own(&its).port();
        drop(its);
        if KINDS.iter().all(|kind| bound(*kind, port).1 == 0) {
            return port;
        }
    }
    needs("a port that nobody has", false);
    0
}
/// Two sockets with one port.
unsafe fn beside() {
    let port = free_port();
    say!("two sockets with one port, the second one is bound to: 127.0.0.1, 0.0.0.0, ::1, ::1 only IPv6, ::, :: only IPv6");
    for kind in KINDS {
        let only = if kind.1 { " only IPv6" } else { "" };
        for hears in [false, true] {
            // Nobody ever listens on all addresses, for then others could come.
            if hears && matches!(kind.0, Place::Any4 | Place::Any6) {
                continue;
            }
            let (first, error) = bound(kind, port);
            needs("the first of two", error == 0);
            if hears {
                needs("one that listens", listen(first.0, NODES) == 0)
            }
            let mut heard = [0; KINDS.len()];
            for (its, other) in heard.iter_mut().zip(KINDS) {
                *its = bound(other, port).1
            }
            say!(
                "  the first is bound to {}{only}, it listens {hears}: {} {} {} {} {} {}",
                kind.0,
                heard[0],
                heard[1],
                heard[2],
                heard[3],
                heard[4],
                heard[5]
            )
        }
    }
    let (its, _) = bound(KINDS[0], 0);
    let (said, error) = binds(&its, &Address::new(Place::Home4, 0));
    say!("one socket is bound a second time: {said} error {error}");
    needs("one that listens", listen(its.0, 1) == 0);
    let (said, error) = after!(listen(its.0, 4));
    say!("  it listens a second time: {said} error {error}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        begins();
        for (letter, part) in [
            (b't', there as unsafe fn()),
            (b'm', meeting),
            (b'q', queueing),
            (b'r', refusing),
            (b'c', closing),
            (b'b', beside),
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

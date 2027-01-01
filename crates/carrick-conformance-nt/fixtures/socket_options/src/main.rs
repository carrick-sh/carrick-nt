//! Clean-room x86_64 Windows console fixture asking about a TCP socket before anybody connects: which kinds there are, what each option says before anybody has set it and
//! afterwards, what becomes of a wrong length and of an option that nobody knows, which options a socket still takes once it's bound, which addresses `bind`
//! takes, and what `WSAEnumProtocolsW` says with too little room.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1 (`deps/uv/src/win/tcp.c`) and Go 1.27.5 (`src/...`).
//! - `TCP_NODELAY`, `SO_KEEPALIVE`, `TCP_KEEPIDLE`, `TCP_KEEPINTVL` and `TCP_KEEPCNT`: `tcp.c` 41 to 111, and Go's `net/tcpsockopt_windows.go` 35 to 64.
//! - `SO_LINGER`: 613, and Go's `net/sockopt_posix.go` 72. `SO_RCVBUF` and `SO_SNDBUF`: 46 and 52 there.
//! - `IPV6_V6ONLY`: 401, and Go's `net/sockopt_windows.go` 17.
//! - `SO_REUSEADDR` and `SO_EXCLUSIVEADDRUSE`: servers that begin again at their port, and programs in Rust and C. libuv says in `tcp.c` 349 why it takes neither.
//! - `SO_ERROR`, `SO_TYPE` and `SO_ACCEPTCONN` are there to be read only, for whoever gets a socket from somebody else.
//! - `WSAEnumProtocolsW`: Go's `internal/poll/fd_windows.go` 31, with room for 32 records, and for TCP alone.
//! - `FIONBIO`: `tcp.c` 164.
//!
//! `socket_meets` has asked what the same calls say where all is right, and `node_names` what they say without a socket. This asks for the rest.
//!
//! **Nobody ever connects, and nothing is sent.** A socket is bound to 127.0.0.1 or ::1 only, and no line has a port.
//!
//! No place is ever null where Microsoft's pages want one, and no length is longer than its place, or below 0. So nothing here should end the program early.
//!
//! What is known beforehand, so that a wrong question shows: a new TCP socket is there, its type is 1, what is set to 1 doesn't say 0 afterwards, and a good address of 16 bytes
//! is bound.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. An answer's bytes are said as one number, the first byte the lowest.
//! With a letter behind its name it asks only one part: `k`, `d`, `l`, `s`, `u`, `b`, `a`, `i` or `e`. It ends with 9 if something can't be asked, and says what. Then it's
//! no recording.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Networking::WinSock::{
    bind, closesocket, getsockname, getsockopt, ioctlsocket, listen, setsockopt, socket,
    WSAEnumProtocolsW, WSASocketW, WSAStartup, AF_INET, AF_INET6, FIONBIO, FIONREAD,
    INVALID_SOCKET, IPPROTO_IPV6, IPPROTO_TCP, IPPROTO_UDP, IPV6_V6ONLY, SOCKADDR, SOCKADDR_IN,
    SOCKADDR_IN6, SOCKADDR_STORAGE, SOCKET, SOCK_DGRAM, SOCK_STREAM, SOL_SOCKET, SO_ACCEPTCONN,
    SO_BROADCAST, SO_ERROR, SO_EXCLUSIVEADDRUSE, SO_KEEPALIVE, SO_LINGER, SO_PROTOCOL_INFOW,
    SO_RCVBUF, SO_REUSEADDR, SO_SNDBUF, SO_TYPE, TCP_KEEPCNT, TCP_KEEPIDLE, TCP_KEEPINTVL,
    TCP_NODELAY, WSADATA, WSAPROTOCOL_INFOW, WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::ExitProcess;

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
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{} is missing: error {}", what, GetLastError());
        ExitProcess(9)
    }
}

// Sockets and addresses.

/// A socket, closed when it goes.
struct Socket(SOCKET);
impl Socket {
    unsafe fn new(family: u16) -> Self {
        let its = socket(family.into(), SOCK_STREAM, IPPROTO_TCP);
        needs("a socket", its != INVALID_SOCKET);
        Self(its)
    }
    /// At a port that Windows chooses.
    unsafe fn bound(family: u16) -> Self {
        let its = Self::new(family);
        needs("a port", its.binds(&Address::home(family)).0 == 0);
        its
    }
    unsafe fn binds(&self, to: &Address) -> (i32, u32) {
        after!(bind(self.0, to.at(), to.len))
    }
}
impl Drop for Socket {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        unsafe {
            closesocket(self.0);
        }
    }
}
struct Address {
    its: SOCKADDR_STORAGE,
    len: i32,
}
impl Address {
    /// 127.0.0.1 or ::1, and no port.
    unsafe fn home(family: u16) -> Self {
        let mut all = Self {
            its: zeroed(),
            len: size_of::<SOCKADDR_IN>() as i32,
        };
        if family == AF_INET6 {
            let six = (&raw mut all.its).cast::<SOCKADDR_IN6>();
            (*six).sin6_family = AF_INET6;
            (*six).sin6_addr.u.Byte[15] = 1;
            all.len = size_of::<SOCKADDR_IN6>() as i32
        } else {
            let four = (&raw mut all.its).cast::<SOCKADDR_IN>();
            (*four).sin_family = AF_INET;
            (*four).sin_addr.S_un.S_addr = u32::from_ne_bytes([127, 0, 0, 1])
        }
        all
    }
    fn at(&self) -> *const SOCKADDR {
        (&raw const self.its).cast()
    }
}

// Options.

#[derive(Clone, Copy)]
struct Opt {
    name: &'static str,
    level: i32,
    number: i32,
}
const fn of_sockets(name: &'static str, number: i32) -> Opt {
    Opt {
        name,
        level: SOL_SOCKET,
        number,
    }
}
const fn of_tcp(name: &'static str, number: i32) -> Opt {
    Opt {
        name,
        level: IPPROTO_TCP,
        number,
    }
}
const ERROR: Opt = of_sockets("SO_ERROR", SO_ERROR);
const KIND: Opt = of_sockets("SO_TYPE", SO_TYPE);
const LISTENS: Opt = of_sockets("SO_ACCEPTCONN", SO_ACCEPTCONN);
const ALIVE: Opt = of_sockets("SO_KEEPALIVE", SO_KEEPALIVE);
const SHARES: Opt = of_sockets("SO_REUSEADDR", SO_REUSEADDR);
const ALONE: Opt = of_sockets("SO_EXCLUSIVEADDRUSE", SO_EXCLUSIVEADDRUSE);
const LINGERS: Opt = of_sockets("SO_LINGER", SO_LINGER);
const TO_READ: Opt = of_sockets("SO_RCVBUF", SO_RCVBUF);
const TO_SEND: Opt = of_sockets("SO_SNDBUF", SO_SNDBUF);
const TO_ALL: Opt = of_sockets("SO_BROADCAST", SO_BROADCAST);
const NO_DELAY: Opt = of_tcp("TCP_NODELAY", TCP_NODELAY);
const IDLE: Opt = of_tcp("TCP_KEEPIDLE", TCP_KEEPIDLE);
const EACH: Opt = of_tcp("TCP_KEEPINTVL", TCP_KEEPINTVL);
const TIMES: Opt = of_tcp("TCP_KEEPCNT", TCP_KEEPCNT);
const ONLY_SIX: Opt = Opt {
    name: "IPV6_V6ONLY",
    level: IPPROTO_IPV6,
    number: IPV6_V6ONLY,
};
const OPTIONS: [Opt; 15] = [
    ERROR, KIND, LISTENS, ALIVE, SHARES, ALONE, LINGERS, TO_READ, TO_SEND, TO_ALL, NO_DELAY, IDLE,
    EACH, TIMES, ONLY_SIX,
];
/// Nobody writes this byte by himself.
const OLD: u8 = 0xAA;
/// What `getsockopt` has said with room for so many bytes.
struct Got {
    said: i32,
    error: u32,
    len: i32,
    bytes: [u8; 16],
}
impl core::fmt::Display for Got {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            to,
            "{} error {}, length {}",
            self.said, self.error, self.len
        )?;
        // The last byte that isn't as it was, and all before it.
        match self.bytes.iter().rposition(|byte| *byte != OLD) {
            None => to.write_str(", nothing is written"),
            Some(last) => {
                let value = (self.bytes[..8].iter().rev())
                    .fold(0u64, |all, byte| all << 8 | u64::from(*byte));
                let bits = 8 * (last as u32 + 1);
                let value = if bits < 64 {
                    value & ((1 << bits) - 1)
                } else {
                    value
                };
                write!(to, ", {} bytes are written: {:#x}", last + 1, value)
            }
        }
    }
}
unsafe fn gets(of: &Socket, what: Opt, room: i32) -> Got {
    let (mut bytes, mut len) = ([OLD; 16], room);
    let (said, error) = after!(getsockopt(
        of.0,
        what.level,
        what.number,
        bytes.as_mut_ptr(),
        &mut len
    ));
    Got {
        said,
        error,
        len,
        bytes,
    }
}
/// The value is at the beginning of 8 bytes, and zeros are behind it.
unsafe fn sets(of: &Socket, what: Opt, value: u64, len: i32) -> (i32, u32) {
    let bytes = value.to_le_bytes();
    after!(setsockopt(
        of.0,
        what.level,
        what.number,
        bytes.as_ptr(),
        len
    ))
}
/// Sets it, and says what it is then.
unsafe fn tries(of: &Socket, what: Opt, value: u64, len: i32) {
    let (said, error) = sets(of, what, value, len);
    say!(
        "  {} with {:#x}, {} bytes: {} error {}; then {}",
        what.name,
        value,
        len,
        said,
        error,
        gets(of, what, 4)
    );
}

// What is asked.

unsafe fn kinds() {
    let (four, six) = (i32::from(AF_INET), i32::from(AF_INET6));
    say!("which kinds there are: family, kind and protocol");
    for (family, kind, protocol) in [
        (four, SOCK_STREAM, IPPROTO_TCP),
        (four, SOCK_STREAM, 0),
        (four, 0, IPPROTO_TCP),
        (four, 0, 0),
        (six, SOCK_STREAM, 0),
        (six, 0, IPPROTO_TCP),
        (0, SOCK_STREAM, IPPROTO_TCP),
        (0, SOCK_STREAM, 0),
        (0, 0, 0),
        (four, SOCK_STREAM, IPPROTO_UDP),
        (four, SOCK_DGRAM, IPPROTO_TCP),
        (four, SOCK_DGRAM, IPPROTO_UDP),
        (four, SOCK_DGRAM, 0),
        (four, 99, IPPROTO_TCP),
        (four, 99, 0),
        (four, SOCK_STREAM, 99),
        (99, SOCK_STREAM, IPPROTO_TCP),
        (99, SOCK_STREAM, 0),
        (-1, SOCK_STREAM, IPPROTO_TCP),
        (four, -1, IPPROTO_TCP),
        (four, SOCK_STREAM, -1),
    ] {
        let (its, error) = after!(socket(family, kind, protocol));
        say!(
            "  {} {} {}: {} error {}",
            family,
            kind,
            protocol,
            its != INVALID_SOCKET,
            error
        );
        if its != INVALID_SOCKET {
            let its = Socket(its);
            say!("    its kind: {}", gets(&its, KIND, 4));
        }
    }
    for flags in [
        0,
        WSA_FLAG_OVERLAPPED,
        WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT,
        0x4000_0000,
    ] {
        let (its, error) = after!(WSASocketW(four, SOCK_STREAM, IPPROTO_TCP, null(), 0, flags));
        say!(
            "  WSASocketW with the flags {:#x}: {} error {}",
            flags,
            its != INVALID_SOCKET,
            error
        );
        if its != INVALID_SOCKET {
            drop(Socket(its))
        }
    }
}
unsafe fn defaults() {
    for (question, family) in [("IPv4", AF_INET), ("IPv6", AF_INET6)] {
        say!("a new socket for {}", question);
        let its = Socket::new(family);
        for option in OPTIONS {
            say!("  {}: {}", option.name, gets(&its, option, 4));
        }
    }
    say!("one that listens");
    let its = Socket::bound(AF_INET);
    needs("a listener", listen(its.0, 1) == 0);
    for option in [LISTENS, ERROR, SHARES, ALONE, TO_READ, TO_SEND] {
        say!("  {}: {}", option.name, gets(&its, option, 4));
    }
}
unsafe fn rooms() {
    say!("how much room somebody gives");
    let its = Socket::new(AF_INET);
    needs("keep alive", sets(&its, ALIVE, 1, 4).0 == 0);
    needs("no delay", sets(&its, NO_DELAY, 1, 4).0 == 0);
    for option in [KIND, ALIVE, LINGERS, TO_READ, NO_DELAY, IDLE] {
        for room in [0, 1, 2, 3, 5, 8] {
            say!(
                "  {}, {} bytes: {}",
                option.name,
                room,
                gets(&its, option, room)
            );
        }
    }
    let all = size_of::<WSAPROTOCOL_INFOW>() as i32;
    // Longer than the record.
    let mut info: [WSAPROTOCOL_INFOW; 2] = zeroed();
    for room in [0, all - 1, all + 1] {
        let mut len = room;
        let (said, error) = after!(getsockopt(
            its.0,
            SOL_SOCKET,
            SO_PROTOCOL_INFOW,
            (&raw mut info).cast(),
            &mut len
        ));
        say!(
            "  SO_PROTOCOL_INFOW, {} bytes: {} error {}, length {}",
            room,
            said,
            error,
            len
        );
    }
}
unsafe fn values() {
    say!("what somebody sets, and what it is then");
    for option in [ALIVE, SHARES, ALONE, TO_ALL, NO_DELAY] {
        let its = Socket::new(AF_INET);
        for (value, len) in [
            (1, 4),
            (0, 4),
            (2, 4),
            (0, 4),
            (0xffff_ffff, 4),
            (0, 4),
            (0x100, 4),
            (0, 4),
            (1, 1),
            (0, 1),
            (1, 2),
            (0, 2),
            (1, 0),
            (1, 3),
            (1, 8),
            (0, 4),
            (0x1_0000_0000, 8),
        ] {
            tries(&its, option, value, len)
        }
    }
    let its = Socket::new(AF_INET6);
    for (value, len) in [(0, 4), (1, 4), (0, 1), (1, 1), (2, 4), (0, 0)] {
        tries(&its, ONLY_SIX, value, len)
    }
    let its = Socket::new(AF_INET);
    for (option, values) in [
        (IDLE, [0, 1, 60, 32_767, 32_768, 0xffff_ffff]),
        (EACH, [0, 1, 60, 32_767, 32_768, 0xffff_ffff]),
        (TIMES, [0, 1, 10, 255, 256, 0xffff_ffff]),
        (TO_READ, [0, 1, 4_096, 100_000, 1 << 20, 0xffff_ffff]),
        (TO_SEND, [0, 1, 4_096, 100_000, 1 << 20, 0xffff_ffff]),
    ] {
        for value in values {
            tries(&its, option, value, 4)
        }
        for len in [0, 1, 2, 8] {
            tries(&its, option, 7, len)
        }
    }
    // Its first two bytes say whether, and the other two how many seconds.
    for (value, len) in [
        (0x0005_0001, 4),
        (0x0005_0000, 4),
        (0x0000_0001, 4),
        (0x0005_0002, 4),
        (0xffff_0001, 4),
        (0, 4),
        (1, 0),
        (1, 2),
        (1, 3),
        (1, 8),
    ] {
        tries(&its, LINGERS, value, len)
    }
    say!("what is only there to be read");
    for option in [ERROR, KIND, LISTENS] {
        tries(&its, option, 1, 4)
    }
}
unsafe fn unknown() {
    say!("an option that nobody knows");
    let its = Socket::new(AF_INET);
    for (name, level, number) in [
        ("a number of sockets", SOL_SOCKET, 0x7777),
        ("a number of TCP", IPPROTO_TCP, 0x7777),
        ("a number of IPv4", 0, 0x7777),
        ("a level", 0x1234, 1),
        ("an option of UDP", IPPROTO_UDP, 1),
    ] {
        let option = Opt {
            name,
            level,
            number,
        };
        for room in [4, 0] {
            say!("  {}, {} bytes: {}", name, room, gets(&its, option, room));
        }
        for len in [4, 0] {
            let (said, error) = sets(&its, option, 1, len);
            say!(
                "  {}, set with {} bytes: {} error {}",
                name,
                len,
                said,
                error
            );
        }
    }
}
unsafe fn with_a_port() {
    say!("who shares an address, and who has it alone");
    for (first, second) in [(SHARES, ALONE), (ALONE, SHARES)] {
        say!("  a new socket, {} first", first.name);
        let its = Socket::new(AF_INET);
        for option in [first, second] {
            tries(&its, option, 1, 4)
        }
        say!("  {} now: {}", first.name, gets(&its, first, 4));
        let (said, error) = its.binds(&Address::home(AF_INET));
        say!("  it's bound: {} error {}", said, error);
    }
    for (state, listens) in [("it's bound", false), ("it listens", true)] {
        for option in [SHARES, ALONE, ALIVE, NO_DELAY, TO_READ] {
            say!("  {}, and then {}", state, option.name);
            let its = Socket::bound(AF_INET);
            if listens {
                needs("a listener", listen(its.0, 1) == 0)
            }
            tries(&its, option, 1, 4);
            tries(&its, option, 0, 4)
        }
        say!("  {} to ::1, and then {}", state, ONLY_SIX.name);
        let its = Socket::bound(AF_INET6);
        if listens {
            needs("a listener", listen(its.0, 1) == 0)
        }
        tries(&its, ONLY_SIX, 0, 4);
        tries(&its, ONLY_SIX, 1, 4)
    }
    say!("a socket that listens without a port");
    let its = Socket::new(AF_INET);
    let (said, error) = after!(listen(its.0, 1));
    say!("  listen: {} error {}", said, error);
    let its = Socket::bound(AF_INET);
    for many in [-1, 0, 1, i32::MAX] {
        let (said, error) = after!(listen(its.0, many));
        say!(
            "  one with a port, room for {}: {} error {}",
            many,
            said,
            error
        );
    }
    let (said, error) = its.binds(&Address::home(AF_INET));
    say!("  it's bound once more: {} error {}", said, error);
}
unsafe fn addresses() {
    say!("which addresses bind takes");
    for (name, family, lens) in [
        ("IPv4", AF_INET, [0, 1, 2, 15, 16, 17, 28, 64, 128]),
        ("IPv6", AF_INET6, [0, 1, 2, 16, 24, 27, 28, 29, 128]),
    ] {
        for len in lens {
            let its = Socket::new(family);
            let mut to = Address::home(family);
            to.len = len;
            let (said, error) = its.binds(&to);
            say!("  {}, {} bytes: {} error {}", name, len, said, error);
        }
    }
    for (name, of, family) in [
        ("IPv4, the address says no family", AF_INET, 0),
        ("IPv4, it says IPv6", AF_INET, AF_INET6),
        ("IPv4, it says 99", AF_INET, 99),
        ("IPv6, it says no family", AF_INET6, 0),
        ("IPv6, it says IPv4", AF_INET6, AF_INET),
    ] {
        let its = Socket::new(of);
        let mut to = Address::home(of);
        to.its.ss_family = family;
        let (said, error) = its.binds(&to);
        say!("  {}: {} error {}", name, said, error);
        let (said, error) = its.binds(&Address::home(of));
        say!("    and then to a good one: {} error {}", said, error);
    }
    say!("its own address, and how much room there is");
    let its = Socket::bound(AF_INET);
    for room in [0, 2, 15, 16, 17, 128] {
        let (mut all, mut len): (SOCKADDR_STORAGE, i32) = (zeroed(), room);
        let (said, error) = after!(getsockname(its.0, (&raw mut all).cast(), &mut len));
        say!(
            "  {} bytes: {} error {}, length {}, its family {}",
            room,
            said,
            error,
            len,
            all.ss_family
        );
    }
}
unsafe fn controls() {
    say!("ioctlsocket, and the number that is there then");
    let its = Socket::new(AF_INET);
    for (name, what, value) in [
        ("FIONBIO with 1", FIONBIO, 1),
        ("FIONBIO with 0", FIONBIO, 0),
        ("FIONBIO with 2", FIONBIO, 2),
        ("FIONREAD", FIONREAD, BEFORE),
        ("one that nobody knows", 0x1234, BEFORE),
        ("another that nobody knows", 0x8004_6677_u32 as i32, BEFORE),
    ] {
        let mut value = value;
        let (said, error) = after!(ioctlsocket(its.0, what, &mut value));
        say!("  {}: {} error {}, {}", name, said, error, value);
    }
    let its = Socket::bound(AF_INET);
    needs("a listener", listen(its.0, 1) == 0);
    let mut value = BEFORE;
    let (said, error) = after!(ioctlsocket(its.0, FIONREAD, &mut value));
    say!(
        "  FIONREAD of one that listens: {} error {}, {}",
        said,
        error,
        value
    );
}

/// As many as Go has room for.
const MANY: usize = 32;
const RECORD: u32 = size_of::<WSAPROTOCOL_INFOW>() as u32;
static mut ROOM: [WSAPROTOCOL_INFOW; MANY] = unsafe { zeroed() };
/// How many it says there are, the error, and the length afterwards. Every byte of the room is as before if nobody writes.
unsafe fn lists(which: &[i32], room: u32) -> (i32, u32, u32) {
    let (at, mut len) = (&raw mut ROOM, room);
    at.cast::<u8>()
        .write_bytes(OLD, MANY * size_of::<WSAPROTOCOL_INFOW>());
    let (said, error) = after!(WSAEnumProtocolsW(which.as_ptr(), at.cast(), &mut len));
    (said, error, len)
}
/// How many bytes of the room aren't as they were, up to the last one.
unsafe fn written() -> usize {
    let at = (&raw const ROOM).cast::<u8>();
    (0..MANY * size_of::<WSAPROTOCOL_INFOW>())
        .rposition(|n| *at.add(n) != OLD)
        .map_or(0, |last| last + 1)
}
unsafe fn protocols() {
    say!("WSAEnumProtocolsW");
    for (name, which) in [
        ("for TCP, as Go", &[IPPROTO_TCP, 0][..]),
        ("for TCP and UDP", &[IPPROTO_TCP, IPPROTO_UDP, 0]),
        ("for none that is there", &[99, 0]),
        ("for an empty list", &[0]),
    ] {
        let all = MANY as u32 * RECORD;
        let (many, error, len) = lists(which, all);
        say!(
            "  {}: {} error {}, its length is as before {}, something is written {}",
            name,
            many,
            error,
            len == all,
            written() > 0
        );
        for n in 0..usize::try_from(many).unwrap_or(0).min(MANY) {
            let its = &raw const ROOM;
            let its = &(*its)[n];
            say!(
                "    family {} kind {} protocol {}, flags {:#x}, services {:#x}, number {}",
                its.iAddressFamily,
                its.iSocketType,
                its.iProtocol,
                its.dwProviderFlags,
                its.dwServiceFlags1,
                its.dwCatalogEntryId
            );
        }
    }
    let tcp = &[IPPROTO_TCP, 0];
    let (_, _, needed) = lists(tcp, 0);
    say!("  for TCP, and the length is 0: it wants {}", needed);
    let whole = needed.min(MANY as u32 * RECORD);
    for (name, room) in [
        ("no room", 0),
        ("one byte", 1),
        ("one record", RECORD),
        ("one byte less than it wants", whole.saturating_sub(1)),
        ("what it wants", whole),
    ] {
        let (many, error, len) = lists(tcp, room);
        say!(
            "  {}: {} error {}, length {}, something is written {}",
            name,
            many,
            error,
            len,
            written() > 0
        );
    }
    let (many, _, _) = lists(tcp, MANY as u32 * RECORD);
    for (name, family) in [("IPv4", AF_INET), ("IPv6", AF_INET6)] {
        let its = Socket::new(family);
        let mut info: WSAPROTOCOL_INFOW = zeroed();
        let mut len = RECORD as i32;
        let said = getsockopt(
            its.0,
            SOL_SOCKET,
            SO_PROTOCOL_INFOW,
            (&raw mut info).cast(),
            &mut len,
        );
        needs("a socket's record", said == 0);
        let bytes = |of: *const WSAPROTOCOL_INFOW| {
            core::slice::from_raw_parts(of.cast::<u8>(), RECORD as usize)
        };
        let all = &raw const ROOM;
        let same = (0..usize::try_from(many).unwrap_or(0).min(MANY)).any(|n| {
            (bytes(all.cast::<WSAPROTOCOL_INFOW>().add(n))
                .iter()
                .zip(bytes(&info)))
            .all(|(one, other)| one == other)
        });
        say!(
            "  the record of a socket for {} is one of these, byte for byte: {}",
            name,
            same
        );
    }
}

/// The letter behind the program's name, or 0.
unsafe fn letter() -> u16 {
    let line: *const u16 = GetCommandLineW();
    let (mut at, mut quoted) = (0, false);
    while *line.add(at) != 0 && (quoted || *line.add(at) != 0x20) {
        quoted ^= *line.add(at) == 0x22;
        at += 1
    }
    while *line.add(at) == 0x20 {
        at += 1
    }
    *line.add(at)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut about: WSADATA = zeroed();
        needs("sockets", WSAStartup(0x0202, &mut about) == 0);
        let letter = letter();
        let parts: [(u8, unsafe fn()); 9] = [
            (b'k', kinds),
            (b'd', defaults),
            (b'l', rooms),
            (b's', values),
            (b'u', unknown),
            (b'b', with_a_port),
            (b'a', addresses),
            (b'i', controls),
            (b'e', protocols),
        ];
        for (its, asks) in parts {
            if letter == 0 || letter == u16::from(its) {
                asks()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

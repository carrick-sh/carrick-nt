//! Clean-room x86_64 Windows console fixture asking for names and addresses where nothing goes over a network: what the machine is called (`gethostname`),
//! what the calls for sockets say to somebody who has none (`closesocket`, `setsockopt`, `getsockname`, `bind`, `ioctlsocket`), and which addresses belong
//! to `127.0.0.1`, `::1` and `localhost` (`GetAddrInfoW`, `FreeAddrInfoW`).
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1, and what becomes of the answer:
//! - `gethostname`: c-ares looks for a domain behind the first point of the name (`deps/cares/src/lib/ares_init.c`), each time that somebody makes a
//!   resolver. It has room for 256 letters. If the call says no, it goes on without a domain.
//! - `GetAddrInfoW`, `FreeAddrInfoW`: libuv's `uv_getaddrinfo` (`deps/uv/src/win/getaddrinfo.c`), for `dns.lookup`. Node wants streams, and
//!   `net.connect` mostly sets `AI_ADDRCONFIG`.
//! - The calls for sockets: libuv's `deps/uv/src/win/tcp.c`, `udp.c` and `winsock.c`.
//!
//! **What it never prints:** the machine's name, how long that is, and any address but those by which a machine reaches itself or means all of its own. Of the
//! name it says only whether the answer is as asked for, and whether another call gives the same one. **It never has a socket,** so nothing can come to the
//! machine. **No name goes to a server:** it looks only for addresses written as numbers, with one exception, `localhost`, and that name stays in the machine
//! ("Resolvers" in RFC 6761, section 6.3). Every other text that is no address comes with `AI_NUMERICHOST`, "the nodename must be a numeric address".
//!
//! With `AI_ADDRCONFIG` the answer depends on whether the machine has an address of that family. Those lines say so of the machine that made the recording.
//!
//! With a letter behind its name (`node_names n`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Networking::WinSock::{
    bind, closesocket, gethostname, getsockname, ioctlsocket, setsockopt, socket, FreeAddrInfoW,
    GetAddrInfoW, WSAStartup, ADDRINFOW, FIONBIO, INVALID_SOCKET, SOCKADDR, SOCKET, SOL_SOCKET,
    SO_REUSEADDR, WSADATA,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW};
use windows_sys::Win32::System::Threading::ExitProcess;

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
/// What a call says, and the last error after it. `WSAGetLastError` says the same one (`runtime_calls.json`).
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Nobody has given this program a handle with this number.
const NOBODYS: SOCKET = 0x7ff4;
/// No name has this byte in it.
const UNTOUCHED: u8 = 0x2a;
/// "A 256-byte buffer is always large enough" ("gethostname function"), and some more behind it.
const ROOM: usize = 256;
type Name = [u8; ROOM + 44];

/// How a program begins with sockets. `first_calls.json` has this answer.
unsafe fn begins() {
    let mut to: WSADATA = zeroed();
    say!("WSAStartup: {}", WSAStartup(0x0202, &mut to))
}
/// What Windows calls the machine, with its zero, and how long that is without it.
unsafe fn known(to: &mut Name) -> usize {
    to.fill(UNTOUCHED);
    gethostname(to.as_mut_ptr(), ROOM as i32);
    to.iter().position(|byte| *byte == 0).unwrap_or(0)
}
/// One call with room for so many bytes. If any are written, it says whether they are how the name begins.
#[inline(never)]
unsafe fn named(question: &str, name: &[u8], room: i32) {
    let mut to: Name = [UNTOUCHED; ROOM + 44];
    let (answer, error) = after!(gethostname(to.as_mut_ptr(), room));
    let written = to.iter().take_while(|byte| **byte != UNTOUCHED).count();
    // One by one, for a comparison of slices would need a C library.
    let begins_so = to[..written]
        .iter()
        .zip(name)
        .all(|(one, other)| one == other);
    say!(
        "{question}: {answer} error {error}, the place is as before {}, the whole name is there {}, only its beginning {}, a zero is the last of it {}, more than the room is written {}",
        written == 0,
        !name.is_empty() && written >= name.len() && begins_so,
        written > 0 && written < name.len() && begins_so,
        written > 0 && to[written - 1] == 0,
        usize::try_from(room).is_ok_and(|room| written > room)
    )
}
/// Nobody has begun with sockets yet.
unsafe fn too_early() {
    let (its, error) = after!(socket(99, 1, 0));
    say!(
        "before anybody has begun, a socket of no family: none {} error {error}",
        its == INVALID_SOCKET
    );
    named("  the machine's name", &[], ROOM as i32);
    named("  its name without room", &[], 0);
    calls("  no socket", INVALID_SOCKET);
    looks("  127.0.0.1", w!("127.0.0.1"), null(), wants(0, NUMERIC));
}
unsafe fn names() {
    begins();
    let mut its: Name = [UNTOUCHED; ROOM + 44];
    let len = known(&mut its);
    let name = &its[..=len];
    named("the machine's name", name, ROOM as i32);
    say!(
        "  it has letters {}, and nobody has touched the rest {}",
        len > 0,
        its[len + 1..].iter().all(|byte| *byte == UNTOUCHED)
    );
    named("  room for it and its zero", name, len as i32 + 1);
    named("  room for all but the zero", name, len as i32);
    named("  room for one byte", name, 1);
    named("  no room", name, 0);
}
/// Whether another call has the same name. It's a part of its own, because nobody on our way makes this call.
unsafe fn same_name() {
    begins();
    let mut its: Name = [UNTOUCHED; ROOM + 44];
    let len = known(&mut its);
    let name = &its[..=len];
    let mut wide = [0u16; ROOM];
    let mut units = ROOM as u32;
    let done = GetComputerNameExW(ComputerNameDnsHostname, wide.as_mut_ptr(), &mut units);
    let wide = &wide[..(units as usize).min(ROOM)];
    let same = |fits: fn(u8, u16) -> bool| {
        wide.len() == len && name.iter().zip(wide).all(|(one, other)| fits(*one, *other))
    };
    say!(
        "GetComputerNameExW says {}: the same name {}, the same but for the size of its letters {}",
        done != 0,
        same(|one, other| u16::from(one) == other),
        same(|one, other| u8::try_from(other).is_ok_and(|it| it.eq_ignore_ascii_case(&one)))
    );
}
/// Each of them wants a socket and gets something that is none.
#[inline(never)]
unsafe fn calls(question: &str, its: SOCKET) {
    // 127.0.0.1, and any port.
    let own: [u16; 8] = [2, 0, 0x7f, 0x100, 0, 0, 0, 0];
    let yes = 1i32;
    let (answer, error) = after!(bind(its, own.as_ptr().cast::<SOCKADDR>(), 16));
    say!("{question}, bind: {answer} error {error}");
    let mut to = [0x2a2au16; 14];
    let mut len = 28;
    let (answer, error) = after!(getsockname(its, to.as_mut_ptr().cast(), &mut len));
    say!(
        "{question}, getsockname: {answer} error {error}, the place and its length are as before {}",
        len == 28 && to.iter().all(|unit| *unit == 0x2a2a)
    );
    let (answer, error) = after!(setsockopt(
        its,
        SOL_SOCKET,
        SO_REUSEADDR,
        (&raw const yes).cast(),
        4
    ));
    say!("{question}, setsockopt: {answer} error {error}");
    let mut wants = 1;
    let (answer, error) = after!(ioctlsocket(its, FIONBIO, &mut wants));
    say!(
        "{question}, ioctlsocket: {answer} error {error}, its number is as before {}",
        wants == 1
    );
    let (answer, error) = after!(closesocket(its));
    say!("{question}, closesocket: {answer} error {error}")
}
unsafe fn no_sockets() {
    begins();
    let (its, error) = after!(socket(99, 1, 0));
    say!(
        "a socket of no family: none {} error {error}",
        its == INVALID_SOCKET
    );
    calls("no socket", INVALID_SOCKET);
    calls("a number that nobody has", NOBODYS)
}

/// `AI_PASSIVE`, `AI_CANONNAME`, `AI_NUMERICHOST` and `AI_ADDRCONFIG`.
const PASSIVE: i32 = 1;
const CANONICAL: i32 = 2;
const NUMERIC: i32 = 4;
const CONFIGURED: i32 = 0x400;
/// `AF_INET`, `AF_INET6`, and `SOCK_STREAM`.
const V4: i32 = 2;
const V6: i32 = 23;
const STREAM: i32 = 1;
/// As libuv asks for Node.
unsafe fn wants(family: i32, flags: i32) -> Option<ADDRINFOW> {
    let mut its: ADDRINFOW = zeroed();
    its.ai_family = family;
    its.ai_socktype = STREAM;
    its.ai_flags = flags;
    Some(its)
}
/// Only an address that every machine has gets a name.
unsafe fn address(of: &ADDRINFOW) -> (&'static str, u16) {
    if of.ai_addr.is_null() || of.ai_addrlen < 16 {
        return ("none", 0);
    }
    let its = of.ai_addr.cast::<u8>();
    let port = u16::from_be_bytes([*its.add(2), *its.add(3)]);
    let byte = |at: usize| *its.add(at);
    let is_zero = |from: usize, to: usize| (from..to).all(|at| byte(at) == 0);
    let is = match (of.ai_family, of.ai_addrlen) {
        (V4, _) if is_zero(4, 8) => "0.0.0.0",
        (V4, _) if (4..8).map(byte).eq([127, 0, 0, 1]) => "127.0.0.1",
        (V6, 28) if is_zero(4, 28) => "::",
        (V6, 28) if is_zero(4, 23) && byte(23) == 1 && is_zero(24, 28) => "::1",
        _ => "another one",
    };
    (is, port)
}
unsafe fn is_same(one: PCWSTR, other: PCWSTR) -> bool {
    if one.is_null() || other.is_null() {
        return one == other;
    }
    let mut at = 0;
    while *one.add(at) == *other.add(at) {
        if *one.add(at) == 0 {
            return true;
        }
        at += 1
    }
    false
}
#[inline(never)]
unsafe fn looks(question: &str, name: PCWSTR, service: PCWSTR, wants: Option<ADDRINFOW>) {
    const NOTHING: usize = 0x2a;
    let mut to = NOTHING as *mut ADDRINFOW;
    let hints = wants.as_ref().map_or(null(), |its| its as *const ADDRINFOW);
    let (answer, error) = after!(GetAddrInfoW(name, service, hints, &mut to));
    let place = match to as usize {
        0 => "null",
        NOTHING => "as before",
        _ => "a list",
    };
    say!("{question}: {answer} error {error}, the place has {place}");
    if to.is_null() || to as usize == NOTHING {
        return;
    }
    let mut next = to;
    while let Some(its) = next.as_ref() {
        let (is, port) = address(its);
        say!(
            "    {is} port {port}, flags {:#x} family {} kind {} protocol {} length {}, a canonical name {}, as asked {}",
            its.ai_flags,
            its.ai_family,
            its.ai_socktype,
            its.ai_protocol,
            its.ai_addrlen,
            !its.ai_canonname.is_null(),
            is_same(its.ai_canonname, name)
        );
        next = its.ai_next
    }
    let ((), error) = after!(FreeAddrInfoW(to));
    say!("    given back: error {error}")
}
unsafe fn addresses() {
    begins();
    let [v4, v6, own] = [w!("127.0.0.1"), w!("::1"), w!("localhost")];
    for (text, name) in [("127.0.0.1", v4), ("::1", v6), ("localhost", own)] {
        for (family_text, family) in [("any family", 0), ("IPv4", V4), ("IPv6", V6)] {
            for (flags_text, flags) in [
                ("no flag", 0),
                ("as a number", NUMERIC),
                ("with its canonical name", CANONICAL),
                ("as the machine is set up", CONFIGURED),
            ] {
                let mut line = Line {
                    bytes: [0; 256],
                    len: 0,
                };
                let _ = write!(line, "{text}, {family_text}, {flags_text}");
                let question = core::str::from_utf8(&line.bytes[..line.len]).unwrap_or("");
                looks(question, name, null(), wants(family, flags))
            }
        }
        looks("  without any wish", name, null(), None)
    }
    let numeric = || wants(0, NUMERIC);
    looks("a port", v4, w!("80"), numeric());
    looks("the last port", v4, w!("65535"), numeric());
    looks("a port that is too high", v4, w!("65536"), numeric());
    looks("no letters for a port", v4, w!(""), numeric());
    looks(
        "a service that nobody has",
        v4,
        w!("nobodys-service"),
        numeric(),
    );
    looks("a port without a name", null(), w!("80"), wants(0, 0));
    looks("  to listen", null(), w!("80"), wants(0, PASSIVE));
    looks("neither a name nor a port", null(), null(), wants(0, 0));
    looks(
        "a number that is no address",
        w!("300.1.1.1"),
        null(),
        numeric(),
    );
    looks(
        "a name in place of a number",
        w!("nobody"),
        null(),
        numeric(),
    );
    looks("a family that nobody has", v4, null(), wants(99, NUMERIC));
    let mut odd = wants(0, NUMERIC);
    if let Some(its) = &mut odd {
        its.ai_socktype = 99
    }
    looks("a kind that nobody has", v4, null(), odd);
    let mut odd = wants(0, NUMERIC);
    if let Some(its) = &mut odd {
        its.ai_addrlen = 1
    }
    looks("a wish with a length", v4, null(), odd);
    looks(
        "a canonical name of nothing",
        null(),
        w!("80"),
        wants(0, CANONICAL),
    )
}
/// Whatever has no place, or less than no room. Windows may end the program at any of these.
unsafe fn nulls() {
    begins();
    let mut its: Name = [UNTOUCHED; ROOM + 44];
    let len = known(&mut its);
    named("less than no room", &its[..=len], -1);
    let (answer, error) = after!(gethostname(null_mut(), 0));
    say!("no place and no room: {answer} error {error}");
    let (answer, error) = after!(gethostname(null_mut(), ROOM as i32));
    say!("no place, but room: {answer} error {error}");
    let ((), error) = after!(FreeAddrInfoW(null()));
    say!("no list given back: error {error}");
    let (answer, error) = after!(GetAddrInfoW(w!("127.0.0.1"), null(), null(), null_mut()));
    say!("no place for a list: {answer} error {error}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'b', too_early as unsafe fn()),
            (b'n', names),
            (b'w', same_name),
            (b's', no_sockets),
            (b'a', addresses),
            (b'0', nulls),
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

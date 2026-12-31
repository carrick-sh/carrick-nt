//! Clean-room x86_64 Windows console fixture asking the rest of what a program can want of names and addresses, where nothing goes over a network: how an address
//! may be written, which kinds of sockets and which services an answer is for (`GetAddrInfoW`), and which name and service belong to an address
//! (`GetNameInfoW`). `node_names` has asked the first questions of `GetAddrInfoW`, and they aren't here again.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, and how they call:
//! - Node v26.15.1, `dns.lookup`: libuv's `uv_getaddrinfo` (`deps/uv/src/win/getaddrinfo.c`, MIT licence), with a wish or without one.
//! - Node, `dns.lookupService`: libuv's `uv_getnameinfo` (`deps/uv/src/win/getnameinfo.c`). Whatever the family is, it says that the address has 128 bytes. It has
//!   room for 1025 letters of the name and 32 of the service, and Node wants a name (`NI_NAMEREQD`).
//! - Go (`src/net/lookup_windows.go`, BSD licence): a name without a service for streams, and a service without a name, with the protocol beside the kind.
//!
//! **No question goes to a server.** The only names that are looked for are `localhost`, in other letters and with a point behind it, which stays in the machine
//! (RFC 6761, section 6.3), and what `gethostname` says, and nothing at all, which "GetAddrInfoW function" says means the machine itself. Only for
//! `127.0.0.1` and `::1` is a name wanted. Every other text comes with `AI_NUMERICHOST`, and without it only if it has letters and Windows has just read it as an address. Every other
//! address comes with `NI_NUMERICHOST`. So what Windows says of a name that nobody has isn't asked here.
//!
//! **What it never prints:** the machine's name, how long that is, and its addresses. It says only whether a name is the one that `gethostname` has. It never has a
//! socket, writes no file and changes nothing.
//!
//! Whatever could end the program is asked by a child, the same program with a number behind its name. It says nothing, and its exit code has the answer.
//!
//! With a letter behind its name (`host_names s`) it asks only the questions of one part. The recording is of all of them. It ends with 9 if something can't be
//! asked, and says what. Then it's no recording.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{w, PCWSTR, PWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError};
use windows_sys::Win32::Networking::WinSock::{
    gethostname, FreeAddrInfoW, GetAddrInfoW, GetNameInfoW, WSACleanup, WSAStartup, ADDRINFOW,
    SOCKADDR, WSADATA,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetExitCodeProcess, TerminateProcess, WaitForSingleObject,
    PROCESS_INFORMATION, STARTUPINFOW,
};

/// One line of text, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Line {
    const EMPTY: Line = Line {
        bytes: [0; 256],
        len: 0,
    };
    fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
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
macro_rules! line {
    ($($text:tt)*) => {{
        let mut line = Line::EMPTY;
        let _ = write!(line, $($text)*);
        line
    }};
}
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = line!($($text)*);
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
/// This can't be asked here, so there is no recording.
unsafe fn not_asked(what: &str) -> ! {
    say!("can't be asked: {}", what);
    ExitProcess(9)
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
unsafe fn begins() {
    let mut to: WSADATA = zeroed();
    if WSAStartup(0x0202, &mut to) != 0 {
        not_asked("sockets don't begin")
    }
}
unsafe fn units(text: PCWSTR) -> usize {
    (0..).take_while(|at| *text.add(*at) != 0).count()
}
fn small(unit: u16) -> u16 {
    match unit {
        0x41..=0x5a => unit + 0x20,
        _ => unit,
    }
}

/// What `gethostname` says. Nobody prints it.
struct Machine {
    name: [u16; 257],
    len: usize,
}
impl Machine {
    /// Sockets have begun.
    unsafe fn this() -> Machine {
        let mut bytes = [0u8; 256];
        if gethostname(bytes.as_mut_ptr(), 256) != 0 || bytes[0] == 0 {
            not_asked("the machine has no name")
        }
        let mut name = [0; 257];
        for (to, from) in name.iter_mut().zip(bytes) {
            *to = u16::from(from)
        }
        let len = name.iter().position(|unit| *unit == 0).unwrap_or(0);
        Machine { name, len }
    }
    /// What a name is, without saying it.
    unsafe fn knows(&self, its: PCWSTR, asked: PCWSTR) -> &'static str {
        if its.is_null() {
            return "none";
        }
        let text = core::slice::from_raw_parts(its, units(its));
        let own = &self.name[..self.len];
        let same = |other: &[u16]| {
            text.len() == other.len() && text.iter().zip(other).all(|(one, two)| one == two)
        };
        let alike = |text: &[u16], other: &[u16]| {
            text.len() == other.len()
                && (text.iter().zip(other)).all(|(one, two)| small(*one) == small(*two))
        };
        const LOCALHOST: PCWSTR = w!("localhost");
        let localhost = core::slice::from_raw_parts(LOCALHOST, units(LOCALHOST));
        if text.is_empty() {
            "empty"
        } else if same(own) {
            "the machine's"
        } else if alike(text, own) {
            "the machine's, in other letters"
        } else if text.len() > own.len()
            && text[own.len()] == u16::from(b'.')
            && alike(&text[..own.len()], own)
        {
            "the machine's, and a domain"
        } else if same(localhost) {
            "localhost"
        } else if !asked.is_null() && same(core::slice::from_raw_parts(asked, units(asked))) {
            "as asked"
        } else {
            "another one"
        }
    }
}

/// `AI_PASSIVE`, `AI_CANONNAME`, `AI_NUMERICHOST`, `AI_NUMERICSERV`, `AI_ALL`, `AI_ADDRCONFIG` and `AI_V4MAPPED`.
const PASSIVE: i32 = 1;
const CANONICAL: i32 = 2;
const NUMERIC: i32 = 4;
const NUMERIC_SERVICE: i32 = 8;
const ALL: i32 = 0x100;
const CONFIGURED: i32 = 0x400;
const MAPPED: i32 = 0x800;
/// "ADDRINFOW structure" and "GetAddrInfoW function" have no flag with this number.
const NOBODYS_FLAG: i32 = 0x200;
/// `AF_INET` and `AF_INET6`.
const V4: i32 = 2;
const V6: i32 = 23;
/// `SOCK_STREAM` and `SOCK_DGRAM`, `IPPROTO_TCP` and `IPPROTO_UDP`.
const STREAM: i32 = 1;
const DATAGRAM: i32 = 2;
const TCP: i32 = 6;
const UDP: i32 = 17;

/// What somebody wants of [`GetAddrInfoW`].
#[derive(Clone, Copy)]
struct Wish {
    family: i32,
    kind: i32,
    protocol: i32,
    flags: i32,
}
const ANY: Wish = Wish {
    family: 0,
    kind: STREAM,
    protocol: 0,
    flags: 0,
};
const NUMBER: Wish = Wish {
    flags: NUMERIC,
    ..ANY
};
impl Wish {
    unsafe fn hints(self) -> ADDRINFOW {
        let mut its: ADDRINFOW = zeroed();
        its.ai_family = self.family;
        its.ai_socktype = self.kind;
        its.ai_protocol = self.protocol;
        its.ai_flags = self.flags;
        its
    }
}
/// Whose addresses an answer has.
#[derive(Clone, Copy, PartialEq)]
enum Whose {
    /// The program wrote it itself, or every machine has it.
    Everybodys,
    /// Nobody prints them, or how many there are.
    Machines,
}
/// The address of an entry, with its port and for IPv6 its scope.
unsafe fn address(of: &ADDRINFOW) -> Line {
    let its = of.ai_addr.cast::<u8>();
    if its.is_null() || of.ai_addrlen < 16 {
        return line!("no address");
    }
    let bytes = |from: usize, n: usize| core::slice::from_raw_parts(its.add(from), n);
    let port = u16::from_be_bytes([*its.add(2), *its.add(3)]);
    if of.ai_family == V4 {
        let b = bytes(4, 4);
        let rest = bytes(8, 8).iter().all(|byte| *byte == 0);
        return line!(
            "{}.{}.{}.{} port {port}, zeros behind it {rest}",
            b[0],
            b[1],
            b[2],
            b[3]
        );
    }
    if of.ai_family != V6 || of.ai_addrlen < 28 {
        return line!("an address of another kind");
    }
    let mut text = Line::EMPTY;
    for pair in bytes(8, 16).chunks_exact(2) {
        let _ = write!(text, "{:x}:", u16::from_be_bytes([pair[0], pair[1]]));
    }
    let flow = bytes(4, 4).iter().all(|byte| *byte == 0);
    let b = bytes(24, 4);
    let scope = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let _ = write!(text, " port {port}, no flow {flow}, scope {scope}");
    text
}
/// One call, and all that it gives. Returns whether it said yes.
#[inline(never)]
unsafe fn looks(
    question: &str,
    name: PCWSTR,
    service: PCWSTR,
    wish: Option<Wish>,
    whose: Whose,
) -> bool {
    let hints = wish.map(|wish| wish.hints());
    looks_with(question, name, service, hints.as_ref(), whose)
}
#[inline(never)]
unsafe fn looks_with(
    question: &str,
    name: PCWSTR,
    service: PCWSTR,
    hints: Option<&ADDRINFOW>,
    whose: Whose,
) -> bool {
    const NOTHING: usize = 0x2a;
    let mut to = NOTHING as *mut ADDRINFOW;
    let hints = hints.map_or(null(), |its| its as *const ADDRINFOW);
    let (answer, error) = after!(GetAddrInfoW(name, service, hints, &mut to));
    let place = match to as usize {
        0 => "null",
        NOTHING => "as before",
        _ => "a list",
    };
    say!("{question}: {answer} error {error}, the place has {place}");
    if to.is_null() || to as usize == NOTHING {
        return answer == 0;
    }
    let machine = Machine::this();
    if whose == Whose::Machines {
        let (mut one, mut fits, mut unnamed) = (false, true, true);
        let kind = hints.as_ref().map_or(0, |its| its.ai_socktype);
        let mut next = to;
        while let Some(its) = next.as_ref() {
            one |= its.ai_family == V4 || its.ai_family == V6;
            fits &= its.ai_socktype == kind && its.ai_protocol == 0;
            unnamed &= next == to || its.ai_canonname.is_null();
            next = its.ai_next
        }
        say!("    the machine's own addresses: IPv4 or IPv6 {one}, all of the kind as asked and no protocol {fits}, the first one's name {}, the others have none {unnamed}",
            machine.knows((*to).ai_canonname, name))
    } else {
        let mut next = to;
        while let Some(its) = next.as_ref() {
            say!(
                "    {}, flags {:#x} family {} kind {} protocol {} length {}, name {}",
                address(its).text(),
                its.ai_flags,
                its.ai_family,
                its.ai_socktype,
                its.ai_protocol,
                its.ai_addrlen,
                machine.knows(its.ai_canonname, name)
            );
            next = its.ai_next
        }
    }
    FreeAddrInfoW(to);
    answer == 0
}
/// How an address may be written. Whatever is none is refused at once, because no name is wanted.
unsafe fn spellings() {
    begins();
    let ours = Whose::Everybodys;
    for (text, name) in [
        ("127.1", w!("127.1")),
        ("127.0.1", w!("127.0.1")),
        ("2130706433", w!("2130706433")),
        ("4294967296", w!("4294967296")),
        ("0x7f.1", w!("0x7f.1")),
        ("0x7F000001", w!("0x7F000001")),
        ("0177.0.0.1", w!("0177.0.0.1")),
        ("127.0.0.010", w!("127.0.0.010")),
        ("127.0.0.08", w!("127.0.0.08")),
        ("127.0.0.256", w!("127.0.0.256")),
        ("127.0.0", w!("127.0.0")),
        ("127.0.0.", w!("127.0.0.")),
        ("127..0.1", w!("127..0.1")),
        ("127.0.0.1.", w!("127.0.0.1.")),
        ("1.2.3.4.5", w!("1.2.3.4.5")),
        ("127.0.0.1:80", w!("127.0.0.1:80")),
        ("127.0.0.1 with a space before", w!(" 127.0.0.1")),
        ("127.0.0.1 with a space behind", w!("127.0.0.1 ")),
        ("0.0.0.0", w!("0.0.0.0")),
        ("255.255.255.255", w!("255.255.255.255")),
        ("::", w!("::")),
        ("0:0:0:0:0:0:0:1", w!("0:0:0:0:0:0:0:1")),
        ("0:0:0:0:0:0:1", w!("0:0:0:0:0:0:1")),
        ("::00001", w!("::00001")),
        ("FFFF::ABCD", w!("FFFF::ABCD")),
        ("1::2::3", w!("1::2::3")),
        ("1:", w!("1:")),
        ("::ffff:127.0.0.1", w!("::ffff:127.0.0.1")),
        ("::127.0.0.1", w!("::127.0.0.1")),
        ("::ffff:127.1", w!("::ffff:127.1")),
        ("[::1]", w!("[::1]")),
        ("[::1]:80", w!("[::1]:80")),
        ("::1%0", w!("::1%0")),
        ("::1%1", w!("::1%1")),
        ("fe80::1%4000000000", w!("fe80::1%4000000000")),
        ("fe80::1%4294967296", w!("fe80::1%4294967296")),
        ("fe80::1%", w!("fe80::1%")),
        ("fe80::1%nobody", w!("fe80::1%nobody")),
        ("::1/128", w!("::1/128")),
        ("a%60b", w!("a%60b")),
        ("a b", w!("a b")),
    ] {
        if looks(text, name, null(), Some(NUMBER), ours) {
            // It's an address, so nobody looks for a name.
            looks("  without the flag", name, null(), Some(ANY), ours);
        }
    }
    // No letters mean the machine itself, so nobody prints what comes back. `own_names` asks without the flag.
    looks("no letters", w!(""), null(), Some(NUMBER), Whose::Machines);
    // Long texts of one letter. The longest host name has 255 bytes, and `NI_MAXHOST` is 1025.
    for len in [63, 64, 255, 256, 1024, 1025] {
        let mut name = [0u16; 1026];
        name[..len].fill(u16::from(b'a'));
        looks(
            line!("{len} letters").text(),
            name.as_ptr(),
            null(),
            Some(NUMBER),
            ours,
        );
    }
    // Half of a letter that needs two.
    let half = [0xd800u16, 0];
    looks("half a letter", half.as_ptr(), null(), Some(NUMBER), ours);
}
/// Names that stay in the machine.
unsafe fn own_names() {
    begins();
    let ours = Whose::Everybodys;
    let named = Wish {
        flags: CANONICAL,
        ..ANY
    };
    looks(
        "localhost, and its name",
        w!("localhost"),
        null(),
        Some(named),
        ours,
    );
    for (text, name) in [
        ("LOCALHOST", w!("LOCALHOST")),
        ("localhost.", w!("localhost.")),
    ] {
        looks(text, name, null(), Some(ANY), ours);
        looks("  and its name", name, null(), Some(named), ours);
    }
    for (text, kind, protocol) in [
        ("any kind", 0, 0),
        ("datagrams", DATAGRAM, 0),
        ("streams by TCP", STREAM, TCP),
        ("streams by UDP", STREAM, UDP),
    ] {
        let wish = Wish {
            kind,
            protocol,
            ..ANY
        };
        looks(
            line!("localhost, {text}").text(),
            w!("localhost"),
            w!("80"),
            Some(wish),
            ours,
        );
    }
    for (text, flags) in [
        ("to listen", PASSIVE),
        ("IPv4 as IPv6", MAPPED),
        ("both as IPv6", MAPPED | ALL),
        ("both, without the first flag", ALL),
        ("a flag that nobody has", NOBODYS_FLAG),
    ] {
        let wish = Wish {
            family: V6,
            flags,
            ..ANY
        };
        looks(
            line!("localhost as IPv6, {text}").text(),
            w!("localhost"),
            null(),
            Some(wish),
            ours,
        );
    }
    // Node hands these three on as they come from the hints of `dns.lookup`.
    for (family_text, family) in [("any family", 0), ("IPv4", V4), ("IPv6", V6)] {
        for (flags_text, flags) in [
            ("as the machine is set up, and mapped", CONFIGURED | MAPPED),
            (
                "as the machine is set up, mapped, and both",
                CONFIGURED | MAPPED | ALL,
            ),
        ] {
            let wish = Wish {
                family,
                flags,
                ..ANY
            };
            looks(
                line!("localhost, {family_text}, {flags_text}").text(),
                w!("localhost"),
                null(),
                Some(wish),
                ours,
            );
        }
    }
    let mapped = Wish {
        flags: MAPPED,
        ..ANY
    };
    looks(
        "localhost, any family, and mapped",
        w!("localhost"),
        null(),
        Some(mapped),
        ours,
    );
    let machine = Machine::this();
    for (text, name) in [
        ("the machine's name", machine.name.as_ptr()),
        ("no name", w!("")),
    ] {
        for (kind_text, kind) in [("any kind", 0), ("streams", STREAM)] {
            for (flags_text, flags) in [("no flag", 0), ("its name", CANONICAL)] {
                let wish = Wish { kind, flags, ..ANY };
                let question = line!("{text}, {kind_text}, {flags_text}");
                looks(question.text(), name, null(), Some(wish), Whose::Machines);
            }
        }
    }
}
/// Which kinds, protocols and flags an address goes with, and what a wish may have beside them.
unsafe fn wishes() {
    begins();
    let ours = Whose::Everybodys;
    let v4 = w!("127.0.0.1");
    for kind in 0..=5 {
        for protocol in [0, 1, TCP, UDP, 99, -1] {
            let wish = Wish {
                kind,
                protocol,
                ..NUMBER
            };
            looks(
                line!("127.0.0.1, kind {kind} protocol {protocol}").text(),
                v4,
                null(),
                Some(wish),
                ours,
            );
        }
    }
    for family in [-1, 1, 3, V6] {
        let wish = Wish { family, ..NUMBER };
        looks(
            line!("127.0.0.1, family {family}").text(),
            v4,
            null(),
            Some(wish),
            ours,
        );
    }
    for (text, family, flags) in [
        ("to listen", 0, PASSIVE),
        ("IPv4 as IPv6", V6, MAPPED),
        ("both as IPv6", V6, MAPPED | ALL),
        ("as IPv4, and mapped", V4, MAPPED),
        ("any family, and mapped", 0, MAPPED),
        ("a flag that nobody has", 0, NOBODYS_FLAG),
        ("its name, and as set up", 0, CANONICAL | CONFIGURED),
    ] {
        let wish = Wish {
            family,
            flags: flags | NUMERIC,
            ..ANY
        };
        looks(
            line!("127.0.0.1, {text}").text(),
            v4,
            null(),
            Some(wish),
            ours,
        );
    }
    // "All other members of the addrinfoW structure must be zero or NULL."
    let mut wish = NUMBER.hints();
    wish.ai_canonname = v4.cast_mut();
    looks_with("a wish with a name", v4, null(), Some(&wish), ours);
    let mut place = [0u16; 8];
    let mut wish = NUMBER.hints();
    wish.ai_addr = place.as_mut_ptr().cast();
    looks_with("a wish with an address", v4, null(), Some(&wish), ours);
    let mut second = NUMBER.hints();
    let mut wish = NUMBER.hints();
    wish.ai_next = &mut second;
    looks_with(
        "a wish with another one behind",
        v4,
        null(),
        Some(&wish),
        ours,
    );
    // Which mistake is named if there are two.
    let wish = Wish {
        family: 99,
        kind: 99,
        ..NUMBER
    };
    looks("neither family nor kind", v4, null(), Some(wish), ours);
    looks(
        "neither a kind nor an address",
        w!("a b"),
        null(),
        Some(Wish { family: 0, ..wish }),
        ours,
    );
    looks(
        "neither an address nor a service",
        w!("a b"),
        w!("nobodys-service"),
        Some(NUMBER),
        ours,
    );
}
/// Which port a service has.
unsafe fn services() {
    begins();
    let ours = Whose::Everybodys;
    let v4 = w!("127.0.0.1");
    for (text, service) in [
        ("0", w!("0")),
        ("080", w!("080")),
        ("+80", w!("+80")),
        ("-1", w!("-1")),
        ("80 with a space before", w!(" 80")),
        ("80 with a space behind", w!("80 ")),
        ("80a", w!("80a")),
        ("0x50", w!("0x50")),
        ("65616", w!("65616")),
        ("4294967376", w!("4294967376")),
        ("http", w!("http")),
        ("HTTP", w!("HTTP")),
        ("www", w!("www")),
        ("ssh", w!("ssh")),
    ] {
        looks(
            line!("service {text}").text(),
            v4,
            service,
            Some(NUMBER),
            ours,
        );
    }
    for (text, service) in [
        ("80", w!("80")),
        ("http", w!("http")),
        ("no letters", w!("")),
    ] {
        let wish = Wish {
            flags: NUMERIC | NUMERIC_SERVICE,
            ..ANY
        };
        looks(
            line!("service {text}, as a number").text(),
            v4,
            service,
            Some(wish),
            ours,
        );
    }
    // Go asks without a name. The first of these is known with both protocols, the second with TCP and the third with UDP only.
    for (text, service) in [
        ("domain", w!("domain")),
        ("http", w!("http")),
        ("tftp", w!("tftp")),
        ("80", w!("80")),
        ("nobodys-service", w!("nobodys-service")),
    ] {
        looks(
            line!("no name, service {text}, no wish").text(),
            null(),
            service,
            None,
            ours,
        );
        for (kind_text, kind, protocol) in [
            ("any kind", 0, 0),
            ("streams", STREAM, 0),
            ("TCP", STREAM, TCP),
            ("UDP", DATAGRAM, UDP),
        ] {
            let wish = Wish {
                family: V4,
                kind,
                protocol,
                flags: 0,
            };
            looks(
                line!("no name, service {text}, {kind_text}").text(),
                null(),
                service,
                Some(wish),
                ours,
            );
        }
    }
    // This one may mean the machine itself too.
    looks(
        "no name, no letters",
        null(),
        w!(""),
        Some(ANY),
        Whose::Machines,
    );
}

/// `NI_NOFQDN`, `NI_NUMERICHOST`, `NI_NAMEREQD`, `NI_NUMERICSERV` and `NI_DGRAM`.
const SHORT: i32 = 1;
const NAME_AS_NUMBER: i32 = 2;
const NAME_WANTED: i32 = 4;
const SERVICE_AS_NUMBER: i32 = 8;
const DATAGRAMS: i32 = 0x10;
/// `NI_MAXHOST`, and `NI_MAXSERV`.
const NAME_ROOM: usize = 1025;
const SERVICE_ROOM: usize = 32;
/// No name and no service has it in it.
const UNTOUCHED: u16 = 0x2a2a;

/// An address in memory, with room for any (`SOCKADDR_STORAGE`), and how long the caller says it is.
#[derive(Clone, Copy)]
#[repr(C, align(8))]
struct Address {
    bytes: [u8; 128],
    len: i32,
}
impl Address {
    const fn of(family: u16, port: u16, at: usize, address: &[u8]) -> Address {
        let mut bytes = [0; 128];
        [bytes[0], bytes[1]] = family.to_le_bytes();
        [bytes[2], bytes[3]] = port.to_be_bytes();
        let mut n = 0;
        while n < address.len() {
            bytes[at + n] = address[n];
            n += 1
        }
        Address { bytes, len: 128 }
    }
    const fn v4(address: [u8; 4], port: u16) -> Address {
        Address::of(V4 as u16, port, 4, &address)
    }
    const fn v6(last: u8, port: u16) -> Address {
        let mut address = [0; 16];
        address[15] = last;
        Address::of(V6 as u16, port, 8, &address)
    }
    const fn long(self, len: i32) -> Address {
        Address { len, ..self }
    }
    const fn family(mut self, family: u16) -> Address {
        [self.bytes[0], self.bytes[1]] = family.to_le_bytes();
        self
    }
}
/// How many letters have room, each behind the other, and whether the place is null.
#[derive(Clone, Copy)]
struct Room {
    name: Option<usize>,
    service: Option<usize>,
}
const AS_LIBUV: Room = Room {
    name: Some(NAME_ROOM),
    service: Some(SERVICE_ROOM),
};
/// A text that everybody may know.
fn plain(text: &[u16]) -> Line {
    let mut line = Line::EMPTY;
    for unit in text {
        let _ = match u8::try_from(*unit) {
            Ok(byte @ 0x20..=0x7e) => write!(line, "{}", char::from(byte)),
            _ => write!(line, "\\u{unit:x}"),
        };
    }
    line
}
#[inline(never)]
unsafe fn names(question: &str, of: &Address, room: Room, flags: i32) {
    let machine = Machine::this();
    let mut name = [UNTOUCHED; NAME_ROOM + 8];
    let mut service = [UNTOUCHED; SERVICE_ROOM + 8];
    let place = |room: Option<usize>, to: PWSTR| room.map_or(null_mut(), |_| to);
    let size = |room: Option<usize>| room.unwrap_or(0);
    let (answer, error) = after!(GetNameInfoW(
        of.bytes.as_ptr().cast::<SOCKADDR>(),
        of.len,
        place(room.name, name.as_mut_ptr()),
        size(room.name) as u32,
        place(room.service, service.as_mut_ptr()),
        size(room.service) as u32,
        flags,
    ));
    // Whether it's a whole text, only its beginning, or nothing.
    let kind = |its: &[u16], room: Option<usize>| {
        let end = its.iter().position(|unit| *unit == 0);
        let touched = its.iter().any(|unit| *unit != UNTOUCHED);
        let past = its[size(room)..].iter().any(|unit| *unit != UNTOUCHED);
        match (touched, end, past) {
            (false, _, _) => (false, "as before"),
            (true, _, true) => (false, "written past its room"),
            (true, None, false) => (false, "a text without an end"),
            (true, Some(_), false) => (true, "a text"),
        }
    };
    let ((has_name, is_name), (has_service, is_service)) =
        (kind(&name, room.name), kind(&service, room.service));
    let mut its_name = Line::EMPTY;
    if let (Some(end), true) = (name.iter().position(|unit| *unit == 0), has_name) {
        let known = machine.knows(name.as_ptr(), null());
        let _ = if flags & NAME_AS_NUMBER != 0 {
            write!(its_name, " {}", plain(&name[..end]).text())
        } else {
            write!(its_name, " {known}")
        };
    }
    let mut its_service = Line::EMPTY;
    if let (Some(end), true) = (service.iter().position(|unit| *unit == 0), has_service) {
        let _ = write!(its_service, " {}", plain(&service[..end]).text());
    }
    say!(
        "{question}: {answer} error {error}, the name {is_name}{}, the service {is_service}{}",
        its_name.text(),
        its_service.text()
    )
}
const OWN: Address = Address::v4([127, 0, 0, 1], 80);
const BOTH_NUMBERS: i32 = NAME_AS_NUMBER | SERVICE_AS_NUMBER;
/// Which name an address has, and which service a port.
unsafe fn reverse() {
    begins();
    for (text, its) in [("127.0.0.1", OWN), ("::1", Address::v6(1, 80))] {
        for (flags_text, flags) in [
            ("no flag", 0),
            ("a short name", SHORT),
            ("a name is wanted", NAME_WANTED),
            ("the name as a number", NAME_AS_NUMBER),
            (
                "a name is wanted, and as a number",
                NAME_WANTED | NAME_AS_NUMBER,
            ),
            ("the service as a number", SERVICE_AS_NUMBER),
            ("both as numbers", BOTH_NUMBERS),
            ("for datagrams", DATAGRAMS),
            ("a flag that nobody has", 0x100),
        ] {
            names(line!("{text}, {flags_text}").text(), &its, AS_LIBUV, flags)
        }
    }
    for port in [0, 1, 22, 53, 69, 80, 512, 514, 9999, 65535] {
        let its = Address::v4([127, 0, 0, 1], port);
        for (text, flags) in [
            ("", 0),
            (" for datagrams", DATAGRAMS),
            (" as a number", SERVICE_AS_NUMBER),
        ] {
            names(
                line!("port {port}{text}").text(),
                &its,
                AS_LIBUV,
                flags | NAME_AS_NUMBER,
            )
        }
    }
    // Only as numbers: a server would know the names of these.
    for (text, its) in [
        ("192.0.2.1", Address::v4([192, 0, 2, 1], 22)),
        ("0.0.0.0", Address::v4([0; 4], 22)),
        ("255.255.255.255", Address::v4([255; 4], 22)),
        ("::", Address::v6(0, 22)),
        ("::ffff:127.0.0.1", {
            let mapped = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1];
            Address::of(V6 as u16, 22, 8, &mapped)
        }),
        ("2001:db8:0:0:1:0:0:1", {
            let two = [0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1];
            Address::of(V6 as u16, 22, 8, &two)
        }),
        ("fe80::1 with scope 7", {
            let mut its = Address::v6(1, 22);
            [its.bytes[8], its.bytes[9], its.bytes[24]] = [0xfe, 0x80, 7];
            its
        }),
        ("2001:db8::1 with scope 7", {
            let mut its = Address::v6(1, 22);
            [its.bytes[8], its.bytes[9], its.bytes[24]] = [0x20, 1, 7];
            [its.bytes[10], its.bytes[11]] = [0xd, 0xb8];
            its
        }),
    ] {
        names(text, &its, AS_LIBUV, BOTH_NUMBERS)
    }
}
/// How much room a text needs, and how long an address has to be.
unsafe fn rooms() {
    begins();
    let some = |name, service| Room { name, service };
    // `127.0.0.1` has 9 letters, `80` has 2 and `http` has 4.
    for (text, room) in [
        ("room for both and their zeros", some(Some(10), Some(3))),
        ("no room for the name's zero", some(Some(9), Some(3))),
        ("room for one letter of the name", some(Some(1), Some(3))),
        ("no room for the name", some(Some(0), Some(3))),
        ("no place for the name", some(None, Some(3))),
        ("no room for the service's zero", some(Some(10), Some(2))),
        (
            "room for one letter of the service",
            some(Some(10), Some(1)),
        ),
        ("no room for the service", some(Some(10), Some(0))),
        ("no place for the service", some(Some(10), None)),
        ("too little room for both", some(Some(9), Some(2))),
        ("no room for either", some(Some(0), Some(0))),
        ("no place for either", some(None, None)),
    ] {
        names(text, &OWN, room, BOTH_NUMBERS)
    }
    names(
        "http, and room for its zero",
        &OWN,
        some(Some(10), Some(5)),
        NAME_AS_NUMBER,
    );
    names(
        "http, and no room for its zero",
        &OWN,
        some(Some(10), Some(4)),
        NAME_AS_NUMBER,
    );
    names(
        "a name in room for one letter",
        &OWN,
        some(Some(1), Some(32)),
        0,
    );
    names(
        "a name is wanted, and there is no place",
        &OWN,
        some(None, Some(32)),
        NAME_WANTED,
    );
    let own6 = Address::v6(1, 80);
    for len in [128, 17, 16, 15, 8, 4, 2, 1, 0, -1] {
        names(
            line!("127.0.0.1 in {len} bytes").text(),
            &OWN.long(len),
            AS_LIBUV,
            BOTH_NUMBERS,
        )
    }
    for len in [128, 28, 27, 24, 16, 2, 0] {
        names(
            line!("::1 in {len} bytes").text(),
            &own6.long(len),
            AS_LIBUV,
            BOTH_NUMBERS,
        )
    }
    for family in [0, 1, 3, 99, 0xffff] {
        names(
            line!("family {family}").text(),
            &OWN.family(family),
            AS_LIBUV,
            BOTH_NUMBERS,
        )
    }
    // Which mistake is named if there are two.
    names(
        "a wrong family in 1 byte",
        &OWN.family(99).long(1),
        AS_LIBUV,
        BOTH_NUMBERS,
    );
    names(
        "a wrong family, and no place for either",
        &OWN.family(99),
        some(None, None),
        BOTH_NUMBERS,
    );
    names(
        "a short address, and too little room",
        &OWN.long(15),
        some(Some(1), Some(1)),
        BOTH_NUMBERS,
    )
}
/// Before anybody has begun with sockets, and once everybody has ended with them. This part has to be the first: whoever has begun once more than ended is still in.
unsafe fn outside() {
    let v4 = w!("127.0.0.1");
    let calls = |when: &str| {
        let mut to = null_mut();
        let hints = NUMBER.hints();
        let (answer, error) = after!(GetAddrInfoW(v4, null(), &hints, &mut to));
        say!(
            "{when}, an address: {answer} error {error}, a list {}",
            !to.is_null()
        );
        let bad = Wish {
            family: 99,
            ..NUMBER
        }
        .hints();
        let mut to = null_mut();
        let (answer, error) = after!(GetAddrInfoW(v4, null(), &bad, &mut to));
        say!(
            "{when}, a wrong family: {answer} error {error}, a list {}",
            !to.is_null()
        );
        let mut name = [UNTOUCHED; 64];
        let (answer, error) = after!(GetNameInfoW(
            OWN.bytes.as_ptr().cast(),
            16,
            name.as_mut_ptr(),
            64,
            null_mut(),
            0,
            BOTH_NUMBERS
        ));
        say!(
            "{when}, a name: {answer} error {error}, the place is as before {}",
            name.iter().all(|unit| *unit == UNTOUCHED)
        );
        let (answer, error) = after!(GetNameInfoW(
            OWN.bytes.as_ptr().cast(),
            1,
            name.as_mut_ptr(),
            64,
            null_mut(),
            0,
            BOTH_NUMBERS
        ));
        say!("{when}, a name for a short address: {answer} error {error}");
        let ((), error) = after!(FreeAddrInfoW(null()));
        say!("{when}, no list given back: error {error}")
    };
    calls("before anybody has begun");
    begins();
    begins();
    WSACleanup();
    calls("begun twice and ended once");
    let mut kept = null_mut();
    let hints = NUMBER.hints();
    if GetAddrInfoW(v4, null(), &hints, &mut kept) != 0 {
        not_asked("there is no list to keep")
    }
    WSACleanup();
    calls("after the last end");
    let ((), error) = after!(FreeAddrInfoW(kept));
    say!("after the last end, a list given back: error {error}")
}

/// What a child is asked to do, and how the question is called.
const FATAL: [&str; 5] = [
    "no address, and its length is 0",
    "no address, and its length is 16",
    "no place for a name, and room for 64",
    "no place for a service, and room for 32",
    "no place for either, and room for both",
];
/// The exit code of a child that got an answer: this, the answer in 16 bits, and one bit if the last error is another number.
const ANSWERED: u32 = 0x4000_0000;
const ANOTHER_ERROR: u32 = 0x1_0000;
unsafe fn child(which: usize) -> ! {
    begins();
    let mut name = [0u16; 64];
    let mut service = [0u16; 32];
    let own: *const SOCKADDR = OWN.bytes.as_ptr().cast();
    let (name, service) = (name.as_mut_ptr(), service.as_mut_ptr());
    let (address, len, name, service) = match which {
        0 => (null(), 0, name, service),
        1 => (null(), 16, name, service),
        2 => (own, 16, null_mut(), service),
        3 => (own, 16, name, null_mut()),
        4 => (own, 16, null_mut(), null_mut()),
        _ => ExitProcess(8),
    };
    let (answer, error) = after!(GetNameInfoW(
        address,
        len,
        name,
        64,
        service,
        32,
        BOTH_NUMBERS
    ));
    let answer = answer as u32;
    let other = if error == answer { 0 } else { ANOTHER_ERROR };
    ExitProcess(ANSWERED | other | (answer & 0xffff))
}
/// It comes much sooner.
const TOO_LONG: u32 = 60_000;
unsafe fn children() {
    let mut path = [0u16; 512];
    let len = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 511);
    if len == 0 || len >= 511 {
        not_asked("where this program lies")
    }
    for (which, question) in FATAL.iter().enumerate() {
        let words = line!("host_names {which}");
        let mut wide = [0u16; 32];
        for (to, from) in wide.iter_mut().zip(&words.bytes[..words.len]) {
            *to = u16::from(*from)
        }
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        let mut its: PROCESS_INFORMATION = zeroed();
        let line = wide.as_mut_ptr();
        let started = CreateProcessW(
            path.as_ptr(),
            line,
            null(),
            null(),
            0,
            0,
            null(),
            null(),
            &how,
            &mut its,
        );
        if started == 0 {
            not_asked("a child doesn't start")
        }
        if WaitForSingleObject(its.hProcess, TOO_LONG) != 0 {
            TerminateProcess(its.hProcess, 3);
            not_asked("a child doesn't end")
        }
        let mut code = 0;
        GetExitCodeProcess(its.hProcess, &mut code);
        CloseHandle(its.hThread);
        CloseHandle(its.hProcess);
        if code & 0xfffe_0000 == ANSWERED {
            say!(
                "{question}: {}, the last error is the same {}",
                code & 0xffff,
                code & ANOTHER_ERROR == 0
            )
        } else {
            say!("{question}: the program has ended with {code:#x}")
        }
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = units(line);
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        if let Some(digit @ b'0'..=b'9') = only {
            child(usize::from(digit - b'0'))
        }
        for (letter, part) in [
            (b'b', outside as unsafe fn()),
            (b't', spellings),
            (b'n', own_names),
            (b'w', wishes),
            (b's', services),
            (b'r', reverse),
            (b'l', rooms),
            (b'c', children),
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

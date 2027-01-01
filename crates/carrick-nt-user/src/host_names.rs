//! What a machine without a network says about names and addresses (`GetAddrInfoW`, `GetNameInfoW`): an address written as a number, `localhost`, and its own name. Every other
//! name is one that nobody has. No server is asked, and nor is the host.
//!
//! Windows' answers are in `host_names.json` and `node_names.json`.
use crate::HasBegun;
use carrick_nt_abi::{AddressInfo, GuestVa, SocketAddress4, SocketAddress6, Win32Error};
use carrick_wire::wrong;
use core::{
    fmt::{self, Write},
    net::{Ipv4Addr, Ipv6Addr},
    str,
};

/// Reads the longest text that can mean anything here, `NI_MAXHOST` with its zero. Whoever writes more has written no name.
///
/// Bare: a count of letters.
const LONGEST: usize = 1025;
/// Letters in ASCII.
#[derive(Clone, Copy, Debug)]
pub struct Plain {
    letters: [u8; LONGEST],
    len: usize,
}
impl Plain {
    /// No letter yet.
    pub const EMPTY: Plain = Plain {
        letters: [0; LONGEST],
        len: 0,
    };
    /// Takes a program's text without its zero, and no more of it than could be a name. False if it's longer, or has a letter that no name here has.
    ///
    /// Bare: UTF-16.
    pub fn takes(&mut self, text: impl Iterator<Item = u16>) -> bool {
        self.len = 0;
        for unit in text {
            let letter = u8::try_from(unit).ok().filter(u8::is_ascii);
            if letter.is_none_or(|its| self.write_char(its.into()).is_err()) {
                return false;
            }
        }
        true
    }
    fn text(&self) -> &str {
        let its = self.letters.get(..self.len).unwrap_or_default();
        str::from_utf8(its).unwrap_or_default()
    }
    /// Bare: ASCII, without a zero.
    pub fn letters(&self) -> impl ExactSizeIterator<Item = u8> + '_ {
        self.letters.iter().copied().take(self.len)
    }
}
impl fmt::Write for Plain {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for its in text.bytes() {
            // The last place is for a zero.
            let room = self.letters.get_mut(..LONGEST.saturating_sub(1));
            *room
                .and_then(|its| its.get_mut(self.len))
                .ok_or(fmt::Error)? = its;
            self.len = self.len.saturating_add(1)
        }
        Ok(())
    }
}

/// An address of a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// IPv4.
    ///
    /// Bare: the first of its four numbers is the highest byte.
    V4(u32),
    /// IPv6, and the number of the link on which it is, or 0.
    ///
    /// Bare: the words as somebody writes them.
    V6([u16; 8], u32),
}
const OWN_4: u32 = 0x7f00_0001;
const OWN_6: [u16; 8] = [0, 0, 0, 0, 0, 0, 0, 1];
impl Address {
    /// This machine for itself.
    pub const OWN: [Address; 2] = [Address::V6(OWN_6, 0), Address::V4(OWN_4)];
    /// Bare: `AF_INET` or `AF_INET6`, as a program sees it.
    pub fn family(self) -> u32 {
        match self {
            Address::V4(_) => V4,
            Address::V6(..) => V6,
        }
    }
    /// Its IPv4 address as an IPv6 one.
    fn mapped(self) -> Address {
        match self {
            Address::V4(its) => {
                let [.., high, low] = Ipv4Addr::from(its).to_ipv6_mapped().segments();
                Address::V6([0, 0, 0, 0, 0, 0xffff, high, low], 0)
            }
            Address::V6(..) => self,
        }
    }
    /// Bare: a port.
    pub fn of_4(from: SocketAddress4) -> (Address, u16) {
        let its = Address::V4(from.address.swap_bytes());
        (its, from.port.swap_bytes())
    }
    /// Bare: a port.
    pub fn of_6(from: SocketAddress6) -> (Address, u16) {
        let its = Address::V6(from.address.map(u16::swap_bytes), from.scope);
        (its, from.port.swap_bytes())
    }
}
impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Address::V4(its) => write!(f, "{}", Ipv4Addr::from(*its)),
            Address::V6(its, 0) => write!(f, "{}", Ipv6Addr::from(*its)),
            Address::V6(its, _) if wrong!(AScopeIsNotSaid) => {
                write!(f, "{}", Ipv6Addr::from(*its))
            }
            Address::V6(its, scope) => write!(f, "{}%{scope}", Ipv6Addr::from(*its)),
        }
    }
}
/// How an address may be written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spelling {
    /// Four numbers of base 10.
    Plain,
    /// Also fewer numbers, and those of base 8 and 16. So it is if a program says that it's an address.
    Any,
}
fn number(text: &str, how: Spelling) -> Option<Address> {
    let plain = text.parse().map(|its: Ipv4Addr| Address::V4(its.into()));
    if let Ok(its) = plain {
        return Some(its);
    }
    if text.contains(':') {
        return long_number(text);
    }
    (how == Spelling::Any || wrong!(AShortNumberIsAnAddress))
        .then(|| short_number(text))?
        .map(Address::V4)
}
/// Up to four numbers. The last one is for all the bytes that are left.
fn short_number(text: &str) -> Option<u32> {
    let mut all = 0u32;
    let mut parts = text.split('.');
    let mut left = 32u32;
    while let Some(part) = parts.next() {
        let its = one_number(part)?;
        let is_last = parts.clone().next().is_none();
        if is_last {
            // Its bits have to fit into what is left.
            let fits = left > 0 && its.checked_shr(left).unwrap_or(0) == 0;
            return fits.then_some(all | its);
        }
        left = left.checked_sub(8).filter(|its| *its > 0)?;
        all |= u32::from(u8::try_from(its).ok()?).checked_shl(left)?
    }
    None
}
fn one_number(text: &str) -> Option<u32> {
    let (digits, base) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (text.get(2..)?, 16),
        [b'0', _, ..] if !wrong!(NoNumberHasTheBase8) => (text, 8),
        _ => (text, 10),
    };
    // The library takes a "+" too.
    let is_plain = digits.bytes().all(|its| its.is_ascii_hexdigit());
    is_plain.then(|| u32::from_str_radix(digits, base).ok())?
}
/// IPv6. It may have a scope behind it, and stand in brackets, with a port behind them that nobody looks at.
fn long_number(text: &str) -> Option<Address> {
    let text = match text.strip_prefix('[') {
        None => text,
        Some(rest) => {
            let (its, behind) = rest.split_once(']')?;
            if let Some(port) = behind.strip_prefix(':') {
                let port = one_number(port)?;
                u16::try_from(port).ok().filter(|its| *its != 0)?;
            } else if !behind.is_empty() {
                return None;
            }
            its
        }
    };
    let (its, scope) = match text.split_once('%') {
        None => (text, 0),
        Some((its, scope)) => {
            let is_plain = scope.bytes().all(|its| its.is_ascii_digit());
            (its, is_plain.then(|| scope.parse().ok())??)
        }
    };
    let its: Ipv6Addr = its.parse().ok()?;
    Some(Address::V6(its.segments(), scope))
}

/// What a socket is for: `IPPROTO_TCP` and `IPPROTO_UDP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Tcp,
    Udp,
}
/// Those that the recording has. Windows knows more. If a port has two names, the first one here is its own.
static SERVICES: [(&str, u16, By); 10] = [
    ("ssh", 22, By::Tcp),
    ("domain", 53, By::Tcp),
    ("domain", 53, By::Udp),
    ("tftp", 69, By::Udp),
    ("http", 80, By::Tcp),
    ("www", 80, By::Tcp),
    ("exec", 512, By::Tcp),
    ("biff", 512, By::Udp),
    ("cmd", 514, By::Tcp),
    ("syslog", 514, By::Udp),
];
/// `AF_UNSPEC`, `AF_INET` and `AF_INET6`.
const ANY: u32 = 0;
const V4: u32 = 2;
const V6: u32 = 23;
/// `SOCK_STREAM`, `SOCK_DGRAM` and `SOCK_RAW`.
const STREAM: u32 = 1;
const DATAGRAM: u32 = 2;
const RAW: u32 = 3;
/// `AI_PASSIVE`, `AI_CANONNAME`, `AI_NUMERICHOST`, `AI_NUMERICSERV`, `AI_ALL` and `AI_V4MAPPED`. The others change nothing here, and Windows refuses none.
const LISTENS: u32 = 1;
const CANONICAL: u32 = 2;
const IS_A_NUMBER: u32 = 4;
const SERVICE_IS_A_NUMBER: u32 = 8;
const BOTH: u32 = 0x100;
const MAPPED: u32 = 0x800;

/// What a program wants, once nothing is wrong with that.
#[derive(Clone, Copy, Debug)]
struct Wish {
    flags: u32,
    family: u32,
    kind: u32,
    protocol: u32,
}
impl Wish {
    fn of(its: Option<AddressInfo>) -> Result<Wish, Win32Error> {
        let Some(its) = its else {
            let (flags, family, kind, protocol) = (0, ANY, 0, 0);
            return Ok(Wish {
                flags,
                family,
                kind,
                protocol,
            });
        };
        // "All other members of the addrinfoW structure must be zero or NULL."
        let places = [its.name, its.address, its.next];
        let is_bare = its.len == 0 && places == [GuestVa::NULL; 3];
        if !is_bare && !wrong!(AWishMayHaveAnything) {
            return Err(Win32Error::NAMES_REFUSED);
        }
        // Of two mistakes the family is named.
        if ![ANY, V4, V6].contains(&its.family) {
            return Err(Win32Error::SOCKETS_NO_FAMILY);
        }
        if ![0, STREAM, DATAGRAM, RAW].contains(&its.kind) {
            return Err(Win32Error::SOCKETS_NO_KIND);
        }
        Ok(Wish {
            flags: its.flags,
            family: its.family,
            kind: its.kind,
            protocol: its.protocol,
        })
    }
    fn has(self, flag: u32) -> bool {
        self.flags & flag != 0
    }
    fn goes_by(self, by: By) -> bool {
        const TCP: u32 = 6;
        const UDP: u32 = 17;
        let (kind, protocol) = match by {
            By::Tcp => (STREAM, TCP),
            By::Udp => (DATAGRAM, UDP),
        };
        [0, kind].contains(&self.kind) && [0, protocol].contains(&self.protocol)
    }
    /// The port, and for which kind of sockets.
    fn port(self, service: &str) -> Result<(u16, u32), Win32Error> {
        if let Some(port) = port_number(service) {
            return Ok((port, self.kind));
        }
        if self.has(SERVICE_IS_A_NUMBER) {
            return Err(Win32Error::NO_SUCH_HOST);
        }
        let mut by = SERVICES.iter().filter(|(name, _, by)| {
            name.eq_ignore_ascii_case(service)
                && (self.goes_by(*by) || wrong!(AServiceGoesByAnything))
        });
        let (_, port, first) = by.next().ok_or(Win32Error::NO_SUCH_SERVICE)?;
        // If only one kind has the service, the answer is for that one.
        let kind = match (self.kind, by.next(), first) {
            (0, None, By::Tcp) => STREAM,
            (0, None, By::Udp) => DATAGRAM,
            (kind, _, _) => kind,
        };
        Ok((*port, kind))
    }
    fn wants(self, its: Address) -> bool {
        self.family == ANY || self.family == its.family()
    }
}
/// The lower half of a number of 32 bits, as C reads one: blanks before it, a sign, and the highest one if it's too large (`strtoul` in ISO C). None at all is 0.
fn port_number(text: &str) -> Option<u16> {
    if text.is_empty() {
        return Some(0);
    }
    let blank = |its: char| its == ' ' || ('\t'..='\r').contains(&its);
    let text = text.trim_start_matches(blank);
    let (digits, is_below) = match text.strip_prefix('-') {
        Some(digits) => (digits, true),
        None => (text.strip_prefix('+').unwrap_or(text), false),
    };
    if digits.is_empty() || !digits.bytes().all(|its| its.is_ascii_digit()) {
        return None;
    }
    let its = digits.parse().unwrap_or(u32::MAX);
    let is_too_large = digits.parse::<u32>().is_err();
    let its = if is_below && !is_too_large {
        its.wrapping_neg()
    } else {
        its
    };
    Some(low_word(its))
}
fn low_word(its: u32) -> u16 {
    u16::try_from(its & 0xffff).unwrap_or(u16::MAX)
}

/// The canonical name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalledAs {
    /// Nobody has asked.
    Nothing,
    /// An address is called as the program has written it.
    AsAsked,
    /// The machine's own name. `localhost` has it too.
    AsTheMachine,
}
/// What a name or a service means.
#[derive(Clone, Copy, Debug)]
pub struct Answer {
    all: [Option<Address>; 2],
    /// The first one of the list is called so, and the others have no name.
    pub called: CalledAs,
    /// `AI_NUMERICHOST` is in each one's flags if the program has written a number.
    flags: u32,
    kind: u32,
    protocol: u32,
    port: u16,
}
/// An address as a program finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InMemory {
    /// IPv4.
    V4(SocketAddress4),
    /// IPv6.
    V6(SocketAddress6),
}
impl Answer {
    /// Each of the list, without the places of its name, its address and the next one.
    pub fn entries(&self) -> impl Iterator<Item = (AddressInfo, InMemory)> + '_ {
        self.all.iter().flatten().map(|its| self.entry(*its))
    }
    fn entry(&self, its: Address) -> (AddressInfo, InMemory) {
        let port = self.port.swap_bytes();
        let (len, address) = match its {
            Address::V4(address) => {
                let its = SocketAddress4 {
                    family: 2,
                    port,
                    address: address.swap_bytes(),
                    zeros: [0; 8],
                };
                (size_of::<SocketAddress4>(), InMemory::V4(its))
            }
            Address::V6(address, scope) => {
                let its = SocketAddress6 {
                    family: 23,
                    port,
                    flow: 0,
                    address: address.map(u16::swap_bytes),
                    scope,
                };
                (size_of::<SocketAddress6>(), InMemory::V6(its))
            }
        };
        let info = AddressInfo {
            flags: self.flags,
            family: its.family(),
            kind: self.kind,
            protocol: self.protocol,
            len: u64::try_from(len).unwrap_or(0),
            name: GuestVa::NULL,
            address: GuestVa::NULL,
            next: GuestVa::NULL,
        };
        (info, address)
    }
}
/// A text of a program's, where it may have none.
#[derive(Clone, Copy, Debug)]
pub enum Said<'t> {
    /// The place was null.
    Nothing,
    /// It has too many letters, or some that no name here has.
    Odd,
    /// Letters, and perhaps none at all.
    Text(&'t Plain),
}
impl<'t> Said<'t> {
    /// `None` if the place was null. An odd text is one that means nothing.
    fn text(self) -> Option<&'t str> {
        match self {
            Said::Nothing => None,
            Said::Odd => Some("?"),
            Said::Text(its) => Some(its.text()),
        }
    }
}
/// `GetAddrInfoW`: the addresses of a machine, by its name or as a number, and a port. The errors come in the order of `host_names.json`.
///
/// Bare: what the machine is called, in ASCII.
pub fn looks_up(
    begun: HasBegun,
    name: Said<'_>,
    service: Said<'_>,
    wish: Option<AddressInfo>,
    ours: impl Iterator<Item = u8>,
) -> Result<Answer, Win32Error> {
    if begun == HasBegun::No && !wrong!(NamesNeedNoWsaStartup) {
        return Err(Win32Error::SOCKETS_NOT_BEGUN);
    }
    let (name, service) = (name.text(), service.text());
    if name.is_none() && service.is_none() {
        return Err(Win32Error::NO_SUCH_HOST);
    }
    let wish = Wish::of(wish)?;
    let wants_a_name = wish.has(CANONICAL);
    if wants_a_name && name.is_none() {
        return Err(Win32Error::SOCKETS_INVALID);
    }
    let (port, kind) = service.map_or(Ok((0, wish.kind)), |its| wish.port(its))?;
    let own = |called| {
        let is_mapped = wish.family == V6 && wish.flags & (MAPPED | BOTH) == MAPPED | BOTH;
        let fits = |its: Address| {
            let its = if is_mapped { its.mapped() } else { its };
            wish.wants(its).then_some(its)
        };
        Answer {
            all: Address::OWN.map(fits),
            called: if wants_a_name {
                called
            } else {
                CalledAs::Nothing
            },
            flags: 0,
            kind,
            protocol: wish.protocol,
            port,
        }
    };
    let Some(name) = name else {
        // Whoever listens does so for everybody. No letters for a service mean the machine too, and it has no other addresses than these.
        let all = if wish.has(LISTENS) && service.is_some_and(|its| !its.is_empty()) {
            [Address::V6([0; 8], 0), Address::V4(0)]
        } else {
            Address::OWN
        };
        let all = all.map(|its| wish.wants(its).then_some(its));
        return Ok(Answer {
            all,
            ..own(CalledAs::Nothing)
        });
    };
    let must_be = wish.has(IS_A_NUMBER);
    let how = if must_be {
        Spelling::Any
    } else {
        Spelling::Plain
    };
    if let Some(its) = number(name, how) {
        // Nobody makes an IPv6 address of a written one, whatever the flags say.
        let its = wish.wants(its).then_some(its);
        let all = [Some(its.ok_or(Win32Error::NO_SUCH_HOST)?), None];
        return Ok(Answer {
            all,
            flags: IS_A_NUMBER,
            ..own(CalledAs::AsAsked)
        });
    }
    let is_ours = name.is_empty() || is_our_name(name, ours);
    if is_ours && (!must_be || wrong!(ANameIsANumber)) {
        Ok(own(CalledAs::AsTheMachine))
    } else {
        Err(Win32Error::NO_SUCH_HOST)
    }
}
/// `localhost` or the machine's own name, in letters of any size. A point behind it says that it's the whole name (RFC 1034, section 3.1).
fn is_our_name(name: &str, ours: impl Iterator<Item = u8>) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    let small = |its: u8| its.to_ascii_lowercase();
    let is_it = name.bytes().map(small).eq(ours.map(small));
    is_it || name.eq_ignore_ascii_case("localhost")
}

/// How an address lies in a program's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub enum Shape {
    V4,
    V6,
}
/// What is there, if so many bytes are enough. The family is read before anybody asks for the length, as on Windows.
///
/// Bare: the first word of an address, and a count of bytes, as a program says them.
pub fn shape(family: u16, len: i32) -> Result<Shape, Win32Error> {
    let (its, needs) = match u32::from(family) {
        V4 => (Shape::V4, size_of::<SocketAddress4>()),
        V6 => (Shape::V6, size_of::<SocketAddress6>()),
        _ => return Err(Win32Error::SOCKETS_NO_FAMILY),
    };
    let len = usize::try_from(len).unwrap_or(0);
    if len < needs && !wrong!(AShortAddressIsRead) {
        return Err(Win32Error::SOCKETS_FAULT);
    }
    Ok(its)
}
/// What [`tells_names`] writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub enum Which {
    Name,
    Service,
}
/// How many letters have room, with the zero. `None` if there is no place at all, and then nobody wants it.
#[derive(Clone, Copy, Debug)]
pub struct Rooms {
    /// Bare: a count of letters.
    pub name: Option<u32>,
    /// Bare: a count of letters.
    pub service: Option<u32>,
}
/// `GetNameInfoW`: which name an address has, and which service a port. `writes` gets each letter with its place, and the zero.
///
/// Bare: a port, bits of a program's, what the machine is called in ASCII, and a place in a count of letters.
pub fn tells_names(
    (address, port): (Address, u16),
    flags: u32,
    rooms: Rooms,
    ours: impl ExactSizeIterator<Item = u8>,
    mut writes: impl FnMut(Which, usize, u8),
) -> Result<(), Win32Error> {
    /// `NI_NUMERICHOST`, `NI_NAMEREQD`, `NI_NUMERICSERV` and `NI_DGRAM`. `NI_NOFQDN` changes nothing: our names have no point in them.
    const AS_A_NUMBER: u32 = 2;
    const WANTED: u32 = 4;
    const SERVICE_AS_A_NUMBER: u32 = 8;
    const DATAGRAMS: u32 = 0x10;
    let has = |flag| flags & flag != 0;
    if let Some(room) = rooms.name {
        let has_one = Address::OWN.contains(&address) && !has(AS_A_NUMBER);
        if !has_one && has(WANTED) && !has(AS_A_NUMBER) && !wrong!(ANumberIsAName) {
            return Err(Win32Error::NO_SUCH_HOST);
        }
        tells_name(address, has_one.then_some(ours), room, |nth, its| {
            writes(Which::Name, nth, its)
        })?
    }
    // No room is as good as no place, but only for a service.
    let Some(room) = rooms.service.filter(|room| *room != 0) else {
        return Ok(());
    };
    let by = if has(DATAGRAMS) { By::Udp } else { By::Tcp };
    let mut services = SERVICES.iter();
    let its = services.find(|(_, its, goes)| *its == port && *goes == by);
    let its = its.filter(|_| !has(SERVICE_AS_A_NUMBER));
    tells_service(port, its.map(|(name, ..)| *name), room, |nth, its| {
        writes(Which::Service, nth, its)
    })
}
/// The name of an address, or its number if it has none. All of it or nothing.
fn tells_name(
    address: Address,
    name: Option<impl Iterator<Item = u8>>,
    room: u32,
    mut writes: impl FnMut(usize, u8),
) -> Result<(), Win32Error> {
    let mut said = Plain::EMPTY;
    let _always_fits = match name {
        Some(mut letters) => letters.try_for_each(|its| said.write_char(its.into())),
        None => write!(said, "{address}"),
    };
    let fits = usize::try_from(room).is_ok_and(|room| said.len < room);
    if !fits && !wrong!(ANameIsCut) {
        return Err(Win32Error::SOCKETS_FAULT);
    }
    for (nth, its) in said.letters().chain([0]).enumerate() {
        writes(nth, its)
    }
    Ok(())
}
/// The service of a port, or its number if it has no name.
fn tells_service(
    port: u16,
    name: Option<&str>,
    room: u32,
    mut writes: impl FnMut(usize, u8),
) -> Result<(), Win32Error> {
    let mut service = Plain::EMPTY;
    let _always_fits = match name {
        Some(name) => service.write_str(name),
        None => write!(service, "{port}"),
    };
    let room = usize::try_from(room).unwrap_or(usize::MAX);
    // If it doesn't fit, its beginning is there, without a zero.
    for (nth, its) in service.letters().chain([0]).enumerate().take(room) {
        writes(nth, its)
    }
    if service.len < room {
        Ok(())
    } else {
        Err(Win32Error::INSUFFICIENT_BUFFER)
    }
}

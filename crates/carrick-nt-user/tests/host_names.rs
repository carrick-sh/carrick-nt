//! `host_names.json` and `node_names.json`, without a machine. `carrick-nt` compares all of the first with what our own library says.
use carrick_nt_abi::{AddressInfo, GuestVa, SocketAddress4, SocketAddress6, Win32Error};
use carrick_nt_user::{
    Address, Answer, CalledAs, HasBegun, InMemory, Plain, Rooms, Said, Shape, WhichText, looks_up,
    shape, tells_names,
};

const OURS: &str = "Kit-7";
const LISTENS: u32 = 1;
const CANONICAL: u32 = 2;
const IS_A_NUMBER: u32 = 4;
const SERVICE_IS_A_NUMBER: u32 = 8;
const BOTH: u32 = 0x100;
const MAPPED: u32 = 0x800;
/// A stream of any family.
fn wish(flags: u32) -> AddressInfo {
    AddressInfo {
        flags,
        family: 0,
        kind: 1,
        protocol: 0,
        len: 0,
        name: GuestVa::NULL,
        address: GuestVa::NULL,
        next: GuestVa::NULL,
    }
}
fn asks(
    name: Option<&str>,
    service: Option<&str>,
    wish: Option<AddressInfo>,
) -> Result<Answer, Win32Error> {
    let mut texts = [Plain::EMPTY; 2];
    let [first, second] = &mut texts;
    looks_up(
        HasBegun::Yes,
        said(name, first),
        said(service, second),
        wish,
        OURS.bytes(),
    )
}
fn said<'t>(text: Option<&str>, to: &'t mut Plain) -> Said<'t> {
    match text {
        None => Said::Nothing,
        Some(its) if to.takes(its.encode_utf16()) => Said::Text(to),
        Some(_) => Said::Odd,
    }
}
/// Each address, a space, its port and its kind.
fn shown(its: Result<Answer, Win32Error>) -> Result<String, u32> {
    let its = its.map_err(Win32Error::as_u32)?;
    let all = its.entries().map(|(info, address)| {
        let ((address, port), len) = match address {
            InMemory::V4(its) => (Address::of_4(its), size_of::<SocketAddress4>()),
            InMemory::V6(its) => (Address::of_6(its), size_of::<SocketAddress6>()),
        };
        assert_eq!(info.len, len as u64);
        assert_eq!(info.family, address.family());
        format!("{address} {port} {}", info.kind)
    });
    Ok(all.collect::<Vec<_>>().join(", "))
}
fn number(text: &str, flags: u32) -> Result<String, u32> {
    shown(asks(Some(text), None, Some(wish(flags)))).map(|its| its.replace(" 0 1", ""))
}
const NOBODY: Result<&str, u32> = Err(11001);

#[test]
fn an_address_is_written_in_many_ways() {
    for (text, expected) in [
        ("127.0.0.1", Ok("127.0.0.1")),
        ("127.1", Ok("127.0.0.1")),
        ("1.2.772", Ok("1.2.3.4")),
        ("2130706433", Ok("127.0.0.1")),
        ("4294967295", Ok("255.255.255.255")),
        ("4294967296", NOBODY),
        ("0x7f.1", Ok("127.0.0.1")),
        ("0177.0.0.1", Ok("127.0.0.1")),
        ("127.0.0.010", Ok("127.0.0.8")),
        ("127.0.0.08", NOBODY),
        ("127.0.0.256", NOBODY),
        ("256.1", NOBODY),
        ("1.2.3.", NOBODY),
        ("1..2", NOBODY),
        (".1", NOBODY),
        ("1.2.3.4.5", NOBODY),
        ("+1", NOBODY),
        ("0x", NOBODY),
        ("0x+1", NOBODY),
        (" 1", NOBODY),
        ("::", Ok("::")),
        ("[::1]", Ok("::1")),
        ("[::1]:80", Ok("::1")),
        ("[::1]:", NOBODY),
        ("[::1]:0", NOBODY),
        ("[::1]:65536", NOBODY),
        ("[::1]x", NOBODY),
        ("[::1", NOBODY),
        ("::1]", NOBODY),
        ("[1.2.3.4]", NOBODY),
        ("::ffff:127.0.0.1", Ok("::ffff:127.0.0.1")),
        ("::ffff:127.1", NOBODY),
        ("::1%0", Ok("::1")),
        ("fe80::1%4294967295", Ok("fe80::1%4294967295")),
        ("fe80::1%4294967296", NOBODY),
        ("fe80::1%", NOBODY),
        ("fe80::1%+7", NOBODY),
        ("1:2:3:4:5:6:7:8:9", NOBODY),
        ("::00001", NOBODY),
        ("", NOBODY),
    ] {
        assert_eq!(
            number(text, IS_A_NUMBER),
            expected.map(String::from),
            "{text:?} as a number"
        );
    }
    // Without the flag only the whole form of base 10 is an address, and the others are names that nobody has.
    for (text, expected) in [
        ("127.0.0.1", Ok("127.0.0.1")),
        ("127.1", NOBODY),
        ("0177.0.0.1", NOBODY),
        ("[::1]", Ok("::1")),
    ] {
        let its = number(text, 0);
        assert_eq!(its, expected.map(String::from), "{text:?} without the flag");
    }
}
#[test]
fn only_this_machine_has_a_name() {
    let own = "::1, 127.0.0.1";
    for (name, expected) in [
        ("localhost", Ok(own)),
        ("LocalHost.", Ok(own)),
        ("kit-7", Ok(own)),
        ("", Ok(own)),
        ("localhost..", NOBODY),
        (".", NOBODY),
        ("kit-77", NOBODY),
        ("carrick.sh", NOBODY),
        ("lo\u{e7}alhost", NOBODY),
    ] {
        assert_eq!(
            number(name, 0),
            expected.map(String::from),
            "{name:?} is a name"
        );
        assert_eq!(
            number(name, IS_A_NUMBER),
            NOBODY.map(String::from),
            "{name:?} is no number"
        );
    }
    for len in [1024, 1025, 100_000] {
        assert_eq!(number(&"a".repeat(len), 0), Err(11001));
    }
    for (family, flags, expected) in [
        (2, 0, Ok("127.0.0.1")),
        (2, MAPPED | BOTH, Ok("127.0.0.1")),
        (23, 0, Ok("::1")),
        (23, MAPPED, Ok("::1")),
        (23, BOTH, Ok("::1")),
        (23, MAPPED | BOTH, Ok("::1, ::ffff:127.0.0.1")),
        (0, MAPPED | BOTH, Ok("::1, 127.0.0.1")),
    ] {
        let its = asks(
            Some("localhost"),
            None,
            Some(AddressInfo {
                family,
                ..wish(flags)
            }),
        );
        let its = shown(its).map(|its| its.replace(" 0 1", ""));
        assert_eq!(
            its,
            expected.map(String::from),
            "family {family}, flags {flags:#x}"
        );
    }
    // Which name is the canonical one.
    for (name, flags, called) in [
        ("localhost", 0, CalledAs::Nothing),
        ("localhost", CANONICAL, CalledAs::AsTheMachine),
        ("", CANONICAL, CalledAs::AsTheMachine),
        ("::1", CANONICAL, CalledAs::AsAsked),
    ] {
        let its = asks(Some(name), None, Some(wish(flags)));
        assert_eq!(its.expect("it's there").called, called, "{name:?}");
    }
}
#[test]
fn a_wrong_wish_is_refused() {
    let with = |change: fn(&mut AddressInfo)| {
        let mut its = wish(IS_A_NUMBER);
        change(&mut its);
        shown(asks(Some("1.2.3.4"), None, Some(its)))
    };
    for (what, its, expected) in [
        ("a length", with(|its| its.len = 16), 11003),
        ("a name", with(|its| its.name = GuestVa::new(0x1000)), 11003),
        (
            "an address",
            with(|its| its.address = GuestVa::new(0x1000)),
            11003,
        ),
        (
            "another one behind",
            with(|its| its.next = GuestVa::new(0x1000)),
            11003,
        ),
        ("family 1", with(|its| its.family = 1), 10047),
        ("family -1", with(|its| its.family = u32::MAX), 10047),
        ("kind 4", with(|its| its.kind = 4), 10044),
        ("both", with(|its| (its.family, its.kind) = (9, 9)), 10047),
        ("another family", with(|its| its.family = 23), 11001),
    ] {
        assert_eq!(its, Err(expected), "{what}");
    }
    let its = asks(None, None, None);
    assert_eq!(shown(its), Err(11001), "neither a name nor a service");
    let its = asks(None, Some("80"), Some(wish(CANONICAL)));
    assert_eq!(shown(its), Err(10022), "a canonical name of nothing");
    let its = looks_up(
        HasBegun::No,
        Said::Nothing,
        Said::Nothing,
        None,
        OURS.bytes(),
    );
    assert_eq!(shown(its), Err(10093), "before WSAStartup");
}
#[test]
fn a_service_has_a_port() {
    for (service, flags, expected) in [
        ("80", 0, Ok("1.2.3.4 80 1")),
        ("+80", 0, Ok("1.2.3.4 80 1")),
        (" \t80", 0, Ok("1.2.3.4 80 1")),
        ("-1", 0, Ok("1.2.3.4 65535 1")),
        ("65616", 0, Ok("1.2.3.4 80 1")),
        ("4294967376", 0, Ok("1.2.3.4 65535 1")),
        ("-4294967376", 0, Ok("1.2.3.4 65535 1")),
        ("", 0, Ok("1.2.3.4 0 1")),
        ("80 ", 0, Err(10109)),
        ("0x50", 0, Err(10109)),
        ("+", 0, Err(10109)),
        (" ", 0, Err(10109)),
        ("HTTP", 0, Ok("1.2.3.4 80 1")),
        ("tftp", 0, Err(10109)),
        ("http", SERVICE_IS_A_NUMBER, Err(11001)),
        ("nobodys", 0, Err(10109)),
    ] {
        let its = asks(Some("1.2.3.4"), Some(service), Some(wish(flags)));
        assert_eq!(shown(its), expected.map(String::from), "{service:?}");
    }
    // Without a kind it's the one that has the service.
    for (service, kind, protocol, expected) in [
        ("domain", 0, 0, Ok("1.2.3.4 53 0")),
        ("http", 0, 0, Ok("1.2.3.4 80 1")),
        ("tftp", 0, 0, Ok("1.2.3.4 69 2")),
        ("http", 1, 6, Ok("1.2.3.4 80 1")),
        ("http", 2, 17, Err(10109)),
        ("http", 0, 17, Err(10109)),
        ("tftp", 1, 0, Err(10109)),
        ("http", 3, 0, Err(10109)),
    ] {
        let wish = AddressInfo {
            kind,
            protocol,
            ..wish(0)
        };
        let its = asks(Some("1.2.3.4"), Some(service), Some(wish));
        assert_eq!(
            shown(its),
            expected.map(String::from),
            "{service} for kind {kind} and protocol {protocol}"
        );
    }
    let its = asks(None, Some("80"), None);
    assert_eq!(shown(its), Ok("::1 80 0, 127.0.0.1 80 0".into()));
    let its = asks(None, Some("80"), Some(wish(LISTENS)));
    let all = "to listen, everybody can come";
    assert_eq!(shown(its), Ok(":: 80 1, 0.0.0.0 80 1".into()), "{all}");
}

/// The answer, and what is in the two places: `.` where nobody has written.
fn names(
    address: Address,
    port: u16,
    flags: u32,
    [name, service]: [Option<u32>; 2],
) -> (Result<(), u32>, String, String) {
    let mut places = [".".repeat(60).into_bytes(), ".".repeat(60).into_bytes()];
    let rooms = Rooms { name, service };
    let its = tells_names(
        (address, port),
        flags,
        rooms,
        OURS.bytes(),
        |which, nth, its| {
            let (to, room) = match which {
                WhichText::Name => (0, name),
                WhichText::Service => (1, service),
            };
            assert!(nth < room.expect("a place") as usize, "behind the room");
            places[to][nth] = if its == 0 { b'|' } else { its };
        },
    );
    let [name, service] = places.map(|its| {
        let its = String::from_utf8(its).expect("ASCII");
        its.trim_end_matches('.').into()
    });
    (its.map_err(Win32Error::as_u32), name, service)
}
const OWN: Address = Address::V4(0x7f00_0001);
#[test]
fn an_address_has_a_name_if_it_is_ours() {
    let room = [Some(60), Some(32)];
    let far = Address::V4(0xc000_0201);
    let linked = Address::V6([0xfe80, 0, 0, 0, 0, 0, 0, 1], 7);
    for (what, its, port, flags, expected) in [
        ("ours", OWN, 80, 0, Ok(("Kit-7|", "http|"))),
        ("ours as a number", OWN, 80, 2, Ok(("127.0.0.1|", "http|"))),
        ("both as numbers", OWN, 80, 10, Ok(("127.0.0.1|", "80|"))),
        ("for datagrams", OWN, 80, 16, Ok(("Kit-7|", "80|"))),
        (
            "the other ours",
            Address::OWN[0],
            22,
            4,
            Ok(("Kit-7|", "ssh|")),
        ),
        ("another one", far, 514, 0, Ok(("192.0.2.1|", "cmd|"))),
        (
            "another one, for datagrams",
            far,
            514,
            16,
            Ok(("192.0.2.1|", "syslog|")),
        ),
        ("a name of another one", far, 80, 4, Err(11001)),
        (
            "a name, and as a number",
            far,
            80,
            6,
            Ok(("192.0.2.1|", "http|")),
        ),
        ("a link", linked, 1, 0, Ok(("fe80::1%7|", "1|"))),
    ] {
        let (says, name, service) = names(its, port, flags, room);
        let expected = expected.map(|(name, service)| (name.into(), service.into()));
        assert_eq!(says.map(|()| (name, service)), expected, "{what}");
    }
}
#[test]
fn nobody_writes_past_the_room() {
    let numbers = 10;
    for (name, service, expected) in [
        (Some(10), Some(3), (Ok(()), "127.0.0.1|", "80|")),
        (Some(9), Some(3), (Err(10014), "", "")),
        (Some(0), Some(3), (Err(10014), "", "")),
        (None, Some(3), (Ok(()), "", "80|")),
        (Some(10), Some(2), (Err(122), "127.0.0.1|", "80")),
        (Some(10), Some(1), (Err(122), "127.0.0.1|", "8")),
        (Some(10), Some(0), (Ok(()), "127.0.0.1|", "")),
        (None, None, (Ok(()), "", "")),
    ] {
        let (says, its_name, its_service) = names(OWN, 80, numbers, [name, service]);
        let its = (says, its_name.as_str(), its_service.as_str());
        assert_eq!(its, expected, "room for {name:?} and {service:?}");
    }
}
#[test]
fn an_address_is_as_long_as_its_family() {
    for (family, len, expected) in [
        (2, 16, Ok(Shape::V4)),
        (2, 128, Ok(Shape::V4)),
        (2, 15, Err(10014)),
        (2, 0, Err(10014)),
        (2, -1, Err(10014)),
        (23, 28, Ok(Shape::V6)),
        (23, 27, Err(10014)),
        (0, 128, Err(10047)),
        (99, 1, Err(10047)),
    ] {
        let its = shape(family, len).map_err(Win32Error::as_u32);
        assert_eq!(its, expected, "family {family} in {len} bytes");
    }
}

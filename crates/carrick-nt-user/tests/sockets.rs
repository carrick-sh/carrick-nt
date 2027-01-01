//! `winsock_start.json`, and the table on Microsoft's page "WSAStartup function".
use carrick_nt_abi::{GuestVa, SocketOptions, SocketsVersion, Win32Error};
use carrick_nt_user::{
    HasBegun, OptionId, Shared64, Sockets, WantsSocket, gives_name, limits, lists_streams,
    protocol_record, socket_function, speaks, takes_flags, why_no_socket,
};

#[test]
fn a_program_gets_a_version_that_it_knows() {
    for (wanted, gets) in [
        ((2, 2), Some((2, 2))),
        ((1, 1), Some((1, 1))),
        ((1, 0), Some((1, 0))),
        ((2, 0), Some((2, 0))),
        // Between two of them it gets the lower one.
        ((1, 2), Some((1, 1))),
        ((2, 1), Some((2, 1))),
        ((2, 3), Some((2, 2))),
        ((3, 0), Some((2, 2))),
        ((255, 255), Some((2, 2))),
        ((0, 0), None),
        ((0, 1), None),
    ] {
        let its = |(major, minor)| SocketsVersion { major, minor };
        let (major, minor) = wanted;
        assert_eq!(
            speaks(its(wanted)),
            gets.map(its),
            "version {major}.{minor}"
        );
    }
    let old = SocketsVersion { major: 1, minor: 1 };
    assert_eq!(
        limits(old),
        [32_767, 65_467],
        "an old program may open none"
    );
    assert_eq!(limits(SocketsVersion::V2_2), [0, 0]);
}
/// Every number leads to the first name behind which the recording has it, and no other one leads anywhere.
#[test]
fn a_number_is_what_windows_says() {
    let recorded = include_str!("../../../tests/oracle/receipts/library_numbers.json");
    let lines = recorded.split("\\r\\n").flat_map(|line| line.split('"'));
    let mut known = 0;
    let mut says = std::collections::BTreeMap::new();
    for (name, numbers) in lines.filter_map(|line| line.split_once(": ")) {
        let numbers: Result<Vec<u16>, _> = numbers.split(' ').map(str::parse).collect();
        for number in numbers
            .into_iter()
            .flatten()
            .filter(|_| !name.contains(' '))
        {
            says.entry(number).or_insert(name);
        }
    }
    for number in 0..=u16::MAX {
        let its = socket_function(number);
        assert_eq!(
            its,
            says.get(&number).copied(),
            "{number} is another function"
        );
        known += u32::from(its.is_some());
    }
    assert!(known > 150, "only {known} numbers are there");
    let some = [
        (115, "WSAStartup"),
        (23, "socket"),
        (1, "accept"),
        (151, "__WSAFDIsSet"),
    ];
    for (number, name) in some {
        assert_eq!(socket_function(number), Some(name));
    }
}
/// `node_names.json` and `node_spends-host.json`, for a name of seven letters.
#[test]
fn a_machines_name_goes_out_whole() {
    let place = GuestVa::new(0x1000);
    let [early, no_place] = [Win32Error::SOCKETS_NOT_BEGUN, Win32Error::SOCKETS_FAULT];
    for (to, room, expected, or) in [
        (place, 256, Ok(()), "c-ares' room"),
        (place, 8, Ok(()), "room for it and its zero"),
        (place, 7, Err(no_place), "no room for the zero"),
        (place, 1, Err(no_place), "room for one letter"),
        (GuestVa::NULL, 256, Err(no_place), "no place"),
        (place, 0, Err(no_place), "no room"),
        (place, -1, Err(no_place), "less than no room"),
        (place, i32::MIN, Err(no_place), "the lowest number"),
        (GuestVa::NULL, 0, Err(no_place), "neither"),
    ] {
        assert_eq!(gives_name(HasBegun::Yes, 7, to, room), expected, "{or}");
        let its = gives_name(HasBegun::No, 7, to, room);
        assert_eq!(its, Err(early), "before WSAStartup, {or}")
    }
}
/// `host_names.json`.
#[test]
fn whoever_begins_twice_ends_twice() {
    let count = Shared64::new(0);
    let early = Err(Win32Error::SOCKETS_NOT_BEGUN);
    assert_eq!(HasBegun::now(&count), HasBegun::No);
    assert_eq!(HasBegun::once_less(&count), early, "nobody has begun");
    HasBegun::once_more(&count);
    HasBegun::once_more(&count);
    assert_eq!(HasBegun::once_less(&count), Ok(()));
    assert_eq!(HasBegun::now(&count), HasBegun::Yes, "ended once");
    assert_eq!(HasBegun::once_less(&count), Ok(()));
    assert_eq!(HasBegun::now(&count), HasBegun::No, "ended twice");
    assert_eq!(HasBegun::once_less(&count), early, "ended once too often");
}
/// `node_names.json`: the program hears first that it hasn't begun.
#[test]
fn whoever_has_no_socket_hears_why() {
    let [early, none] = [HasBegun::No, HasBegun::Yes].map(why_no_socket);
    assert_eq!(early, Win32Error::SOCKETS_NOT_BEGUN, "before WSAStartup");
    assert_eq!(none, Win32Error::NO_SOCKET);
}

/// Windows has more of them: that's in `docs/windows.md`.
#[test]
fn which_sockets_there_are() {
    use Sockets::{AreThere, NotYet};
    let stream = WantsSocket::STREAM;
    let of = |family, kind, protocol| WantsSocket {
        family,
        kind,
        protocol,
    };
    let (begun, not) = (HasBegun::Yes, HasBegun::No);
    for (what, its, begun, sockets, expected) in [
        ("before WSAStartup", stream, not, AreThere, Err(10093)),
        (
            "before WSAStartup, and there are none",
            stream,
            not,
            NotYet,
            Err(10093),
        ),
        ("a stream", stream, begun, AreThere, Ok(())),
        ("any protocol", of(2, 1, 0), begun, AreThere, Ok(())),
        ("there are none yet", stream, begun, NotYet, Err(10047)),
        ("IPv6", of(23, 1, 6), begun, AreThere, Err(10047)),
        ("any family", of(0, 1, 6), begun, AreThere, Err(10047)),
        (
            "an unknown family",
            of(99, 1, 0),
            begun,
            AreThere,
            Err(10047),
        ),
        ("nothing at all", of(0, 0, 0), begun, AreThere, Err(10022)),
        ("only a stream", of(0, 1, 0), begun, AreThere, Err(10022)),
        ("any kind", of(2, 0, 0), begun, AreThere, Ok(())),
        ("any kind over TCP", of(2, 0, 6), begun, AreThere, Ok(())),
        ("an unknown kind", of(2, 99, 6), begun, AreThere, Err(10044)),
        ("no kind", of(2, -1, 6), begun, AreThere, Err(10044)),
        (
            "a stream over UDP",
            of(2, 1, 17),
            begun,
            AreThere,
            Err(10043),
        ),
        (
            "datagrams over TCP",
            of(2, 2, 6),
            begun,
            AreThere,
            Err(10043),
        ),
        (
            "an unknown protocol",
            of(2, 1, 99),
            begun,
            AreThere,
            Err(10043),
        ),
        ("no protocol", of(2, 1, -1), begun, AreThere, Err(10043)),
        ("datagrams", of(2, 2, 0), begun, AreThere, Err(10044)),
        (
            "datagrams over UDP",
            of(2, 2, 17),
            begun,
            AreThere,
            Err(10044),
        ),
    ] {
        let said = its.opens(begun, sockets).map_err(Win32Error::as_u32);
        assert_eq!(said, expected, "{what}")
    }
}
/// `socket_meets.json`, in its own words.
#[test]
fn the_protocols_record_is_as_on_windows() {
    let its = protocol_record();
    let [first, second, third, last] = its.services;
    let said = format!(
        "  services {first:#x} {second:#x} {third:#x} {last:#x}, provider {:#x}, chain {}\r\n  version {} family {} addresses {} to {}, kind {} protocol {} to {}, order {} security {} message {:#x}\r\n",
        its.provider_flags,
        its.chain_len,
        its.version,
        its.family,
        its.shortest_address,
        its.longest_address,
        its.kind,
        its.protocol,
        its.protocol_more,
        its.byte_order,
        its.security,
        its.longest_message,
    );
    let theirs =
        include_str!("../../../tests/oracle/receipts/socket_meets.json").replace("\\r\\n", "\r\n");
    let from = theirs.find("  services ").expect("it was asked");
    assert!(theirs[from..].starts_with(&said), "{said}")
}
#[test]
fn which_options_a_socket_has() {
    const SOCKETS: i32 = 0xffff;
    let of = |level, number| OptionId { level, number }.is_set();
    assert_eq!(of(SOCKETS, 4), Ok(SocketOptions::TOGETHER), "SO_REUSEADDR");
    assert_eq!(
        of(SOCKETS, !4),
        Ok(SocketOptions::ALONE),
        "SO_EXCLUSIVEADDRUSE"
    );
    let errors = [
        (SOCKETS, 8, 10042),
        (6, 1, 10042),
        (0, 4, 10042),
        (17, 1, 10022),
        (0x7777, 4, 10022),
    ];
    for (level, number, why) in errors {
        let said = of(level, number).map_err(Win32Error::as_u32);
        assert_eq!(said, Err(why), "{level} {number}")
    }
}
#[test]
fn which_flags_a_socket_takes() {
    let flags = [0, 1, 0x81, 0x40, 0x4000_0000];
    let said = flags.map(|its| takes_flags(its).map_err(Win32Error::as_u32));
    // Windows has the fourth one, and ours doesn't.
    assert_eq!(said, [Ok(()), Ok(()), Ok(()), Err(10045), Err(10022)]);
}
#[test]
fn which_protocols_there_are() {
    use Sockets::{AreThere, NotYet};
    let of = |all: &'static [i32]| Some(all.iter().copied());
    assert!(lists_streams(of(&[6]), AreThere), "TCP");
    assert!(lists_streams(of(&[17, 6]), AreThere), "TCP and UDP");
    assert!(
        lists_streams(None::<core::iter::Empty<i32>>, AreThere),
        "all"
    );
    assert!(!lists_streams(of(&[99]), AreThere), "none that is there");
    assert!(!lists_streams(of(&[]), AreThere), "an empty list");
    assert!(!lists_streams(of(&[6]), NotYet), "there are no sockets yet");
}

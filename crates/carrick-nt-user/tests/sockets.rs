//! `winsock_start.json`, and the table on Microsoft's page "WSAStartup function".
use carrick_nt_abi::{GuestVa, SocketsVersion, Win32Error};
use carrick_nt_user::{
    HasBegun, Shared64, gives_name, limits, socket_function, speaks, why_no_socket,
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

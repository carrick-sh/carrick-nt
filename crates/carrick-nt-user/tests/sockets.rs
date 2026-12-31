//! `winsock_start.json`, and the table on Microsoft's page "WSAStartup function".
use carrick_nt_abi::{GuestVa, SocketsVersion, Win32Error};
use carrick_nt_user::{limits, no_name, socket_function, speaks};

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
/// Whoever could hear a name hears that there is no network, and whoever couldn't hears that (`node_names.json`).
#[test]
fn a_machine_has_no_name() {
    let place = GuestVa::new(0x1000);
    let [none, no_place] = [Win32Error::SOCKETS_NO_NETWORK, Win32Error::SOCKETS_FAULT];
    for (to, room, expected, or) in [
        (place, 256, none, "c-ares' room"),
        (place, 1, none, "room for one byte"),
        (GuestVa::NULL, 256, no_place, "no place"),
        (place, 0, no_place, "no room"),
        (place, -1, no_place, "less than no room"),
        (place, i32::MIN, no_place, "the lowest number"),
        (GuestVa::NULL, 0, no_place, "neither"),
    ] {
        assert_eq!(no_name(to, room), expected, "{or}")
    }
}

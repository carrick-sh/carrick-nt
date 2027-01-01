//! Sockets, as a program meets them that makes the kernel's calls itself. What Windows says is in `socket_meets.json`, `socket_ends.json` and
//! `socket_options.json`, and its rules are in `carrick_nt_user::socket_rules`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{LaunchSpec, Stdio};
use carrick_arch::PAGE;
use carrick_nt_abi::{
    NtServiceId as Of, NtStatus, SocketAddress4, SocketAddress6, SocketOptions, Win32Error,
};
use carrick_wire::bytes_of;
use common::*;
use ours::*;
use std::{io::Read, net::Ipv4Addr};

const LOCALHOST: Ipv4Addr = Ipv4Addr::LOCALHOST;
const ALL: Ipv4Addr = Ipv4Addr::UNSPECIFIED;
/// Addresses lie here, one behind the other.
const ADDRESSES: u64 = DATA + 4 * PAGE as u64;
const LEN: u64 = size_of::<SocketAddress4>() as u64;
const PORT: u16 = 7000;

fn address(ip: Ipv4Addr, port: u16) -> SocketAddress4 {
    SocketAddress4 {
        family: SocketAddress4::FAMILY,
        port: port.to_be(),
        address: u32::from(ip).to_be(),
        zeros: [0; 8],
    }
}
/// A program that makes these calls and has these addresses. `list` is for a program that it starts, and gets all marked handles.
fn with(all: &[Asks], addresses: &[SocketAddress4], list: &[u8]) -> LaunchSpec {
    let mut data = data_with_a_list(1, all, &[]);
    data.resize((ADDRESSES - DATA) as usize, 0);
    data.extend(addresses.iter().flat_map(bytes_of));
    data.resize((LIST - DATA) as usize, 0);
    data.extend(list);
    let at = (BLOCKS - DATA) as usize + 8;
    data[at..at + 8].copy_from_slice(bytes_of(&(list.len() as u64)));
    program(makes_calls(), DATA, THREAD, &data)
}
fn makes() -> Asks {
    asks(Of::MakesSocket, [])
}
fn closes(socket: u64) -> Asks {
    asks(Of::ClosesSocket, [socket])
}
/// To the address with this number.
fn binds(socket: u64, nth: u64) -> Asks {
    asks(Of::BindsSocket, [socket, ADDRESSES + nth * LEN, LEN])
}
fn address_of(socket: u64) -> Asks {
    asks(Of::TellsSocketAddress, [socket])
}
fn sets(socket: u64, one: SocketOptions, to: u64) -> Asks {
    asks(Of::SetsSocket, [socket, one.as_u32().into(), to])
}
const fn says(error: Win32Error) -> NtStatus {
    error.as_status()
}
const TAKEN: NtStatus = says(Win32Error::SOCKETS_ADDRESS_IN_USE);
const INVALID: NtStatus = says(Win32Error::SOCKETS_INVALID);
const THIRD: u64 = SECOND + 4;

#[test]
fn a_port_is_taken_until_the_last_handle_goes() {
    alone(|| {
        let machine = machine(1);
        let all = [
            makes(),
            binds(FIRST, 0),
            address_of(FIRST),
            asks(Of::CopiesHandle, [FIRST]),
            makes(),
            binds(THIRD, 0),
            closes(FIRST),
            address_of(SECOND),
            binds(THIRD, 0),
            closes(SECOND),
            binds(THIRD, 0),
            // `CloseHandle` is as good.
            asks(Of::NtClose, [THIRD]),
            makes(),
            binds(FIRST, 0),
        ];
        let its = found(
            &all,
            run(&machine, with(&all, &[address(LOCALHOST, PORT)], &[])),
        );
        let expected = [
            (GOOD_CALL, "a socket"),
            (GOOD_CALL, "it's bound"),
            (GOOD_CALL, "its address"),
            (GOOD_CALL, "a copy"),
            (GOOD_CALL, "a second socket"),
            (TAKEN, "the same port"),
            (GOOD_CALL, "the first handle goes"),
            (GOOD_CALL, "the copy has the address"),
            (TAKEN, "a copy is there"),
            (GOOD_CALL, "the copy goes"),
            (GOOD_CALL, "nobody has the port"),
            (GOOD_CALL, "the second socket goes"),
            (GOOD_CALL, "a third one"),
            (GOOD_CALL, "the port is free again"),
        ];
        expect(&its, &expected);
        let there = [u64::from(u32::from(LOCALHOST).to_be()), PORT.into()];
        assert_eq!([its.more[2], its.more[7]], [there; 2], "its address");
        nothing_is_left(machine);
    })
}
/// The new program has the only handle, and sleeps. It's ended with the port in its hands.
#[test]
fn an_ended_program_has_no_port() {
    alone(|| {
        let machine = machine(1);
        let all = [
            asks(Of::MakesSocket, [1]),
            binds(FIRST, 0),
            starts(),
            closes(FIRST),
            makes(),
            binds(FIRST, 0),
            ends(SECOND, 5),
            waits_for(SECOND),
            binds(FIRST, 0),
        ];
        let list = list_of(&[sleeps()]);
        let its = found(
            &all,
            run(&machine, with(&all, &[address(LOCALHOST, PORT)], &list)),
        );
        let mut expected = [(GOOD_CALL, "a call"); 9];
        expected[5] = (TAKEN, "the other program has the port");
        expected[8].1 = "its port is free";
        expect(&its, &expected);
        nothing_is_left(machine);
    })
}
#[test]
fn which_sockets_stand_beside_each_other() {
    alone(|| {
        let machine = machine(1);
        let together = SocketOptions::TOGETHER;
        let all = [
            makes(),
            binds(FIRST, 0),
            makes(),
            binds(SECOND, 1),
            makes(),
            sets(THIRD, together, 1),
            binds(THIRD, 0),
            sets(THIRD, together, 0),
            binds(THIRD, 0),
            sets(THIRD, SocketOptions::ALONE, 1),
            binds(THIRD, 0),
            // Each of these wants any port.
            binds(THIRD, 2),
            address_of(THIRD),
            makes(),
            binds(THIRD + 4, 2),
            address_of(THIRD + 4),
        ];
        let addresses = [
            address(LOCALHOST, PORT),
            address(ALL, PORT),
            address(LOCALHOST, 0),
        ];
        let its = found(&all, run(&machine, with(&all, &addresses, &[])));
        let mut expected = [(GOOD_CALL, "a call"); 16];
        expected[3].1 = "all addresses beside one";
        expected[6] = (
            says(Win32Error::SOCKETS_ACCESS),
            "it wants to share the port",
        );
        expected[8] = (TAKEN, "it wants nothing any more");
        expected[10] = (TAKEN, "it wants the port alone");
        expect(&its, &expected);
        let ports = [its.more[12], its.more[15]].map(|[_, port]| port);
        let range = 49_152..=65_535;
        assert!(
            ports.iter().all(|port| range.contains(port)) && ports[0] != ports[1],
            "any two ports: {ports:?}"
        );
        nothing_is_left(machine);
    })
}
#[test]
fn what_sockets_refuse() {
    alone(|| {
        let machine = machine(1);
        let other_family = SocketAddress4 {
            family: SocketAddress6::FAMILY,
            ..address(LOCALHOST, PORT)
        };
        let no_family = SocketAddress4 {
            family: 0,
            ..address(LOCALHOST, PORT)
        };
        let addresses = [
            address(LOCALHOST, PORT),
            other_family,
            address(Ipv4Addr::new(10, 1, 2, 3), PORT),
            no_family,
        ];
        let long = size_of::<SocketAddress6>() as u64;
        let of = |at: u64, len: u64| asks(Of::BindsSocket, [FIRST, at, len]);
        let listens = || asks(Of::ListensSocket, [FIRST, 5]);
        const EVENT: u64 = SECOND;
        let unwritten = NtStatus::STATUS_NOT_IMPLEMENTED;
        let no_socket = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
        let all = [
            (makes(), GOOD_CALL, "a socket"),
            (asks(Of::MakesEvent, []), GOOD_CALL, "an event"),
            (closes(EVENT), no_socket, "an event is closed as a socket"),
            (
                asks(Of::SetsEvent, [EVENT, 1]),
                GOOD_CALL,
                "it's still there",
            ),
            (binds(EVENT, 0), no_socket, "an event is bound"),
            (
                asks(Of::SetsEvent, [FIRST, 1]),
                no_socket,
                "a socket is no event",
            ),
            (waits_for(FIRST), no_socket, "nobody waits for a socket"),
            (
                asks(Of::TellsHandle, [FIRST]),
                no_socket,
                "a socket is no file",
            ),
            (address_of(FIRST), INVALID, "the address of a new one"),
            (listens(), INVALID, "a new one listens"),
            (
                of(ADDRESSES, LEN - 1),
                says(Win32Error::SOCKETS_FAULT),
                "too short",
            ),
            (
                of(ADDRESSES, u64::from(u32::MAX)),
                says(Win32Error::SOCKETS_FAULT),
                "less than none",
            ),
            (
                of(1 << 46, LEN),
                NtStatus::STATUS_ACCESS_VIOLATION,
                "nothing is there",
            ),
            (
                of(ADDRESSES + LEN, long),
                says(Win32Error::SOCKETS_NO_FAMILY),
                "too long is fine, and another family",
            ),
            (
                binds(FIRST, 3),
                says(Win32Error::SOCKETS_NO_FAMILY),
                "no family",
            ),
            (
                binds(FIRST, 1),
                says(Win32Error::SOCKETS_NO_FAMILY),
                "an address of IPv6",
            ),
            (
                binds(FIRST, 2),
                says(Win32Error::SOCKETS_NO_ADDRESS),
                "not of this machine",
            ),
            (
                sets(FIRST, SocketOptions::from_raw(8), 1),
                unwritten,
                "an unknown option",
            ),
            (sets(FIRST, SocketOptions::ALONE, 1), GOOD_CALL, "alone"),
            (
                sets(FIRST, SocketOptions::TOGETHER, 1),
                INVALID,
                "and together",
            ),
            (
                sets(FIRST, SocketOptions::TOGETHER, 0),
                unwritten,
                "not together, and nobody has asked",
            ),
            (of(ADDRESSES, long), GOOD_CALL, "after all that it's as new"),
            (binds(FIRST, 0), INVALID, "a second time"),
            (binds(FIRST, 1), INVALID, "and by another family"),
            (
                sets(FIRST, SocketOptions::ALONE, 0),
                GOOD_CALL,
                "no wish any more, after the bind",
            ),
            (
                sets(FIRST, SocketOptions::TOGETHER, 1),
                GOOD_CALL,
                "another one",
            ),
            (
                sets(FIRST, SocketOptions::NEVER_WAITS, 1),
                GOOD_CALL,
                "it never waits",
            ),
            (
                asks(Of::TellsSocket, [FIRST]),
                GOOD_CALL,
                "what it remembers",
            ),
            (
                listens(),
                unwritten,
                "it listens, and nobody has written that",
            ),
            (closes(FIRST), GOOD_CALL, "it goes"),
            (
                closes(FIRST),
                NtStatus::STATUS_INVALID_HANDLE,
                "it goes again",
            ),
        ];
        let calls = all.map(|(call, ..)| call);
        let its = found(&calls, run(&machine, with(&calls, &addresses, &[])));
        expect(&its, &all.map(|(_, status, what)| (status, what)));
        let both = SocketOptions::TOGETHER.and(SocketOptions::NEVER_WAITS);
        assert_eq!(
            its.more[27][0],
            u64::from(both.as_u32()),
            "what it remembers"
        );
        nothing_is_left(machine);
    })
}
/// Programs that weren't started together share no ports. The first one has the port for as long as the second one runs.
#[test]
fn each_launch_has_its_own_ports() {
    alone(|| {
        let machine = machine(1);
        let addresses = [address(LOCALHOST, PORT)];
        let has = [
            makes(),
            binds(FIRST, 0),
            Asks::write(8, DATA, 1, BLOCKS + 0x400),
            sleeps(),
        ];
        let what = LaunchSpec {
            stdout: Stdio::Piped,
            ..with(&has, &addresses, &[])
        };
        let mut running = machine.run(what).expect("it starts");
        let mut its = running.take_stdout().expect("its output");
        its.read_exact(&mut [0]).expect("it has the port");
        let all = [makes(), binds(FIRST, 0)];
        let its = found(&all, run(&machine, with(&all, &addresses, &[])));
        expect(
            &its,
            &[(GOOD_CALL, "a socket"), (GOOD_CALL, "the same port")],
        );
        running.kill(LIMIT.time()).expect("it ends");
        running.wait().expect("it has ended");
        nothing_is_left(machine);
    })
}

fn listens(socket: u64, many: u64) -> Asks {
    asks(Of::BeginsToListen, [socket, many])
}
/// To the address with this number.
fn connects(socket: u64, nth: u64) -> Asks {
    asks(Of::ConnectsSocket, [socket, ADDRESSES + nth * LEN, LEN])
}
fn accepts(listener: u64, into: u64) -> Asks {
    asks(Of::AcceptsSocket, [listener, into])
}
/// As many bytes as a place has, from the address with this number.
fn sends(socket: u64, nth: u64) -> Asks {
    asks(Of::SendsToSocket, [socket, ADDRESSES + nth * LEN, LEN])
}
/// Into the place with this number in [`BLOCKS`].
fn receives(socket: u64, nth: u64, len: u64) -> Asks {
    asks(Of::ReceivesFromSocket, [socket, BLOCKS + nth * LEN, len])
}
fn shuts(socket: u64) -> Asks {
    asks(Of::ShutsSocket, [socket])
}
/// The sockets of these tests, by their handles.
const LISTENER: u64 = FIRST;
const SERVER: u64 = SECOND;
const CLIENT: u64 = THIRD;
const NEXT: u64 = THIRD + 4;
/// The listener's address, and any port for a client.
fn two_addresses() -> [SocketAddress4; 2] {
    [address(LOCALHOST, PORT), address(LOCALHOST, 0)]
}
/// The client is connected to the server.
fn a_connection() -> [Asks; 8] {
    [
        makes(),
        makes(),
        makes(),
        binds(LISTENER, 0),
        listens(LISTENER, 5),
        binds(CLIENT, 1),
        connects(CLIENT, 0),
        accepts(LISTENER, SERVER),
    ]
}
const WOULD_WAIT: NtStatus = says(Win32Error::SOCKETS_WOULD_WAIT);
const REFUSED: NtStatus = NtStatus::STATUS_CONNECTION_REFUSED;
const SHUT: NtStatus = says(Win32Error::SOCKETS_SHUT);
const ABORTED: NtStatus = says(Win32Error::SOCKETS_ABORTED);
const RESET: NtStatus = says(Win32Error::SOCKETS_RESET);
const NOT_CONNECTED: NtStatus = says(Win32Error::SOCKETS_NOT_CONNECTED);

/// What one call hears, and how many bytes it says. `None` is for a call that says no number.
type Hears = (Asks, NtStatus, Option<u64>, &'static str);
/// These calls one after the other, in a machine of their own, and then it has nothing left.
fn goes(all: &[Hears], addresses: &[SocketAddress4]) -> Found {
    let machine = machine(1);
    let calls: Vec<Asks> = all.iter().map(|(call, ..)| *call).collect();
    let its = found(&calls, run(&machine, with(&calls, addresses, &[])));
    let expected: Vec<_> = all
        .iter()
        .map(|(_, status, _, or)| (*status, *or))
        .collect();
    expect(&its, &expected);
    for (nth, (.., count, or)) in all.iter().enumerate() {
        if let Some(count) = count {
            assert_eq!(its.more[nth][0], *count, "{or} (call {nth})")
        }
    }
    assert_eq!(its.end, DONE);
    nothing_is_left(machine);
    its
}
fn good(all: &[Asks]) -> Vec<Hears> {
    all.iter()
        .map(|call| (*call, GOOD_CALL, None, "a call"))
        .collect()
}
#[test]
fn bytes_go_both_ways() {
    alone(|| {
        let mut all = good(&a_connection());
        all.extend([
            (
                address_of(SERVER),
                INVALID,
                None,
                "whoever was accepted doesn't know its address yet",
            ),
            (address_of(CLIENT), GOOD_CALL, None, "the client does"),
            (
                receives(SERVER, 0, LEN),
                WOULD_WAIT,
                None,
                "nothing has come",
            ),
            (
                receives(SERVER, 0, 0),
                WOULD_WAIT,
                None,
                "nobody hears of anything",
            ),
            (sends(CLIENT, 0), GOOD_CALL, Some(LEN), "the client sends"),
            (
                receives(SERVER, 0, 0),
                GOOD_CALL,
                Some(0),
                "something is there",
            ),
            (receives(SERVER, 0, 5), GOOD_CALL, Some(5), "a part of it"),
            (
                receives(SERVER, 1, LEN),
                GOOD_CALL,
                Some(LEN - 5),
                "the rest",
            ),
            (sends(SERVER, 0), GOOD_CALL, Some(LEN), "the server sends"),
            (
                receives(CLIENT, 2, LEN),
                GOOD_CALL,
                Some(LEN),
                "the client has it",
            ),
            (
                shuts(CLIENT),
                GOOD_CALL,
                None,
                "the client sends nothing more",
            ),
            (sends(CLIENT, 0), SHUT, None, "and can't"),
            (receives(SERVER, 3, LEN), GOOD_CALL, Some(0), "the end"),
            (
                sends(SERVER, 1),
                GOOD_CALL,
                Some(LEN),
                "the other way is open",
            ),
            (
                receives(CLIENT, 3, LEN),
                GOOD_CALL,
                Some(LEN),
                "the client reads on",
            ),
            (shuts(CLIENT), GOOD_CALL, None, "a second time"),
        ]);
        let addresses = two_addresses();
        let its = goes(&all, &addresses);
        let came = |nth: u64, len: usize| {
            let from = (BLOCKS - ROOM + nth * LEN) as usize;
            &its.room[from..from + len]
        };
        let [first, second] = addresses.each_ref().map(bytes_of);
        assert_eq!(
            [came(0, 5), came(1, 11)],
            [&first[..5], &first[5..]],
            "what the client has sent"
        );
        assert_eq!(
            [came(2, 16), came(3, 16)],
            [first, second],
            "what the server has sent"
        );
    })
}
#[test]
fn how_a_connection_ends() {
    alone(|| {
        let closed = [&a_connection()[..], &[closes(SERVER)]].concat();
        let mut all = good(&closed);
        all.extend([
            (
                receives(CLIENT, 0, LEN),
                GOOD_CALL,
                Some(0),
                "the other side has closed",
            ),
            (
                sends(CLIENT, 0),
                GOOD_CALL,
                Some(LEN),
                "the first send after that",
            ),
            (sends(CLIENT, 0), ABORTED, None, "the next one"),
            (receives(CLIENT, 0, LEN), ABORTED, None, "and a read"),
        ]);
        goes(&all, &two_addresses());
        let mut all = good(&a_connection());
        all.extend([
            (sends(SERVER, 0), GOOD_CALL, None, "bytes for the client"),
            (sends(CLIENT, 0), GOOD_CALL, None, "bytes for the server"),
            (closes(SERVER), GOOD_CALL, None, "it has read none"),
            (
                receives(CLIENT, 0, LEN),
                RESET,
                None,
                "a break while it reads",
            ),
            (
                receives(CLIENT, 0, 0),
                RESET,
                None,
                "a break while it only hears",
            ),
            (sends(CLIENT, 0), RESET, None, "a break while it sends"),
            (shuts(CLIENT), GOOD_CALL, None, "this never fails"),
        ]);
        goes(&all, &two_addresses());
    })
}
#[test]
fn a_queue_has_a_length() {
    alone(|| {
        const LAST: u64 = NEXT + 4;
        let all = [
            (makes(), GOOD_CALL, None, "a listener"),
            (makes(), GOOD_CALL, None, "a server"),
            (makes(), GOOD_CALL, None, "a client"),
            (makes(), GOOD_CALL, None, "a second one"),
            (binds(LISTENER, 0), GOOD_CALL, None, "its port"),
            (binds(CLIENT, 1), GOOD_CALL, None, "any port"),
            (binds(NEXT, 1), GOOD_CALL, None, "any port"),
            (connects(CLIENT, 0), REFUSED, None, "nobody listens"),
            (listens(LISTENER, 1), GOOD_CALL, None, "one place"),
            (
                accepts(LISTENER, SERVER),
                WOULD_WAIT,
                None,
                "nobody has come",
            ),
            (connects(CLIENT, 0), GOOD_CALL, None, "it tries again"),
            (connects(NEXT, 0), REFUSED, None, "the queue is full"),
            (listens(LISTENER, 2), GOOD_CALL, None, "it listens again"),
            (connects(NEXT, 0), GOOD_CALL, None, "a longer queue"),
            (accepts(LISTENER, SERVER), GOOD_CALL, None, "the first one"),
            (sends(CLIENT, 0), GOOD_CALL, None, "it's the first client"),
            (
                receives(SERVER, 0, LEN),
                GOOD_CALL,
                Some(LEN),
                "the first came first",
            ),
            (makes(), GOOD_CALL, None, "another socket"),
            (binds(LAST, 0), TAKEN, None, "somebody listens there"),
            (closes(LISTENER), GOOD_CALL, None, "with one in the queue"),
            (
                receives(NEXT, 0, LEN),
                RESET,
                None,
                "nobody has accepted it",
            ),
            (
                binds(LAST, 0),
                GOOD_CALL,
                None,
                "a connection doesn't keep the port",
            ),
            (
                sends(CLIENT, 0),
                GOOD_CALL,
                None,
                "it has outlived the listener",
            ),
            (receives(SERVER, 0, LEN), GOOD_CALL, Some(LEN), "both ways"),
        ];
        goes(&all, &two_addresses());
    })
}
#[test]
fn what_sockets_refuse_of_a_connection() {
    alone(|| {
        const EVENT: u64 = NEXT + 4;
        let connected = says(Win32Error::SOCKETS_CONNECTED);
        let no_bytes = NtStatus::STATUS_ACCESS_VIOLATION;
        let unwritten = NtStatus::STATUS_NOT_IMPLEMENTED;
        let other_family = SocketAddress4 {
            family: SocketAddress6::FAMILY,
            ..address(LOCALHOST, PORT)
        };
        let addresses = [
            address(LOCALHOST, PORT),
            address(LOCALHOST, 0),
            other_family,
            address(Ipv4Addr::new(10, 1, 2, 3), PORT),
        ];
        let nowhere = |of| asks(of, [CLIENT, 1 << 46, LEN]);
        let mut all = good(&a_connection());
        all.extend([
            (makes(), GOOD_CALL, None, "a new socket"),
            (asks(Of::MakesEvent, []), GOOD_CALL, None, "an event"),
            (
                listens(EVENT, 1),
                NtStatus::STATUS_OBJECT_TYPE_MISMATCH,
                None,
                "an event listens",
            ),
            (listens(NEXT, 1), INVALID, None, "a new one listens"),
            (connects(NEXT, 0), INVALID, None, "a new one connects"),
            (
                receives(NEXT, 0, LEN),
                NOT_CONNECTED,
                None,
                "a new one reads",
            ),
            (sends(NEXT, 0), NOT_CONNECTED, None, "a new one sends"),
            (shuts(NEXT), NOT_CONNECTED, None, "a new one shuts"),
            (accepts(NEXT, NEXT), INVALID, None, "a new one accepts"),
            (
                accepts(LISTENER, LISTENER),
                INVALID,
                None,
                "it gets its own connection",
            ),
            (
                accepts(LISTENER, CLIENT),
                INVALID,
                None,
                "a client gets one",
            ),
            (accepts(CLIENT, NEXT), INVALID, None, "a client accepts"),
            (listens(CLIENT, 1), connected, None, "a client listens"),
            (
                listens(SERVER, 1),
                connected,
                None,
                "a server's end listens",
            ),
            (
                connects(CLIENT, 0),
                connected,
                None,
                "a client connects again",
            ),
            (connects(LISTENER, 0), INVALID, None, "a listener connects"),
            (
                receives(LISTENER, 0, LEN),
                NOT_CONNECTED,
                None,
                "a listener reads",
            ),
            (binds(CLIENT, 1), INVALID, None, "a client is bound again"),
            (
                nowhere(Of::SendsToSocket),
                no_bytes,
                None,
                "bytes that aren't there",
            ),
            (sends(SERVER, 0), GOOD_CALL, None, "bytes for the client"),
            (
                nowhere(Of::ReceivesFromSocket),
                no_bytes,
                None,
                "no place for them",
            ),
            (
                receives(CLIENT, 0, LEN),
                GOOD_CALL,
                Some(LEN),
                "they are still there",
            ),
            (binds(NEXT, 1), GOOD_CALL, None, "any port"),
            (
                connects(NEXT, 2),
                NtStatus::STATUS_INVALID_ADDRESS_COMPONENT,
                None,
                "an address of IPv6",
            ),
            (
                connects(NEXT, 1),
                unwritten,
                None,
                "port 0, and nobody has asked",
            ),
            (
                connects(NEXT, 3),
                unwritten,
                None,
                "there is no other machine",
            ),
            (
                connects(NEXT, 0),
                GOOD_CALL,
                None,
                "after all that it still can",
            ),
        ]);
        goes(&all, &addresses);
    })
}
/// Nobody reads, so a send gets only a part in, and the next one nothing. Once somebody has read, there is room again.
#[test]
fn a_full_connection_takes_a_part() {
    alone(|| {
        const PAGES: u64 = 100;
        const MUCH: u64 = PAGES * PAGE as u64;
        let much = |of| asks(of, [CLIENT, DATA, MUCH]);
        let machine = machine(1);
        let mut all = a_connection().to_vec();
        let before = all.len();
        all.extend([much(Of::SendsToSocket); 10]);
        all.push(asks(
            Of::ReceivesFromSocket,
            [SERVER, DATA + 16 * PAGE as u64, MUCH],
        ));
        all.push(much(Of::SendsToSocket));
        let its = found(&all, run(&machine, with(&all, &two_addresses(), &[])));
        let heard: Vec<_> = its.answers.iter().zip(&its.more).collect();
        let (sent, after) = heard[before..].split_at(10);
        let ok = u64::from(GOOD_CALL.as_u32());
        let full = u64::from(WOULD_WAIT.as_u32());
        let whole = sent
            .iter()
            .take_while(|(how, more)| (**how, more[0]) == (ok, MUCH))
            .count();
        let part = sent[whole];
        assert!(
            *part.0 == ok && (1..MUCH).contains(&part.1[0]),
            "{whole} sends go in whole, and then a part: {sent:?}"
        );
        assert!(
            sent.len() > whole + 1 && sent[whole + 1..].iter().all(|(how, _)| **how == full),
            "there is no room: {sent:?}"
        );
        assert!(
            after.iter().all(|(how, more)| **how == ok && more[0] > 0),
            "there is some again: {after:?}"
        );
        nothing_is_left(machine);
    })
}
/// Another program has the only handle of a listener, and is ended with somebody in the queue.
#[test]
fn a_listener_goes_with_the_last_program() {
    alone(|| {
        let machine = machine(1);
        const OTHER: u64 = SECOND;
        // After the socket, the other program, and its first thread.
        const CLIENT: u64 = FIRST + 4 * 3;
        let list = list_of(&[sleeps()]);
        let all = [
            (
                asks(Of::MakesSocket, [1]),
                GOOD_CALL,
                "a socket that goes along",
            ),
            (binds(FIRST, 0), GOOD_CALL, "its port"),
            (listens(FIRST, 5), GOOD_CALL, "it listens"),
            (starts(), GOOD_CALL, "the other program"),
            (makes(), GOOD_CALL, "a client"),
            (binds(CLIENT, 1), GOOD_CALL, "any port"),
            (closes(FIRST), GOOD_CALL, "the other program has a handle"),
            (
                connects(FIRST, 0),
                NtStatus::STATUS_INVALID_HANDLE,
                "it's gone here",
            ),
            (connects(CLIENT, 0), GOOD_CALL, "it still listens"),
            (ends(OTHER, 5), GOOD_CALL, "the other program is ended"),
            (waits_for(OTHER), GOOD_CALL, "it has ended"),
            (receives(CLIENT, 0, LEN), RESET, "nobody has accepted it"),
            (makes(), GOOD_CALL, "another socket"),
            (binds(FIRST, 0), GOOD_CALL, "the port is free"),
        ];
        let calls = all.map(|(call, ..)| call);
        let its = found(&calls, run(&machine, with(&calls, &two_addresses(), &list)));
        expect(&its, &all.map(|(_, status, or)| (status, or)));
        nothing_is_left(machine);
    })
}

// Its calls are as those of `makes_calls`, without any on the stack. All of them have to go well. It makes them a thousand times, asks how much memory
// is free, and then the same again. It ends with 77 if both answers are the same, with 78 if not, and with 100 and more if a call fails.
code!(
    goes_round,
    "mov rbx, rcx",
    "xor r15d, r15d",
    "mov ebp, 2",
    "2: mov r14d, 1000",
    "3: mov r12, [rbx]",
    "lea r13, [rbx + 8]",
    "4: mov r10, [r13 + 8]",
    "mov rdx, [r13 + 16]",
    "mov r8, [r13 + 24]",
    "mov r9, [r13 + 32]",
    "mov rax, [r13]",
    "syscall",
    "test eax, eax",
    "jnz 6f",
    "add r13, 80",
    "dec r12",
    "jnz 4b",
    "dec r14d",
    "jnz 3b",
    "mov eax, 58",
    "syscall",
    "dec ebp",
    "jz 5f",
    "mov r15, r8",
    "jmp 2b",
    "5: cmp r15, r8",
    "mov edx, 77",
    "je 7f",
    "mov edx, 78",
    "jmp 7f",
    "6: lea edx, [r12 + 100]",
    "7: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// A connection with bytes that nobody reads, and one that nobody accepts.
#[test]
fn two_thousand_connections_leave_nothing() {
    alone(|| {
        let machine = machine(1);
        let mut all = a_connection().to_vec();
        all.extend([
            sends(CLIENT, 0),
            sends(SERVER, 0),
            makes(),
            binds(NEXT, 1),
            connects(NEXT, 0),
            sends(NEXT, 0),
            closes(LISTENER),
            closes(SERVER),
            closes(CLIENT),
            closes(NEXT),
        ]);
        let mut data = the_calls(&all);
        data.resize((ADDRESSES - DATA) as usize, 0);
        data.extend(two_addresses().iter().flat_map(bytes_of));
        let output = run(&machine, program(goes_round(), DATA, THREAD, &data));
        assert_eq!(
            output.end, DONE,
            "78: more is in use. 100 and more: a call has failed"
        );
        nothing_is_left(machine);
    })
}

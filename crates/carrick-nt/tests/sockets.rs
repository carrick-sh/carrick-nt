//! Sockets before anybody connects, as a program meets them that makes the kernel's calls itself. What Windows says is in `socket_meets.json`, `socket_ends.json` and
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

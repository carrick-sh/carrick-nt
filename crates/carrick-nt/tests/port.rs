//! A completion port, as the kernel has them. What a program for Windows sees of it, `windows.rs` compares with real Windows.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick_nt_abi::{NtServiceId, NtStatus};
use common::*;
use ours::*;
use std::time::{Duration, Instant};

const SUCCESS: u64 = 0;
const fn status(of: NtStatus) -> u64 {
    of.as_u32() as u64
}
const INVALID: u64 = status(NtStatus::STATUS_INVALID_HANDLE);
const OTHER_KIND: u64 = status(NtStatus::STATUS_OBJECT_TYPE_MISMATCH);
const VIOLATION: u64 = status(NtStatus::STATUS_ACCESS_VIOLATION);
const TIMEOUT: u64 = status(NtStatus::STATUS_TIMEOUT);
const OUTPUT: u64 = 8;
/// The first handle that a program makes: the three that it has are lower.
const PORT: u64 = 16;
const NOWHERE: u64 = 0x5000_0000;
const FOR_EVER: u64 = u32::MAX as u64;
/// Where the packets go, four words each.
const ENTRIES: u64 = BLOCKS + 0x100;
/// So long is each.
const ENTRY: u64 = 32;

fn asks<const N: usize>(service: NtServiceId, of: [u64; N]) -> Asks {
    let mut first = [0; 4];
    first[..N].copy_from_slice(&of);
    Asks {
        number: service.as_u32().into(),
        first,
        ..Asks::default()
    }
}
fn close(handle: u64) -> Asks {
    asks(NtServiceId::NtClose, [handle])
}
fn make() -> Asks {
    asks(NtServiceId::MakesPort, [])
}
fn put(port: u64, nth: u64) -> Asks {
    // The upper half of a count of bytes means nothing.
    let bytes = 0xdead_beef_0000_0000 | nth;
    asks(NtServiceId::PutsPacket, [port, bytes, nth * 16, nth * 256])
}
/// As many as there is room for, to this address.
fn take(port: u64, to: u64, room: u64, milliseconds: u64) -> Asks {
    asks(NtServiceId::TakesPackets, [port, to, room, milliseconds])
}
/// The number that [`put`] has given to the packet at this place, if all of it is there.
fn packet(found: &Found, nth: u64) -> u64 {
    let at = ENTRIES + ENTRY * nth;
    let ([key, overlapped], [internal, bytes]) = (found.block(at), found.block(at + 16));
    assert_eq!([key, overlapped, internal], [bytes * 16, bytes * 256, 0]);
    bytes
}

/// The lowest number that is free is the next handle.
#[test]
fn a_port_has_one_handle() {
    alone(|| {
        let machine = machine(1);
        let all = [
            make(),
            make(),
            close(PORT),
            close(PORT),
            make(),
            // It would be closed with either of them, so there is no second one.
            asks(NtServiceId::CopiesHandle, [PORT]),
            put(PORT + 4, 1),
            // It ends with two ports that it has never closed, and a packet.
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let unwritten = status(NtStatus::STATUS_NOT_IMPLEMENTED);
        let says = [
            SUCCESS, SUCCESS, SUCCESS, INVALID, SUCCESS, unwritten, SUCCESS,
        ];
        assert_eq!(found.answers, says);
        let handles = [0, 1, 4].map(|nth| found.more[nth][0]);
        assert_eq!(handles, [PORT, PORT + 4, PORT]);
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

#[test]
fn packets_come_out_in_order() {
    alone(|| {
        let machine = machine(1);
        let to = |nth| ENTRIES + ENTRY * nth;
        let all = [
            make(),
            put(PORT, 1),
            put(PORT, 2),
            put(PORT, 3),
            take(PORT, to(0), 1, 0),
            // There is room for four, and it has two.
            take(PORT, to(1), 4, 0),
            take(PORT, to(5), 4, 0),
            put(PORT, 4),
            put(PORT, 5),
            // One is there, so nobody waits, however long they would.
            take(PORT, to(9), 1, FOR_EVER),
            // It ends with one that nobody has taken.
        ];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(packet(&found, 0), 1, "the first of three");
        let taken = [4, 5, 9].map(|nth: usize| found.more[nth][0]);
        assert_eq!(taken, [1, 2, 1], "how many came at once");
        assert_eq!([1, 2, 3, 9].map(|nth| packet(&found, nth)), [2, 3, 0, 4]);
        let mut says = [SUCCESS; 10];
        says[6] = TIMEOUT;
        assert_eq!(found.answers, says);
        nothing_is_left(machine);
    })
}

/// Whoever gives a wrong address hears that before anything is taken.
#[test]
fn no_packet_is_lost_for_a_bad_address() {
    alone(|| {
        let machine = machine(1);
        let end = DATA + (DATA_PAGES * carrick_arch::PAGE) as u64;
        let all = [
            make(),
            put(PORT, 1),
            take(PORT, 0, 1, 0),
            // The second of two would lie behind the program's memory.
            take(PORT, end - ENTRY, 2, 0),
            take(PORT, NOWHERE, 1, 0),
            // It can be read, and nobody can write there.
            take(PORT, CODE, 1, 0),
            // So long that it ends behind all addresses.
            take(PORT, ENTRIES, u32::MAX.into(), 0),
            // No room.
            take(PORT, ENTRIES, 0, 0),
            take(PORT, ENTRIES, 1, 0),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers[8], SUCCESS, "the packet has gone");
        assert_eq!(packet(&found, 0), 1);
        assert_eq!(found.answers[2..7], [VIOLATION; 5]);
        let wrong = status(NtStatus::STATUS_INVALID_PARAMETER);
        assert_eq!(found.answers[7], wrong);
        nothing_is_left(machine);
    })
}

#[test]
fn a_port_is_no_file_and_a_file_no_port() {
    alone(|| {
        let machine = machine(1);
        let all = [
            make(),
            Asks::write(PORT, DATA, 8, BLOCKS + 0x80),
            put(OUTPUT, 1),
            put(4, 1),
            put(0, 1),
            put(u64::MAX, 1),
            take(OUTPUT, ENTRIES, 1, 0),
            take(PORT + 4, ENTRIES, 1, 0),
            asks(NtServiceId::WaitsForOne, [PORT, 0]),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let says = [
            SUCCESS, OTHER_KIND, OTHER_KIND, OTHER_KIND, INVALID, INVALID, OTHER_KIND, INVALID,
            OTHER_KIND,
        ];
        assert_eq!(found.answers, says);
        assert_eq!(found.stdout, b"");
        nothing_is_left(machine);
    })
}

#[test]
fn a_time_limit_ends_a_wait_at_a_port() {
    alone(|| {
        let machine = machine(1);
        const TIME: Duration = Duration::from_millis(50);
        let all = [make(), take(PORT, ENTRIES, 1, TIME.as_millis() as u64)];
        let begins = Instant::now();
        let found = found(&all, run(&machine, calls(&all)));
        let took = begins.elapsed();
        assert_eq!(found.answers, [SUCCESS, TIMEOUT]);
        assert!(took >= TIME, "it didn't wait: {took:?} for {TIME:?}");
        nothing_is_left(machine);
    })
}

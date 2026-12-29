//! A completion port, as the kernel has them. What a program for Windows sees of it, `windows.rs` compares with real Windows.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_nt::{Parameters, Program};
use carrick_nt_abi::{NtServiceId, NtStatus};
use common::*;
use ours::*;
use std::time::Duration;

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

/// The program looks at the clock right before the call and right behind it, so a slow start doesn't count.
///
/// Whoever takes its CPU away between the two for as long as that can still hide a wait that didn't happen. `a_wait_at_a_port_lasts_its_time` is
/// certain: there the test moves the clock.
#[test]
fn a_time_limit_ends_a_wait_at_a_port() {
    alone(|| {
        let machine = machine(1);
        const TIME: Duration = Duration::from_millis(50);
        let time = asks(NtServiceId::TellsTime, []);
        let waits = take(PORT, ENTRIES, 1, TIME.as_millis() as u64);
        let all = [make(), time, waits, time];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers, [SUCCESS, SUCCESS, TIMEOUT, SUCCESS]);
        // In units of 100 ns.
        let [begins, ends] = [1, 3].map(|nth: usize| found.more[nth][0]);
        let took = Duration::from_nanos(100 * (ends - begins));
        assert!(took >= TIME, "it didn't wait: {took:?} for {TIME:?}");
        nothing_is_left(machine);
    })
}

// It gives a place that isn't there for each answer of a call, and its handler goes on right behind the call. The exit code has a digit for each:
// 0 if the call has failed, 1 if it's done, and 2 if there was an exception.
file!(
    bad_places_file,
    [
        50 "AddVectoredExceptionHandler",
        51 "CreateIoCompletionPort",
        52 "PostQueuedCompletionStatus",
        53 "GetQueuedCompletionStatus",
        54 "GetQueuedCompletionStatusEx",
        55 "CreateEventW",
        56 "DuplicateHandle",
        57 "ExitProcess",
    ],
    "sub rsp, 0xa8",
    "mov ecx, 1",
    "lea rdx, [rip + 29f]",
    "call qword ptr [rip + 50f]",
    "mov dword ptr [rsp + 0x60], 0",
    // A port with one packet.
    "mov rcx, -1",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 51f]",
    "mov [rsp + 0x68], rax",
    "mov rcx, rax",
    "mov edx, 7",
    "mov r8d, 8",
    "mov r9d, 9",
    "call qword ptr [rip + 52f]",
    // No place for the bytes, none for the key, and none for the count of packets.
    "xor edx, edx",
    "lea r8, [rsp + 0x70]",
    "call 21f",
    "lea rdx, [rsp + 0x78]",
    "xor r8d, r8d",
    "call 21f",
    "mov rcx, [rsp + 0x68]",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 1",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0",
    "lea rax, [rip + 54f]",
    "call 22f",
    // All places are there, so this one gets the packet.
    "lea rdx, [rsp + 0x78]",
    "lea r8, [rsp + 0x70]",
    "call 21f",
    // An event, and three copies of its handle: nobody hears of the first, and the second has a place that isn't there.
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 55f]",
    "mov [rsp + 0x68], rax",
    "xor r9d, r9d",
    "call 23f",
    "mov r9d, 8",
    "call 23f",
    "lea r9, [rsp + 0x70]",
    "call 23f",
    // The third is the second after the event's: one more digit for how many numbers lie between.
    "mov rax, [rsp + 0x70]",
    "sub rax, [rsp + 0x68]",
    "shr eax, 2",
    "mov ecx, [rsp + 0x60]",
    "shl ecx, 4",
    "or ecx, eax",
    "call qword ptr [rip + 57f]",
    "ud2",
    // One packet, without waiting: `rdx` and `r8` are there already. There is a return address on the stack.
    "21: mov rcx, [rsp + 0x70]",
    "lea r9, [rsp + 0x98]",
    "mov qword ptr [rsp + 0x28], 0",
    "lea rax, [rip + 53f]",
    "jmp 22f",
    // A copy of the event, to the place in `r9`.
    "23: mov rdx, [rsp + 0x70]",
    "mov rcx, -1",
    "mov r8, -1",
    "mov dword ptr [rsp + 0x28], 0",
    "mov dword ptr [rsp + 0x30], 0",
    "mov dword ptr [rsp + 0x38], 2",
    "lea rax, [rip + 56f]",
    // The function that `rax` names. It finds its arguments where its own caller has put them, because the return address is replaced.
    "22: pop r10",
    "mov [rsp + 0x58], r10",
    "lea r10, [rip + 24f]",
    "mov gs:[0x1480], r10",
    "mov gs:[0x1488], rsp",
    "call qword ptr [rax]",
    "24: mov ecx, [rsp + 0x60]",
    "shl ecx, 4",
    "or ecx, eax",
    "mov [rsp + 0x60], ecx",
    "jmp qword ptr [rsp + 0x58]",
    // The handler. The thread's own slots say where it goes on.
    "29: mov rdx, [rcx + 8]",
    "mov rax, gs:[0x1480]",
    "mov [rdx + 0xf8], rax",
    "mov rax, gs:[0x1488]",
    "mov [rdx + 0x98], rax",
    "mov qword ptr [rdx + 0x78], 2",
    "mov eax, -1",
    "ret",
);
/// What only `kernel32` knows: it looks at the places for its answers before it asks for something that would be lost.
#[test]
fn nothing_is_lost_for_a_place_that_isnt_there() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(bad_places_file()).expect("it can start");
        let end = run(
            &machine,
            what.launch(&Parameters::default()).expect("it can start"),
        )
        .end;
        assert_eq!(end.how, How::Exited);
        assert_eq!(
            end.code, 0x2221_1212,
            "a packet or a handle is lost: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

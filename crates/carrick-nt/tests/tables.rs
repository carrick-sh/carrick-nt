//! The tables for code that a program has written itself, as the kernel keeps them. What a program for Windows sees of them, `windows.rs` compares with real Windows.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick_nt_abi::{FunctionTable, GuestVa, NtServiceId, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const NOBODYS: NtStatus = NtStatus::STATUS_NO_MORE_ENTRIES;
const NOT_THERE: NtStatus = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
const TAKEN: NtStatus = NtStatus::STATUS_CONFLICTING_ADDRESSES;
const NONSENSE: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;

/// How many words a table has.
const WORDS: u64 = size_of::<FunctionTable>() as u64 / 8;
/// Where the answers go, behind all tables of a test.
const ANSWERS: u64 = BLOCKS + 0x400;
fn asks(service: NtServiceId, first: u64, second: u64) -> Asks {
    Asks {
        number: service.as_u32().into(),
        first: [first, second, 0, 0],
        ..Asks::default()
    }
}
/// A table out of the ones that are at [`BLOCKS`].
fn add(nth: u64) -> Asks {
    asks(NtServiceId::AddsTable, BLOCKS + nth * WORDS * 8, 0)
}
fn remove(handle: u64) -> Asks {
    asks(NtServiceId::RemovesTable, handle, 0)
}
fn find(at: u64) -> Asks {
    asks(NtServiceId::FindsTable, at, ANSWERS)
}
/// What a program has after these calls, with a table for each of these ranges at [`BLOCKS`].
fn made(ranges: &[(u64, u64)], all: &[(Asks, NtStatus, &str)]) {
    let words: Vec<u64> = (0..)
        .zip(ranges)
        .flat_map(|(nth, (from, to))| [100 + nth, nth, *from, *to])
        .collect();
    let machine = machine(1);
    let asks: Vec<_> = all.iter().map(|(asks, _, _)| *asks).collect();
    let found = found(&asks, run(&machine, calls_with(&asks, &words)));
    assert_eq!(found.end, DONE);
    for (answer, (_, status, what)) in found.answers.iter().zip(all) {
        assert_eq!(*answer, u64::from(status.as_u32()), "{what}");
    }
    nothing_is_left(machine);
}
/// Two tables with a gap, and each address finds its own one or none. Some are left as the program ends.
#[test]
fn a_table_has_its_range() {
    let ranges = [(0x1000, 0x2000), (0x3000, 0x3001)];
    alone(move || {
        made(
            &ranges,
            &[
                (find(0x1000), NOBODYS, "before there is one"),
                (add(1), OK, "the second one"),
                (add(0), OK, "the first one, which lies before it"),
                (find(0xfff), NOBODYS, "before the first one"),
                (find(0x1000), OK, "its first byte"),
                (find(0x1fff), OK, "its last byte"),
                (find(0x2000), NOBODYS, "behind the first one"),
                (find(0x3000), OK, "the only byte of the second one"),
                (find(0x3001), NOBODYS, "behind the second one"),
                (find(u64::MAX), NOBODYS, "the last address of all"),
                (remove(0x1000), OK, "the first one goes"),
                (remove(0x1000), NOT_THERE, "it goes twice"),
                (remove(0x1001), NOT_THERE, "a handle that nobody has got"),
                (find(0x1000), NOBODYS, "once it's gone"),
                (find(0x3000), OK, "the other one stays"),
            ],
        );
    })
}
#[test]
fn no_two_tables_have_the_same_address() {
    let ranges = [
        (0x1000, 0x3000),
        (0x2fff, 0x4000),
        (0x800, 0x1001),
        (0x1800, 0x1801),
        (0x800, 0x4000),
        (0x3000, 0x4000),
        (0x800, 0x1000),
        (0x1000, 0x1000),
        (0x5000, 0x4000),
        (0, 0x100),
    ];
    alone(move || {
        made(
            &ranges[..2],
            &[
                (add(0), OK, "the first one"),
                (add(1), TAKEN, "over its last byte"),
            ],
        );
        made(
            &ranges,
            &[
                (add(0), OK, "the first one"),
                (add(2), TAKEN, "over its first byte"),
                (add(3), TAKEN, "in its middle"),
                (add(4), TAKEN, "all around it"),
                (add(5), OK, "right behind it"),
                (add(6), OK, "right before it"),
                (add(7), NONSENSE, "without a byte"),
                (add(8), NONSENSE, "from the end to the beginning"),
                (add(9), NONSENSE, "its handle would be none"),
                (
                    asks(NtServiceId::AddsTable, 0x10, 0),
                    NOWHERE,
                    "a table that isn't there",
                ),
                (
                    asks(NtServiceId::FindsTable, 0x1000, 0x10),
                    NOWHERE,
                    "nowhere to put it",
                ),
                (remove(0x1000), OK, "the first one goes"),
                (add(3), OK, "there is room for a small one"),
            ],
        );
        made(
            &ranges[..1],
            &[
                (add(0), OK, "the only one"),
                (add(0), TAKEN, "the same once more"),
            ],
        )
    })
}
/// The words come back as the program has said them.
#[test]
fn a_table_comes_back_as_it_was() {
    alone(|| {
        let table = FunctionTable::new(
            GuestVa::new(0x7777_8888_9999),
            0xffff_ffff,
            (GuestVa::new(0x1000), GuestVa::new(u64::MAX)),
        );
        let words: Vec<u64> = bytes_of(&table)
            .chunks_exact(8)
            .map(|its| carrick_wire::Cursor::new(its).take().expect("a word"))
            .collect();
        let machine = machine(1);
        // The status of a program's own write says that the answer is there: its bytes go to the output.
        let all = [
            add(0),
            find(0x1000),
            Asks::write(8, ANSWERS, WORDS * 8, ANSWERS + 0x100),
        ];
        let output = run(&machine, calls_with(&all, &words));
        assert_eq!(output.stdout.bytes, bytes_of(&table), "it's another one");
        nothing_is_left(machine);
    })
}

// It adds tables of one byte each until there is no more room. If nobody ever says that, it stops at 9,000. Then it takes one back and adds one, and there has to be room for that, and for no second one. It
// ends with how many there are, or with 1 if there was no room, or with 2 if there was too much. The table is on its stack.
code!(
    fills_it,
    "sub rsp, 0x40",
    "mov qword ptr [rsp], 0",
    "mov qword ptr [rsp + 8], 0",
    "mov ebx, 1",
    "2: call 5f",
    "jnz 3f",
    "inc ebx",
    "cmp ebx, 9000",
    "jb 2b",
    "3: cmp eax, 0xc000009a",
    "jne 4f",
    "mov r10d, 1",
    "mov eax, 60",
    "syscall",
    "call 5f",
    "mov ecx, 1",
    "cmovnz ebx, ecx",
    "jnz 4f",
    "inc ebx",
    "call 5f",
    "mov ecx, 2",
    "cmovz ebx, ecx",
    "4: mov r10, -1",
    "mov edx, ebx",
    "mov eax, 1",
    "syscall",
    "ud2",
    // One more, for the byte whose address is in `rbx`.
    "5: mov [rsp + 0x18], rbx",
    "lea rcx, [rbx + 1]",
    "mov [rsp + 0x20], rcx",
    "lea r10, [rsp + 8]",
    "mov eax, 59",
    "syscall",
    "test eax, eax",
    "ret",
);
/// Its 4,096 tables are left as it ends, and the kernel has as much memory as before.
#[test]
fn tables_have_a_limit() {
    alone(|| {
        let machine = machine(2);
        let output = run(&machine, program(fills_it(), DATA, THREAD, &[]));
        assert_eq!(output.end.how, carrick::How::Exited);
        assert_ne!(output.end.code, 1, "the place of one that has gone");
        assert_eq!(output.end.code, 1 + 4096 + 1, "more than there is room for");
        nothing_is_left(machine);
    })
}

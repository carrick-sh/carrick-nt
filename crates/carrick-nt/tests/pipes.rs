//! A program's own pipes, as the kernel has them: a cancel, a suspended thread, a kill, and what is left behind. What a program for Windows sees of them,
//! `windows.rs` compares with real Windows. Which orders there are, `pipes/model.rs` in `carrick-guest-nt` goes through.
//!
//! The answers are those of real Windows in `pipe_stops.json` and `pipe_cancels.json`. Their programs can't run here: they also ask for something that
//! nobody has written.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick_arch::PAGE;
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const CANCELLED: NtStatus = NtStatus::STATUS_CANCELLED;
const NOTHING: NtStatus = NtStatus::STATUS_NOT_FOUND;
const NO_ROOM: NtStatus = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
const BROKEN: NtStatus = NtStatus::STATUS_PIPE_BROKEN;
const CLOSING: NtStatus = NtStatus::STATUS_PIPE_CLOSING;
const DENIED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
const NO_HANDLE: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
const OTHER_KIND: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
const UNWRITTEN: NtStatus = NtStatus::STATUS_NOT_IMPLEMENTED;
const LATE: NtStatus = NtStatus::STATUS_TIMEOUT;
/// The handles that a program gets, one after the other. It has three from the beginning.
const READS: u64 = 16;
const WRITES: u64 = 20;
const FIRST: u64 = 24;
const SECOND: u64 = 28;
const THIRD: u64 = 32;
/// Longer than anything here takes. Only a test that has failed waits so long.
const TOO_LONG: u64 = 20_000;

/// A thread's call is a record of so many words: what it asks, and then its answer.
const RECORD: usize = 12;
fn record(nth: u64) -> u64 {
    BLOCKS + 8 * RECORD as u64 * nth
}
/// Status blocks, bytes and registers that no test looks at. They lie behind what the program shows.
const SOMEWHERE: u64 = ROOM + PAGE as u64;
const CONTEXT: u64 = SOMEWHERE + PAGE as u64;
const BYTES: u64 = CONTEXT + PAGE as u64;
/// How long a `CONTEXT` is, and where its flags are.
const CONTEXT_LEN: usize = 1232;
const FLAGS: usize = 0x30;
const CONTROL: u32 = 0x10_0001;

// It makes the call that its record says, notes the answer behind it, and ends. Before the call it says in the last word that this comes next.
code!(
    makes_one_call,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    ".irp nr, 0, 1, 2, 3, 4",
    "mov rax, [rbx + 40 + 8 * \\nr]",
    "mov [rsp + 0x28 + 8 * \\nr], rax",
    ".endr",
    "mov r10, [rbx + 8]",
    "mov rdx, [rbx + 16]",
    "mov r8, [rbx + 24]",
    "mov r9, [rbx + 32]",
    "mov eax, [rbx]",
    "mov qword ptr [rbx + 88], 1",
    "syscall",
    "mov [rbx + 80], rax",
    "xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
    ".balign 16, 0x90",
);
// Its record has a thread, a `CONTEXT`, an address, and where the thread says that its call comes next. It suspends the thread then, and looks whether its
// next instruction is at that address. If not, the thread gets a millisecond for the one that is missing.
code!(
    stops_another_there,
    "mov rbx, rcx",
    "mov rcx, [rbx + 24]",
    "4: pause",
    "cmp qword ptr [rcx], 0",
    "je 4b",
    "2: mov r10, [rbx]",
    "mov eax, 29",
    "syscall",
    "mov r10, [rbx]",
    "mov rdx, [rbx + 8]",
    "mov eax, 31",
    "syscall",
    "mov rdx, [rbx + 8]",
    "mov rax, [rdx + 0xf8]",
    "cmp rax, [rbx + 16]",
    "je 3f",
    "mov r10, [rbx]",
    "mov eax, 30",
    "syscall",
    "mov r10d, 1",
    "mov eax, 15",
    "syscall",
    "jmp 2b",
    "3: xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
    ".balign 16, 0x90",
);
// Its record has a handle. It cancels what goes on there until there is something. Then it notes the answer.
code!(
    cancels_until_it_can,
    "mov rbx, rcx",
    "2: mov r10, [rbx]",
    "mov eax, 65",
    "syscall",
    "cmp eax, 0xc0000225",
    "je 2b",
    "mov [rbx + 80], rax",
    "xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
    ".balign 16, 0x90",
);
fn threads() -> Vec<u8> {
    [
        makes_one_call(),
        stops_another_there(),
        cancels_until_it_can(),
    ]
    .concat()
}
/// Where a thread's next instruction is while it's in its one call.
fn in_its_call() -> u64 {
    let call = makes_one_call()
        .windows(2)
        .position(|two| two == [0x0f, 0x05]);
    behind() + call.expect("it makes a call") as u64 + 2
}

fn read(len: u64, block: u64) -> Asks {
    Asks {
        number: NtServiceId::NtReadFile.as_u32().into(),
        first: [READS, 0, 0, 0],
        more: [block, BYTES + PAGE as u64, len, 0, 0],
    }
}
fn write(len: u64, block: u64) -> Asks {
    Asks::write(WRITES, BYTES, len, block)
}
fn pipe(size: u64) -> Asks {
    asks(NtServiceId::MakesPipe, [size])
}
fn cancel(handle: u64) -> Asks {
    asks(NtServiceId::CancelsCall, [handle])
}
fn close(handle: u64) -> Asks {
    asks(NtServiceId::NtClose, [handle])
}
fn wait(object: u64) -> Asks {
    asks(NtServiceId::WaitsForOne, [object, TOO_LONG])
}
fn let_go(thread: u64) -> Asks {
    asks(NtServiceId::LetsThreadGo, [thread])
}
/// A thread that makes the call in this record.
fn calls_beside(nth: u64) -> Asks {
    make([record(nth), 0])
}
fn stops(nth: u64) -> Asks {
    make_at(
        behind() + makes_one_call().len() as u64,
        [record(nth), 0],
        STEP,
    )
}
fn cancels(nth: u64) -> Asks {
    let before = makes_one_call().len() + stops_another_there().len();
    make_at(behind() + before as u64, [record(nth), 0], STEP)
}

/// What a thread is told.
enum Told {
    Call(Asks),
    /// To suspend this thread in its call. The thread has that record.
    Stops(u64, u64),
    /// To cancel what goes on at this handle.
    Cancels(u64),
}
/// These calls beside threads with these records.
fn found_beside(told: impl FnOnce() -> Vec<Told>, all: impl FnOnce() -> Vec<Asks>) -> Found {
    let code = threads();
    // The code of the program itself is always as long.
    beside(&[], &code, Vec::new);
    let mut data: Vec<u8> = Vec::new();
    for one in told() {
        let words = match one {
            Told::Call(call) => [&[call.number][..], &call.first, &call.more].concat(),
            Told::Stops(thread, nth) => {
                vec![thread, CONTEXT, in_its_call(), record(nth) + 88]
            }
            Told::Cancels(handle) => vec![handle],
        };
        let before = data.len();
        data.extend(words.iter().flat_map(bytes_of));
        data.resize(before + 8 * RECORD, 0)
    }
    let context = (CONTEXT - BLOCKS) as usize;
    data.resize(context + CONTEXT_LEN, 0);
    data[context + FLAGS..][..4].copy_from_slice(bytes_of(&CONTROL));
    let (what, all) = beside_with(&[], &code, &data, all);
    let machine = machine(2);
    let found = found(&all, run(&machine, what));
    for (nth, answer) in found.answers.iter().enumerate() {
        let is_late = *answer == u64::from(LATE.as_u32());
        assert!(!is_late, "somebody waits for ever, call {nth}")
    }
    assert_eq!(found.end, DONE);
    nothing_is_left(machine);
    found
}
/// What a thread has noted.
fn noted(found: &Found, nth: u64) -> NtStatus {
    let [_, answer] = found.block(record(nth) + 72);
    NtStatus::from_raw(u32::try_from(answer).expect("a status"))
}
/// Where the program shows how a call has gone.
fn block(nth: u64) -> u64 {
    record(8) + 16 * nth
}

/// The read has nothing, and says so.
#[test]
fn a_read_that_waits_is_cancelled() {
    alone(|| {
        let found = found_beside(
            || vec![Told::Call(read(8, block(0))), Told::Cancels(READS)],
            || {
                vec![
                    pipe(0),
                    calls_beside(0),
                    cancels(1),
                    wait(SECOND),
                    wait(FIRST),
                ]
            },
        );
        expect(
            &found,
            &[
                (OK, "a pipe"),
                (OK, "a reader"),
                (OK, "somebody who cancels"),
                (OK, "the cancel comes back"),
                (OK, "the read ends"),
            ],
        );
        assert_eq!(noted(&found, 0), CANCELLED, "the read");
        assert_eq!(noted(&found, 1), OK, "the cancel");
        assert_eq!(
            found.block(block(0)),
            [0; 2],
            "a read that failed says how it went"
        );
    })
}
/// Whoever reads after a cancelled read gets the next byte.
#[test]
fn a_cancelled_read_takes_nothing_along() {
    alone(|| {
        let found = found_beside(
            || vec![Told::Call(read(8, block(0))), Told::Cancels(READS)],
            || {
                vec![
                    pipe(0),
                    calls_beside(0),
                    cancels(1),
                    wait(SECOND),
                    wait(FIRST),
                    write(1, block(1)),
                    read(8, block(2)),
                    cancel(READS),
                    cancel(WRITES),
                ]
            },
        );
        expect(
            &found,
            &[
                (OK, "a pipe"),
                (OK, "a reader"),
                (OK, "somebody who cancels"),
                (OK, "the cancel comes back"),
                (OK, "the read ends"),
                (OK, "a byte goes in"),
                (OK, "and out"),
                (NOTHING, "nobody reads"),
                (NOTHING, "nobody writes"),
            ],
        );
        assert_eq!(
            found.block(block(2)),
            [0, 1],
            "the next read has the next byte"
        );
    })
}

/// It stands still in its read. Bytes come, and nobody else can take them. So the read is as good as done, and nobody waits for its thread.
#[test]
fn bytes_that_are_there_are_a_readers() {
    alone(|| {
        let found = found_beside(
            || {
                vec![
                    Told::Call(read(8, block(0))),
                    Told::Stops(FIRST, 0),
                    Told::Call(cancel(READS)),
                ]
            },
            || {
                vec![
                    pipe(0),
                    calls_beside(0),
                    stops(1),
                    wait(SECOND),
                    write(5, block(1)),
                    calls_beside(2),
                    wait(THIRD),
                    let_go(FIRST),
                    wait(FIRST),
                ]
            },
        );
        expect(
            &found,
            &[
                (OK, "a pipe"),
                (OK, "a reader"),
                (OK, "somebody who stops it"),
                (OK, "it stands still in its read"),
                (OK, "bytes come"),
                (OK, "somebody cancels it"),
                (OK, "the cancel waits for a read that has its bytes"),
                (OK, "it goes on"),
                (OK, "the read ends"),
            ],
        );
        assert_eq!(noted(&found, 2), NOTHING, "it's too late to cancel");
        assert_eq!(noted(&found, 0), OK, "the read");
        assert_eq!(found.block(block(0)), [0, 5], "how many bytes it has");
    })
}

/// The cancel comes first, and then bytes. The canceller is suspended too, until the end has been busy with another read.
#[test]
fn a_canceller_hears_of_its_own_call() {
    alone(|| {
        let found = found_beside(
            || {
                vec![
                    Told::Call(read(8, block(0))),
                    Told::Stops(FIRST, 0),
                    Told::Call(cancel(READS)),
                    Told::Stops(THIRD, 2),
                ]
            },
            || {
                vec![
                    pipe(0),
                    calls_beside(0),
                    stops(1),
                    wait(SECOND),
                    calls_beside(2),
                    stops(3),
                    wait(THIRD + 4),
                    write(5, block(1)),
                    let_go(FIRST),
                    wait(FIRST),
                    read(8, block(2)),
                    let_go(THIRD),
                    wait(THIRD),
                ]
            },
        );
        assert_eq!(found.answers, [0; 13]);
        assert_eq!(noted(&found, 0), CANCELLED, "the read");
        assert_eq!(
            noted(&found, 2),
            OK,
            "the cancel says something else than the read"
        );
        assert_eq!(
            found.block(block(2)),
            [0, 5],
            "the bytes are for the next read"
        );
    })
}

/// A write whose bytes are read, but for as many as there is room for, is over. It doesn't matter that its thread hasn't heard that yet.
#[test]
fn a_write_that_is_over_isnt_cancelled() {
    alone(|| {
        let found = found_beside(
            || {
                vec![
                    Told::Call(write(1000, block(0))),
                    Told::Stops(FIRST, 0),
                    Told::Call(cancel(WRITES)),
                ]
            },
            || {
                vec![
                    pipe(100),
                    calls_beside(0),
                    stops(1),
                    wait(SECOND),
                    read(900, block(1)),
                    calls_beside(2),
                    wait(THIRD),
                    let_go(FIRST),
                    wait(FIRST),
                ]
            },
        );
        assert_eq!(
            found.answers[6], 0,
            "the cancel waits for a write that is over"
        );
        assert_eq!(
            noted(&found, 2),
            NOTHING,
            "a write that is over is cancelled"
        );
        assert_eq!(noted(&found, 0), OK, "the write");
        assert_eq!(found.block(block(0)), [0, 1000], "how many it has written");
    })
}

/// Its bytes stay here, and on Windows they go. They take no room from the next write.
#[test]
fn a_cancelled_write_takes_no_room() {
    alone(|| {
        let found = found_beside(
            || {
                vec![
                    Told::Call(write(1000, block(0))),
                    Told::Cancels(WRITES),
                    Told::Call(write(100, block(1))),
                ]
            },
            || {
                vec![
                    pipe(100),
                    calls_beside(0),
                    read(1, block(2)),
                    cancels(1),
                    wait(SECOND),
                    wait(FIRST),
                    calls_beside(2),
                    wait(THIRD),
                    read(2000, block(3)),
                ]
            },
        );
        assert_eq!(noted(&found, 0), CANCELLED, "the write");
        assert_eq!(noted(&found, 1), OK, "the cancel");
        assert_eq!(found.answers[7], 0, "a write waits that is over on Windows");
        assert_eq!(noted(&found, 2), OK, "the next write");
        assert_eq!(found.block(block(3)), [0, 1099], "what is there in the end");
    })
}

/// 1 MiB is the most.
#[test]
fn a_pipe_has_a_size_or_there_is_none() {
    alone(|| {
        let sizes = [1 << 20, (1 << 20) + 1, u64::from(u32::MAX)];
        let found = found_beside(Vec::new, || sizes.map(pipe).to_vec());
        expect(
            &found,
            &[
                (OK, "1 MiB"),
                (NO_ROOM, "a byte more than 1 MiB"),
                (NO_ROOM, "as much as a size can be"),
            ],
        );
    })
}
/// Who may do what.
#[test]
fn what_a_pipe_refuses() {
    alone(|| {
        let found = found_beside(Vec::new, || {
            let read_from = |handle| Asks {
                first: [handle, 0, 0, 0],
                ..read(1, block(0))
            };
            vec![
                pipe(0),
                read_from(WRITES),
                Asks::write(READS, BYTES, 1, block(0)),
                asks(NtServiceId::MakesEvent, []),
                cancel(FIRST),
                cancel(8),
                cancel(0),
                close(READS),
                write(1, block(0)),
                write(0, block(0)),
                cancel(WRITES),
                pipe(0),
                close(SECOND),
                read(8, block(0)),
                read(0, block(0)),
            ]
        });
        expect(
            &found,
            &[
                (OK, "a pipe"),
                (DENIED, "the writing end is read"),
                (DENIED, "somebody writes to the reading end"),
                (OK, "an event"),
                (OTHER_KIND, "an event is cancelled"),
                (UNWRITTEN, "an output is cancelled"),
                (NO_HANDLE, "nothing is cancelled"),
                (OK, "nobody reads any more"),
                (CLOSING, "a write to nobody"),
                (CLOSING, "a write of nothing to nobody"),
                (NOTHING, "nobody writes"),
                (OK, "the next pipe"),
                (OK, "nobody writes any more"),
                (BROKEN, "a read from nobody"),
                (BROKEN, "a read of nothing from nobody"),
            ],
        );
        assert_eq!(found.more[0], [READS, WRITES], "its two handles");
        assert_eq!(found.more[11], [READS, SECOND], "the lowest that are free");
    })
}

// Its first word is the pipe's size. For every length from 1 to a page's, it writes pieces of that until no more fit into the size. It reads a third of
// all, fills the pipe again, and reads the rest. It ends with 77, or with 78 if a call has failed.
code!(
    fills_a_pipe,
    "mov rbx, rcx",
    "mov r15, [rbx]",
    "sub rsp, 0x68",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "lea rax, [rbx + 0x4000]",
    "mov [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "xor r14d, r14d",
    "mov r12d, 1",
    "2: mov r13d, 2",
    "3: lea rax, [r14 + r12]",
    "cmp rax, r15",
    "ja 4f",
    "mov r14, rax",
    "mov [rsp + 0x38], r12",
    "mov r10d, 20",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "test eax, eax",
    "jnz 8f",
    "jmp 3b",
    "4: mov rax, r14",
    "dec r13d",
    "jz 5f",
    "xor edx, edx",
    "mov ecx, 3",
    "div rcx",
    "5: test rax, rax",
    "jz 6f",
    "mov [rsp + 0x38], rax",
    "mov r10d, 16",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 39",
    "syscall",
    "test eax, eax",
    "jnz 8f",
    "sub r14, [rsp + 0x58]",
    "6: test r13d, r13d",
    "jnz 3b",
    "mov rax, r14",
    "test r14, r14",
    "jnz 5b",
    "inc r12",
    "cmp r12, 0x1000",
    "jbe 2b",
    "mov r10d, 77",
    "7: xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
    "8: mov r10d, 78",
    "jmp 7b",
);
/// The core's pipe has pages, and a program's size is a count of bytes. Pieces of one length may fill each page by half and a bit.
#[test]
fn a_write_that_fits_never_waits() {
    alone(|| {
        let machine = machine(2);
        for size in [1u64, 100, 4096, 5000, 8192, 12_289] {
            let (what, all) = beside_with(&[], fills_a_pipe(), bytes_of(&size), || {
                let how = asks(NtServiceId::TellsThread, [FIRST]);
                vec![pipe(size), make([BLOCKS, 0]), wait(FIRST), how]
            });
            let found = found(&all, run(&machine, what));
            assert_ne!(
                found.answers[2],
                u64::from(LATE.as_u32()),
                "a write waits that fits into {size} bytes"
            );
            assert_eq!(found.more[3][0], 77, "a call has failed, size {size}");
        }
        nothing_is_left(machine);
    })
}

/// A program ends while its threads wait for bytes, for room, for their turn, for the end of a call that they cancel, and for one whose handle they close.
#[test]
fn a_program_may_end_in_each_wait() {
    alone(|| {
        let machine = machine(4);
        let code = threads();
        beside(&[], &code, Vec::new);
        // The second pipe's ends.
        let (empty, full) = (READS, WRITES + 8);
        let read_from = |handle, nth| Asks {
            first: [handle, 0, 0, 0],
            ..read(8, block(nth))
        };
        let write_to = |handle, nth| Asks::write(handle, BYTES, 1000, block(nth));
        let calls = [
            read_from(empty, 0),
            read_from(empty, 1),
            cancel(empty),
            close(empty),
            write_to(full, 2),
            write_to(full, 3),
            cancel(full),
            close(full),
        ];
        let mut data: Vec<u8> = Vec::new();
        for call in calls {
            let words = [&[call.number][..], &call.first, &call.more, &[0; 2]].concat();
            data.extend(words.iter().flat_map(bytes_of))
        }
        for round in 0..2000 {
            let (what, all) = beside_with(&[], &code, &data, || {
                let mut all = vec![pipe(100), pipe(100)];
                all.extend((0..8).map(calls_beside));
                all
            });
            let found = found(&all, run(&machine, what));
            assert_eq!(
                (found.answers, found.end),
                (vec![0; 10], DONE),
                "round {round}"
            );
        }
        nothing_is_left(machine);
    })
}

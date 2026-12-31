//! A program's own pipes, as the kernel has them: a cancel, a suspended thread, a kill, and what is left behind. What a program for Windows sees of them,
//! `windows.rs` compares with real Windows. Which orders there are, `pipes/model.rs` in `carrick-guest-nt` goes through.
//!
//! The answers are those of real Windows in `pipe_stops.json` and `pipe_cancels.json`. Their programs can't run here: they also ask for something that
//! nobody has written.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_arch::PAGE;
use carrick_nt::{Parameters, Program};
use carrick_nt_abi::{GuestVa, NewNamedPipe, NtServiceId, NtStatus, PipeRights};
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
// Its record has a handle, and which call cancels: by a pipe's handle or by a thread's. It does that until there is something to cancel. Then it notes the answer.
code!(
    cancels_until_it_can,
    "mov rbx, rcx",
    // No record, and not only what this thread has begun.
    "2: mov r10, [rbx]",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov eax, [rbx + 8]",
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
    /// To cancel what this thread does.
    CancelsThread(u64),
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
            Told::Cancels(handle) => {
                vec![handle, NtServiceId::CancelsCall.as_u32().into()]
            }
            Told::CancelsThread(handle) => {
                vec![handle, NtServiceId::CancelsThread.as_u32().into()]
            }
        };
        let before = data.len();
        data.extend(words.iter().flat_map(bytes_of));
        data.resize(before + 8 * RECORD, 0)
    }
    let context = (CONTEXT - BLOCKS) as usize;
    data.resize(context + CONTEXT_LEN, 0);
    data[context + FLAGS..][..4].copy_from_slice(bytes_of(&CONTROL));
    data.resize((NAMES - BLOCKS) as usize, 0);
    data.extend(what_names_are_there());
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
fn flush(handle: u64) -> Asks {
    asks(NtServiceId::Flushes, [handle])
}
fn cancel_thread(handle: u64) -> Asks {
    asks(NtServiceId::CancelsThread, [handle])
}
/// Two reads, one of them of nothing, a write that has more than there is room for, and a flush. Whoever cancels asks again until there is a call.
#[test]
fn a_thread_is_cancelled_wherever_it_waits() {
    alone(|| {
        let write = Asks::write(WRITES, BLOCKS, 5 * PAGE as u64, block(0));
        for (what, bytes, call) in [
            ("a read", 0, read(8, block(0))),
            ("a read of nothing", 0, read(0, block(0))),
            ("a write", 0, write),
            ("a flush", 5, flush(WRITES)),
        ] {
            let found = found_beside(
                || vec![Told::Call(call), Told::CancelsThread(FIRST)],
                || {
                    vec![
                        pipe(4096),
                        write_by(WRITES, bytes, 1),
                        calls_beside(0),
                        cancels(1),
                        wait(SECOND),
                        wait(FIRST),
                    ]
                },
            );
            they_say(&found, &[OK; 6]);
            assert_eq!(
                [noted(&found, 0), noted(&found, 1)],
                [CANCELLED, OK],
                "{what}"
            )
        }
    })
}
/// Its thread stands still, and whoever cancels goes on at once. The read ends when the thread does.
#[test]
fn a_cancel_by_thread_waits_for_nobody() {
    alone(|| {
        let found = found_beside(
            || vec![Told::Call(read(8, block(0))), Told::Stops(FIRST, 0)],
            || {
                vec![
                    pipe(0),
                    calls_beside(0),
                    stops(1),
                    wait(SECOND),
                    cancel_thread(FIRST),
                    cancel_thread(FIRST),
                    write(1, block(1)),
                    cancel_thread(FIRST),
                    let_go(FIRST),
                    wait(FIRST),
                    // The byte is still there.
                    read(8, block(2)),
                    cancel_thread(FIRST),
                ]
            },
        );
        let mut says = [OK; 12];
        // A byte is there, so whoever looks now finds a read that ends by itself. And at last the thread has ended.
        says[7] = NOTHING;
        says[11] = NOTHING;
        they_say(&found, &says);
        assert_eq!(noted(&found, 0), CANCELLED, "the read");
        assert_eq!(found.block(block(2)), [0, 1], "the byte");
    })
}
/// Windows was asked about nothing, a closed handle, an event and the thread itself (`node_pipes.json`).
#[test]
fn what_a_cancel_by_thread_refuses() {
    alone(|| {
        const MYSELF: u64 = -2_i64 as u64;
        const EVENT: u64 = READS;
        const COPY: u64 = WRITES;
        /// `SYNCHRONIZE`.
        const TO_WAIT: u64 = 0x10_0000;
        let found = found_beside(
            || vec![Told::Call(wait(EVENT))],
            || {
                vec![
                    cancel_thread(0),
                    cancel_thread(u64::MAX),
                    cancel_thread(READS),
                    asks(NtServiceId::MakesEvent, [1, 0]),
                    cancel_thread(EVENT),
                    cancel_thread(MYSELF),
                    asks(NtServiceId::CopiesHandle, [MYSELF, 0, 1, TO_WAIT]),
                    cancel_thread(COPY),
                    calls_beside(0),
                    // It waits for an event, or will.
                    cancel_thread(FIRST),
                    asks(NtServiceId::SetsEvent, [EVENT, 1]),
                    wait(FIRST),
                    cancel_thread(FIRST),
                ]
            },
        );
        they_say(
            &found,
            &[
                NO_HANDLE, NO_HANDLE, NO_HANDLE, OK, OTHER_KIND, NOTHING, OK, DENIED, OK, NOTHING,
                OK, OK, NOTHING,
            ],
        );
        // A server waits until somebody comes, and nobody can cancel that yet.
        let found = found_beside(
            || {
                let meets = asks(NtServiceId::MeetsAtPipe, [SERVER]);
                vec![Told::Call(meets), Told::CancelsThread(COMER)]
            },
            || {
                vec![
                    makes_named(0),
                    calls_beside(0),
                    cancels(1),
                    wait(FIRST),
                    comes_to(0, both_rights()),
                    wait(COMER),
                ]
            },
        );
        they_say(&found, &[OK; 6]);
        assert_eq!([noted(&found, 0), noted(&found, 1)], [OK, UNWRITTEN]);
    })
}
/// What isn't the writing end of a pipe, and one from which nobody reads any more. If all was read before, nothing is lost.
#[test]
fn what_a_flush_says_at_once() {
    alone(|| {
        let found = found_beside(Vec::new, || {
            vec![
                pipe(0),
                flush(0),
                flush(8),
                flush(READS),
                flush(WRITES),
                asks(NtServiceId::MakesEvent, [1, 0]),
                flush(FIRST),
                close(READS),
                flush(WRITES),
                pipe(4096),
                write_by(SECOND, 5, 0),
                close(READS),
                flush(SECOND),
                close(SECOND),
                flush(SECOND),
                makes_named(0),
                flush(READS),
            ]
        });
        let no_such = NtStatus::STATUS_INVALID_DEVICE_REQUEST;
        they_say(
            &found,
            &[
                OK, NO_HANDLE, no_such, DENIED, OK, OK, OTHER_KIND, OK, OK, OK, OK, OK, BROKEN, OK,
                NO_HANDLE, OK, UNWRITTEN,
            ],
        );
    })
}
/// Whoever reads the last byte lets the flush go, and somebody who closes its handle waits for it.
#[test]
fn a_flush_is_over_when_all_is_read() {
    alone(|| {
        let found = found_beside(
            || {
                vec![
                    Told::Call(flush(WRITES)),
                    Told::Stops(FIRST, 0),
                    Told::Call(close(WRITES)),
                ]
            },
            || {
                vec![
                    pipe(4096),
                    write(5, block(0)),
                    calls_beside(0),
                    // From here on it's in its call, and stands still.
                    stops(1),
                    wait(SECOND),
                    calls_beside(2),
                    read(2, block(1)),
                    // A call that writes comes behind a flush. So nothing is there but the rest.
                    read(8, block(2)),
                    let_go(FIRST),
                    wait(FIRST),
                    wait(THIRD),
                    read(8, block(3)),
                ]
            },
        );
        let mut says = [OK; 12];
        says[11] = BROKEN;
        they_say(&found, &says);
        assert_eq!([noted(&found, 0), noted(&found, 2)], [OK; 2]);
        assert_eq!(found.block(block(2)), [0, 3], "the rest");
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

/// What a pipe with a name says of itself lies here, one after the other: how each is made, and then their letters.
const NAMES: u64 = BYTES + 2 * PAGE as u64;
const LETTERS: u64 = NAMES + 2048;
/// How large a pipe is to its server, and from it.
const TO_IT: u32 = 100;
const FROM_IT: u32 = 200;
/// `(1, 1)` is for both directions, and the first number is the one to the server.
const WAYS: [(u32, u32); 3] = [(1, 1), (1, 0), (0, 1)];
/// Each of [`WAYS`] has a letter of its own for a name, and this one has all of them.
const LONG_NAME: u64 = WAYS.len() as u64;
/// The first way once more, for reads and writes that go on after their calls.
const GOES_ON: u64 = LONG_NAME + 1;
fn what_names_are_there() -> Vec<u8> {
    let mut all = Vec::new();
    for (nth, (to, from)) in WAYS.into_iter().chain([(1, 1); 2]).enumerate() {
        let right = |does, right| if does == 1 { right } else { PipeRights::TO_ASK };
        let rights = right(to, PipeRights::TO_READ).with(right(from, PipeRights::TO_WRITE));
        let (first, units) = match nth as u64 {
            LONG_NAME => (0, LONG_NAME),
            GOES_ON => (0, 1),
            its => (its, 1),
        };
        let new = NewNamedPipe {
            name: GuestVa::new(LETTERS + 2 * first),
            units,
            rights,
            goes_on: (nth as u64 == GOES_ON).into(),
            is_first: 1,
            most: 0,
            patience: 50,
            to_server: TO_IT,
            from_server: FROM_IT,
            unused: 0,
        };
        all.extend(bytes_of(&new))
    }
    all.resize((LETTERS - NAMES) as usize, 0);
    all.extend((0..WAYS.len()).flat_map(|nth| [b'a' + nth as u8, 0]));
    all
}
/// A server for this one of [`WAYS`].
fn makes_named(way: u64) -> Asks {
    let at = NAMES + size_of::<NewNamedPipe>() as u64 * way;
    asks(NtServiceId::MakesNamedPipe, [at])
}
/// Somebody comes to it.
fn comes_to(way: u64, rights: PipeRights) -> Asks {
    let name = LETTERS + 2 * way;
    asks(
        NtServiceId::OpensNamedPipe,
        [name, 1, rights.as_u32().into(), 0],
    )
}
fn both_rights() -> PipeRights {
    PipeRights::TO_READ.with(PipeRights::TO_WRITE)
}
fn read_by(handle: u64, len: u64, nth: u64) -> Asks {
    Asks {
        first: [handle, 0, 0, 0],
        ..read(len, block(nth))
    }
}
fn write_by(handle: u64, len: u64, nth: u64) -> Asks {
    Asks::write(handle, BYTES, len, block(nth))
}
fn looks_into(handle: u64) -> Asks {
    asks(NtServiceId::LooksIntoPipe, [handle])
}
/// `FilePipeLocalInformation`, where [`block`] has these.
fn tells_how(handle: u64, nth: u64) -> Asks {
    Asks {
        more: [24, 0, 0, 0, 0],
        ..asks(NtServiceId::TellsFile, [handle, SOMEWHERE, block(nth), 40])
    }
}
/// The room of its reads and the bytes there, the room of its writes and what is left of it, the state, and which side it is.
fn told_how(found: &Found, nth: u64) -> [u32; 6] {
    let [[_, _], [in_, out], [ends, _]] = [0, 1, 2].map(|more| found.block(block(nth + more)));
    let halves = |word: u64| [word as u32, (word >> 32) as u32];
    let ([in_room, there], [out_room, left], [state, end]) =
        (halves(in_), halves(out), halves(ends));
    [in_room, there, out_room, left, state, end]
}
/// The server is 16, and whoever comes 20: [`READS`] and [`WRITES`].
const SERVER: u64 = READS;
const COMER: u64 = WRITES;

/// Bytes go both ways, and each side sees what is there and how much room is left.
#[test]
fn both_sides_read_and_write() {
    alone(|| {
        let found = found_beside(Vec::new, || {
            vec![
                makes_named(0),
                comes_to(0, both_rights()),
                write_by(SERVER, 5, 0),
                looks_into(COMER),
                looks_into(SERVER),
                tells_how(SERVER, 10),
                tells_how(COMER, 13),
                read_by(COMER, 2, 1),
                tells_how(SERVER, 16),
                write_by(COMER, 7, 2),
                read_by(SERVER, 100, 3),
                read_by(COMER, 100, 4),
                looks_into(COMER),
            ]
        });
        assert_eq!(found.answers, [0; 13], "a call has failed");
        assert_eq!([found.more[0], found.more[1]], [[SERVER, 0], [COMER, 0]]);
        assert_eq!(found.more[3][0], 5, "whoever has come can read them");
        assert_eq!(found.more[4][0], 0, "the server hears itself");
        let how = [10, 13, 16].map(|nth| told_how(&found, nth));
        assert_eq!(
            how,
            [
                [TO_IT, 0, FROM_IT, FROM_IT - 5, 3, 1],
                [FROM_IT, 5, TO_IT, TO_IT, 3, 0],
                [TO_IT, 0, FROM_IT, FROM_IT - 3, 3, 1],
            ],
            "what each side says of the pipe"
        );
        let read = [1, 3, 4].map(|nth| found.block(block(nth)));
        assert_eq!(read, [[0, 2], [0, 7], [0, 3]], "the wrong bytes came");
        assert_eq!(found.more[12][0], 0, "something is left");
    })
}
/// Before anybody has come there is only one program, and a name is cut if there is no room for all of it.
#[test]
fn a_side_tells_its_program_and_its_name() {
    alone(|| {
        let called = |room| Asks {
            more: [9, 0, 0, 0, 0],
            ..asks(NtServiceId::TellsFile, [SERVER, block(20), block(0), room])
        };
        let tell = asks(NtServiceId::TellsPipe, [SERVER]);
        let some = found_beside(Vec::new, || vec![makes_named(LONG_NAME), tell, called(8)]);
        let all = found_beside(Vec::new, || vec![makes_named(LONG_NAME), called(100)]);
        let [comer, server] = some.more[1];
        assert!(comer == 0 && server != 0, "who has come, and who made it");
        let cut = u64::from(NtStatus::STATUS_BUFFER_OVERFLOW.as_u32());
        assert_eq!(some.answers, [0, 0, cut], "some of the name is missing");
        // How many bytes it has, and then a backslash and its letters.
        let begins = 8 | u64::from(b'\\') << 32 | u64::from(b'a') << 48;
        let ends = u64::from(b'b') | u64::from(b'c') << 16;
        assert_eq!(some.block(block(0)), [begins, 0]);
        assert_eq!(all.answers, [0; 2]);
        assert_eq!(all.block(block(0)), [begins, ends]);
    })
}
/// One thread waits in a read or a write of a side, and another ends that by the same handle.
#[test]
fn a_side_that_waits_is_cancelled() {
    alone(|| {
        for call in [
            read_by(SERVER, 8, 0),
            write_by(SERVER, 1000, 0),
            read_by(COMER, 8, 0),
            write_by(COMER, 1000, 0),
        ] {
            let [handle, ..] = call.first;
            let found = found_beside(
                || vec![Told::Call(call), Told::Cancels(handle)],
                || {
                    vec![
                        makes_named(0),
                        comes_to(0, both_rights()),
                        calls_beside(0),
                        cancels(1),
                        wait(SECOND),
                        wait(FIRST),
                        cancel(handle),
                    ]
                },
            );
            assert_eq!(noted(&found, 0), CANCELLED, "the call");
            assert_eq!(noted(&found, 1), OK, "the cancel");
            assert_eq!(
                found.answers[6],
                u64::from(NOTHING.as_u32()),
                "nobody waits"
            );
        }
    })
}
/// A thread stands still in its read, and another one cancels that and stands still too. Then the read ends, and the server's only handle goes. Whoever has come
/// hears of it at once, although the cancel still has to come back.
#[test]
fn a_cancel_that_waits_keeps_no_side() {
    alone(|| {
        const FOURTH: u64 = THIRD + 4;
        let found = found_beside(
            || {
                vec![
                    Told::Call(read_by(SERVER, 8, 0)),
                    Told::Stops(FIRST, 0),
                    Told::Call(cancel(SERVER)),
                    Told::Stops(THIRD, 2),
                ]
            },
            || {
                vec![
                    makes_named(0),
                    comes_to(0, both_rights()),
                    calls_beside(0),
                    stops(1),
                    wait(SECOND),
                    calls_beside(2),
                    // It ends when the cancel is in its call. Its way back begins only when the read has ended.
                    stops(3),
                    wait(FOURTH),
                    let_go(FIRST),
                    wait(FIRST),
                    close(SERVER),
                    looks_into(COMER),
                    let_go(THIRD),
                    wait(THIRD),
                ]
            },
        );
        let (noted_read, noted_cancel) = (noted(&found, 0), noted(&found, 2));
        assert_eq!([noted_read, noted_cancel], [CANCELLED, OK]);
        let mut expected = [0; 14];
        expected[11] = u64::from(BROKEN.as_u32());
        assert_eq!(
            found.answers, expected,
            "the other side doesn't hear that the server has gone"
        );
    })
}
/// The other side goes while a thread waits. What it hears is what a pipe without a name says.
#[test]
fn a_side_that_waits_hears_that_the_other_goes() {
    alone(|| {
        for (call, other) in [
            (read_by(SERVER, 8, 0), COMER),
            (write_by(SERVER, 1000, 0), COMER),
            (read_by(COMER, 8, 0), SERVER),
            (write_by(COMER, 1000, 0), SERVER),
        ] {
            let found = found_beside(
                || vec![Told::Call(call), Told::Stops(FIRST, 0)],
                || {
                    vec![
                        makes_named(0),
                        comes_to(0, both_rights()),
                        calls_beside(0),
                        // This one ends when the other is in its call.
                        stops(1),
                        wait(SECOND),
                        let_go(FIRST),
                        close(other),
                        wait(FIRST),
                    ]
                },
            );
            assert_eq!(found.answers, [0; 8], "a call has failed");
            assert_eq!(noted(&found, 0), BROKEN);
        }
    })
}
/// The server waits for somebody, and they come. Or its handle goes.
#[test]
fn a_server_waits_by_its_handle() {
    alone(|| {
        for (then, says) in [
            (comes_to(0, both_rights()), OK),
            (close(SERVER), NtStatus::STATUS_PIPE_BROKEN),
        ] {
            let found = found_beside(
                || {
                    vec![
                        Told::Call(asks(NtServiceId::MeetsAtPipe, [SERVER])),
                        Told::Stops(WRITES, 0),
                    ]
                },
                || {
                    vec![
                        makes_named(0),
                        calls_beside(0),
                        // This one ends when the server is in its call. It never misses that.
                        stops(1),
                        wait(FIRST),
                        let_go(WRITES),
                        then,
                        wait(WRITES),
                    ]
                },
            );
            assert_eq!(noted(&found, 0), says);
            assert_eq!(found.answers[5], 0, "what ends it");
        }
    })
}
/// Who may do what.
#[test]
fn what_a_named_pipe_refuses() {
    alone(|| {
        let meet = |handle| asks(NtServiceId::MeetsAtPipe, [handle]);
        let tell = |handle| asks(NtServiceId::TellsPipe, [handle]);
        let open = |name, units, rights: PipeRights| {
            asks(
                NtServiceId::OpensNamedPipe,
                [name, units, rights.as_u32().into(), 0],
            )
        };
        let found = found_beside(Vec::new, || {
            vec![
                asks(NtServiceId::MakesNamedPipe, [0x5000_0000]),
                comes_to(1, both_rights()),
                // It only reads.
                makes_named(1),
                read_by(SERVER, 8, 0),
                write_by(SERVER, 8, 0),
                looks_into(SERVER),
                cancel(SERVER),
                comes_to(1, both_rights()),
                comes_to(1, PipeRights::TO_ASK),
                open(LETTERS + 2, 1000, both_rights()),
                open(0x5000_0000, 1, both_rights()),
                comes_to(1, PipeRights::TO_WRITE),
                comes_to(1, PipeRights::TO_WRITE),
                read_by(COMER, 8, 0),
                looks_into(COMER),
                meet(SERVER),
                meet(COMER),
                meet(8),
                tell(8),
                tell(0),
                makes_named(1),
            ]
        });
        const LISTENS: NtStatus = NtStatus::STATUS_PIPE_LISTENING;
        const NOBODY: NtStatus = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
        const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        expect(
            &found,
            &[
                (NOWHERE, "it's made of nothing"),
                (NOBODY, "nobody has the name"),
                (OK, "a server that only reads"),
                (LISTENS, "it reads before anybody has come"),
                (DENIED, "it writes"),
                (
                    NtStatus::STATUS_INVALID_PIPE_STATE,
                    "it looks before anybody has come",
                ),
                (UNWRITTEN, "somebody may wait at its door"),
                (DENIED, "somebody comes who wants to read too"),
                (UNWRITTEN, "somebody comes who does neither"),
                (NtStatus::STATUS_NAME_TOO_LONG, "a name that is too long"),
                (NOWHERE, "a name that isn't there"),
                (OK, "somebody comes who writes"),
                (NtStatus::STATUS_PIPE_NOT_AVAILABLE, "a second one"),
                (DENIED, "whoever only writes reads"),
                (DENIED, "whoever only writes looks"),
                (
                    NtStatus::STATUS_PIPE_CONNECTED,
                    "the server waits, and somebody is there",
                ),
                (UNWRITTEN, "whoever has come waits"),
                (OTHER_KIND, "an output waits for somebody"),
                (OTHER_KIND, "an output says who has come"),
                (NO_HANDLE, "nothing says who has come"),
                (DENIED, "it must be the first, and isn't"),
            ],
        );
    })
}

/// The calls, one after the other.
fn they_say(found: &Found, all: &[NtStatus]) {
    let says = |answer: &u64| NtStatus::from_raw(u32::try_from(*answer).expect("a status"));
    let answers: Vec<_> = found.answers.iter().map(says).collect();
    assert_eq!(answers, all, "what the calls say")
}
/// An event, or 0, and what comes with a packet, or 0.
fn on(event: u64, context: u64, call: Asks) -> Asks {
    let [handle, ..] = call.first;
    Asks {
        first: [handle, event, 0, context],
        ..call
    }
}
/// A server and somebody who has come, both for operations that go on.
fn both_go_on() -> [Asks; 2] {
    let rights = both_rights().as_u32().into();
    let comes = asks(NtServiceId::OpensNamedPipe, [LETTERS, 1, rights, 1]);
    [makes_named(GOES_ON), comes]
}
const GOES_ON_STILL: NtStatus = NtStatus::STATUS_PENDING;
/// A call that waits counts the bytes that an operation has read or written beside it. Otherwise the second write here would wait for ever.
#[test]
fn an_operation_counts_for_calls_that_wait() {
    alone(|| {
        let len = u64::from(TO_IT);
        // If one of these waited for ever, only its thread would.
        let writes = || {
            vec![
                Told::Call(write_by(COMER, len, 2)),
                Told::Call(write_by(COMER, 5, 5)),
            ]
        };
        let found = found_beside(writes, || {
            let [makes, comes] = both_go_on();
            vec![
                makes,
                comes,
                asks(NtServiceId::MakesEvent, [1, 0]),
                write_by(COMER, len, 0),
                on(0, 1, read_by(SERVER, len, 1)),
                calls_beside(0),
                wait(FIRST + 4),
                on(0, 1, read_by(SERVER, len, 3)),
                on(FIRST, 1, read_by(SERVER, len, 4)),
                calls_beside(1),
                wait(FIRST + 8),
                wait(FIRST),
                on(0, 1, write_by(COMER, len, 6)),
                read_by(SERVER, len, 7),
            ]
        });
        let [ok, still] = [OK, GOES_ON_STILL];
        let mut says = [ok; 14];
        says[8] = still;
        they_say(&found, &says);
        assert_eq!([noted(&found, 0), noted(&found, 1)], [ok; 2], "the writes");
        let all = u64::from(TO_IT);
        let read = [1, 3, 4, 7].map(|nth| found.block(block(nth)));
        assert_eq!(read, [[0, all], [0, all], [0, 5], [0, all]], "so many came");
    })
}
/// A write that has more bytes than all the room goes on, and it's over once a reader has made enough. If it's cancelled before, what is in stays there.
#[test]
fn a_write_without_room_goes_on() {
    alone(|| {
        /// A pipe of a hundred bytes has three pages.
        const ROOM_OF_ALL: u64 = 3 * PAGE as u64;
        const LEN: u64 = 5 * PAGE as u64;
        let found = found_beside(Vec::new, || {
            let [makes, comes] = both_go_on();
            let write = |nth| on(FIRST, 1, Asks::write(COMER, BLOCKS, LEN, block(nth)));
            let mut all = vec![
                makes,
                comes,
                asks(NtServiceId::MakesEvent, [1, 0]),
                write(0),
                asks(NtServiceId::CancelsCall, [COMER, block(0), 0]),
                wait(FIRST),
                looks_into(SERVER),
                write(1),
            ];
            // Whole pages go in, and whole pages come out.
            let pages = (ROOM_OF_ALL + LEN) / PAGE as u64;
            all.extend((0..pages).map(|_| read_by(SERVER, PAGE as u64, 2)));
            all.push(wait(FIRST));
            all.push(looks_into(SERVER));
            all
        });
        let mut says = vec![OK; found.answers.len()];
        says[3] = GOES_ON_STILL;
        says[7] = GOES_ON_STILL;
        they_say(&found, &says);
        let cancelled = u64::from(CANCELLED.as_u32());
        assert_eq!(found.block(block(0)), [cancelled, 0], "it's cancelled");
        assert_eq!(found.more[6][0], ROOM_OF_ALL, "so much is in");
        assert_eq!(found.block(block(1)), [0, LEN], "it has room now");
        assert_eq!(found.more[found.more.len() - 1][0], 0, "something is left");
    })
}
/// What an operation needs, and what a port and a mode refuse. Of `NtReadFile`'s questions, Windows was asked through `ReadFile` only.
#[test]
fn what_an_operation_refuses() {
    alone(|| {
        const NOWHERE: u64 = 0x5000_0000;
        const WRONG: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        let bind = |handle, port| asks(NtServiceId::BindsToPort, [handle, port, 7]);
        let modes = |handle, modes| asks(NtServiceId::SetsModes, [handle, modes]);
        let cancels = |record, mine| asks(NtServiceId::CancelsCall, [SERVER, record, mine]);
        let read = || read_by(SERVER, 8, 0);
        let no_block = Asks {
            more: [NOWHERE, BYTES, 8, 0, 0],
            ..read()
        };
        let nowhere = Asks {
            more: [block(0), NOWHERE, 8, 0, 0],
            ..read()
        };
        let mut routine = on(0, 1, read());
        routine.first[2] = CODE;
        let found = found_beside(Vec::new, || {
            let [makes, comes] = both_go_on();
            vec![
                makes,
                comes,
                asks(NtServiceId::MakesPort, []),
                bind(SERVER, FIRST),
                bind(SERVER, FIRST),
                bind(SERVER, COMER),
                bind(FIRST, FIRST),
                modes(SERVER, 3),
                modes(SERVER, 4),
                modes(SERVER, 256),
                modes(FIRST, 1),
                on(8, 1, read()),
                on(400, 1, read()),
                on(FIRST, 1, read()),
                on(0, 1, no_block),
                on(0, 1, nowhere),
                routine,
                // None of these has begun.
                cancels(0, 1),
                cancels(block(0), 0),
                on(0, 1, read()),
                cancels(block(1), 0),
                cancels(block(0), 0),
            ]
        });
        let bad = NtStatus::STATUS_ACCESS_VIOLATION;
        they_say(
            &found,
            &[
                OK,
                OK,
                OK,
                OK,
                WRONG,
                OTHER_KIND,
                OTHER_KIND,
                OK,
                WRONG,
                WRONG,
                OTHER_KIND,
                OTHER_KIND,
                NO_HANDLE,
                OTHER_KIND,
                bad,
                bad,
                UNWRITTEN,
                OK,
                NOTHING,
                GOES_ON_STILL,
                NOTHING,
                OK,
            ],
        );
        // Whoever has come by a handle for calls that wait hears that nobody has written it.
        let found = found_beside(Vec::new, || {
            vec![
                makes_named(0),
                asks(NtServiceId::MeetsAtPipe, [SERVER, block(0), 0, 1]),
                comes_to(0, both_rights()),
                on(0, 1, read()),
                on(0, 1, write_by(COMER, 8, 0)),
            ]
        });
        they_say(&found, &[OK, UNWRITTEN, OK, UNWRITTEN, UNWRITTEN]);
    })
}

// A program whose first thread reads and waits for the end, with an event that somebody else has set. The second one writes once the first has taken
// that away: until then it sets the event again. So nothing here hangs on who is faster.
file!(
    waits_on_file,
    [
        50 "CreateNamedPipeW", 51 "CreateFileW", 52 "CreateEventW", 53 "ReadFile", 54 "SetEvent", 55 "CreateThread",
        56 "GetOverlappedResult", 57 "WaitForSingleObject", 58 "WriteFile", 59 "Sleep", 61 "ExitProcess"
    ],
    "sub rsp, 0xc8",
    // The server, the client, the event, two counts, the record, and the bytes.
    "lea rbx, [rsp + 0x60]",
    "lea rcx, [rip + 9f]",
    "mov edx, 0x40000003",
    "xor r8d, r8d",
    "mov r9d, 1",
    "mov qword ptr [rsp + 32], 4096",
    "mov qword ptr [rsp + 40], 4096",
    "mov qword ptr [rsp + 48], 0",
    "mov qword ptr [rsp + 56], 0",
    "call [rip + 50f]",
    "mov [rbx], rax",
    "lea rcx, [rip + 9f]",
    "mov edx, 0xc0000000",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 32], 3",
    "mov qword ptr [rsp + 40], 0",
    "mov qword ptr [rsp + 48], 0",
    "call [rip + 51f]",
    "mov [rbx + 8], rax",
    // First an event that goes with the first wait, then one that stays.
    "xor esi, esi",
    "xor edi, edi",
    "2: xor ecx, ecx",
    "mov edx, esi",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call [rip + 52f]",
    "mov [rbx + 16], rax",
    "mov qword ptr [rbx + 24], 0",
    // A place in a file, which says nothing at a pipe. Go counts it up all the same.
    "mov [rbx + 48], rsi",
    "mov [rbx + 56], rax",
    "mov rcx, [rbx]",
    "lea rdx, [rbx + 64]",
    "mov r8d, 5",
    "xor r9d, r9d",
    "lea rax, [rbx + 32]",
    "mov [rsp + 32], rax",
    "call [rip + 53f]",
    // It goes on: 0.
    "shl edi, 4",
    "or edi, eax",
    "mov rcx, [rbx + 16]",
    "call [rip + 54f]",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 5f]",
    "mov r9, rbx",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "call [rip + 55f]",
    "mov rcx, [rbx]",
    "lea rdx, [rbx + 32]",
    "lea r8, [rbx + 24]",
    "mov r9d, 1",
    "call [rip + 56f]",
    "shl edi, 4",
    "or edi, eax",
    "shl edi, 4",
    "or edi, [rbx + 24]",
    "inc esi",
    "cmp esi, 2",
    "jne 2b",
    // The one that stays is still set: 0.
    "mov rcx, [rbx + 16]",
    "xor edx, edx",
    "call [rip + 57f]",
    "shl edi, 4",
    "or edi, eax",
    "mov ecx, edi",
    "call [rip + 61f]",
    "ud2",
    // The second thread.
    "5: push rbx",
    "sub rsp, 48",
    "mov rbx, rcx",
    "6: mov rcx, [rbx + 16]",
    "xor edx, edx",
    "call [rip + 57f]",
    "cmp eax, 0x102",
    "je 7f",
    "mov rcx, [rbx + 16]",
    "call [rip + 54f]",
    "mov ecx, 1",
    "call [rip + 59f]",
    "jmp 6b",
    "7: mov rcx, [rbx + 8]",
    "lea rdx, [rbx + 72]",
    "mov r8d, 5",
    "lea r9, [rbx + 28]",
    "mov qword ptr [rsp + 32], 0",
    "call [rip + 58f]",
    "xor eax, eax",
    "add rsp, 48",
    "pop rbx",
    "ret",
    ".balign 2",
    r"9: .word '\\', '\\', '.', '\\', 'p', 'i', 'p', 'e', '\\', 'a', 0",
);
/// "The function does not return until the operation has been completed" (Microsoft's page of `GetOverlappedResult`). An operation's status is there before
/// its event is set, so a program can begin the next one with the same event in between, and that one hears the end of the first.
#[test]
fn a_wait_for_an_end_outlasts_a_set_event() {
    alone(|| {
        for cpus in [1, 2] {
            let machine = machine(cpus);
            let what = Program::new(waits_on_file()).expect("it can start");
            let what = what.launch(&Parameters::default()).expect("it can start");
            let end = run(&machine, what).end;
            assert_eq!(end.how, How::Exited);
            assert_eq!(
                end.code, 0x015_0150,
                "goes on, is over with 5 bytes, twice, and the event is set: {:#x}",
                end.code
            );
            nothing_is_left(machine);
        }
    })
}

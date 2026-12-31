//! Threads of one program, as the kernel has them. What a program for Windows sees of them, `windows.rs` compares with real Windows. One small
//! program goes through our libraries here, for a kind of event that no recorded program has yet.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How};
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_nt::{Parameters, Program};
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const TIME_OVER: NtStatus = NtStatus::STATUS_TIMEOUT;
const RUNS: NtStatus = NtStatus::STATUS_PENDING;
const FOR_EVER: u64 = u32::MAX as u64;
const MYSELF: u64 = u64::MAX - 1;
/// The first handle that a program gets here. It has three from the beginning.
const FIRST: u64 = 16;

/// The upper half of a time means nothing.
fn wait(object: u64, milliseconds: u64) -> Asks {
    let time = 0xdead_beef_0000_0000 | milliseconds;
    asks(NtServiceId::WaitsForOne, [object, time])
}
fn tell(thread: u64) -> Asks {
    asks(NtServiceId::TellsThread, [thread])
}
fn close(handle: u64) -> Asks {
    asks(NtServiceId::NtClose, [handle])
}
fn sleep(milliseconds: u64) -> Asks {
    asks(NtServiceId::Sleeps, [milliseconds])
}
/// Something that isn't 0 is at this address from now on: how many bytes were written, in a block that begins a word before.
fn write_a_word(at: u64) -> Asks {
    Asks::write(8, DATA, 1, at - 8)
}
// It waits until there is something at the address that it got, and ends with the other word.
code!(
    waits_for_a_word,
    "mov rbx, rcx",
    "mov rsi, rdx",
    "2: cmp qword ptr [rbx], 0",
    "jne 3f",
    "mov r10d, 1",
    "mov eax, 15",
    "syscall",
    "jmp 2b",
    "3: mov r10, rsi",
    "mov rdx, rsi",
    "mov eax, 12",
    "syscall",
    "ud2",
);
#[test]
fn a_thread_comes_and_goes() {
    alone(|| {
        let code = 0xffff_0007;
        let (what, all) = beside(&[], waits_for_a_word(), || {
            vec![
                make([BLOCKS + 8, 0xdead_beef_0000_0000 | code]),
                tell(FIRST),
                wait(FIRST, 0),
                wait(FIRST, 20),
                write_a_word(BLOCKS + 8),
                wait(FIRST, FOR_EVER),
                wait(FIRST, 0),
                wait(FIRST, 1),
                tell(FIRST),
                close(FIRST),
                wait(FIRST, 0),
                close(FIRST),
            ]
        });
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it doesn't come"),
                (OK, "nobody knows it"),
                (TIME_OVER, "one that runs has ended"),
                (TIME_OVER, "one that runs has ended"),
                (OK, "a word"),
                (OK, "it has ended"),
                (OK, "a look at one that has ended"),
                (OK, "a wait for one that has ended"),
                (OK, "nobody knows it any more"),
                (OK, "its handle"),
                (NtStatus::STATUS_INVALID_HANDLE, "a closed handle"),
                (NtStatus::STATUS_INVALID_HANDLE, "a closed handle"),
            ],
        );
        let [handle, number] = found.more[0];
        assert_eq!(handle, FIRST);
        assert!(number != 0 && number % 4 == 0, "a number that isn't one");
        assert_eq!(found.more[1], [RUNS.as_u32().into(), number]);
        assert_eq!(
            found.more[8],
            [code, number],
            "it ended with something else"
        );
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}
/// Nobody asks for its code here: if a thread seems to have ended with its program, whoever asks for that waits for the program's end.
#[test]
fn a_thread_that_runs_has_not_ended() {
    alone(|| {
        let (what, all) = beside(&[], waits_for_a_word(), || {
            vec![
                make([BLOCKS + 8, 0]),
                wait(FIRST, 0),
                wait(FIRST, 20),
                write_a_word(BLOCKS + 8),
                wait(FIRST, FOR_EVER),
            ]
        });
        let machine = machine(2);
        expect(
            &found(&all, run(&machine, what)),
            &[
                (OK, "it doesn't come"),
                (TIME_OVER, "a look at one that runs"),
                (TIME_OVER, "a wait for one that runs"),
                (OK, "a word"),
                (OK, "it has ended"),
            ],
        );
        nothing_is_left(machine);
    })
}
/// `small_answers.exe` has waited for a handle with each of these bits, and closed one with both.
#[test]
fn the_lowest_bits_of_a_handle_say_nothing() {
    alone(|| {
        let (what, all) = beside(&[], waits_for_a_word(), || {
            vec![
                make([BLOCKS + 8, 0]),
                write_a_word(BLOCKS + 8),
                wait(FIRST, FOR_EVER),
                wait(FIRST + 1, 0),
                wait(FIRST + 2, 0),
                wait(FIRST + 3, 0),
                close(FIRST + 3),
                wait(FIRST, 0),
                // Null has these two bits as well.
                wait(3, 0),
            ]
        });
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it doesn't come"),
                (OK, "a word"),
                (OK, "it has ended"),
                (OK, "a wait with the lowest bit"),
                (OK, "a wait with the second bit"),
                (OK, "a wait with both"),
                (OK, "closing it with both"),
                (NtStatus::STATUS_INVALID_HANDLE, "a closed handle"),
                (NtStatus::STATUS_INVALID_HANDLE, "null with both"),
            ],
        );
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

// It makes the vector state and the way of computing something that no thread begins with.
code!(
    computes_in_its_own_way,
    "pcmpeqd xmm0, xmm0",
    "movdqa xmm6, xmm0",
    "vinsertf128 ymm7, ymm0, xmm0, 1",
    "push 0x9fc0",
    "ldmxcsr [rsp]",
    "mov dword ptr [rsp], 0x0c7f",
    "fldcw [rsp]",
    "pop rax",
    "fld1",
);
// It notes at its first address all that it began with, and ends.
code!(
    notes_how_it_began,
    "mov [rcx], rax",
    "mov [rcx + 8], rbx",
    "mov [rcx + 16], rcx",
    "mov [rcx + 24], rdx",
    "mov [rcx + 32], rsi",
    "mov [rcx + 40], rdi",
    "mov [rcx + 48], rbp",
    "mov [rcx + 56], rsp",
    "mov [rcx + 64], r8",
    "mov [rcx + 72], r9",
    "mov [rcx + 80], r10",
    "mov [rcx + 88], r11",
    "mov [rcx + 96], r12",
    "mov [rcx + 104], r13",
    "mov [rcx + 112], r14",
    "mov [rcx + 120], r15",
    // Whether its thread pointer has its block.
    "mov dword ptr [r9], 0x1234",
    "mov rax, gs:[0]",
    "mov [rcx + 128], rax",
    // The word above its stack pointer: nobody to return to.
    "mov rax, [rsp]",
    "mov [rcx + 136], rax",
    "vextractf128 [rcx + 144], ymm7, 1",
    "fxsave64 [rcx + 256]",
    "xor r10d, r10d",
    "mov eax, 12",
    "syscall",
    "ud2",
);
#[test]
fn a_thread_begins_with_its_own_registers() {
    alone(|| {
        const MINE: u64 = 0x1234_5678_9abc_def0;
        let stack = 3 * STEP;
        let (what, all) = beside(computes_in_its_own_way(), notes_how_it_began(), || {
            let behind = behind();
            vec![
                make_at(behind, [BLOCKS, MINE], stack),
                wait(FIRST, FOR_EVER),
            ]
        });
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(&found, &[(OK, "it comes"), (OK, "it ends")]);
        let noted = &found.room[found.room.len() / 2..];
        let word = |nth: usize| word(&noted[nth * 8..]);
        let [rsp, number, block, lowest] = [7, 8, 9, 10].map(word);
        assert_eq!([word(2), word(3)], [BLOCKS, MINE], "what its maker told it");
        assert_eq!(number, found.more[0][1]);
        assert_eq!(block - lowest, stack, "how long its stack is");
        assert_eq!(lowest % STEP, 0);
        assert_eq!(rsp, block - 40, "as after a call");
        assert_eq!([word(16), word(17)], [0x1234, 0]);
        let others = [0, 1, 4, 5, 6, 11, 12, 13, 14, 15].map(word);
        assert_eq!(others, [0; 10], "something of its maker's");
        assert_eq!([word(18), word(19)], [0; 2], "something of its maker's");
        let float = &noted[256..];
        assert_eq!(float[..2], *bytes_of(&0x027fu16), "the x87 control word");
        assert_eq!(float[4], 0, "x87 has a value already");
        assert_eq!(float[24..28], *bytes_of(&0x1f80u32), "mxcsr");
        assert!(float[160..416].iter().all(|byte| *byte == 0));
        nothing_is_left(machine);
    })
}

// It waits for its first word, which is a thread's handle, and ends with the second.
code!(
    ends_after_another,
    "mov rbx, rdx",
    "mov r10, rcx",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "mov r10, rbx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
fn ends(code: u64) -> Asks {
    asks(NtServiceId::EndsThread, [code])
}
/// A handle of the same thing.
fn copy(handle: u64) -> Asks {
    asks(NtServiceId::CopiesHandle, [handle])
}
/// The program ends with the code of the thread that ends last: its only one, one that another thread has outlived, and one that ends after another.
///
/// `last_one.exe` asks Windows how many threads there are, and nobody has written that here. So this makes the same three ends by itself, and compares
/// with what Windows recorded.
#[test]
fn a_program_has_the_code_of_its_last_thread() {
    let recorded = |name: &str| {
        let file = root().join("tests/oracle/receipts").join(name);
        let its = OracleReceipt::from_file(file.with_extension("json"));
        its.expect("what Windows did").execution.exit_code
    };
    alone(move || {
        let machine = machine(1);
        let says = |thread: &[u8], all: fn() -> Vec<Asks>, or: &str, name: &str| {
            let (what, _) = beside(&[], thread, all);
            let is = run(&machine, what).end;
            let code = u32::try_from(recorded(name)).expect("a small one");
            let how = How::Exited;
            assert_eq!(is, End { how, code }, "{or}");
        };
        let alone = || vec![ends(5)];
        says(&[], alone, "its only thread", "last_one");
        // The other one gets a handle of the first, and ends when that has.
        let another = || vec![copy(MYSELF), make([FIRST, 6]), ends(5)];
        let or = "another one ends after it";
        says(ends_after_another(), another, or, "last_one-another");
        let before = || vec![make([DATA, 6]), wait(FIRST, FOR_EVER), ends(5)];
        let or = "another one has ended before";
        says(waits_for_a_word(), before, or, "last_one-before");
        nothing_is_left(machine);
    })
}
/// The first thread hears that another one has ended, and only then it ends itself.
#[test]
fn the_last_thread_says_how_the_process_ends() {
    alone(|| {
        let (what, _) = beside(&[], waits_for_a_word(), || {
            vec![
                make([DATA, 7]),
                wait(FIRST, FOR_EVER),
                asks(NtServiceId::EndsThread, [5]),
            ]
        });
        let machine = machine(2);
        let how = How::Exited;
        let ended = run(&machine, what).end;
        assert_eq!(ended, End { how, code: 5 }, "the code of another thread");
        nothing_is_left(machine);
    })
}

// It makes one thread after the other, waits for each, and closes its handle. The threads are `waits_for_a_word`, and find one.
code!(
    makes_many,
    "mov rbx, rcx",
    "mov r12d, 6000",
    "2: lea r10, [rip + 4f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "test eax, eax",
    "jnz 3f",
    "mov r13, rdx",
    "mov r10, r13",
    "mov rdx, -1",
    "mov eax, 14",
    "syscall",
    "mov r10, r13",
    "mov eax, 3",
    "syscall",
    "dec r12d",
    "jnz 2b",
    "3: mov r10, -1",
    "mov edx, r12d",
    "mov eax, 1",
    "syscall",
    "ud2",
    // Something of its stack and of its block is there now.
    "4: push rax",
    "mov gs:[0], rcx",
    "xor r10d, r10d",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// If each left only its stack and its block, this machine would be too small.
#[test]
fn what_a_thread_had_goes_with_it() {
    alone(|| {
        let machine = machine_with(2, 32 << 20);
        let output = run(&machine, program(makes_many(), DATA, THREAD, &[]));
        let (how, code) = (How::Exited, 0);
        assert_eq!(output.end, End { how, code }, "it ran out of memory");
        nothing_is_left(machine);
    })
}

// Four threads do nothing but make others, and nobody closes a handle. The first one ends the process once they have made some.
code!(
    ends_in_the_middle,
    "mov rbx, rcx",
    "mov r12d, 4",
    "2: lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "dec r12d",
    "jnz 2b",
    "3: cmp dword ptr [rbx], 100",
    "jae 4f",
    "mov r10d, 1",
    "mov eax, 15",
    "syscall",
    "jmp 3b",
    "4: mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
    // One of the four.
    "5: mov rbx, rcx",
    "6: lea r10, [rip + 7f]",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "lock inc dword ptr [rbx]",
    "jmp 6b",
    "7: xor r10d, r10d",
    "mov eax, 12",
    "syscall",
    "ud2",
);
#[test]
fn a_process_ends_while_it_makes_threads() {
    alone(|| {
        let machine = machine(4);
        for _ in 0..50 {
            let output = run(&machine, program(ends_in_the_middle(), DATA, THREAD, &[]));
            assert_eq!(output.end, DONE);
        }
        nothing_is_left(machine);
    })
}

// The first thread makes a second one, which makes a third. The second one stays in the kernel when the third has all it needs and isn't there
// yet. It says so with the first word here, and then the first one ends the process.
#[cfg(carrick_planted)]
code!(
    ends_a_late_maker,
    "mov rbx, rcx",
    "lea r10, [rip + 4f]",
    "mov rdx, rbx",
    "mov r8, [rbx + 8]",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "test eax, eax",
    "jnz 5f",
    "2: cmp qword ptr [rbx], 0",
    "jne 3f",
    "mov r10d, 1",
    "mov eax, 15",
    "syscall",
    "jmp 2b",
    "3: mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
    // The second one. The kernel knows the word only if all its bits are turned, so the first call was like any other.
    "4: mov r8, rdx",
    "not r8",
    "mov rdx, rcx",
    "lea r10, [rip + 5f]",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    // The third one, or a maker that got an answer.
    "5: mov r10, -1",
    "mov edx, 78",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// No luck is in it: the maker sleeps in the very place until the process ends.
#[cfg(carrick_planted)]
#[test]
fn a_maker_is_ended_before_its_thread_comes() {
    alone(|| {
        let machine = machine(2);
        let data = [0, !carrick_guest_nt::late::MAKER];
        let data: Vec<_> = data.iter().flat_map(bytes_of).copied().collect();
        let output = run(&machine, program(ends_a_late_maker(), DATA, THREAD, &data));
        assert_eq!(output.end, DONE, "it came too far");
        nothing_is_left(machine);
    })
}

/// The next thread gets the same place as one that has ended before, so nothing of the failed one is there.
#[cfg(carrick_planted)]
#[test]
fn a_thread_without_memory_leaves_nothing() {
    alone(|| {
        const LATER: u64 = 1024;
        let (what, all) = beside(&[], notes_how_it_began(), || {
            vec![
                make([BLOCKS, 0]),
                wait(FIRST, FOR_EVER),
                close(FIRST),
                make([carrick_guest_nt::late::NO_MEMORY; 2]),
                make([BLOCKS + LATER, 0]),
                wait(FIRST, FOR_EVER),
            ]
        });
        let machine = machine(1);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it comes"),
                (OK, "it ends"),
                (OK, "nobody needs it"),
                (NtStatus::STATUS_NO_MEMORY, "a thread without memory"),
                (OK, "another one comes, with the same handle"),
                (OK, "it ends"),
            ],
        );
        let noted = &found.room[found.room.len() / 2..];
        let block = |from: u64| word(&noted[from as usize + 9 * 8..]);
        assert_ne!(block(0), 0);
        assert_eq!(block(LATER), block(0), "its stack is still there");
        nothing_is_left(machine);
    })
}

code!(fails, "ud2");
/// Nobody handles an exception of the second thread, so the program ends with its code. The first one is there too, and only waits for that
/// thread. If the new one gets the only CPU before that wait begins, the result is the same.
#[test]
fn a_failing_thread_ends_the_one_that_waits_for_it() {
    alone(|| {
        let (what, _) = beside(&[], fails(), || vec![make([0, 0]), wait(FIRST, FOR_EVER)]);
        let machine = machine(1);
        let how = How::Faulted;
        let code = NtStatus::STATUS_ILLEGAL_INSTRUCTION.as_u32();
        assert_eq!(run(&machine, what).end, End { how, code });
        nothing_is_left(machine);
    })
}

#[test]
fn what_cant_be_is_refused() {
    alone(|| {
        const NONSENSE: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const NO_ROOM: NtStatus = NtStatus::STATUS_NO_MEMORY;
        const OTHER: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
        const NOBODY: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
        let (what, all) = beside(&[], waits_for_a_word(), || {
            let here = [DATA, 0];
            vec![
                make_at(CODE, here, 0),
                make_at(CODE, here, STEP + 1),
                make_at(CODE, here, 1 << 47),
                make_at(CODE, here, 0u64.wrapping_sub(STEP)),
                make_at(1 << 63, here, STEP),
                // This one isn't there because of them.
                make(here),
                wait(FIRST, FOR_EVER),
                wait(8, 0),
                wait(0, 0),
                tell(8),
                tell(0),
                Asks::write(FIRST, DATA, 1, BLOCKS + 16),
                // A thread knows itself without a handle.
                wait(MYSELF, 0),
                tell(MYSELF),
                close(MYSELF),
                sleep(0),
                sleep(3),
            ]
        });
        let machine = machine(1);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (NONSENSE, "no stack"),
                (NONSENSE, "a stack that isn't whole"),
                (NO_ROOM, "a stack that nobody has room for"),
                (NO_ROOM, "the longest stack"),
                (NtStatus::STATUS_ACCESS_VIOLATION, "it begins nowhere"),
                (OK, "a good one"),
                (OK, "it ends"),
                (OTHER, "a wait for the output"),
                (NOBODY, "a wait for nothing"),
                (OTHER, "an output isn't a thread"),
                (NOBODY, "nor is nothing"),
                (OTHER, "a thread isn't an output"),
                (TIME_OVER, "a wait for itself"),
                (OK, "itself"),
                (OK, "its own handle can't be closed"),
                (OK, "a turn for others"),
                (OK, "a rest"),
            ],
        );
        assert_eq!(found.more[5][0], FIRST, "a handle is gone");
        let [code, number] = found.more[13];
        assert_eq!(code, u64::from(RUNS.as_u32()));
        assert_ne!(number, found.more[5][1], "two threads with one number");
        nothing_is_left(machine);
    })
}

// It has an event that is reset by itself. The exit code has a digit for each call after the first: 1 if a wait got the event or a call worked,
// 2 if a wait's time was over.
file!(
    an_event_file,
    [
        50 "CreateEventW",
        51 "SetEvent",
        52 "ResetEvent",
        53 "WaitForSingleObject",
        54 "ExitProcess",
        55 "WaitForMultipleObjects",
        56 "GetLastError",
    ],
    "sub rsp, 40",
    // An event that is set.
    "xor ecx, ecx",
    "xor edx, edx",
    "mov r8d, 1",
    "xor r9d, r9d",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "xor edi, edi",
    "call 25f",
    "call 25f",
    "call 22f",
    "call 23f",
    "call 25f",
    "call 22f",
    "call 25f",
    "call 25f",
    "mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
    "22: lea rsi, [rip + 51f]",
    "jmp 24f",
    "23: lea rsi, [rip + 52f]",
    // It works, or it doesn't.
    "24: sub rsp, 40",
    "mov rcx, rbx",
    "call qword ptr [rsi]",
    "neg eax",
    "sbb eax, eax",
    "neg eax",
    "jmp 28f",
    // A look: a wait without a time.
    "25: sub rsp, 40",
    "mov rcx, rbx",
    "xor edx, edx",
    "call qword ptr [rip + 53f]",
    "mov ecx, 1",
    "test eax, eax",
    "jz 27f",
    "mov ecx, 2",
    "cmp eax, 0x102",
    "je 27f",
    "mov ecx, 15",
    "27: mov eax, ecx",
    "28: shl edi, 4",
    "or edi, eax",
    "add rsp, 40",
    "ret",
);
/// It's set, and two look. It's set and reset, and one looks. It's set, and two look.
#[test]
fn an_event_that_is_reset_by_itself() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(an_event_file()).expect("it can start");
        let end = run(
            &machine,
            what.launch(&Parameters::default()).expect("it can start"),
        )
        .end;
        assert_eq!(end.how, How::Exited);
        let [got, over, worked] = [1, 2, 1];
        let digits = [got, over, worked, worked, over, worked, got, over];
        let code = digits.into_iter().fold(0, |code, digit| code << 4 | digit);
        assert_eq!(
            end.code, code,
            "a call said something else: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

fn event(stays: u64, is_set: u64) -> Asks {
    asks(NtServiceId::MakesEvent, [stays, is_set])
}
fn set(event: u64) -> Asks {
    asks(NtServiceId::SetsEvent, [event, 1])
}
fn wait_for_any(count: u64, handles: u64, milliseconds: u64) -> Asks {
    let up = 0xdead_beef_0000_0000;
    let words = [up | count, handles, up | milliseconds];
    asks(NtServiceId::WaitsForAny, words)
}
/// `first_calls.json`: one of one has let its wait through, and gets more. How many it would have let through before comes in a register, and nobody looks there here.
#[test]
fn a_program_lets_more_through_a_semaphore() {
    alone(|| {
        let up = 0xdead_beef_0000_0000;
        let one = 16;
        let gives = |to: u64, more: i32| {
            let words = [to, up | u64::from(more.cast_unsigned())];
            asks(NtServiceId::LetsMoreThrough, words)
        };
        let all = [
            asks(NtServiceId::MakesSemaphore, [1, 1]),
            asks(NtServiceId::MakesEvent, [0, 0]),
            wait(one, 0),
            gives(one, 0),
            gives(one, -1),
            gives(one, 2),
            gives(one, i32::MAX),
            wait(one, 0),
            gives(one, 1),
            gives(one, 1),
            wait(one, 0),
            wait(one, 0),
            gives(20, 1),
            gives(24, 1),
            close(one),
            close(20),
        ];
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with(&all, &[])));
        const NONSENSE: (NtStatus, &str) = (
            NtStatus::STATUS_INVALID_PARAMETER,
            "none and fewer are nonsense",
        );
        const TOO_MANY: (NtStatus, &str) = (
            NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED,
            "that would be too many",
        );
        expect(
            &found,
            &[
                (OK, "it's there"),
                (OK, "an event"),
                (OK, "the first one"),
                NONSENSE,
                NONSENSE,
                TOO_MANY,
                TOO_MANY,
                (TIME_OVER, "all of that changed nothing"),
                (OK, "one more"),
                TOO_MANY,
                (OK, "the one more"),
                (TIME_OVER, "and nobody after it"),
                (
                    NtStatus::STATUS_OBJECT_TYPE_MISMATCH,
                    "an event has no count",
                ),
                (NtStatus::STATUS_INVALID_HANDLE, "nothing is there"),
                (OK, "it's closed"),
                (OK, "it's closed"),
            ],
        );
        nothing_is_left(machine);
    })
}
// It makes a semaphore without any left, and 200 threads that wait for it. Then it gives as many, waits for each thread's end, and gives one more. It ends
// with how many were left before that one.
code!(
    gives_many,
    "xor r10d, r10d",
    "mov edx, 1000",
    "mov eax, 56",
    "syscall",
    "test eax, eax",
    "jnz 5f",
    "mov r14, rdx",
    "mov r12d, 200",
    "2: lea r10, [rip + 4f]",
    "mov rdx, r14",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "test eax, eax",
    "jnz 5f",
    "push rdx",
    "dec r12d",
    "jnz 2b",
    "mov r10, r14",
    "mov edx, 200",
    "mov eax, 57",
    "syscall",
    "or eax, edx",
    "jnz 5f",
    "mov r12d, 200",
    "3: pop r10",
    "mov rdx, -1",
    "mov eax, 14",
    "syscall",
    "test eax, eax",
    "jnz 5f",
    "dec r12d",
    "jnz 3b",
    "mov r10, r14",
    "mov edx, 1",
    "mov eax, 57",
    "syscall",
    "test eax, eax",
    "jnz 5f",
    "mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // A thread: it waits, and ends.
    "4: mov r10, rcx",
    "mov rdx, -1",
    "mov eax, 14",
    "syscall",
    "xor r10d, r10d",
    "mov eax, 12",
    "syscall",
    "5: ud2",
);
/// More than come in one hold. Each thread goes once, whether it waits already or comes later, and nothing is left.
#[test]
fn a_semaphore_lets_many_through_at_once() {
    alone(|| {
        let machine = machine(2);
        let output = run(&machine, program(gives_many(), DATA, THREAD, &[]));
        let (how, code) = (How::Exited, 0);
        assert_eq!(output.end, End { how, code }, "each of them takes one");
        nothing_is_left(machine);
    })
}
/// `first_calls.json`.
#[test]
fn a_semaphore_lets_so_many_through() {
    alone(|| {
        const NONSENSE: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const NOBODY: &str = "no semaphore is like this";
        let makes = |count: i32, most: i32| {
            // The upper half of a register can be anything.
            let up = 0xdead_beef_0000_0000;
            let words = [count, most].map(|its| up | u64::from(its.cast_unsigned()));
            asks(NtServiceId::MakesSemaphore, words)
        };
        let [one, none] = [16, 20];
        let all = [
            makes(1, 1),
            makes(0, i32::MAX),
            wait(one, 0),
            wait(one, 0),
            wait(none, 0),
            asks(NtServiceId::SetsEvent, [one, 1]),
            makes(2, 1),
            makes(-1, 1),
            makes(0, 0),
            makes(0, -1),
            close(one),
            close(none),
        ];
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with(&all, &[])));
        expect(
            &found,
            &[
                (OK, "it lets one through"),
                (OK, "it lets nobody through"),
                (OK, "the first one"),
                (TIME_OVER, "nobody after that"),
                (TIME_OVER, "nobody at all"),
                (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "it's no event"),
                (NONSENSE, NOBODY),
                (NONSENSE, NOBODY),
                (NONSENSE, NOBODY),
                (NONSENSE, NOBODY),
                (OK, "it's closed"),
                (OK, "it's closed"),
            ],
        );
        nothing_is_left(machine);
    })
}
/// Which of several it was, and that nothing happens to any of them if one handle is wrong. Real Windows says the same (`waits_many.json`).
#[test]
fn a_wait_for_several_looks_first() {
    alone(|| {
        let [a, b, closed] = [16, 20, 24];
        const NONSENSE: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        let all = [
            event(0, 0),
            event(0, 1),
            event(0, 0),
            close(closed),
            wait_for_any(2, BLOCKS, 0),
            wait_for_any(2, BLOCKS, 0),
            wait_for_any(2, BLOCKS, 20),
            set(a),
            wait_for_any(3, BLOCKS, FOR_EVER),
            wait(a, 0),
            set(a),
            // The last one is an output.
            wait_for_any(4, BLOCKS + 24, FOR_EVER),
            wait(a, 0),
            wait_for_any(0, BLOCKS, 0),
            wait_for_any(65, BLOCKS, 0),
            wait_for_any(9, BLOCKS, 0),
            wait_for_any(1, 0x10, 0),
            wait_for_any(1, u64::MAX - 3, 0),
            tell(a),
            asks(NtServiceId::SetsEvent, [MYSELF, 1]),
        ];
        let machine = machine(1);
        let handles = [a, b, closed, a, b, b, 8];
        let found = found(&all, run(&machine, calls_with(&all, &handles)));
        expect(
            &found,
            &[
                (OK, "an event"),
                (OK, "an event"),
                (OK, "an event"),
                (OK, "it's closed"),
                (OK, "the second one is set"),
                (TIME_OVER, "none is set"),
                (TIME_OVER, "none is set"),
                (OK, "the first one"),
                (NtStatus::STATUS_INVALID_HANDLE, "a closed handle"),
                (OK, "the first one is still set"),
                (OK, "the first one"),
                (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "an output"),
                (OK, "the first one is still set"),
                (NONSENSE, "none"),
                (NONSENSE, "more than Windows allows"),
                (NtStatus::STATUS_NOT_IMPLEMENTED, "more than we can"),
                (NOWHERE, "no list"),
                (NOWHERE, "a list that no address has"),
                (
                    NtStatus::STATUS_OBJECT_TYPE_MISMATCH,
                    "an event is no thread",
                ),
                (
                    NtStatus::STATUS_OBJECT_TYPE_MISMATCH,
                    "a thread is no event",
                ),
            ],
        );
        assert_eq!(found.more[4][0], 1, "which one it was");
        nothing_is_left(machine);
    })
}

// It opens itself, once to look and once to end itself. The exit code has a digit for each answer.
file!(
    a_handle_of_itself_file,
    [
        50 "GetCurrentProcessId",
        51 "OpenProcess",
        52 "GetExitCodeProcess",
        53 "GetProcessId",
        54 "TerminateProcess",
        55 "GetLastError",
        56 "WaitForSingleObject",
    ],
    "sub rsp, 56",
    "call qword ptr [rip + 50f]",
    "mov esi, eax",
    // PROCESS_QUERY_LIMITED_INFORMATION and SYNCHRONIZE.
    "mov ecx, 0x101000",
    "xor edx, edx",
    "mov r8d, esi",
    "call qword ptr [rip + 51f]",
    "mov rbx, rax",
    // 1: it says yes, and that the program runs.
    "mov rcx, rbx",
    "lea rdx, [rsp + 40]",
    "call qword ptr [rip + 52f]",
    "xor edi, edi",
    "cmp dword ptr [rsp + 40], 259",
    "jne 21f",
    "mov edi, eax",
    // 1: the number is its own.
    "21: mov rcx, rbx",
    "call qword ptr [rip + 53f]",
    "shl edi, 4",
    "cmp eax, esi",
    "jne 22f",
    "or edi, 1",
    // 5: this handle can't end it.
    "22: mov rcx, rbx",
    "mov edx, 6",
    "call qword ptr [rip + 54f]",
    "call qword ptr [rip + 55f]",
    "shl edi, 4",
    "or edi, eax",
    // 2: it hasn't ended, 0x102.
    "mov rcx, rbx",
    "xor edx, edx",
    "call qword ptr [rip + 56f]",
    "and eax, 15",
    "shl edi, 4",
    "or edi, eax",
    // 0x57: nobody has the number 0, and there is no handle.
    "mov ecx, 1",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 51f]",
    "mov rbx, rax",
    "call qword ptr [rip + 55f]",
    "shl edi, 8",
    "or edi, eax",
    "or rdi, rbx",
    // And now with the right for it.
    "mov ecx, 1",
    "xor edx, edx",
    "mov r8d, esi",
    "call qword ptr [rip + 51f]",
    "mov rcx, rax",
    "mov edx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
);
/// The same, through our libraries. What a handle without the right says, and what each number means, real Windows has said for a child (`child_rules.json`).
#[test]
fn a_program_opens_itself_through_our_libraries() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(a_handle_of_itself_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let how = How::Exited;
        let end = End {
            how,
            code: 0x11_5257,
        };
        assert_eq!(
            run(&machine, what).end,
            end,
            "a digit for each answer: 1 it runs, 1 its number, 5 refused, 2 it hasn't ended, 57 nobody has the number 0"
        );
        nothing_is_left(machine);
    })
}

// It asks for its own times until it has run a millisecond longer than at first. The exit code has a digit for each answer.
file!(
    its_times_file,
    [
        50 "GetProcessTimes",
        51 "GetSystemTimeAsFileTime",
        52 "GetLastError",
        53 "ExitProcess",
    ],
    "sub rsp, 104",
    "mov rcx, -1",
    "call 21f",
    "mov edi, eax",
    "mov rbx, [rsp + 40]",
    "mov rsi, [rsp + 64]",
    // 1: it began before now.
    "lea rcx, [rsp + 72]",
    "call qword ptr [rip + 51f]",
    "shl edi, 4",
    "test rbx, rbx",
    "je 22f",
    "cmp rbx, [rsp + 72]",
    "ja 22f",
    "or edi, 1",
    "22:",
    // 1: it hasn't ended.
    "shl edi, 4",
    "cmp qword ptr [rsp + 48], 0",
    "jne 23f",
    "or edi, 1",
    "23:",
    "add rsi, 10000",
    "24:",
    "mov rcx, -1",
    "call 21f",
    "cmp [rsp + 64], rsi",
    "jb 24b",
    // 1: it began when it began.
    "shl edi, 4",
    "cmp rbx, [rsp + 40]",
    "jne 25f",
    "or edi, 1",
    "25:",
    // 0 and then 6: there is no such handle.
    "xor ecx, ecx",
    "call 21f",
    "shl edi, 4",
    "or edi, eax",
    "call qword ptr [rip + 52f]",
    "shl edi, 4",
    "or edi, eax",
    "mov ecx, edi",
    "call qword ptr [rip + 53f]",
    "ud2",
    // The four places, as whoever calls this sees them: from 40 on.
    "21:",
    "sub rsp, 56",
    "lea rdx, [rsp + 104]",
    "lea r8, [rsp + 112]",
    "lea r9, [rsp + 120]",
    "lea rax, [rsp + 128]",
    "mov [rsp + 32], rax",
    "call qword ptr [rip + 50f]",
    "add rsp, 56",
    "ret",
);
/// Go asks this for each program that it has waited for. What Windows says is in `start_rules.json`.
#[test]
fn a_program_knows_its_times() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(its_times_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let how = How::Exited;
        let end = End {
            how,
            code: 0x11_1106,
        };
        assert_eq!(
            run(&machine, what).end,
            end,
            "a digit for each answer: 1 yes, 1 it began before now, 1 it runs, 1 it began at the same time, 0 no handle, 6 the error"
        );
        nothing_is_left(machine);
    })
}

// What Go does with the handles of a child, and how it ends one: it marks them, closes a copy into no program at all, and copies the handle that it
// has for looking into one that may end the program. The exit code has a digit for each answer.
file!(
    as_go_does_file,
    [
        50 "GetCurrentProcessId",
        51 "OpenProcess",
        52 "SetHandleInformation",
        53 "DuplicateHandle",
        54 "TerminateProcess",
        55 "GetLastError",
        56 "CreateEventW",
    ],
    "sub rsp, 88",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 56f]",
    "mov rbx, rax",
    "xor edi, edi",
    // 1: its event goes along, and 1: it doesn't any more.
    "mov rcx, rbx",
    "mov edx, 1",
    "mov r8d, 1",
    "call 21f",
    "mov rcx, rbx",
    "mov edx, 1",
    "xor r8d, r8d",
    "call 21f",
    // 1: a flag that nobody has.
    "mov rcx, rbx",
    "mov edx, 0x10",
    "mov r8d, 0x10",
    "call 21f",
    // 0 and then 6: null has no mark.
    "xor ecx, ecx",
    "mov edx, 1",
    "mov r8d, 1",
    "call 21f",
    "call qword ptr [rip + 55f]",
    "shl edi, 4",
    "or edi, eax",
    // 1: DUPLICATE_CLOSE_SOURCE into no program. Then the handle has gone, 0.
    "mov rcx, -1",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0",
    "mov qword ptr [rsp + 0x30], 1",
    "call qword ptr [rip + 53f]",
    "shl edi, 4",
    "or edi, eax",
    "mov rcx, rbx",
    "mov edx, 1",
    "mov r8d, 1",
    "call 21f",
    // A handle that only looks, and a copy of it with PROCESS_TERMINATE.
    "call qword ptr [rip + 50f]",
    "mov ecx, 0x1000",
    "xor edx, edx",
    "mov r8d, eax",
    "call qword ptr [rip + 51f]",
    "mov rcx, -1",
    "mov rdx, rax",
    "mov r8, -1",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 1",
    "mov qword ptr [rsp + 0x28], 0",
    "mov qword ptr [rsp + 0x30], 0",
    "call qword ptr [rip + 53f]",
    "shl edi, 4",
    "or edi, eax",
    "mov rcx, [rsp + 0x40]",
    "mov edx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
    "21: sub rsp, 40",
    "call qword ptr [rip + 52f]",
    "shl edi, 4",
    "or edi, eax",
    "add rsp, 40",
    "ret",
);
#[test]
fn a_program_treats_its_handles_as_go_does() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(as_go_does_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let how = How::Exited;
        let end = End {
            how,
            code: 0x1110_6101,
        };
        assert_eq!(run(&machine, what).end, end, "a digit for each answer");
        nothing_is_left(machine);
    })
}

// It waits for several events. The exit code has a digit for each wait: which event it was, 8 if the time was over, 9 for error 87, and 10 for
// error 1, which stands for "nobody has written it".
file!(
    several_events_file,
    [
        50 "CreateEventW",
        51 "SetEvent",
        52 "ResetEvent",
        53 "WaitForSingleObject",
        54 "ExitProcess",
        55 "WaitForMultipleObjects",
        56 "GetLastError",
    ],
    // Two events that are reset by themselves. The second is set.
    "sub rsp, 104",
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 50f]",
    "mov r12, rax",
    "xor ecx, ecx",
    "xor edx, edx",
    "mov r8d, 1",
    "xor r9d, r9d",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    // The list has eight: the first one, but for the second place and the last.
    "lea rbx, [rsp + 32]",
    "xor eax, eax",
    "21: mov [rbx + 8 * rax], r12",
    "inc eax",
    "cmp eax, 8",
    "jne 21b",
    "mov [rbx + 8], r13",
    "mov [rbx + 56], r13",
    "xor edi, edi",
    // Any of two, twice.
    "mov ecx, 2",
    "xor r8d, r8d",
    "call 25f",
    "mov ecx, 2",
    "xor r8d, r8d",
    "call 25f",
    // Both, and one of them is set. Then any of them.
    "mov rcx, r12",
    "call qword ptr [rip + 51f]",
    "mov ecx, 2",
    "mov r8d, 1",
    "call 25f",
    "mov ecx, 2",
    "xor r8d, r8d",
    "call 25f",
    // All of one.
    "mov rcx, r12",
    "call qword ptr [rip + 51f]",
    "mov ecx, 1",
    "mov r8d, 1",
    "call 25f",
    // None, and more than there can be.
    "xor ecx, ecx",
    "xor r8d, r8d",
    "call 25f",
    "mov ecx, 65",
    "xor r8d, r8d",
    "call 25f",
    // Any of eight, and only the last one is set.
    "mov [rbx + 8], r12",
    "mov rcx, r13",
    "call qword ptr [rip + 51f]",
    "mov ecx, 8",
    "xor r8d, r8d",
    "call 25f",
    "mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
    // A wait without a time.
    "25: sub rsp, 40",
    "mov rdx, rbx",
    "xor r9d, r9d",
    "call qword ptr [rip + 55f]",
    "cmp eax, 8",
    "jb 28f",
    "mov ecx, 8",
    "cmp eax, 0x102",
    "je 27f",
    "mov ecx, 15",
    "cmp eax, -1",
    "jne 27f",
    "call qword ptr [rip + 56f]",
    "mov ecx, 9",
    "cmp eax, 87",
    "je 27f",
    "mov ecx, 10",
    "cmp eax, 1",
    "je 27f",
    "mov ecx, 15",
    "27: mov eax, ecx",
    "28: shl edi, 4",
    "or edi, eax",
    "add rsp, 40",
    "ret",
);
/// What only `kernel32` knows of a wait for several: its answers, and that it refuses to wait for all of them.
#[test]
fn a_wait_for_several_events_through_kernel32() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(several_events_file()).expect("it can start");
        let end = run(
            &machine,
            what.launch(&Parameters::default()).expect("it can start"),
        )
        .end;
        assert_eq!(end.how, How::Exited);
        let [over, nonsense, unwritten] = [8, 9, 10];
        // If a wait for both ended with one, that one wouldn't be there for the next wait.
        let digits = [1, over, unwritten, 0, 0, nonsense, nonsense, 7];
        let code = digits.into_iter().fold(0, |code, digit| code << 4 | digit);
        assert_eq!(
            end.code, code,
            "a wait said something else: {:#x}",
            end.code
        );
        nothing_is_left(machine);
    })
}

/// The handle from `CreateThread` has gone, and the copy is as good.
#[test]
fn a_copy_tells_of_the_end_of_its_thread() {
    alone(|| {
        const CODE: u64 = 7;
        const COPY: u64 = FIRST + 4;
        let (what, all) = beside(&[], waits_for_a_word(), || {
            vec![
                make([BLOCKS + 8, CODE]),
                asks(NtServiceId::CopiesHandle, [FIRST]),
                close(FIRST),
                wait(COPY, 20),
                write_a_word(BLOCKS + 8),
                wait(COPY, FOR_EVER),
                tell(COPY),
                close(COPY),
            ]
        });
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it doesn't come"),
                (OK, "a copy"),
                (OK, "the first one goes"),
                (TIME_OVER, "it runs, and the copy says that it has ended"),
                (OK, "a word"),
                (OK, "it has ended"),
                (OK, "nobody knows it"),
                (OK, "the copy goes"),
            ],
        );
        assert_eq!(found.more[1][0], COPY);
        assert_eq!(found.more[6][0], CODE, "it ended with something else");
        nothing_is_left(machine);
    })
}

/// It opens itself by its number, once to look and once to end it, and the copy of -1 is as good as that. While it runs, nobody hears of an end.
#[test]
fn a_program_has_a_handle_of_itself() {
    alone(|| {
        const OTHER: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
        const REFUSED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
        const NOBODY: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
        const ITSELF: u64 = u64::MAX;
        const LOOKS: u64 = FIRST;
        const ENDS: u64 = FIRST + 4;
        const COPY: u64 = FIRST + 8;
        const THREAD: u64 = FIRST + 12;
        const CODE: u64 = 0x9000_0007;
        // The first program of each machine has the same number.
        let number = {
            let (what, all) = beside(&[], fails(), || vec![asks(NtServiceId::TellsMachine, [])]);
            found(&all, run(&machine(1), what)).more[0][1]
        };
        let program = |handle| asks(NtServiceId::TellsProcess, [handle]);
        let open = |number, may| asks(NtServiceId::OpensProcess, [number, may]);
        let end = |handle| asks(NtServiceId::NtTerminateProcess, [handle, CODE]);
        let asked = || {
            vec![
                open(number, 0),
                open(number, 1),
                asks(NtServiceId::CopiesHandle, [ITSELF]),
                asks(NtServiceId::CopiesHandle, [MYSELF]),
                program(ITSELF),
                program(LOOKS),
                program(ENDS),
                program(COPY),
                wait(LOOKS, 0),
                wait(ITSELF, 20),
                program(THREAD),
                program(MYSELF),
                program(8),
                program(0),
                tell(LOOKS),
                asks(NtServiceId::TellsHandle, [LOOKS]),
                open(number + 4, 0),
                open(0, 0),
                end(LOOKS),
                end(8),
                end(THREAD),
                close(ENDS),
                end(ENDS),
            ]
        };
        let (what, all) = beside(&[], fails(), asked);
        let first = machine(1);
        let its = found(&all, run(&first, what));
        nothing_is_left(first);
        expect(
            &its,
            &[
                (OK, "a handle that looks"),
                (OK, "a handle that ends it"),
                (OK, "a copy of -1"),
                (OK, "a handle of its thread"),
                (OK, "-1"),
                (OK, "a handle that looks tells"),
                (OK, "the one that ends it tells"),
                (OK, "the copy tells"),
                (TIME_OVER, "it runs"),
                (TIME_OVER, "it still runs"),
                (OTHER, "a thread is no program"),
                (OTHER, "nor is the caller's own"),
                (OTHER, "an output is no program"),
                (NOBODY, "nothing"),
                (OTHER, "a program is no thread"),
                (OTHER, "a program is no file"),
                (NtStatus::STATUS_INVALID_PARAMETER, "nobody has that number"),
                (NtStatus::STATUS_INVALID_PARAMETER, "nobody has the 0"),
                (REFUSED, "a handle that only looks"),
                (OTHER, "the end of an output"),
                (OTHER, "the end of a thread"),
                (OK, "it goes"),
                (NOBODY, "it has gone"),
            ],
        );
        assert_eq!(
            [its.more[0][0], its.more[1][0], its.more[2][0]],
            [LOOKS, ENDS, COPY]
        );
        for told in &its.more[4..8] {
            assert_eq!(*told, [RUNS.as_u32().into(), number], "what it tells");
        }
        for handle in [ENDS, COPY, ITSELF] {
            let asked = || {
                let mut all = asked();
                all.truncate(3);
                all.push(end(handle));
                all
            };
            let (what, _) = beside(&[], fails(), asked);
            let is = run(&machine(1), what).end;
            let code = u32::try_from(CODE).expect("32 bits");
            let how = How::Exited;
            assert_eq!(is, End { how, code }, "it ends through {handle:#x}");
        }
    })
}

/// Its CPUs, its number, what its handles are for, and a second handle for the same thing.
#[test]
fn a_program_asks_about_itself() {
    alone(|| {
        const OTHER: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
        const NOBODY: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
        const INPUT: u64 = 4;
        const OUTPUT: u64 = 8;
        const SECOND: u64 = FIRST + 4;
        let kind = |handle| asks(NtServiceId::TellsHandle, [handle]);
        let copy = |handle| asks(NtServiceId::CopiesHandle, [handle]);
        let (what, all) = beside(&[], fails(), || {
            vec![
                asks(NtServiceId::TellsMachine, []),
                tell(MYSELF),
                kind(OUTPUT),
                kind(INPUT),
                kind(0),
                // One that is set, and stays so.
                asks(NtServiceId::MakesEvent, [1, 1]),
                kind(FIRST),
                copy(FIRST),
                close(FIRST),
                wait(SECOND, 0),
                wait(FIRST, 0),
                copy(MYSELF),
                tell(FIRST),
                copy(0),
                copy(u64::MAX),
                close(SECOND),
                close(FIRST),
            ]
        });
        let machine = machine(3);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "its machine"),
                (OK, "itself"),
                (OK, "its output"),
                (OK, "its input"),
                (NOBODY, "nothing"),
                (OK, "an event"),
                (OTHER, "an event is no file"),
                (OK, "a copy"),
                (OK, "the first one goes"),
                (OK, "the copy is for the same event"),
                (NOBODY, "the first one is gone"),
                (OK, "a real handle of this thread"),
                (OK, "it tells of this thread"),
                (NOBODY, "a copy of nothing"),
                (OK, "a copy of this process"),
                (OK, "the copy goes"),
                (OK, "and this one"),
            ],
        );
        let [cpus, number] = found.more[0];
        assert_eq!(cpus, 0b111, "its CPUs");
        assert_ne!(number, 0);
        assert_eq!(number % 4, 0);
        assert_ne!(number, found.more[1][1], "the number of its thread");
        assert_eq!(found.more[12][1], found.more[1][1], "another thread");
        // Its input ends at once, and somebody reads its output.
        assert_eq!([found.more[2][0], found.more[3][0]], [3, 2], "their kinds");
        assert_eq!([found.more[7][0], found.more[11][0]], [SECOND, FIRST]);
        nothing_is_left(machine);
    })
}
/// `WaitOnAddress` with a page that nobody has touched yet, with a value on both sides of a page's end, and where nothing is. No time passes for any of them.
#[test]
fn a_value_may_lie_anywhere() {
    alone(|| {
        const PLACE: u64 = 0x5000_0000;
        const RESERVES_AND_COMMITS: u64 = 0x3000;
        const MAY_WRITE: u64 = 4;
        const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        const UNTOUCHED: &str = "a page that nobody has touched";
        let watch = |at, was, len| asks(NtServiceId::WatchesValue, [at, was, len, 0]);
        let two = [PLACE, 0x2000, RESERVES_AND_COMMITS, MAY_WRITE];
        let end = PLACE + 0x2000;
        let all = [
            asks(NtServiceId::AllocatesMemory, two),
            watch(PLACE + 8, 0, 8),
            watch(PLACE + 0xffc, 0, 8),
            watch(PLACE + 0xffc, 1 << 32, 8),
            watch(PLACE + 0xfff, 0, 2),
            watch(end - 4, 0, 8),
            watch(end - 8, 0, 8),
            watch(end, 0, 1),
            watch(u64::MAX - 3, 0, 8),
            watch(0, 0, 4),
            watch(PLACE, 0, 3),
        ];
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with(&all, &[])));
        expect(
            &found,
            &[
                (OK, "two pages"),
                (TIME_OVER, UNTOUCHED),
                (TIME_OVER, "one half in the next page"),
                (OK, "the upper half is another one"),
                (TIME_OVER, "one byte in each page"),
                (NOWHERE, "its second half is behind the last page"),
                (TIME_OVER, "the last 8 bytes"),
                (NOWHERE, "a page that isn't there"),
                (NOWHERE, "it ends behind the last address"),
                (NOWHERE, "nowhere"),
                (NtStatus::STATUS_INVALID_PARAMETER, "3 bytes"),
            ],
        );
        nothing_is_left(machine);
    })
}

// Whether a handle goes along to another program, as Node says it for its input and its outputs. The exit code has a digit for each answer, and two for the last error.
file!(
    marks_file,
    [
        50 "SetHandleInformation",
        51 "GetLastError",
        52 "CreateEventW",
        53 "GetStdHandle",
        54 "ExitProcess",
    ],
    "sub rsp, 40",
    "xor edi, edi",
    // 1: its output doesn't go along.
    "mov ecx, -11",
    "call qword ptr [rip + 53f]",
    "mov rcx, rax",
    "mov edx, 1",
    "xor r8d, r8d",
    "call 21f",
    // 1: an event does, and 1: a flag that nobody has.
    "xor ecx, ecx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 52f]",
    "mov rbx, rax",
    "mov rcx, rbx",
    "mov edx, 1",
    "mov r8d, 1",
    "call 21f",
    "mov rcx, rbx",
    "mov edx, 0x10",
    "mov r8d, 0x10",
    "call 21f",
    // 0: nobody may close it, and that isn't written. Then null isn't a handle, and the error is 6.
    "mov rcx, rbx",
    "mov edx, 2",
    "mov r8d, 2",
    "call 21f",
    "call qword ptr [rip + 51f]",
    "shl edi, 8",
    "or edi, eax",
    "xor ecx, ecx",
    "mov edx, 2",
    "mov r8d, 2",
    "call 21f",
    "call qword ptr [rip + 51f]",
    "shl edi, 4",
    "or edi, eax",
    "mov ecx, edi",
    "call qword ptr [rip + 54f]",
    "ud2",
    "21: sub rsp, 40",
    "call qword ptr [rip + 50f]",
    "shl edi, 4",
    "or edi, eax",
    "add rsp, 40",
    "ret",
);
#[test]
fn a_program_says_which_handles_it_keeps_for_itself() {
    alone(|| {
        let machine = machine(1);
        let what = Program::new(marks_file()).expect("it can start");
        let what = what.launch(&Parameters::default()).expect("it can start");
        let end = End {
            how: How::Exited,
            // 1, 1, 1 and 0, then error 1, then 0 and error 6.
            code: 0x1110_0106,
        };
        assert_eq!(run(&machine, what).end, end, "a digit for each answer");
        nothing_is_left(machine);
    })
}

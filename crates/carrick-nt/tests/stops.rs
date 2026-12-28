//! A thread is stopped by another one, asked for its registers, and told to go on somewhere else. What a program for Windows sees of it,
//! `windows.rs` compares with real Windows. Which orders there are, `stops/tests.rs` in `carrick-guest-nt` goes through without a real CPU.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How, LaunchSpec, Stdio};
use carrick_arch::PAGE;
use carrick_ladder::rounds::{Cut, Did};
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::{Count, bytes_of};
use common::*;
use ours::*;
use std::io::Read;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const NO_HANDLE: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
const OTHER_KIND: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
const VIOLATION: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
const ENDED: NtStatus = NtStatus::STATUS_THREAD_IS_TERMINATING;
const FAILED: NtStatus = NtStatus::STATUS_UNSUCCESSFUL;
const ODD: NtStatus = NtStatus::STATUS_DATATYPE_MISALIGNMENT;
const FOR_EVER: u64 = u32::MAX as u64;
const MYSELF: u64 = u64::MAX - 1;
/// The handles that a program gets, one after the other. It has three from the beginning.
const FIRST: u64 = 16;
const SECOND: u64 = 20;
const THIRD: u64 = 24;

/// How long a `CONTEXT` is, and where in it these are ("CONTEXT structure").
const LEN: usize = 1232;
const FLAGS: usize = 0x30;
const MXCSR: usize = 0x34;
const EFLAGS: usize = 0x44;
const RBX: usize = 0x90;
const RSP: usize = 0x98;
const RIP: usize = 0xf8;
const FCW: usize = 0x100;
const XMM: usize = 0x1a0;
/// Its parts.
const OF_X86_64: u32 = 0x10_0000;
const CONTROL: u32 = OF_X86_64 | 1;
const INTEGER: u32 = OF_X86_64 | 2;
const FLOATING_POINT: u32 = OF_X86_64 | 8;
/// A program's record is full of these before it asks, and what nobody has asked for stays so.
const FILLED: u8 = 0x55;

/// Where the record lies in the page that the program shows at its end, behind room for something else.
const CONTEXT_AT: usize = 672;
const CONTEXT: u64 = BLOCKS + CONTEXT_AT as u64;
/// A record that asks for these parts.
fn context(parts: u32) -> Vec<u8> {
    let mut its = vec![FILLED; LEN];
    set(&mut its, FLAGS, &parts);
    its
}
fn set(its: &mut [u8], at: usize, what: &impl carrick_wire::Record) {
    let what = bytes_of(what);
    its[at..at + what.len()].copy_from_slice(what)
}
/// The record in its place.
fn blocks(context: &[u8]) -> Vec<u8> {
    [&[0; CONTEXT_AT], context].concat()
}
/// What the program has shown from [`BLOCKS`] on.
fn shown(found: &Found) -> &[u8] {
    &found.room[found.room.len() / 2..]
}

fn stop(thread: u64) -> Asks {
    asks(NtServiceId::StopsThread, [thread])
}
fn let_go(thread: u64) -> Asks {
    asks(NtServiceId::LetsThreadGo, [thread])
}
fn tell(thread: u64, context: u64) -> Asks {
    asks(NtServiceId::TellsRegisters, [thread, context])
}
fn change(thread: u64, context: u64) -> Asks {
    asks(NtServiceId::SetsRegisters, [thread, context])
}
fn wait(object: u64) -> Asks {
    asks(NtServiceId::WaitsForOne, [object, FOR_EVER])
}
fn event() -> Asks {
    asks(NtServiceId::MakesEvent, [])
}
fn raise(event: u64) -> Asks {
    asks(NtServiceId::SetsEvent, [event, 1])
}

// It ends with its second word.
code!(
    ends,
    "mov r10, rdx",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// It's at its first instruction until somebody lets it go.
#[test]
fn a_thread_can_come_suspended() {
    alone(|| {
        let (what, all) = beside_with(&[], ends(), &blocks(&context(CONTROL)), || {
            let new = [behind(), 0, 7, STEP];
            vec![
                asks(NtServiceId::MakesStoppedThread, new),
                tell(FIRST, CONTEXT),
                stop(FIRST),
                let_go(FIRST),
                let_go(FIRST),
                wait(FIRST),
                stop(FIRST),
                let_go(FIRST),
                tell(FIRST, CONTEXT),
                change(FIRST, CONTEXT),
            ]
        });
        let first = behind();
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it doesn't come"),
                (OK, "it doesn't answer"),
                (OK, "it can't be stopped again"),
                (OK, "the first resume"),
                (OK, "the second one"),
                (OK, "it ends"),
                (ENDED, "one that has ended is stopped"),
                (OK, "one that has ended is let go"),
                (FAILED, "one that has ended is asked"),
                (FAILED, "one that has ended is moved"),
            ],
        );
        let its = &shown(&found)[CONTEXT_AT..];
        assert_eq!(word(&its[RIP..]), first, "it has taken a step");
        let counts = [2, 3, 4, 7].map(|nth| found.more[nth][0]);
        assert_eq!(counts, [1, 2, 1, 0], "how often it was stopped before");
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

/// A thread asks for a part of its own registers, and then for something that nobody can have.
#[test]
fn only_what_was_asked_for_comes_back() {
    alone(|| {
        let (what, all) = beside_with(&[], ends(), &blocks(&context(INTEGER)), || {
            vec![
                tell(MYSELF, CONTEXT),
                tell(MYSELF, CONTEXT + 8),
                change(MYSELF, CONTEXT + 8),
                tell(MYSELF, 0),
                tell(MYSELF, 0x5000_0000),
                tell(MYSELF, u64::MAX - 15),
                change(MYSELF, 0x5000_0000),
                event(),
                stop(FIRST),
                let_go(FIRST),
                tell(FIRST, CONTEXT),
                stop(8),
                stop(0),
                let_go(0),
                tell(0, CONTEXT),
            ]
        });
        let machine = machine(1);
        let found = found(&all, run(&machine, what));
        expect(
            &found,
            &[
                (OK, "it doesn't hear from itself"),
                (ODD, "a record at an odd place"),
                (ODD, "a change from there"),
                (VIOLATION, "a record at null"),
                (VIOLATION, "a record that isn't there"),
                (VIOLATION, "one in the kernel's half"),
                (VIOLATION, "a change from nowhere"),
                (OK, "an event"),
                (OTHER_KIND, "an event stops"),
                (OTHER_KIND, "an event goes on"),
                (OTHER_KIND, "an event has registers"),
                (OTHER_KIND, "an output stops"),
                (NO_HANDLE, "nobody stops"),
                (NO_HANDLE, "nobody goes on"),
                (NO_HANDLE, "nobody has registers"),
            ],
        );
        let its = &shown(&found)[CONTEXT_AT..][..LEN];
        // Its first word is still in RBX.
        assert_eq!(word(&its[RBX..]), DATA, "what it has in a register");
        let asked = |at| matches!(at, 0x78..0x98 | 0xa0..RIP | FLAGS..MXCSR);
        for (at, byte) in its.iter().enumerate() {
            assert!(
                asked(at) || *byte == FILLED,
                "a register that nobody named, at {at:#x}"
            );
        }
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

/// What `has_its_own` has in the register with this number, and in each half of a vector register.
const fn own(nr: u64) -> u64 {
    0x0101_0101_0101_0101 * (nr + 1)
}
// Its vector registers are at its first word. All general ones that a call leaves alone get something of their own. Then it says that it's ready
// with the event 16, and waits for the event 20 until somebody tells it to be elsewhere.
code!(
    has_its_own,
    "vmovdqu ymm0, [rcx]",
    ".irp nr, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "vmovdqa ymm\\nr, ymm0",
    ".endr",
    "movabs rbx, 0x0404040404040404",
    "movabs rbp, 0x0606060606060606",
    "movabs rsi, 0x0707070707070707",
    "movabs rdi, 0x0808080808080808",
    "movabs r12, 0x0d0d0d0d0d0d0d0d",
    "movabs r13, 0x0e0e0e0e0e0e0e0e",
    "movabs r14, 0x0f0f0f0f0f0f0f0f",
    "movabs r15, 0x1010101010101010",
    "mov r10d, 16",
    "mov edx, 1",
    "mov eax, 17",
    "syscall",
    "mov r10d, 20",
    "mov rdx, -1",
    "mov eax, 14",
    "syscall",
    "ud2",
);
// It notes at its stack pointer what it finds, and ends with 42.
code!(
    notes_what_it_has,
    "mov [rsp], rbx",
    "mov [rsp + 8], rbp",
    "mov [rsp + 16], rsi",
    "mov [rsp + 24], rdi",
    "mov [rsp + 32], r12",
    "mov [rsp + 40], r13",
    "mov [rsp + 48], r14",
    "mov [rsp + 56], r15",
    "setc byte ptr [rsp + 64]",
    ".irp nr, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "vmovdqu [rsp + 128 + 32 * \\nr], ymm\\nr",
    ".endr",
    "mov r10d, 42",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// It gets another place, another stack and other lower halves. Everything else stays: `CONTEXT` is full of something else, and has no room
/// for the upper halves.
#[test]
fn a_thread_has_the_registers_that_others_choose() {
    alone(|| {
        let thread = [has_its_own(), notes_what_it_has()].concat();
        let new = |nr: u64| [0xabc0 + nr, 0xdef0 + nr];
        // The program's code is always as long, so the thread's lies where it does without any calls.
        beside(&[], &[], Vec::new);
        let lands = behind() + has_its_own().len() as u64;
        let mut its = context(CONTROL | FLOATING_POINT);
        set(&mut its, RIP, &lands);
        set(&mut its, RSP, &BLOCKS);
        set(&mut its, EFLAGS, &1u32);
        set(&mut its, MXCSR, &0x1f80u32);
        set(&mut its, FCW, &0x027fu16);
        for nr in 0..16 {
            set(&mut its, XMM + 16 * nr as usize, &new(nr))
        }
        let mut data = blocks(&its);
        set(&mut data, 0, &[own(0); 4]);
        let (what, all) = beside_with(&[], &thread, &data, || {
            vec![
                event(),
                event(),
                make([BLOCKS, 0]),
                wait(FIRST),
                stop(THIRD),
                change(THIRD, CONTEXT),
                let_go(THIRD),
                raise(SECOND),
                wait(THIRD),
                asks(NtServiceId::TellsThread, [THIRD]),
            ]
        });
        let machine = machine(2);
        let found = found(&all, run(&machine, what));
        assert_eq!(found.answers, [0; 10]);
        assert_eq!(found.more[9][0], 42, "it hasn't gone where it was told");
        let noted = shown(&found);
        let general = [3, 5, 6, 7, 12, 13, 14, 15];
        for (nth, nr) in general.into_iter().enumerate() {
            let is = word(&noted[8 * nth..]);
            assert_eq!(is, own(nr), "a register that nobody named, {nr}");
        }
        assert_eq!(noted[64], 1, "a flag that somebody has chosen");
        for nr in 0..16 {
            let its = &noted[128 + 32 * nr as usize..];
            let [low, high, upper, last] = [0, 8, 16, 24].map(|at| word(&its[at..]));
            assert_eq!([low, high], new(nr), "xmm{nr} isn't what somebody chose");
            assert_eq!([upper, last], [own(0); 2], "the upper halves of {nr}");
        }
        assert_eq!(found.end, DONE);
        nothing_is_left(machine);
    })
}

// Its first word is a number that it adds to a sum as often as it likes, and its second one says whether it may stop. It has no call in its loop.
// The first thread runs this before it makes any call of its own.
code!(
    the_first_computes,
    // The second thread needs a handle for this one.
    "mov rbx, rcx",
    "mov r10, -2",
    "mov eax, 25",
    "syscall",
    "mov r12, rdx",
    "lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "mov r8, r12",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "xor eax, eax",
    "xor edx, edx",
    "mov qword ptr [rbx + 0x1000], 1",
    "2: inc rdx",
    "add rax, rdx",
    "cmp qword ptr [rbx + 0x1008], 0",
    "je 2b",
    // The sum of 1 to n, twice, is n * (n + 1).
    "lea rcx, [rdx + 1]",
    "imul rcx, rdx",
    "add rax, rax",
    "mov edx, 78",
    "cmp rax, rcx",
    "jne 3f",
    "mov edx, 77",
    "3: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // The second thread: once the first one is in its loop, 100 times.
    "5: mov rbx, rcx",
    "mov r13, rdx",
    "4: cmp qword ptr [rbx + 0x1000], 0",
    "je 4b",
    "mov r14d, 100",
    "mov dword ptr [rbx + 0x1130], 0x10000f",
    "6: mov eax, 29",
    "call 8f",
    "mov eax, 31",
    "call 8f",
    "mov eax, 32",
    "call 8f",
    "mov eax, 30",
    "call 8f",
    "dec r14d",
    "jnz 6b",
    "mov qword ptr [rbx + 0x1008], 1",
    "7: jmp 7b",
    "8: mov r10, r13",
    "lea rdx, [rbx + 0x1100]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "ret",
    // A call has failed.
    "9: mov r10, -1",
    "mov edx, 79",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// Nobody has made the first thread, so it learns itself how others reach it. All of its registers are read and set again while it computes.
#[test]
fn the_first_thread_can_be_stopped() {
    alone(|| {
        let machine = machine(2);
        let end = run(&machine, program(the_first_computes(), DATA, THREAD, &[])).end;
        assert_eq!(
            end, DONE,
            "its sum is wrong (78), or a call has failed (79)"
        );
        nothing_is_left(machine);
    })
}
/// Windows takes any address for a thread to go on at. The thread fails there, and the kernel doesn't mind.
#[test]
fn a_thread_may_be_sent_nowhere() {
    alone(|| {
        let machine = machine(1);
        for nowhere in [0, 1 << 63, 0xffff_8000_0000_0000, u64::MAX] {
            let mut its = context(CONTROL);
            set(&mut its, RIP, &nowhere);
            let (what, _) = beside_with(&[], ends(), &blocks(&its), || {
                vec![
                    asks(NtServiceId::MakesStoppedThread, [behind(), 0, 7, STEP]),
                    change(FIRST, CONTEXT),
                    let_go(FIRST),
                    wait(FIRST),
                ]
            });
            let failed = End {
                how: How::Faulted,
                code: VIOLATION.as_u32(),
            };
            assert_eq!(run(&machine, what).end, failed, "at {nowhere:#x}");
        }
        nothing_is_left(machine);
    })
}

/// The answers are those of real Windows (`thread_stops.json`).
#[test]
fn a_thread_is_at_an_address_that_can_be() {
    alone(|| {
        let machine = machine(1);
        for (chosen, says) in [
            (0u64, 0u64),
            (1 << 63, 0),
            (1 << 47, 0xffff_8000_0000_0000),
            (0xffff_8000_0000_0000, 0xffff_8000_0000_0000),
            (u64::MAX >> 1, u64::MAX),
            (0xabcd_1234_5678_9abc, 0x1234_5678_9abc),
            (0x1234_8765_4321_0fed, 0xffff_8765_4321_0fed),
        ] {
            let mut its = context(CONTROL);
            set(&mut its, RIP, &chosen);
            let (what, all) = beside_with(&[], ends(), &blocks(&its), || {
                vec![
                    asks(NtServiceId::MakesStoppedThread, [behind(), 0, 7, STEP]),
                    change(FIRST, CONTEXT),
                    tell(FIRST, CONTEXT),
                ]
            });
            let found = found(&all, run(&machine, what));
            assert_eq!(found.answers, [0; 3], "a call has failed");
            let its = word(&shown(&found)[CONTEXT_AT + RIP..]);
            assert_eq!(
                its, says,
                "{chosen:#x}: the upper bits are like the highest one below them"
            );
        }
        nothing_is_left(machine);
    })
}

// It writes to the output what lies behind the room, as much as its first word says, and ends.
code!(
    writes_much,
    "sub rsp, 0x68",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rdx",
    "mov [rsp + 0x38], rcx",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 8",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov r10d, eax",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// A thread writes more than there is room for, and nobody reads. So it's in the middle of that when it's stopped and asked, twice. While it stands
/// still, somebody else's bytes go out. Then it goes on where it was.
#[test]
fn a_stopped_write_goes_on_where_it_was() {
    alone(|| {
        const MUCH: usize = (DATA_PAGES - 2) * PAGE;
        const FROM: u64 = ROOM + PAGE as u64;
        const OUTPUT: u64 = 8;
        const ERRORS: u64 = 12;
        /// More than any pipe holds.
        const FULL: usize = DATA_PAGES * PAGE;
        const BETWEEN: [u8; 4] = [0xff; 4];
        let numbers: Vec<u32> = (0..(MUCH / 4) as u32).collect();
        let numbers: Vec<u8> = numbers.iter().flat_map(bytes_of).copied().collect();
        let mut data = blocks(&context(CONTROL));
        data[..4].copy_from_slice(&BETWEEN);
        data.resize(PAGE / 2, 0);
        data.extend(&numbers);
        let (what, all) = beside_with(&[], writes_much(), &data, || {
            let block = BLOCKS + 32;
            vec![
                make([MUCH as u64, FROM]),
                // The first of these comes back once the test has read it, and that's after the thread's first byte.
                Asks::write(ERRORS, DATA, FULL as u64, block),
                stop(FIRST),
                tell(FIRST, CONTEXT),
                // It stands still for certain now, and has no alert left.
                tell(FIRST, CONTEXT),
                let_go(FIRST),
                stop(FIRST),
                tell(FIRST, CONTEXT),
                Asks::write(ERRORS, DATA, 1, block),
                Asks::write(OUTPUT, BLOCKS, 4, block),
                let_go(FIRST),
                wait(FIRST),
                asks(NtServiceId::TellsThread, [FIRST]),
            ]
        });
        let machine = machine(2);
        let what = LaunchSpec {
            stdout: Stdio::Piped,
            stderr: Stdio::Piped,
            ..what
        };
        let mut running = machine.run(what).expect("it starts");
        let mut stdout = running.take_stdout().expect("its output");
        let mut stderr = running.take_stderr().expect("its other output");
        let mut all_of_it = vec![0];
        stdout.read_exact(&mut all_of_it).expect("it has begun");
        stderr
            .read_exact(&mut vec![0; FULL])
            .expect("the first one waits");
        if stderr.read_exact(&mut [0]).is_err() {
            panic!("it never says that it stands still: {:?}", running.wait())
        }
        let reads = std::thread::spawn(move || {
            stdout.read_to_end(&mut all_of_it).expect("the rest");
            all_of_it
        });
        let mut page = Vec::new();
        stderr.read_to_end(&mut page).expect("what it found");
        let mut out = reads.join().expect("it reads");
        assert_eq!(running.wait().expect("it ends"), DONE);
        assert_eq!(
            out.len(),
            MUCH + BETWEEN.len(),
            "a byte came twice, or never"
        );
        let between = out.windows(4).position(|some| some == BETWEEN);
        let between = between.expect("whoever stands still keeps the output");
        out.drain(between..between + 4);
        assert!(out == numbers, "its bytes come in another order");
        let answers = page.chunks(24).take(all.len()).map(word);
        assert!(answers.eq([0; 13]), "a call has failed");
        assert_eq!(word(&page[12 * 24 + 8..]), 0, "its write has failed");
        nothing_is_left(machine);
    })
}

// Three threads: one asks the next one for its registers again and again, that one asks the first, and the third stands still. Then the process
// ends. `r12` to `r14` are their handles.
code!(
    ends_in_the_middle,
    "mov rbx, rcx",
    "lea r10, [rip + 5f]",
    "lea rdx, [rbx + 0x3000]",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 33",
    "syscall",
    "lea r10, [rip + 5f]",
    "lea rdx, [rbx + 0x4000]",
    "mov r8d, 1",
    "mov r9d, 0x10000",
    "mov eax, 33",
    "syscall",
    "lea r10, [rip + 5f]",
    "lea rdx, [rbx + 0x5000]",
    "mov r8d, 2",
    "mov r9d, 0x10000",
    "mov eax, 33",
    "syscall",
    "mov r10d, 16",
    "mov eax, 30",
    "syscall",
    "mov r10d, 20",
    "mov eax, 30",
    "syscall",
    // Both have an answer of the other one.
    "2: cmp dword ptr [rbx + 0x3000], 0",
    "je 2b",
    "3: cmp dword ptr [rbx + 0x4000], 0",
    "je 3b",
    "mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
    "5: mov rbx, rcx",
    "mov r12d, 20",
    "mov r13d, 16",
    "test edx, edx",
    "cmovne r12d, r13d",
    "mov dword ptr [rbx + 0x130], 0x10000f",
    "6: mov r10d, r12d",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    "test eax, eax",
    "jnz 6b",
    "mov dword ptr [rbx], 1",
    "jmp 6b",
);
#[test]
fn a_process_may_end_in_the_middle_of_a_question() {
    alone(|| {
        let machine = machine(4);
        for round in 0..2000 {
            let end = run(&machine, program(ends_in_the_middle(), DATA, THREAD, &[])).end;
            let how = How::Exited;
            assert_eq!(end, End { how, code: 77 }, "round {round}");
        }
        nothing_is_left(machine);
    })
}

/// What `stops_as_go_does` is told, one word each: how many rounds, how many threads, and whether they compute (1) or wait (0). It stops the
/// first of them.
fn as_go(rounds: u64, threads: u64, compute: u64) -> LaunchSpec {
    let what = [rounds, threads, compute];
    let mut data = vec![0; PAGE + PAGE / 2];
    data[..24].copy_from_slice(bytes_of(&what));
    data.extend(blocks(&context(CONTROL)));
    program(stops_as_go_does(), DATA, THREAD, &data)
}
// Each round is what Go does to a goroutine that never calls: suspend its thread, read where it is, change that, and resume it. It notes when it
// began, when it was done, and the longest round, all from the CPU's counter, and what time the first two were for the kernel. It ends with how
// many calls have failed.
code!(
    stops_as_go_does,
    "mov rbx, rcx",
    "xor ebp, ebp",
    "mov r12, [rbx + 8]",
    "lea rsi, [rip + 7f]",
    "lea rdi, [rip + 6f]",
    "cmp qword ptr [rbx + 16], 0",
    "cmove rsi, rdi",
    "2: mov r10, rsi",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "dec r12",
    "jnz 2b",
    "mov eax, 22",
    "syscall",
    "mov [rbx + 0x1000], rdx",
    "mov r12, [rbx]",
    "xor r13d, r13d",
    "3: rdtsc",
    "shl rdx, 32",
    "lea r14, [rdx + rax]",
    "mov eax, 29",
    "call 5f",
    "mov eax, 31",
    "call 5f",
    "mov eax, 32",
    "call 5f",
    "mov eax, 30",
    "call 5f",
    "rdtsc",
    "shl rdx, 32",
    "add rax, rdx",
    "sub rax, r14",
    "add [rbx + 0x1018], rax",
    "cmp rax, r13",
    "cmova r13, rax",
    "dec r12",
    "jnz 3b",
    "mov eax, 22",
    "syscall",
    "mov [rbx + 0x1008], rdx",
    "mov [rbx + 0x1010], r13",
    "sub rsp, 0x68",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "lea rax, [rbx + 0x1000]",
    "mov [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x38], 32",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 8",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov r10, -1",
    "mov edx, ebp",
    "mov eax, 1",
    "syscall",
    "ud2",
    "5: mov r10d, 16",
    "lea rdx, [rbx + 0x1aa0]",
    "syscall",
    "cmp eax, 1",
    "sbb ebp, -1",
    "ret",
    // It waits for a thread that never ends: itself.
    "6: mov r10, -2",
    "mov rdx, -1",
    "mov eax, 14",
    "syscall",
    "ud2",
    "7: inc rax",
    "jmp 7b",
);
/// Whoever asks makes one question for each of the two, and sleeps until it's answered. The other one sleeps again after each answer.
#[test]
fn a_round_has_its_price() {
    alone(|| {
        const ROUNDS: u64 = 1000;
        let counts = |rounds| {
            // One CPU, and the other thread only waits.
            let machine = machine(1);
            let end = run(&machine, as_go(rounds, 1, 0)).end;
            let how = How::Exited;
            assert_eq!(end, End { how, code: 0 }, "a call has failed");
            nothing_is_left(machine).kernel
        };
        let runs = [counts(ROUNDS), counts(2 * ROUNDS)];
        // If the clock ends somebody's turn, the two may meet at another place, for one call or sleep more or less.
        const MEETS_ELSEWHERE: Cut = Cut { less: 1, more: 1 };
        for (what, each, cut) in [
            (Count::Copy, 9, Cut::CHANGES_NOTHING),
            (Count::PieceOut, 2, Cut::CHANGES_NOTHING),
            (Count::PieceBack, 2, Cut::CHANGES_NOTHING),
            (Count::Call, 4, MEETS_ELSEWHERE),
            (Count::Slept, 4, MEETS_ELSEWHERE),
        ] {
            let did = runs.each_ref().map(|run| Did::of(run, what));
            // One more or less in every round is so many, and the cuts can't hide that.
            let cuts = did[0].cuts + did[1].cuts;
            assert!(
                cuts < ROUNDS as i64 / 2,
                "{cuts} cuts are too many to judge"
            );
            let its = cut.each_did(ROUNDS as i64, did, each);
            assert_eq!(
                its,
                Ok(()),
                "{what:?} in each round, not {each}, with {cuts} cuts"
            );
        }
    })
}

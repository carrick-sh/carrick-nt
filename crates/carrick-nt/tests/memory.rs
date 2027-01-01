//! What a program does with its addresses, as the kernel has it. What a program for Windows sees of it, `windows.rs` compares with real Windows,
//! and that recording (`memory_pages.json`) has every status here as an error of Win32.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{How, LaunchSpec, Stdin};
use carrick_arch::PAGE;
use carrick_mem::POCKET_CAP;
use carrick_nt_abi::{MemoryInformation, NtServiceId, NtStatus};
use common::*;
use ours::*;
use std::iter;

const SUCCESS: u64 = 0;
const fn status(of: NtStatus) -> u64 {
    of.as_u32() as u64
}
const TAKEN: u64 = status(NtStatus::STATUS_CONFLICTING_ADDRESSES);
const NOT_THERE: u64 = status(NtStatus::STATUS_NOT_COMMITTED);
const NOBODYS: u64 = status(NtStatus::STATUS_MEMORY_NOT_ALLOCATED);
const NOT_ITS_FIRST: u64 = status(NtStatus::STATUS_FREE_VM_NOT_AT_BASE);
const NOT_LIKE_THAT: u64 = status(NtStatus::STATUS_UNABLE_TO_FREE_VM);
const UNWRITTEN: u64 = status(NtStatus::STATUS_NOT_IMPLEMENTED);
const OUTPUT: u64 = 8;

/// Far from everything that these programs begin with.
const AT: u64 = 0x5000_0000;
const LEN: u64 = PAGE as u64;
/// Another region right behind the first one.
const NEXT: u64 = AT + STEP;
const COMMIT: u64 = 0x1000;
const RESERVE: u64 = 0x2000;
const BOTH: u64 = RESERVE | COMMIT;
const DECOMMIT: u64 = 0x4000;
const RELEASE: u64 = 0x8000;
const READ: u64 = 2;
const WRITE: u64 = 4;
const GUARD: u64 = 0x100;

fn allocate(at: u64, bytes: u64, how: u64, protection: u64) -> Asks {
    asks(
        NtServiceId::AllocatesMemory,
        [at, bytes, how | UPPER, protection | UPPER],
    )
}
/// The upper half of a number with 32 bits means nothing.
const UPPER: u64 = 0xdead_beef_0000_0000;
fn free(at: u64, bytes: u64, how: u64) -> Asks {
    asks(NtServiceId::FreesMemory, [at, bytes, how | UPPER])
}
/// The old protection goes to the first bytes of [`BLOCKS`].
fn protect(at: u64, bytes: u64, protection: u64) -> Asks {
    asks(
        NtServiceId::ProtectsMemory,
        [at, bytes, protection | UPPER, BLOCKS],
    )
}
fn tell(at: u64, to: u64) -> Asks {
    asks(NtServiceId::TellsMemory, [at, to])
}
/// So long is each answer.
const TOLD: u64 = 48;
/// Where the answer with this number goes.
fn answer(nth: u64) -> u64 {
    BLOCKS + 0x100 + TOLD * nth
}
/// What it says: the first page, where its region begins, the length, the state, and the protection.
fn told(found: &Found, nth: u64) -> [u64; 5] {
    let at = answer(nth);
    let ([base, region], [_, len], [state, _]) =
        (found.block(at), found.block(at + 16), found.block(at + 32));
    [base, region, len, state & u64::from(u32::MAX), state >> 32]
}
const FREE: u64 = MemoryInformation::FREE as u64;

/// It's there with the first call, and all of it goes with the last one.
#[test]
fn a_region_comes_and_goes() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT + 0x2345, LEN, RESERVE, WRITE),
            tell(AT + 0x1234, answer(0)),
            allocate(AT + 5 * LEN, LEN, RESERVE, WRITE),
            free(AT + LEN, 0, RELEASE),
            free(AT, LEN, RELEASE),
            free(AT, 0, RELEASE),
            tell(AT, answer(1)),
            free(AT, 0, RELEASE),
            free(AT, 0, DECOMMIT),
            // Any place will do, and twice.
            allocate(0, 1, COMMIT, WRITE),
            allocate(0, 1, BOTH, WRITE),
            allocate(AT + 0x2345, 0, RESERVE, WRITE),
            allocate(AT, 0, RESERVE, WRITE),
            allocate(0, 0, BOTH, WRITE),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let its = &found.answers;
        assert_eq!(its[..3], [SUCCESS, SUCCESS, TAKEN]);
        assert_eq!(its[3], NOT_ITS_FIRST, "a region goes from its middle");
        let invalid = status(NtStatus::STATUS_INVALID_PARAMETER);
        assert_eq!(its[11..], [invalid; 3], "a region of no bytes");
        assert_eq!(
            its[4..11],
            [
                invalid, SUCCESS, SUCCESS, NOBODYS, NOBODYS, SUCCESS, SUCCESS
            ]
        );
        // Its address is rounded down to 64 KiB, and it goes as far as the page of its last byte.
        assert_eq!(found.more[0][0], AT);
        let state = MemoryInformation::RESERVED.into();
        assert_eq!(told(&found, 0), [AT + LEN, AT, 3 * LEN, state, 0]);
        assert_eq!(told(&found, 1)[..2], [AT, 0]);
        assert_eq!(told(&found, 1)[3..], [FREE, 1]);
        let [first, second] = [9, 10].map(|nth: usize| found.more[nth][0]);
        assert!(first != second && first % STEP == 0 && second % STEP == 0);
        nothing_is_left(machine);
    })
}
/// They look alike, and nothing goes from one into the other.
#[test]
fn two_regions_side_by_side() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT, STEP, BOTH, WRITE),
            allocate(NEXT, STEP, BOTH, WRITE),
            allocate(NEXT - LEN, 2 * LEN, COMMIT, WRITE),
            protect(NEXT - LEN, 2 * LEN, READ),
            free(NEXT - LEN, 2 * LEN, DECOMMIT),
            tell(AT, answer(0)),
            free(AT, 0, RELEASE),
            tell(NEXT, answer(1)),
            tell(AT, answer(2)),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let border = [TAKEN, TAKEN, NOT_LIKE_THAT];
        assert_eq!(found.answers[2..5], border, "a call goes over the border");
        assert_eq!(found.answers[..2], [SUCCESS; 2]);
        assert_eq!(found.answers[5..], [SUCCESS; 4]);
        let state = MemoryInformation::COMMITTED.into();
        assert_eq!(told(&found, 0), [AT, AT, STEP, state, WRITE]);
        assert_eq!(told(&found, 1), [NEXT, NEXT, STEP, state, WRITE]);
        assert_eq!(told(&found, 2), [AT, 0, STEP, FREE, 1]);
        nothing_is_left(machine);
    })
}
/// An answer of the kernel's goes into the page, and the program writes that to its output.
#[test]
fn a_page_keeps_its_bytes() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT, 2 * LEN, RESERVE, WRITE),
            allocate(AT, LEN, COMMIT, WRITE),
            tell(AT, AT),
            allocate(AT, 2 * LEN, COMMIT, READ),
            Asks::write(OUTPUT, AT, 8, BLOCKS),
            tell(AT, AT),
            free(AT, LEN, DECOMMIT),
            Asks::write(OUTPUT, AT, 8, BLOCKS),
            allocate(AT, LEN, COMMIT, WRITE),
            Asks::write(OUTPUT, AT, 8, BLOCKS),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let nowhere = status(NtStatus::STATUS_ACCESS_VIOLATION);
        let mut says = [SUCCESS; 10];
        // It may only be read now, and then it isn't there.
        (says[5], says[7]) = (nowhere, nowhere);
        assert_eq!(found.answers, says);
        let bytes: Vec<_> = found.stdout.chunks(8).map(word).collect();
        assert_eq!(bytes, [AT, 0], "a byte that the program has written");
        nothing_is_left(machine);
    })
}
#[test]
fn a_new_protection_is_for_all_or_none() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT, STEP, RESERVE, WRITE),
            allocate(AT, LEN, COMMIT, WRITE),
            protect(AT, 2 * LEN, READ),
            tell(AT, answer(0)),
            protect(AT, LEN, READ),
            tell(AT, answer(1)),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let [before, after] = [0, 1].map(|nth| told(&found, nth)[4]);
        assert_eq!(before, WRITE, "a page has changed, and the call has failed");
        assert_eq!(found.answers[2], NOT_THERE);
        assert_eq!(after, READ);
        assert_eq!(found.block(BLOCKS)[0], WRITE, "the old protection");
        nothing_is_left(machine);
    })
}
/// The first thread that a program makes has the highest place that there is. This is the lowest address of its stack.
const STACKS: u64 = 0x7fff_fffd_0000;
/// A thread's stack and its block are regions, and only the thread's end takes them. The first thread's stay as long as the process.
#[test]
fn a_program_cant_take_a_threads_memory() {
    alone(|| {
        let machine = machine(1);
        let (what, all) = beside(&[], touches_a_guard(), || {
            vec![
                // It never takes a step.
                asks(NtServiceId::MakesStoppedThread, [behind(), 0, 0, STEP]),
                tell(STACKS, answer(0)),
                free(STACKS, 0, RELEASE),
                free(STACKS, LEN, DECOMMIT),
            ]
        });
        let found = found(&all, run(&machine, what));
        assert_eq!(found.answers, [SUCCESS, SUCCESS, UNWRITTEN, UNWRITTEN]);
        let state = MemoryInformation::COMMITTED.into();
        assert_eq!(told(&found, 0), [STACKS, STACKS, STEP, state, WRITE]);

        let all = [
            free(THREAD, 0, RELEASE),
            free(STACK, LEN, DECOMMIT),
            free(STACK, 0, RELEASE),
        ];
        let output = run(&machine, calls(&all));
        assert_eq!(output.end, DONE, "the first thread's stack has gone");
        assert_eq!(ours::found(&all, output).answers, [UNWRITTEN; 3]);
        nothing_is_left(machine);
    })
}

const ALLOCATES: u32 = NtServiceId::AllocatesMemory.as_u32();
// It makes a guard page and touches it. If nothing happens, it ends with 0.
code!(
    touches_a_guard,
    "mov r10d, 0x50000000",
    "mov edx, 0x1000",
    "mov r8d, 0x3000",
    "mov r9d, 0x104",
    concat!("mov eax, ", 34),
    "syscall",
    "mov al, [r10]",
    "mov r10, -1",
    "xor edx, edx",
    "mov eax, 1",
    "syscall",
    "ud2",
);
const _: () = assert!(ALLOCATES == 34, "the program above makes another call");
// The first time it notes the exception's code, touches the page again, and ends with that code. The second time it ends with 2.
code!(
    touches_it_again,
    "mov edx, 2",
    "xchg esi, edx",
    "cmp edx, 2",
    "mov edx, 2",
    "je 3f",
    "mov ebx, [rcx]",
    "mov eax, 0x50000000",
    "mov al, [rax]",
    "mov edx, ebx",
    "3: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
#[test]
fn a_guard_page_alarms_once() {
    alone(|| {
        let machine = machine(1);
        let what = program_that_hears(touches_a_guard(), touches_it_again(), DATA, THREAD, &[], 1);
        let end = run(&machine, what).end;
        assert_ne!(end.code, 0, "nobody hears of the first touch");
        assert_ne!(end.code, 2, "the second touch");
        let alarm = NtStatus::STATUS_GUARD_PAGE_VIOLATION.as_u32();
        assert_eq!((end.how, end.code), (How::Exited, alarm));
        nothing_is_left(machine);
    })
}
/// `WriteFile` uses the guard up, and the program hears nothing of it (`memory_rules.json`).
#[test]
fn a_write_from_a_guard_page() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT, 2 * LEN, BOTH, WRITE | GUARD),
            tell(AT, answer(0)),
            Asks::write(OUTPUT, AT + LEN - 4, 8, BLOCKS),
            tell(AT, answer(1)),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers, [SUCCESS; 4], "a write from a guard page");
        assert_eq!(found.stdout, [0; 8]);
        let [before, after] = [0, 1].map(|nth| told(&found, nth)[4]);
        assert_eq!([before, after], [WRITE | GUARD, WRITE]);
        nothing_is_left(machine);
    })
}
/// Each page is a guard page as something goes there. The program hears of that, and finds an ordinary page the next time. Real Windows says so
/// of the first and the third (`memory_pages.json`, `memory_rules.json`).
#[test]
fn an_answer_uses_a_guard_up() {
    let port = 16;
    let first = |nth| AT + nth * LEN;
    let calls = [
        ("VirtualQuery's answer", tell(CODE, first(0))),
        (
            "a list of packets",
            asks(NtServiceId::TakesPackets, [port, first(1), 1, 0]),
        ),
        (
            "what a read brings",
            Asks {
                number: NtServiceId::NtReadFile.as_u32().into(),
                ..Asks::write(4, first(2), 8, BLOCKS)
            },
        ),
        (
            "a thread's registers",
            asks(NtServiceId::TellsRegisters, [u64::MAX - 1, first(3)]),
        ),
    ];
    alone(move || {
        let machine = machine(1);
        let mut all = vec![
            asks(NtServiceId::MakesPort, []),
            asks(NtServiceId::PutsPacket, [port, 1, 2, 3]),
            allocate(AT, calls.len() as u64 * LEN, BOTH, WRITE | GUARD),
        ];
        let mut expected = vec![
            (NtStatus::STATUS_SUCCESS, "a port"),
            (NtStatus::STATUS_SUCCESS, "a packet"),
            (NtStatus::STATUS_SUCCESS, "four guard pages"),
        ];
        for (what, call) in calls {
            all.extend([call; 2]);
            expected.extend([
                (NtStatus::STATUS_GUARD_PAGE_VIOLATION, what),
                (NtStatus::STATUS_SUCCESS, what),
            ])
        }
        let what = LaunchSpec {
            stdin: Stdin::Bytes(b"abcdefgh".to_vec()),
            ..ours::calls(&all)
        };
        expect(&found(&all, run(&machine, what)), &expected);
        nothing_is_left(machine);
    })
}
/// `memory_pages.json` has each flag alone.
#[test]
fn a_flag_that_means_nothing() {
    const WRONG: u64 = status(NtStatus::STATUS_INVALID_PARAMETER);
    alone(|| {
        let machine = machine(1);
        let flags = [0x1, 0x20, 0x20_0000, 0x40, 0x4000_0000];
        let all = flags.map(|flag| allocate(0, LEN, BOTH | flag, WRITE));
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(
            found.answers[..3],
            [SUCCESS; 3],
            "a flag that Windows doesn't mind"
        );
        assert_eq!(
            found.answers[3..],
            [WRONG; 2],
            "a flag that isn't let through"
        );
        nothing_is_left(machine);
    })
}
/// The program touches each of its pages, and from then on so much less is free. But a CPU may have had a few of them ready, and those counted as
/// taken before.
#[test]
fn a_program_hears_what_it_has_taken() {
    const PAGES: u64 = 64;
    const READY: u64 = POCKET_CAP.bytes();
    alone(|| {
        let machine = machine(1);
        let free = asks(NtServiceId::TellsFreeMemory, [0; 3]);
        let mut all = vec![allocate(AT, PAGES * LEN, BOTH, WRITE), free];
        // Each answer lies on two pages.
        all.extend(
            (1..PAGES)
                .step_by(2)
                .map(|nth| tell(AT, AT + nth * LEN - TOLD / 2)),
        );
        all.push(asks(NtServiceId::TellsFreeMemory, [0; 3]));
        let found = found(&all, run(&machine, calls(&all)));
        assert!(found.answers.iter().all(|its| *its == SUCCESS));
        let [memory, before] = found.more[1];
        let [still, after] = *found.more.last().expect("the last one");
        assert_eq!(memory, still, "the machine has as much as before");
        assert!(before < memory, "all of it is free");
        let less = before.saturating_sub(after);
        assert!(
            less >= PAGES * LEN - READY,
            "it took 256 KiB, and {less} bytes are gone"
        );
        nothing_is_left(machine);
    })
}
/// It takes 32 pages and gives them back. They were there at most, and they aren't there now.
#[test]
fn a_program_hears_what_it_has_used() {
    const PAGES: u64 = 32;
    alone(|| {
        let machine = machine(1);
        let used = |nth: u64| asks(NtServiceId::TellsUse, [answer(2 * nth)]);
        let mut all = vec![allocate(AT, PAGES * LEN, BOTH, WRITE), used(0)];
        all.extend((0..PAGES).map(|nth| tell(AT, AT + nth * LEN)));
        all.extend([used(1), free(AT, 0, RELEASE), used(2)]);
        all.push(asks(NtServiceId::TellsUse, [AT]));
        let found = found(&all, run(&machine, calls(&all)));
        let (nowhere, others) = found.answers.split_last().expect("the last one");
        assert!(others.iter().all(|its| *its == SUCCESS));
        assert_eq!(*nowhere, status(NtStatus::STATUS_ACCESS_VIOLATION));
        let [before, with, after] = [0, 1, 2].map(|nth| {
            let at = answer(2 * nth);
            let ([there, most], [holds, brought]) = (found.block(at), found.block(at + 16));
            assert!(most >= there, "less than there is now");
            (there, most, holds, brought)
        });
        let more = PAGES * LEN;
        assert!(with.0 >= before.0 + more, "32 pages are there");
        assert!(with.2 >= before.2 + more, "it holds them");
        // Here the kernel itself touches all of them. The program's own first steps are another matter.
        assert!(before.3 > 0, "somebody has brought its first pages");
        assert!(after.0 + more <= with.0, "they are gone");
        assert!(after.1 >= with.0, "and they were there");
        nothing_is_left(machine);
    })
}
/// How often it has written, and how many bytes that were.
fn has_written(found: &Found, at: u64) -> [u64; 2] {
    let ([_, writes], [_, bytes]) = (found.block(at + 48), found.block(at + 64));
    [writes, bytes]
}
#[test]
fn a_program_hears_what_it_has_written() {
    const BYTES: u64 = 100;
    alone(|| {
        let machine = machine(1);
        let used = |nth: u64| asks(NtServiceId::TellsUse, [answer(2 * nth)]);
        let write = |handle| Asks::write(handle, DATA, BYTES, BLOCKS);
        // Its second write is refused, because nobody has that handle.
        let all = [used(0), write(8), used(1), write(0x7000), used(2)];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers[..3], [SUCCESS; 3]);
        assert_eq!(found.stdout.len() as u64, BYTES);
        let [before, with, after] = [0, 1, 2].map(|nth| has_written(&found, answer(2 * nth)));
        assert_eq!(before, [0, 0], "it has written nothing yet");
        assert_eq!(with, [1, BYTES], "one write, and all of its bytes");
        assert_eq!(after, with, "a write that is refused is none");
        nothing_is_left(machine);
    })
}
// A second or less, and no call.
code!(computes, "mov eax, 1000000000", "2: dec eax", "jnz 2b");
/// `process.cpuUsage()` in Node says both, and they are for different things. This program does nothing but compute for a long time.
#[test]
fn a_program_hears_who_has_worked() {
    alone(|| {
        let machine = machine(1);
        let (what, all) = beside(computes(), &[], || {
            vec![asks(NtServiceId::TellsUse, [answer(0)])]
        });
        let found = found(&all, run(&machine, what));
        assert_eq!(found.answers, [SUCCESS]);
        let [in_program, in_kernel] = found.block(answer(0) + 32);
        assert!(
            in_program > in_kernel,
            "the kernel has worked longer than the program: {in_kernel} and {in_program}"
        );
        nothing_is_left(machine);
    })
}
/// `memory_pages.json`.
#[test]
fn a_protection_may_take_its_own_answer_away() {
    alone(|| {
        let machine = machine(1);
        let all = [
            allocate(AT, LEN, BOTH, WRITE),
            asks(NtServiceId::ProtectsMemory, [AT, LEN, READ, AT]),
            tell(AT, answer(0)),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers, [SUCCESS; 3], "it has worked all the same");
        assert_eq!(told(&found, 0)[4], READ);
        nothing_is_left(machine);
    })
}

/// Of 1 GiB, only the pages that get bytes need memory. The machine has an eighth of that, so the pages come in pieces that fit one by one.
#[test]
fn more_room_than_memory() {
    const LONG: u64 = 1 << 30;
    // Below 4 GiB there isn't so much behind the other places: the page with the time lies there.
    const FAR: u64 = 1 << 32;
    const PIECE: u64 = LONG / 16;
    let port = 16;
    alone(move || {
        let machine = machine(1);
        let pieces = (0..16).map(|nth| allocate(FAR + nth * PIECE, PIECE, COMMIT, WRITE));
        let rest = [
            asks(NtServiceId::MakesPort, []),
            asks(NtServiceId::PutsPacket, [port, 1, 2, 3]),
            read(FAR, LONG),
            asks(NtServiceId::TakesPackets, [port, FAR, LONG / 32, 0]),
        ];
        let region = allocate(FAR, LONG, RESERVE, WRITE);
        let all: Vec<_> = iter::once(region).chain(pieces).chain(rest).collect();
        let what = LaunchSpec {
            stdin: Stdin::Bytes(b"abc".to_vec()),
            ..ours::calls(&all)
        };
        let output = run(&machine, what);
        let how = output.end.how;
        assert_eq!(
            how,
            How::Exited,
            "three bytes need more memory than there is"
        );
        let pieces = ["a piece of it"; 16];
        let rest = [
            "a port",
            "a packet",
            "a read of three bytes",
            "a list of one packet",
        ];
        let all_of_them = ["a long region"].into_iter().chain(pieces).chain(rest);
        let expected: Vec<_> = all_of_them
            .map(|or| (NtStatus::STATUS_SUCCESS, or))
            .collect();
        expect(&found(&all, output), &expected);
        nothing_is_left(machine);
    })
}
fn read(to: u64, len: u64) -> Asks {
    Asks {
        number: NtServiceId::NtReadFile.as_u32().into(),
        ..Asks::write(4, to, len, BLOCKS)
    }
}
/// The first page and the last one are right. Three bytes would fit into the first one, and the last read has all of them.
#[test]
fn a_buffer_with_a_hole() {
    const NO: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
    const YES: NtStatus = NtStatus::STATUS_SUCCESS;
    let far = AT + 4 * STEP;
    let cases = [
        (allocate(AT, 3 * LEN, BOTH, WRITE), YES, "three pages"),
        (allocate(far, LEN, BOTH, WRITE), YES, "one further on"),
        (
            read(AT, far + LEN - AT),
            NO,
            "over a hole between two regions",
        ),
        (
            read(AT + 2 * LEN, far - AT),
            NO,
            "the same, from the last page on",
        ),
        (protect(AT + LEN, LEN, READ), YES, "one can only be read"),
        (read(AT, 3 * LEN), NO, "a page that can only be read"),
        (free(AT + LEN, LEN, DECOMMIT), YES, "one goes"),
        (read(AT, 3 * LEN), NO, "a page that is only reserved"),
        (allocate(AT + LEN, LEN, COMMIT, WRITE), YES, "it comes back"),
        (read(AT + 1, 3 * LEN - 1), YES, "a right one"),
    ];
    alone(move || {
        let machine = machine(1);
        let all = cases.map(|(asks, ..)| asks);
        let what = LaunchSpec {
            stdin: Stdin::Bytes(b"abc".to_vec()),
            ..ours::calls(&all)
        };
        let found = found(&all, run(&machine, what));
        expect(&found, &cases.map(|(_, status, what)| (status, what)));
        assert_eq!(found.block(BLOCKS)[1], 3, "a wrong read has taken some");
        nothing_is_left(machine);
    })
}

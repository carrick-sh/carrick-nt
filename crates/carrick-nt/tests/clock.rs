//! The page in which a program reads the time by itself (`KUSER_SHARED_DATA`). Real Windows was asked about it in `memory_rules.json`, under "the
//! shared page". That program also needs pipes and views, so it can't run here yet, and these ask the same.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::How;
use carrick_arch::PAGE;
use carrick_nt_abi::{MemoryInformation, NtServiceId, NtStatus};
use carrick_nt_payload::CLOCK;
use carrick_wire::Cursor;
use common::*;
use ours::*;

const OUTPUT: u64 = 8;
const LEN: u64 = PAGE as u64;
const READ: u64 = 2;
const WRITE: u64 = 4;
const UNWRITTEN: u64 = NtStatus::STATUS_NOT_IMPLEMENTED.as_u32() as u64;

fn tell(at: u64, to: u64) -> Asks {
    asks(NtServiceId::TellsMemory, [at, to])
}
/// A number of 64 bits, and its upper half again behind it.
fn time(page: &[u8], at: usize) -> u64 {
    let halves: [u32; 3] = Cursor::new(&page[at..]).take().expect("three halves");
    let [low, high, again] = halves.map(u64::from);
    assert_eq!(high, again, "halves of two times");
    high << 32 | low
}

/// The page is where Windows has it, and `VirtualQuery` says the same of it. Its times are those that the kernel tells whoever asks.
#[test]
fn a_program_reads_the_time_from_a_page() {
    alone(|| {
        let machine = machine(1);
        let its_time = asks(NtServiceId::TellsTime, [0]);
        let all = [
            tell(CLOCK + 0x14, BLOCKS + 0x100),
            its_time,
            Asks::write(OUTPUT, CLOCK, LEN, BLOCKS),
            its_time,
        ];
        let found = found(&all, run(&machine, calls(&all)));
        let page = &found.stdout;
        assert_eq!(page.len(), PAGE, "there is no page with the time");
        assert_eq!(found.answers, [0u64; 4]);
        let told = [0, 16, 32].map(|nth| found.block(BLOCKS + 0x100 + nth));
        let state = u64::from(MemoryInformation::COMMITTED) | READ << 32;
        let private = u64::from(MemoryInformation::PRIVATE);
        assert_eq!(told[0], [CLOCK; 2]);
        assert_eq!(told[1], [READ, LEN]);
        assert_eq!(
            [told[2][0], told[2][1] & u64::from(u32::MAX)],
            [state, private]
        );
        // The kernel writes it again once it's a millisecond old, on the way back to the program. Whoever asks later hears nothing earlier.
        const OLD: u64 = 10_000;
        let (before, after) = (found.more[1], found.more[3]);
        for (what, nth, at) in [("the counter's time", 0, 8), ("the wall's time", 1, 0x14)] {
            let its = time(page, at);
            let may_be = before[nth].saturating_sub(OLD)..=after[nth];
            assert!(may_be.contains(&its), "{what}: {its} isn't in {may_be:?}");
        }
        // Nothing else stands there.
        assert_eq!(page[..8], [0u8; 8]);
        assert!(page[0x20..].iter().all(|byte| *byte == 0));
        nothing_is_left(machine);
    })
}

/// A program waits for a timer, and then reads the page. Without a word from the timer the page may be a millisecond old, and a round here is much
/// shorter. The page counts from the same counter as the kernel's answer.
#[test]
fn a_timer_is_never_ahead_of_the_page() {
    const TIMER: u64 = 16;
    const FOR_EVER: u64 = u32::MAX as u64;
    // So many units of 100 ns after it is set.
    const LATER: u64 = 100;
    const ROUNDS: usize = 10;
    alone(|| {
        let machine = machine(1);
        let round = [
            asks(NtServiceId::TellsTime, [0]),
            asks(NtServiceId::SetsTimer, [TIMER, LATER.wrapping_neg(), 0]),
            asks(NtServiceId::WaitsForOne, [TIMER, FOR_EVER]),
            Asks::write(OUTPUT, CLOCK, SHOWN as u64, BLOCKS),
        ];
        const SHOWN: usize = 0x20;
        let mut all = vec![asks(NtServiceId::MakesTimer, [0])];
        all.extend(std::iter::repeat_n(round, ROUNDS).flatten());
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers, vec![0u64; all.len()]);
        assert_eq!(found.more[0][0], TIMER);
        let pages = found.stdout.chunks_exact(SHOWN);
        assert_eq!(pages.len(), ROUNDS);
        for (nth, page) in pages.enumerate() {
            let [before, _] = found.more[1 + nth * round.len()];
            let its = time(page, 8);
            assert!(
                before + LATER <= its,
                "the page is behind the timer: {its}, and it was {before} before that"
            );
        }
        nothing_is_left(machine);
    })
}

// It makes no call until 20 ms are over by the page, or until it has looked 2^26 times. That takes longer on any CPU.
code!(
    looks_at_the_clock,
    "mov r8, 0x7ffe0008",
    "mov r9, [r8]",
    "xor edx, edx",
    "mov ecx, 1 << 26",
    "2: pause",
    "mov rax, [r8]",
    "sub rax, r9",
    "cmp rax, 200000",
    "jae 3f",
    "dec ecx",
    "jnz 2b",
    "inc edx",
    "3: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// Nothing brings such a program into the kernel but an alarm of the core's.
#[test]
fn time_goes_on_while_a_program_computes() {
    alone(|| {
        let machine = machine(1);
        let what = program(looks_at_the_clock(), DATA, THREAD, &[]);
        let end = run(&machine, what).end;
        assert_eq!(
            (end.how, end.code),
            (How::Exited, 0),
            "the time stood still"
        );
        nothing_is_left(machine);
    })
}

code!(
    writes_to_the_clock,
    "mov r8, 0x7ffe0008",
    "mov qword ptr [r8], 1",
    "ud2",
);
/// It can't be written, given away or changed, neither by an instruction nor by a call.
#[test]
fn nobody_changes_the_page_with_the_time() {
    const COMMIT: u64 = 0x1000;
    const DECOMMIT: u64 = 0x4000;
    const RELEASE: u64 = 0x8000;
    alone(|| {
        let machine = machine(1);
        let all = [
            asks(NtServiceId::FreesMemory, [CLOCK, 0, RELEASE]),
            asks(NtServiceId::FreesMemory, [CLOCK, LEN, DECOMMIT]),
            asks(NtServiceId::AllocatesMemory, [CLOCK, LEN, COMMIT, WRITE]),
            asks(NtServiceId::ProtectsMemory, [CLOCK, LEN, WRITE, BLOCKS]),
            tell(CODE, CLOCK),
            Asks::write(OUTPUT, CLOCK, LEN, BLOCKS),
        ];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers[0], UNWRITTEN, "it goes");
        assert_eq!(found.answers[1..4], [UNWRITTEN; 3]);
        let refused = NtStatus::STATUS_ACCESS_VIOLATION.as_u32();
        assert_eq!(found.answers[4], u64::from(refused), "a call writes there");
        assert_eq!(found.answers[5], 0);
        assert_ne!(time(&found.stdout, 8), 0);
        let what = program(writes_to_the_clock(), DATA, THREAD, &[]);
        assert_eq!(
            run(&machine, what).end.code,
            refused,
            "a program writes there"
        );
        nothing_is_left(machine);
    })
}

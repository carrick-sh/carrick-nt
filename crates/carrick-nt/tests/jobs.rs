//! Jobs: programs that end with the last handle of what holds them together. What the guest kernel's own tests can't show: that programs really end, and what each of them hears.
//!
//! Real Windows is asked by `child_ends.exe`. **Until its recording is there, two answers here are guesses:** with which code a program ends that its job has ended, and what one hears who puts a
//! program into the same job again. Both are one constant each, here and in the kernel.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How, LaunchSpec};
use carrick_arch::{PAGE, Rights};
use carrick_nt_abi::{ExtendedLimits, JobLimits, NtServiceId as Of, NtStatus};
use carrick_nt_payload::{Lie, Part, Region, Stretch};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

/// Waits for `child_ends.json`.
const ENDED_BY_ITS_JOB: u64 = 0;
/// The same.
const IS_IN_IT_ALREADY: NtStatus = NtStatus::STATUS_ACCESS_DENIED;

/// Where a program finds the limits that its calls say.
const LIMITS: u64 = DATA + 4 * PAGE as u64;
const LEN: u64 = size_of::<ExtendedLimits>() as u64;
const ITSELF: u64 = u64::MAX;
/// The third handle, and so on.
const fn nth(nth: u64) -> u64 {
    FIRST + 4 * nth
}
/// As [`with_a_list`], and each of these limits is a record of its own.
fn with(all: &[Asks], list: &[u8], limits: &[u32]) -> LaunchSpec {
    let mut data = data_with_a_list(1, all, list);
    for (nth, &flags) in limits.iter().enumerate() {
        let its = ExtendedLimits {
            flags,
            ..ExtendedLimits::with(JobLimits::NONE)
        };
        let at = (LIMITS - DATA) as usize + nth * LEN as usize;
        data[at..at + LEN as usize].copy_from_slice(bytes_of(&its));
    }
    program(makes_calls(), DATA, THREAD, &data)
}
const ENDS_ALL: u32 = JobLimits::ENDS_ALL.as_u32();
const CHILDREN_LEAVE: u32 = JobLimits::CHILDREN_LEAVE.as_u32();
fn makes_job() -> Asks {
    asks(Of::MakesJob, [])
}
/// The record is the one with this number.
fn limits(job: u64, nth: u64) -> Asks {
    asks(Of::LimitsJob, [job, LIMITS + nth * LEN, LEN])
}
fn joins(job: u64, program: u64) -> Asks {
    asks(Of::JoinsJob, [job, program])
}
fn is_in(program: u64, job: u64) -> Asks {
    asks(Of::IsInJob, [program, job])
}
fn closes(handle: u64) -> Asks {
    asks(Of::NtClose, [handle])
}
fn code_of(program: u64) -> Asks {
    asks(Of::TellsProcess, [program])
}

#[test]
fn a_job_ends_its_programs_with_its_last_handle() {
    alone(|| {
        let machine = machine(2);
        const JOB: u64 = FIRST;
        const CHILD: u64 = nth(1);
        const COPY: u64 = nth(3);
        let all = [
            makes_job(),
            limits(JOB, 0),
            starts(),
            joins(JOB, CHILD),
            is_in(CHILD, JOB),
            asks(Of::CopiesHandle, [JOB]),
            closes(JOB),
            is_in(CHILD, COPY),
            closes(COPY),
            waits_for(CHILD),
            code_of(CHILD),
        ];
        let its = found(
            &all,
            run(&machine, with(&all, &list_of(&[sleeps()]), &[ENDS_ALL])),
        );
        assert_eq!(its.more[5][0], COPY, "a second handle");
        assert_eq!(its.more[4][0], 1, "it's in the job");
        assert_eq!(its.more[7][0], 1, "a job has another handle");
        let mut expected = [(GOOD_CALL, "a call"); 11];
        expected[9].1 = "what ended it";
        expect(&its, &expected);
        assert_eq!(its.more[10][0], ENDED_BY_ITS_JOB, "its code");

        // Without the limit the program goes on, and is in no job any more. Somebody else ends it, and then the next job closes at once: the first word counts.
        let all = [
            makes_job(),
            starts(),
            joins(JOB, CHILD),
            closes(JOB),
            is_in(CHILD, 0),
            makes_job(),
            limits(JOB, 0),
            joins(JOB, CHILD),
            is_in(CHILD, 0),
            ends(CHILD, 5),
            closes(JOB),
            waits_for(CHILD),
            code_of(CHILD),
        ];
        let its = found(
            &all,
            run(&machine, with(&all, &list_of(&[sleeps()]), &[ENDS_ALL])),
        );
        expect(&its, &[(GOOD_CALL, "a call"); 13]);
        assert_eq!([its.more[4][0], its.more[8][0]], [0, 1], "in any job");
        assert_eq!(its.more[12][0], 5, "the first one who ends it is right");

        // It ends by itself, in its job, and leaves it.
        let all = [
            makes_job(),
            limits(JOB, 0),
            asks(Of::StartsProgram, [BLOCKS, 1]),
            joins(JOB, CHILD),
            asks(Of::LetsThreadGo, [nth(2)]),
            waits_for(CHILD),
            is_in(CHILD, JOB),
            closes(JOB),
            code_of(CHILD),
        ];
        let mut output = run(&machine, with(&all, &list_of(&[]), &[ENDS_ALL]));
        // What the new program has found comes first.
        output.stderr.bytes.drain(..PAGE);
        let its = found(&all, output);
        expect(&its, &[(GOOD_CALL, "a call"); 9]);
        assert_eq!(its.more[6][0], 0, "an ended program is in a job");
        assert_eq!(its.more[8][0], 77, "it keeps its own code");
        nothing_is_left(machine);
    })
}
/// The maker is in two jobs. One of them wants no new programs.
#[test]
fn a_new_program_is_in_its_makers_jobs() {
    alone(|| {
        let machine = machine(2);
        const TAKES_ALL: u64 = FIRST;
        const CHILDREN_STAY_OUT: u64 = SECOND;
        const CHILD: u64 = nth(2);
        let all = [
            makes_job(),
            joins(TAKES_ALL, ITSELF),
            makes_job(),
            limits(CHILDREN_STAY_OUT, 0),
            joins(CHILDREN_STAY_OUT, ITSELF),
            starts(),
            is_in(CHILD, TAKES_ALL),
            is_in(CHILD, CHILDREN_STAY_OUT),
            ends(CHILD, 5),
            waits_for(CHILD),
            limits(TAKES_ALL, 1),
        ];
        let sleeps = list_of(&[sleeps()]);
        let limits_of_both = [CHILDREN_LEAVE, ENDS_ALL];
        let its = found(&all, run(&machine, with(&all, &sleeps, &limits_of_both)));
        expect(&its, &[(GOOD_CALL, "a call"); 11]);
        let is_in_both = [its.more[6][0], its.more[7][0]];
        assert_eq!(is_in_both, [1, 0], "whether it's in its maker's job");

        // With the job both of them end, its maker in the middle of the call.
        let all = [
            makes_job(),
            limits(FIRST, 0),
            joins(FIRST, ITSELF),
            starts(),
            closes(FIRST),
        ];
        let output = run(&machine, with(&all, &sleeps, &[ENDS_ALL]));
        let code = u32::try_from(ENDED_BY_ITS_JOB).expect("a code");
        let how = How::Exited;
        assert_eq!(output.end, End { how, code }, "it has closed its own job");

        // This one has a part that isn't in its file, so it was in the job, and never began.
        let part = Part {
            pages: pages(CODE, 1),
            rights: Some(Rights {
                write: false,
                execute: true,
            }),
            begins: Some(Region::Own),
            bytes: Stretch::new(1 << 40, PAGE as u64).expect("a place in a file"),
            lie: Lie::InTheFile,
        };
        let all = [makes_job(), joins(FIRST, ITSELF), starts(), closes(FIRST)];
        let its = found(
            &all,
            run(&machine, with(&all, &with_parts(&[part], &[]), &[])),
        );
        let cannot_load = NtStatus::STATUS_INVALID_IMAGE_FORMAT;
        let expected = [
            (GOOD_CALL, "a job"),
            (GOOD_CALL, "it's in it"),
            (cannot_load, "it can't load"),
            (GOOD_CALL, "the job goes"),
        ];
        expect(&its, &expected);
        nothing_is_left(machine);
    })
}
/// `PROCESS_TERMINATE` and `PROCESS_SET_QUOTA`, and it takes both (Microsoft's page of `AssignProcessToJobObject`).
#[test]
fn who_can_be_put_into_a_job() {
    alone(|| {
        let machine = machine(2);
        const JOB: u64 = FIRST;
        const OTHER: u64 = SECOND;
        const CHILD: u64 = nth(2);
        const THREAD_OF_IT: u64 = nth(3);
        let copies = |rights| asks(Of::CopiesHandle, [CHILD, 0, 1, rights]);
        let denied = (NtStatus::STATUS_ACCESS_DENIED, "a handle with few rights");
        let good = (GOOD_CALL, "a call");
        let another_kind = (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "another kind");
        let nothing = (NtStatus::STATUS_INVALID_HANDLE, "no handle");
        let (all, expected): (Vec<_>, Vec<_>) = [
            (makes_job(), good),
            (makes_job(), good),
            (starts(), good),
            (copies(0x1), good),
            (copies(0x100), good),
            (copies(0x10_0000), good),
            (copies(0x101), good),
            (joins(OTHER, nth(4)), denied),
            (joins(OTHER, nth(5)), denied),
            (joins(OTHER, nth(6)), denied),
            (joins(OTHER, nth(7)), good),
            (is_in(nth(7), OTHER), denied),
            (joins(JOB, 0), nothing),
            (joins(0, CHILD), nothing),
            (joins(JOB, THREAD_OF_IT), another_kind),
            (joins(CHILD, CHILD), another_kind),
            (joins(JOB, CHILD), good),
            (joins(JOB, CHILD), (IS_IN_IT_ALREADY, "it's in it already")),
            (is_in(CHILD, JOB), good),
            (is_in(CHILD, OTHER), good),
            (ends(CHILD, 5), good),
            (waits_for(CHILD), good),
            (
                joins(JOB, CHILD),
                (NtStatus::STATUS_PROCESS_IS_TERMINATING, "it has ended"),
            ),
            (is_in(CHILD, 0), good),
        ]
        .into_iter()
        .unzip();
        let its = found(&all, run(&machine, with(&all, &list_of(&[sleeps()]), &[])));
        expect(&its, &expected);
        let said = [18, 19, 23].map(|nth: usize| its.more[nth][0]);
        assert_eq!(said, [1, 1, 0], "in both, and in none after its end");
        nothing_is_left(machine);
    })
}
#[test]
fn which_limits_a_job_takes() {
    alone(|| {
        let machine = machine(1);
        const AS_LIBUV: u32 = 0x3c00;
        const EVENT: u64 = SECOND;
        let tells = || asks(Of::TellsJob, [FIRST]);
        let long = |len| asks(Of::LimitsJob, [FIRST, LIMITS, len]);
        let good = (GOOD_CALL, "a call");
        let another_len = (NtStatus::STATUS_INFO_LENGTH_MISMATCH, "another length");
        let another_kind = (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "another kind");
        let (all, expected): (Vec<_>, Vec<_>) = [
            (makes_job(), good),
            (tells(), good),
            (limits(FIRST, 0), good),
            (tells(), good),
            (long(LEN - 1), another_len),
            (long(LEN + 1), another_len),
            (long(0), another_len),
            (
                limits(FIRST, 1),
                (
                    NtStatus::STATUS_INVALID_PARAMETER,
                    "a bit without a meaning",
                ),
            ),
            // Four programs at most. We don't have that.
            (
                limits(FIRST, 2),
                (NtStatus::STATUS_NOT_IMPLEMENTED, "a limit that isn't there"),
            ),
            (
                asks(Of::LimitsJob, [FIRST, 0, LEN]),
                (NtStatus::STATUS_ACCESS_VIOLATION, "there is no record"),
            ),
            (tells(), good),
            (limits(FIRST, 3), good),
            (tells(), good),
            (asks(Of::MakesEvent, [1, 0]), good),
            (limits(EVENT, 0), another_kind),
            (
                limits(0, 0),
                (NtStatus::STATUS_INVALID_HANDLE, "there is no job"),
            ),
            (waits_for(FIRST), another_kind),
        ]
        .into_iter()
        .unzip();
        let flags = [AS_LIBUV, 0x8000_0000, ENDS_ALL | 0x8, 0];
        let its = found(&all, run(&machine, with(&all, &[], &flags)));
        expect(&its, &expected);
        let said = [1, 3, 10, 12].map(|nth: usize| its.more[nth][0]);
        let as_libuv = u64::from(AS_LIBUV);
        assert_eq!(said, [0, as_libuv, as_libuv, 0], "which limits it has");
        nothing_is_left(machine);
    })
}

// It starts a program, makes a job for it, and starts the next one, which gets the only handle of that job. So each has the job of the one before it. After so
// many it ends the last one, and waits for the first. It ends with 1000 and the first one's code, or with 7 if a call fails.
code!(
    makes_a_chain,
    "mov rbx, rcx",
    "mov r12d, [rbx + 48]",
    "call 5f",
    "mov rbp, rsi",
    // At rsi is the newest one, and at r13 its job.
    "2: xor edx, edx",
    "mov eax, [rbx + 8]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r13, rdx",
    "mov r10, r13",
    "mov rdx, [rbx + 40]",
    "mov r8d, 144",
    "mov eax, [rbx + 12]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r10, r13",
    "mov edx, 1",
    "mov eax, [rbx + 16]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r10, r13",
    "mov rdx, rsi",
    "mov eax, [rbx + 20]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "call 5f",
    "mov r10, r13",
    "mov eax, [rbx + 24]",
    "syscall",
    "dec r12d",
    "jnz 2b",
    "mov r10, rsi",
    "mov edx, 5",
    "mov eax, 1",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r10, rbp",
    "mov edx, 60000",
    "mov eax, [rbx + 28]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r10, rbp",
    "mov eax, [rbx + 32]",
    "syscall",
    "add edx, 1000",
    "jmp 8f",
    "9: mov edx, 7",
    "8: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // Starts one.
    "5: mov r10, [rbx]",
    "xor edx, edx",
    "mov eax, [rbx + 36]",
    "syscall",
    "test eax, eax",
    "jnz 9b",
    "mov rsi, rdx",
    "ret",
);
/// Whoever closes a job only tells its programs. So however long the chain is, no kernel stack goes deeper with it.
#[test]
fn jobs_close_one_after_the_other() {
    alone(|| {
        const LINKS: u64 = 100;
        let machine = machine(2);
        let list = list_of(&[sleeps()]);
        let calls = [
            Of::MakesJob,
            Of::LimitsJob,
            Of::MarksHandle,
            Of::JoinsJob,
            Of::NtClose,
            Of::WaitsForOne,
            Of::TellsProcess,
            Of::StartsProgram,
        ];
        let mut data = bytes_of(&BLOCKS).to_vec();
        data.extend(calls.map(Of::as_u32).iter().flat_map(bytes_of));
        data.extend([LIMITS, LINKS].iter().flat_map(bytes_of));
        let mut all = data_with_a_list(1, &[], &list);
        all[..data.len()].copy_from_slice(&data);
        let limits = ExtendedLimits::with(JobLimits::ENDS_ALL);
        let at = (LIMITS - DATA) as usize;
        all[at..at + LEN as usize].copy_from_slice(bytes_of(&limits));
        let output = run(&machine, program(makes_a_chain(), DATA, THREAD, &all));
        let end = End {
            how: How::Exited,
            code: 1000 + ENDED_BY_ITS_JOB as u32,
        };
        assert_eq!(output.end, end, "a job in the chain hasn't closed");
        nothing_is_left(machine);
    })
}

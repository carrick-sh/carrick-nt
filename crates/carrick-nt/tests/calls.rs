//! The two calls, and how a program begins and ends, with a few instructions of our own and no file.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, Error, How, LaunchSpec, PersonalityName, StartError, Stdio};
use carrick_arch::PAGE;
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_linux_abi::LINUX;
use carrick_nt::NT;
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::{Count, bytes_of};
use common::*;
use ours::*;

const OUTPUT: u64 = 8;
const SUCCESS: u64 = 0;
const fn status(of: NtStatus) -> u64 {
    of.as_u32() as u64
}
const VIOLATION: u64 = status(NtStatus::STATUS_ACCESS_VIOLATION);
/// Nothing is mapped there.
const NOWHERE: u64 = 0x5000_0000;

// It compares what is behind GS with its argument, and asks how the CPU computes. The code has the two control words, and then 1 in the
// lowest bit if GS is right.
code!(
    looks,
    "mov rax, gs:[0x30]",
    "xor edx, edx",
    "cmp rax, rcx",
    "sete dl",
    "sub rsp, 16",
    "fnstcw [rsp]",
    "stmxcsr [rsp + 8]",
    "movzx eax, word ptr [rsp]",
    "shl eax, 16",
    "or edx, eax",
    "mov eax, [rsp + 8]",
    "shl eax, 1",
    "or edx, eax",
    "mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// "The x64 ABI considers the 53-bit precision" and "all exceptions masked", so 0x027f; and MXCSR is 0x1f80. `carrick_process_start` isn't there:
/// this is what the kernel itself gives.
#[test]
fn a_program_finds_its_thread_and_how_it_computes() {
    alone(|| {
        let machine = machine(1);
        let output = run(&machine, program(looks(), THREAD, THREAD, &[]));
        let End { how, code } = output.end;
        // With no base at all, the program can't even read there.
        let right = how == How::Exited && code & 1 == 1;
        assert!(
            right,
            "GS isn't at the thread's block: {how:?}, and {code:#x}"
        );
        assert!(
            code > 0xffff,
            "the exit code has lost some of its bits: {code:#x}"
        );
        assert_eq!(code >> 16, 0x027f, "the x87 control word");
        assert_eq!(code & 0xfffe, 0x1f80 << 1 & 0xfffe, "MXCSR");
        nothing_is_left(machine);
    })
}

#[test]
fn a_length_has_32_bits() {
    alone(|| {
        let machine = machine(1);
        let all = [Asks {
            // The text is in the program's own data: the word that says how many calls it makes.
            ..Asks::write(OUTPUT, DATA, 0xdead_beef_0000_0008, BLOCKS)
        }];
        let output = run(&machine, calls(&all));
        let found = found(&all, output);
        assert_eq!(
            found.answers,
            [SUCCESS],
            "the upper half of a length counts"
        );
        assert_eq!(found.stdout, bytes_of(&1u64));
        assert_eq!(found.block(BLOCKS), [SUCCESS, 8]);
        nothing_is_left(machine);
    })
}

/// More than a stream holds, in one call. Its data is the call's own words, and then zeros.
#[test]
fn a_long_write_goes_out_whole() {
    alone(|| {
        let machine = machine(1);
        let len = (DATA_PAGES * PAGE) as u64;
        let all = [Asks::write(OUTPUT, DATA, len, BLOCKS)];
        let output = run(&machine, calls(&all));
        let found = found(&all, output);
        assert_eq!(found.stdout.len() as u64, len, "some of it never came");
        assert_eq!(found.answers, [SUCCESS]);
        assert_eq!(found.block(BLOCKS), [SUCCESS, len]);
        nothing_is_left(machine);
    })
}

/// A program's keys come from these, so nobody may get the same ones again: not in the next call, and not in another process.
#[test]
fn random_bytes_never_come_twice() {
    alone(|| {
        let machine = machine(1);
        let mut came = Vec::new();
        for _ in 0..2 {
            let all = [(); 20].map(|()| asks(NtServiceId::GivesRandom, []));
            let found = found(&all, run(&machine, calls(&all)));
            assert_eq!(found.answers, [SUCCESS; 20]);
            came.extend(found.more);
        }
        for (nth, one) in came.iter().enumerate() {
            assert!(!came[..nth].contains(one), "16 bytes came twice");
        }
        let half = came.iter().any(|one| one.contains(&0));
        assert!(!half, "half of them are missing");
        nothing_is_left(machine);
    })
}

/// None of these stops the kernel, and none writes a byte.
#[test]
fn a_bad_handle_or_address_is_refused() {
    alone(|| {
        let machine = machine(1);
        let write = |handle, buffer, len| Asks::write(handle, buffer, len, BLOCKS);
        const INVALID: u64 = status(NtStatus::STATUS_INVALID_HANDLE);
        const DENIED: u64 = status(NtStatus::STATUS_ACCESS_DENIED);
        let cases = [
            ("a handle that nobody has", write(16, DATA, 8), INVALID),
            ("no handle", write(0, DATA, 8), INVALID),
            ("the process itself", write(u64::MAX, DATA, 8), INVALID),
            ("the input", write(4, DATA, 8), DENIED),
            ("nothing is there", write(OUTPUT, NOWHERE, 8), VIOLATION),
            ("the kernel's half", write(OUTPUT, 1 << 63, 8), VIOLATION),
            ("over the end", write(OUTPUT, u64::MAX, 8), VIOLATION),
            (
                "4 GiB less one",
                write(OUTPUT, NOWHERE, 0xffff_ffff),
                VIOLATION,
            ),
        ];
        let all = cases.map(|(_, asks, _)| asks);
        let output = run(&machine, calls(&all));
        let found = found(&all, output);
        for ((what, _, says), answer) in cases.iter().zip(&found.answers) {
            assert_eq!(answer, says, "{what}: {answer:#x}");
        }
        assert_eq!(found.stdout, b"", "something was written");
        assert_eq!(
            found.block(BLOCKS),
            [0, 0],
            "a call that failed says how much"
        );
        assert_eq!(found.end.code, 77);
        nothing_is_left(machine);
    })
}
/// No bytes go out if the status block isn't writable, matching `write_edges.json` from real Windows.
#[test]
fn a_status_block_that_isnt_there_is_refused() {
    alone(|| {
        let machine = machine(1);
        // The code can be read, and nobody may write there.
        let all = [NOWHERE, CODE, 1 << 63].map(|block| Asks::write(OUTPUT, DATA, 8, block));
        let output = run(&machine, calls(&all));
        let found = ours::found(&all, output);
        assert_eq!(found.answers, [VIOLATION; 3]);
        assert_eq!(
            found.stdout, b"",
            "bytes went out despite a bad status block"
        );
        nothing_is_left(machine);
    })
}

/// No bytes go out if only the first part of the buffer is mapped, matching `write_partial.json`
/// from real Windows (10+6 and 4096+1 bytes, to both a captured output and a pipe).
#[test]
fn a_partially_mapped_buffer_writes_nothing() {
    let receipt = OracleReceipt::from_file(root().join("tests/oracle/receipts/write_partial.json"))
        .expect("what Windows recorded for write_partial");
    let recorded = &receipt.execution.stdout_raw;
    for expected in [
        "partial 10+6: c0000005, block aaaaaaaa aaaaaaaa",
        "partial 4096+1: c0000005, block aaaaaaaa aaaaaaaa",
        "pipe partial 10+6: c0000005, block aaaaaaaa aaaaaaaa",
        "pipe avail after 10+6: 00000000",
        "pipe partial 4096+1: c0000005, block aaaaaaaa aaaaaaaa",
        "pipe avail after 4096+1: 00000000",
    ] {
        assert!(
            recorded.contains(expected),
            "write_partial.json missing expected line: {expected}"
        );
    }

    alone(|| {
        let machine = machine(1);
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        let cases = [
            // 10 mapped bytes at the end of DATA followed by 6 unmapped bytes.
            ("10+6", Asks::write(OUTPUT, end - 10, 16, BLOCKS)),
            // One full mapped page followed by 1 unmapped byte.
            (
                "4096+1",
                Asks::write(OUTPUT, end - PAGE as u64, PAGE as u64 + 1, BLOCKS),
            ),
            // Multiple mapped pages followed by 1 unmapped byte.
            (
                "3*4096+1",
                Asks::write(OUTPUT, end - 3 * PAGE as u64, 3 * PAGE as u64 + 1, BLOCKS),
            ),
        ];
        let all = cases.map(|(_, asks)| asks);
        let output = run(&machine, calls(&all));
        let found = found(&all, output);
        for ((what, _), answer) in cases.iter().zip(&found.answers) {
            assert_eq!(*answer, VIOLATION, "{what}: {answer:#x}");
        }
        assert_eq!(
            found.stdout, b"",
            "bytes went out despite a partially mapped buffer"
        );
        assert_eq!(
            found.block(BLOCKS),
            [0, 0],
            "status block was touched on partial buffer failure"
        );
        assert_eq!(found.end.code, 77);

        // Same cases writing to a pipe: not one byte enters the pipe.
        let mut piped = Vec::new();
        let spec = LaunchSpec {
            stdout: Stdio::Piped,
            stderr: ALL,
            ..calls(&all)
        };
        let mut running = machine.run(spec).expect("it starts");
        let mut reader = running.take_stdout().expect("its pipe");
        std::io::Read::read_to_end(&mut reader, &mut piped).expect("a pipe");
        let output = running.wait_with_output().expect("it ends");
        let found = ours::found(&all, output);
        assert_eq!(found.answers, [VIOLATION; 3]);
        assert_eq!(
            piped, b"",
            "bytes went into the pipe despite a partially mapped buffer"
        );
        assert_eq!(
            found.block(BLOCKS),
            [0, 0],
            "status block was touched on partial pipe write failure"
        );

        // A buffer spanning more than one probe turn (> 512 pages) followed by an unmapped byte:
        // exercises the pause between turns and still writes nothing.
        const LONG_PAGES: usize = 600;
        let long_len = (LONG_PAGES * PAGE) as u64 + 1;
        let long_all = [Asks::write(OUTPUT, DATA, long_len, BLOCKS)];
        let long_out = run(&machine, calls_of(&long_all, LONG_PAGES));
        let long_found = ours::found(&long_all, long_out);
        assert_eq!(long_found.answers, [VIOLATION]);
        assert_eq!(
            long_found.stdout, b"",
            "bytes went out despite a long partially mapped buffer"
        );
        assert_eq!(
            long_found.block(BLOCKS),
            [0, 0],
            "status block was touched on long partial buffer failure"
        );
        nothing_is_left(machine);
    })
}

/// Writing to a closed pipe returns `STATUS_PIPE_CLOSING` (0xC00000B1), even for a zero-length
/// write or a bad buffer, without touching the status block (`write_to_pipes.json`).
#[test]
fn a_write_to_a_closed_pipe_is_refused() {
    alone(|| {
        let machine = machine(1);
        const CLOSING: u64 = status(NtStatus::STATUS_PIPE_CLOSING);
        let more_than_ring = (DATA_PAGES * PAGE) as u64;
        let all = [
            // First write exceeds the ring buffer, so the host reports the closed capture limit.
            Asks::write(OUTPUT, DATA, more_than_ring, BLOCKS),
            Asks::write(OUTPUT, DATA, 8, BLOCKS),
            Asks::write(OUTPUT, DATA, 0, BLOCKS),
            Asks::write(OUTPUT, NOWHERE, 8, BLOCKS),
        ];
        let spec = LaunchSpec {
            stdout: Stdio::Captured { most: 0 },
            stderr: ALL,
            ..calls(&all)
        };
        let running = machine.run(spec).expect("it starts");
        let output = running.wait_with_output().expect("it ends");
        let found = found(&all, output);
        assert_eq!(
            found.answers[2], CLOSING,
            "a zero-length write to a closed pipe succeeded"
        );
        assert_eq!(found.answers, [CLOSING; 4]);
        assert_eq!(
            found.block(BLOCKS),
            [0, 0],
            "status block was touched on failure"
        );
        nothing_is_left(machine);
    })
}

/// `NtQuerySystemInformation`: a class that nobody has written isn't one that nobody has. A place that isn't there is an error, and nothing is written.
#[test]
fn a_class_of_the_system_has_an_answer_or_a_reason() {
    const ONE: u64 = 48;
    let tells = |class, to, room, len| asks(NtServiceId::TellsSystem, [class, to, room, len]);
    let [unwritten, nobodys, odd] = [
        NtStatus::STATUS_NOT_IMPLEMENTED,
        NtStatus::STATUS_INVALID_INFO_CLASS,
        NtStatus::STATUS_INFO_LENGTH_MISMATCH,
    ]
    .map(status);
    alone(move || {
        let cases = [
            (tells(5, BLOCKS, ONE, BLOCKS), unwritten, "all programs"),
            (tells(0, BLOCKS, ONE, BLOCKS), unwritten, "the machine"),
            (tells(135, BLOCKS, ONE, BLOCKS), nobodys, "nobody's class"),
            (tells(8, NOWHERE, ONE, 0), VIOLATION, "no place"),
            (tells(8, 1 << 63, ONE, 0), VIOLATION, "the kernel's half"),
            (tells(8, u64::MAX, ONE, 0), VIOLATION, "over the end"),
            (
                tells(8, BLOCKS, ONE, NOWHERE),
                VIOLATION,
                "no place for the length",
            ),
            (tells(8, NOWHERE, 1, 0), odd, "no place, and nobody asks"),
            (tells(8, BLOCKS + 8, ONE, BLOCKS), SUCCESS, "one processor"),
        ];
        let machine = machine(1);
        let all = cases.map(|(asks, ..)| asks);
        let found = found(&all[..], run(&machine, calls(&all)));
        for ((_, says, what), answer) in cases.iter().zip(&found.answers) {
            assert_eq!(answer, says, "{what}: {answer:#x}")
        }
        assert_eq!(found.block(BLOCKS), [ONE, 0], "its length, and no time");
        nothing_is_left(machine);
    })
}
/// A place in the file means nothing for an output, but it has to be said somewhere. Nobody has asked Windows about one that isn't there.
#[test]
fn a_write_says_its_place_where_something_is() {
    alone(|| {
        let machine = machine(1);
        let good = Asks::write(OUTPUT, DATA, 8, BLOCKS);
        let with = |at| {
            let mut asks = good;
            asks.more[3] = at;
            asks
        };
        let all = [with(1), with(BLOCKS + 64)];
        let found = found(&all, run(&machine, calls(&all)));
        assert_eq!(found.answers[0], VIOLATION, "nothing is at 1");
        assert_eq!(found.answers[1], SUCCESS, "a place that means nothing");
        assert_eq!(found.stdout.len(), 8, "only the second one has written");
        nothing_is_left(machine);
    })
}
#[test]
fn an_unknown_call_is_refused_and_counted() {
    alone(|| {
        let machine = machine(1);
        let good = Asks::write(OUTPUT, DATA, 8, BLOCKS);
        let with = |change: fn(&mut Asks)| {
            let mut asks = good;
            change(&mut asks);
            asks
        };
        let all = [
            // No such call.
            Asks::default(),
            Asks {
                number: 0xffff_ffff,
                ..good
            },
            // An event, a routine and its context, and a key.
            with(|asks| asks.first[1] = 1),
            with(|asks| asks.first[2] = 1),
            with(|asks| asks.first[3] = 1),
            with(|asks| asks.more[4] = 1),
        ];
        let output = run(&machine, calls(&all));
        let found = found(&all, output);
        for (asks, answer) in all.iter().zip(&found.answers) {
            assert_ne!(*answer, SUCCESS, "it looks as if it had worked: {asks:x?}");
            let says = status(NtStatus::STATUS_NOT_IMPLEMENTED);
            assert_eq!(*answer, says, "{asks:x?}");
        }
        assert_eq!(found.stdout, b"");
        let counts = nothing_is_left(machine);
        assert_eq!(counts.kernel[Count::UnknownCall as usize], all.len() as u64);
    })
}

code!(reads_nothing, "xor eax, eax", "mov eax, [rax]");
code!(writes_to_its_code, "mov [rip - 7], eax");
code!(divides, "xor ecx, ecx", "xor edx, edx", "div ecx");
code!(isnt_code, "ud2");
code!(breaks, "int3");
code!(jumps_away, "movabs rax, 0x7fff00000000", "jmp rax");
#[test]
fn a_fault_ends_it_with_its_code() {
    alone(|| {
        let machine = machine(1);
        const VIOLATION: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        for (what, code, says) in [
            ("it reads address 0", reads_nothing(), VIOLATION),
            ("it writes to its code", writes_to_its_code(), VIOLATION),
            ("it jumps away", jumps_away(), VIOLATION),
            (
                "it divides by 0",
                divides(),
                NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO,
            ),
            (
                "it has no such instruction",
                isnt_code(),
                NtStatus::STATUS_ILLEGAL_INSTRUCTION,
            ),
            (
                "it stops for a debugger",
                breaks(),
                NtStatus::STATUS_BREAKPOINT,
            ),
        ] {
            let output = run(&machine, program(code, DATA, THREAD, &[]));
            let want = End {
                how: How::Faulted,
                code: says.as_u32(),
            };
            assert_ne!(output.end.code, 0, "it doesn't say what happened: {what}");
            assert_eq!(output.end, want, "{what}");
        }
        nothing_is_left(machine);
    })
}

/// The kernel file's own list, and what a launch finds.
#[test]
fn the_kernel_file_knows_whom_it_names() {
    alone(|| {
        let machine = machine(1);
        // Nobody has such a program. If a personality is there, it says so, and otherwise the core says that there's none.
        let says = |name| {
            let running = machine.run(LaunchSpec::new(name, vec![1]));
            let why = running
                .and_then(|it| it.wait())
                .expect_err("it has no program");
            let Error::NotStarted(why) = why else {
                panic!("{why:?}")
            };
            why
        };
        for (who, name) in [("nt", NT), ("linux", LINUX)] {
            let why = says(name);
            assert_ne!(
                why,
                StartError::NoPersonality,
                "the kernel doesn't know {who}"
            );
            assert_eq!(why, StartError::BadProgram, "{who}");
        }
        let other = PersonalityName::of(b"other");
        assert_eq!(says(other), StartError::NoPersonality);
        nothing_is_left(machine);
    })
}

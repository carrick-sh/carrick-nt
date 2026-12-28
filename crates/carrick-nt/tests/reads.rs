//! A program reads its input. What a program for Windows sees of it, `windows.rs` compares with real Windows.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{LaunchSpec, Stdin, Stdio};
use carrick_arch::PAGE;
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::bytes_of;
use common::*;
use ours::*;
use std::io::{Read, Write};

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
const NO_HANDLE: NtStatus = NtStatus::STATUS_INVALID_HANDLE;
const OTHER_KIND: NtStatus = NtStatus::STATUS_OBJECT_TYPE_MISMATCH;
const DENIED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
const VIOLATION: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
const BROKEN: NtStatus = NtStatus::STATUS_PIPE_BROKEN;
const INPUT: u64 = 4;
const OUTPUT: u64 = 8;
/// Nothing is mapped there.
const NOWHERE: u64 = 0x5000_0000;
/// The first handle that a program gets by itself.
const FIRST: u64 = 16;

fn read(handle: u64, to: u64, len: u64, block: u64) -> Asks {
    Asks {
        number: NtServiceId::NtReadFile.as_u32().into(),
        ..Asks::write(handle, to, len, block)
    }
}
/// Each read has a status block and 16 bytes of its own, and the test looks at both.
fn block(nth: u64) -> u64 {
    BLOCKS + 32 * nth
}
fn bytes(nth: u64) -> u64 {
    block(nth) + 16
}
fn come(found: &Found, nth: u64) -> (u64, &[u8]) {
    let [status, count] = found.block(block(nth));
    assert_eq!(status, 0, "read {nth} says it has failed");
    let at = usize::try_from(bytes(nth) - ROOM).expect("a place in the room");
    (count, &found.room[at..at + 16])
}
fn with(input: Stdin, all: &[Asks]) -> LaunchSpec {
    LaunchSpec {
        stdin: input,
        ..calls(all)
    }
}

/// A read takes what is there, and leaves the rest for the next one. At the end it says so, each time.
#[test]
fn a_read_takes_what_is_there() {
    alone(|| {
        let machine = machine(1);
        let all = [3u64, 0, 8, 8, 8, 0];
        let all: Vec<_> = (0..)
            .zip(all)
            .map(|(nth, len)| read(INPUT, bytes(nth), len, block(nth)))
            .collect();
        let input = Stdin::Bytes(b"abcdefg".to_vec());
        let found = found(&all, run(&machine, with(input, &all)));
        expect(
            &found,
            &[
                (OK, "three bytes"),
                (OK, "no bytes"),
                (OK, "the rest"),
                (BROKEN, "the end"),
                (BROKEN, "the end, once more"),
                (BROKEN, "no bytes, at the end"),
            ],
        );
        assert_eq!(come(&found, 0), (3, &b"abc\0\0\0\0\0\0\0\0\0\0\0\0\0"[..]));
        assert_eq!(come(&found, 1), (0, &[0; 16][..]));
        assert_eq!(come(&found, 2), (4, &b"defg\0\0\0\0\0\0\0\0\0\0\0\0"[..]));
        nothing_is_left(machine);
    })
}
/// Where nothing ever comes isn't a pipe that somebody has closed.
#[test]
fn nothing_comes_from_nowhere() {
    alone(|| {
        let machine = machine(1);
        let all = [read(INPUT, bytes(0), 8, block(0))];
        let found = found(&all, run(&machine, with(Stdin::Null, &all)));
        expect(&found, &[(NtStatus::STATUS_END_OF_FILE, "the end")]);
        nothing_is_left(machine);
    })
}
/// It takes none, however many there are. That it waits for them, `a_stopped_read_goes_on_where_it_was` sees.
#[test]
fn a_read_of_no_bytes_takes_none() {
    alone(|| {
        let machine = machine(1);
        let all = [
            Asks::write(OUTPUT, bytes(0), 1, block(0)),
            read(INPUT, bytes(1), 0, block(1)),
            read(INPUT, bytes(2), 0, block(2)),
            read(INPUT, bytes(3), 8, block(3)),
            read(INPUT, bytes(4), 0, block(4)),
        ];
        let what = LaunchSpec {
            stdout: Stdio::Piped,
            stderr: ALL,
            ..with(Stdin::Piped, &all)
        };
        let mut running = machine.run(what).expect("it starts");
        let mut input = running.take_stdin().expect("its input");
        let mut output = running.take_stdout().expect("its output");
        output.read_exact(&mut [0]).expect("it has begun");
        input.write_all(b"ab").expect("it's there");
        drop(input);
        let found = found(&all, running.wait_with_output().expect("it ends"));
        expect(
            &found,
            &[
                (OK, "it has begun"),
                (OK, "it finds that there are some"),
                (OK, "and takes none"),
                (OK, "both bytes"),
                (BROKEN, "the end"),
            ],
        );
        assert_eq!(come(&found, 3).0, 2, "one has taken some");
        nothing_is_left(machine);
    })
}
/// Only one number has an answer yet: how a file waits. It says that a read or a write is done when it comes back.
#[test]
fn what_a_program_hears_of_a_file() {
    alone(|| {
        let machine = machine(1);
        const MODE: u64 = 16;
        let tells = |handle, block, to, len, what| Asks {
            number: NtServiceId::TellsFile.as_u32().into(),
            first: [handle, block, to, len],
            more: [what, 0, 0, 0, 0],
        };
        let of = |handle, nth| tells(handle, block(nth), bytes(nth), 4, MODE);
        const NO_CLASS: NtStatus = NtStatus::STATUS_INVALID_INFO_CLASS;
        let (at, to) = (block(9), bytes(9));
        let cases = [
            (of(INPUT, 0), OK, "the input"),
            (of(OUTPUT, 1), OK, "the output"),
            (
                tells(INPUT, block(2), bytes(2), 8, MODE),
                OK,
                "with more room",
            ),
            (asks(NtServiceId::MakesEvent, []), OK, "an event"),
            (
                tells(INPUT, at, to, 3, MODE),
                NtStatus::STATUS_INFO_LENGTH_MISMATCH,
                "too little room",
            ),
            (tells(INPUT, at, to, 4, 9999), NO_CLASS, "no such number"),
            (tells(INPUT, at, to, 4, 0), NO_CLASS, "no number"),
            (tells(INPUT, at, NOWHERE, 4, MODE), VIOLATION, "no place"),
            (tells(INPUT, NOWHERE, to, 4, MODE), VIOLATION, "no block"),
            (of(0, 9), NO_HANDLE, "no handle"),
            (of(FIRST + 4, 9), NO_HANDLE, "a handle that nobody has"),
            (of(FIRST, 9), OTHER_KIND, "the event"),
        ];
        let all = cases.map(|(asks, ..)| asks);
        let found = found(&all, run(&machine, calls(&all)));
        expect(&found, &cases.map(|(_, status, what)| (status, what)));
        for nth in 0..3 {
            let (len, mode) = come(&found, nth);
            assert_eq!((len, word(mode)), (4, 0x20), "answer {nth}");
        }
        assert_eq!(come(&found, 9), (0, &[0; 16][..]), "a refused one writes");
        nothing_is_left(machine);
    })
}
/// None of these takes a byte: the last read finds all of them.
#[test]
fn a_wrong_read_takes_nothing() {
    alone(|| {
        let machine = machine(1);
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        let at = |to, len| read(INPUT, to, len, block(0));
        let of = |handle| read(handle, bytes(0), 8, block(0));
        let cases = [
            (asks(NtServiceId::MakesEvent, []), OK, "an event"),
            (of(0), NO_HANDLE, "no handle"),
            (of(FIRST + 4), NO_HANDLE, "a handle that nobody has"),
            (of(OUTPUT), DENIED, "the output"),
            (of(FIRST), OTHER_KIND, "the event"),
            (at(NOWHERE, 8), VIOLATION, "nothing is there"),
            (at(CODE, 8), VIOLATION, "it can only be read"),
            (at(1 << 63, 8), VIOLATION, "the kernel's half"),
            (at(u64::MAX, 8), VIOLATION, "over the end"),
            (
                at(end - 8, 16),
                VIOLATION,
                "the buffer goes on where nothing is",
            ),
            (
                read(INPUT, bytes(0), 8, NOWHERE),
                VIOLATION,
                "no status block",
            ),
            (read(INPUT, bytes(1), 8, block(1)), OK, "a right one"),
        ];
        let all = cases.map(|(asks, ..)| asks);
        let input = Stdin::Bytes(b"abcd".to_vec());
        let found = found(&all, run(&machine, with(input, &all)));
        expect(&found, &cases.map(|(_, status, what)| (status, what)));
        assert_eq!(
            come(&found, 1),
            (4, &b"abcd\0\0\0\0\0\0\0\0\0\0\0\0"[..]),
            "a wrong read has taken some"
        );
        nothing_is_left(machine);
    })
}

// A thread reads as many bytes as the word before its place says, and there are none. The first one asks where that thread is until it's in the middle of its read, stops it, and says so
// with a byte on the output. Then it reads one byte itself, and lets the other one go. At the end it writes its own byte, and the other one's eight.
// A thread in the middle of a read and one that has just come back from it are at the same place. So the first thread also looks at the other one's
// status block: as long as nobody has written it, the read isn't over. And whoever comes back stays at that place until it's told to go on. Then
// a read that is over too early always looks the same, whichever thread is faster.
code!(
    stops_a_reader,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    "mov qword ptr [rbx + 0x2000], 0x103",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "lea r10, [rip + 5f]",
    "lea rdx, [rbx + 0x1000]",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "2: mov dword ptr [rbx + 0x130], 0x100001",
    "mov r10d, 16",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "lea rax, [rip + 6f]",
    "cmp rax, [rbx + 0x1f8]",
    "jne 2b",
    "mov r10d, 16",
    "mov eax, 29",
    "syscall",
    "mov r10d, 16",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    // It stands still, and its read isn't over.
    "mov edx, 78",
    "cmp qword ptr [rbx + 0x2000], 0x103",
    "jne 9f",
    "mov byte ptr [rbx + 0x3000], '!'",
    "lea rax, [rbx + 0x3000]",
    "mov esi, 1",
    "mov edi, 8",
    "mov ebp, 2",
    "call 7f",
    // One byte for the first thread.
    "lea rax, [rbx + 0x3000]",
    "mov esi, 1",
    "mov edi, 4",
    "mov ebp, 39",
    "call 7f",
    "mov byte ptr [rbx + 0x2010], 1",
    "mov r10d, 16",
    "mov eax, 30",
    "syscall",
    "mov r10d, 16",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "lea rax, [rbx + 0x3000]",
    "mov esi, 1",
    "mov edi, 8",
    "mov ebp, 2",
    "call 7f",
    "lea rax, [rbx + 0x1000]",
    "mov esi, 8",
    "mov edi, 8",
    "mov ebp, 2",
    "call 7f",
    "mov edx, 77",
    "9: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // A read or a write: so many bytes (esi) at this place (rax), of this handle (edi).
    "7: mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], rsi",
    "lea rax, [rsp + 0x58]",
    "mov [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x48], 0",
    "mov qword ptr [rsp + 0x50], 0",
    "pop r12",
    "mov r10d, edi",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, ebp",
    "syscall",
    "mov edx, 76",
    "test eax, eax",
    "jnz 9b",
    "jmp r12",
    // The thread. It gets the place for its bytes.
    "5: mov rbx, rcx",
    "sub rsp, 0x68",
    "lea rax, [rcx + 0x1000]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rcx",
    "mov rax, [rcx - 8]",
    "mov [rsp + 0x38], rax",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 4",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 39",
    "syscall",
    "6: cmp byte ptr [rbx + 0x1010], 0",
    "je 6b",
    "xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// The code with which `stops_a_reader` ends then.
const IS_OVER: u32 = 78;
/// Whoever stands still in a read takes nothing, and keeps nobody else from it. Once it goes on, it waits again, or finds the rest. One that wants
/// no bytes waits like any other.
#[test]
fn a_stopped_read_goes_on_where_it_was() {
    for (wants, gets) in [(8u64, b"abcdefg\0\0"), (0, b"a\0\0\0\0\0\0\0\0")] {
        alone(move || {
            let mut data = vec![0; PAGE - 8];
            data.extend(bytes_of(&wants));
            let found = starts_and_reads(2, stops_a_reader(), &data, b"abcdefg");
            assert_eq!(
                found, gets,
                "a byte has gone to the wrong thread, or to none"
            )
        })
    }
}
/// The program says with a byte that somebody waits for its input. Then these bytes come, and more may follow. What it writes until it ends.
fn starts_and_reads(cpus: u32, code: &[u8], data: &[u8], bytes: &[u8]) -> Vec<u8> {
    let machine = machine(cpus);
    let what = LaunchSpec {
        stdin: Stdin::Piped,
        stdout: Stdio::Piped,
        ..program(code, DATA, THREAD, data)
    };
    let mut running = machine.run(what).expect("it starts");
    let mut input = running.take_stdin().expect("its input");
    let mut output = running.take_stdout().expect("its output");
    if output.read_exact(&mut [0]).is_err() {
        let end = running.wait().expect("it ends");
        assert_ne!(end.code, IS_OVER, "a read is over, and no byte has come");
        panic!("it never says that one waits: {end:?}")
    }
    input.write_all(bytes).expect("it's there");
    let mut found = Vec::new();
    output.read_to_end(&mut found).expect("what they have read");
    assert_eq!(running.wait().expect("it ends"), DONE);
    drop(input);
    nothing_is_left(machine);
    found
}

// Two threads read a byte each. When both are in the middle of that, the first thread says so with a byte on the output. Once both have ended, it
// writes what they have read. Then a third one reads, and in the middle of that the program ends.
code!(
    two_readers,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "lea r13, [rbx + 0x1000]",
    "mov r14d, 16",
    "call 3f",
    "lea r13, [rbx + 0x1008]",
    "mov r14d, 20",
    "call 3f",
    "mov byte ptr [rbx + 0x3000], '!'",
    "lea rax, [rbx + 0x3000]",
    "mov esi, 1",
    "call 7f",
    "mov r10d, 16",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "mov r10d, 20",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "mov al, [rbx + 0x1008]",
    "mov [rbx + 0x1001], al",
    "lea rax, [rbx + 0x1000]",
    "mov esi, 2",
    "call 7f",
    "lea r13, [rbx + 0x1010]",
    "mov r14d, 24",
    "call 3f",
    "mov edx, 77",
    "9: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // A new thread, which has to get this handle (r14). It goes on when that one is in its read.
    "3: lea r10, [rip + 5f]",
    "mov rdx, r13",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "mov edx, 75",
    "test eax, eax",
    "jnz 9b",
    "2: mov dword ptr [rbx + 0x130], 0x100001",
    "mov r10d, r14d",
    "lea rdx, [rbx + 0x100]",
    "mov eax, 31",
    "syscall",
    "mov edx, 76",
    "test eax, eax",
    "jnz 9b",
    "lea rax, [rip + 6f]",
    "cmp rax, [rbx + 0x1f8]",
    "jne 2b",
    "ret",
    // Writes so many bytes (esi) from this place (rax).
    "7: mov [rsp + 0x38], rax",
    "mov [rsp + 0x40], rsi",
    "lea rax, [rsp + 0x58]",
    "mov [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x48], 0",
    "mov qword ptr [rsp + 0x50], 0",
    "pop r12",
    "mov r10d, 8",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov edx, 74",
    "test eax, eax",
    "jnz 9b",
    "jmp r12",
    // A thread. It gets the place for its byte.
    "5: sub rsp, 0x68",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], rcx",
    "mov qword ptr [rsp + 0x38], 1",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 4",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 39",
    "syscall",
    "6: xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
);
/// Each byte goes to one of them, and none to both. A third one that waits doesn't keep the program from its end.
#[test]
fn two_threads_wait_for_one_input() {
    alone(|| {
        let mut found = starts_and_reads(2, two_readers(), &[], b"ab");
        found.sort();
        assert_eq!(found, b"ab", "a byte is lost, or came twice");
    })
}

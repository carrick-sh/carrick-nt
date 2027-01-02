//! A program that starts another one. `start_rules.json` and `child_rules.json` have what Windows says. The programs that asked there need files that they
//! can write, so here is one of our own that makes the same calls.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How, LaunchSpec, Stdio};
use carrick_arch::{PAGE, Rights};
use carrick_nt::{Folder, MachineName, Parameters, Program};
use carrick_nt_abi::{GuestVa, NewNamedPipe, NtServiceId, NtStatus, PipeRights};
use carrick_nt_payload::{Lie, Part, Region, Stretch};
use carrick_wire::{Writer, bytes_of};
use common::*;
use ours::*;
use std::io::Read;

// It makes one call, and ends with the error, or with 0 if there was none. The numbers and the texts are written into it: at 71 whether handles go
// along, the flags, and how long the startup information says it is, and at 72 four places for texts, each with a word that says whether
// there is one.
file!(
    starts_one_file,
    [
        50 "CreateProcessW",
        51 "GetLastError",
        52 "SetLastError",
        53 "ExitProcess",
    ],
    "jmp 21f",
    ".balign 16",
    // At 0x1010.
    "71: .long 0, 0, 0, 0",
    // At 0x1020: 8 bytes and 28 units for each.
    "72: .fill 4 * 64, 1, 0",
    "21: sub rsp, 0x108",
    "lea rdi, [rsp + 0x50]",
    "xor eax, eax",
    "mov ecx, 16",
    "rep stosq",
    "mov eax, [rip + 71b + 8]",
    "mov [rsp + 0x50], eax",
    "mov ecx, 777",
    "call qword ptr [rip + 52f]",
    "lea rsi, [rip + 72b]",
    "call 25f",
    "mov rcx, rax",
    "call 25f",
    "mov rdx, rax",
    "call 25f",
    "mov [rsp + 0x30], rax",
    "call 25f",
    "mov [rsp + 0x38], rax",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, [rip + 71b]",
    "mov [rsp + 0x20], rax",
    "mov eax, [rip + 71b + 4]",
    "mov [rsp + 0x28], rax",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x40], rax",
    "lea rax, [rsp + 0xe0]",
    "mov [rsp + 0x48], rax",
    "call qword ptr [rip + 50f]",
    "xor ecx, ecx",
    "test eax, eax",
    "jnz 22f",
    "call qword ptr [rip + 51f]",
    "mov ecx, eax",
    "22: call qword ptr [rip + 53f]",
    "ud2",
    // The next text, or null.
    "25: lea rax, [rsi + 8]",
    "cmp qword ptr [rsi], 0",
    "jne 26f",
    "xor eax, eax",
    "26: add rsi, 64",
    "ret",
);
/// A name, a line, an environment and a folder.
#[derive(Clone, Copy)]
struct Call<'t> {
    texts: [Option<&'t str>; 4],
    inherits: u32,
    flags: u32,
    len: u32,
}
/// Go's call.
const GOOD: Call<'static> = Call {
    texts: [Some(r"C:\program.exe"), None, None, None],
    inherits: 1,
    flags: 0x8_0400,
    len: 112,
};
impl Call<'_> {
    fn file(self) -> Vec<u8> {
        const NUMBERS: usize = 0x200 + 0x10;
        const TEXTS: usize = 0x200 + 0x20;
        let mut file = starts_one_file().to_vec();
        let mut to = Writer::new(&mut file[NUMBERS..]);
        to.put(&[self.inherits, self.flags, self.len])
            .expect("it has room");
        for (nth, text) in self.texts.into_iter().enumerate() {
            let Some(text) = text else { continue };
            let mut to = Writer::new(&mut file[TEXTS + 64 * nth..][..64]);
            to.put(&1u64).expect("it has room");
            for unit in text.encode_utf16().chain([0]) {
                to.put(&unit).expect("it has room")
            }
        }
        file
    }
}

/// The errors of `CreateProcessW` for a wrong name, folder or environment, and for whatever nobody has written. A good call starts the program once more, and that
/// one does the same. The first one doesn't wait for it, and all of them end with the first.
#[test]
fn a_program_hears_why_another_one_doesnt_start() {
    const IT_STARTS: u32 = 0;
    let name = |its| Call {
        texts: [its, None, None, None],
        ..GOOD
    };
    let environment = |its| Call {
        texts: [GOOD.texts[0], None, Some(its), None],
        ..GOOD
    };
    let folder = |its| Call {
        texts: [GOOD.texts[0], None, None, Some(its)],
        ..GOOD
    };
    let both = |its, folder| Call {
        texts: [Some(its), None, None, Some(folder)],
        ..GOOD
    };
    let all = [
        ("itself", GOOD, IT_STARTS),
        ("its name alone", name(Some("program.exe")), IT_STARTS),
        ("large letters", name(Some("PROGRAM.EXE")), IT_STARTS),
        (
            "a point and a slash",
            name(Some("./program.exe.")),
            IT_STARTS,
        ),
        ("a file that isn't there", name(Some("nobody.exe")), 2),
        ("a name without its end", name(Some("program")), 2),
        ("a folder that isn't there", name(Some(r"nobody\x.exe")), 3),
        ("an empty name", name(Some("")), 3),
        ("a folder", name(Some("sub")), 5),
        ("a text", name(Some("other.txt")), 193),
        ("words", environment("b=1\0A=2\0=C:=C:\\x\0a=\0"), IT_STARTS),
        ("no words", environment(""), IT_STARTS),
        ("a word without a value", environment("b=1\0a\0"), 87),
        ("a folder to begin in", folder(r"C:\sub\"), IT_STARTS),
        ("that isn't there", folder("nobody"), 267),
        ("that is a file", folder("other.txt"), 267),
        ("with an empty name", folder(""), 123),
        // Two mistakes, and the folder is the one that counts (`other_files.json`, "two mistakes").
        (
            "that isn't there, for a file that isn't either",
            both("nobody.exe", "nobody"),
            267,
        ),
        (
            "that isn't there, for a file in one that isn't",
            both(r"nobody\x.exe", "nobody"),
            267,
        ),
        (
            "that isn't there, for a text",
            both("other.txt", "nobody"),
            267,
        ),
        (
            "in a console of its own",
            Call {
                flags: 0x8_0410,
                ..GOOD
            },
            1,
        ),
        ("a wrong length", Call { len: 104, ..GOOD }, 87),
        ("no name and no line", name(None), 87),
        (
            "no list",
            Call {
                flags: 0x400,
                len: 104,
                ..GOOD
            },
            IT_STARTS,
        ),
    ];
    alone(move || {
        let mut files = Folder::default();
        for path in ["other.txt", "sub/inside.txt"] {
            files.file(path, b"text".as_slice()).expect("a name");
        }
        let machine = machine(1);
        for (what, call, error) in all {
            let (file, mut files) = (call.file(), files.clone());
            files.file("program.exe", &*file).expect("a name");
            let program = Program::with_files(&file, &files).expect("it can start");
            let what_starts = program
                .launch(&Parameters::default())
                .expect("it can start");
            let how = How::Exited;
            assert_eq!(
                run(&machine, what_starts).end,
                End { how, code: error },
                "{what}"
            );
        }
        nothing_is_left(machine);
    })
}
// It opens its own file to read and shares what 71 says, starts it, and ends with the error, or with 0 if there was none.
file!(
    holds_its_file,
    [
        50 "CreateFileW",
        51 "CreateProcessW",
        52 "GetLastError",
        53 "ExitProcess",
    ],
    "jmp 21f",
    ".balign 16",
    // At 0x1010.
    "71: .long 0, 0, 0, 0",
    "72: .short 'C', ':', 92, 'p', 'r', 'o', 'g', 'r', 'a', 'm', '.', 'e', 'x', 'e', 0",
    "21: sub rsp, 0x108",
    "lea rdi, [rsp + 0x50]",
    "xor eax, eax",
    "mov ecx, 16",
    "rep stosq",
    "mov dword ptr [rsp + 0x50], 104",
    // To read, and the file is there.
    "lea rcx, [rip + 72b]",
    "mov edx, 0x80000000",
    "mov r8d, [rip + 71b]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "cmp rax, -1",
    "mov ecx, 777",
    "je 22f",
    "lea rcx, [rip + 72b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    // Without that it would have to name the three standard handles.
    "mov qword ptr [rsp + 0x20], 1",
    // Suspended, so that it never does the same.
    "mov qword ptr [rsp + 0x28], 4",
    "mov [rsp + 0x30], r9",
    "mov [rsp + 0x38], r9",
    "lea rax, [rsp + 0x50]",
    "mov [rsp + 0x40], rax",
    "lea rax, [rsp + 0xe0]",
    "mov [rsp + 0x48], rax",
    "call qword ptr [rip + 51f]",
    "xor ecx, ecx",
    "test eax, eax",
    "jnz 22f",
    "call qword ptr [rip + 52f]",
    "mov ecx, eax",
    "22: call qword ptr [rip + 53f]",
    "ud2",
);
/// Whoever has the program's own file open and doesn't share reading stands in its way, as with every other file (`other_files.json`).
#[test]
fn a_program_cant_start_its_file_if_somebody_keeps_it() {
    alone(|| {
        let machine = machine(1);
        for (shares, error) in [(0u32, 32), (1, 0)] {
            let mut file = holds_its_file().to_vec();
            file[0x200 + 0x10..][..4].copy_from_slice(bytes_of(&shares));
            let mut files = Folder::default();
            files.file("program.exe", &*file).expect("a name");
            let program = Program::with_files(&file, &files).expect("it can start");
            let what = program.launch(&Parameters::default());
            let end = run(&machine, what.expect("it can start")).end;
            assert_eq!(end.code, error, "it shares {shares}");
        }
        nothing_is_left(machine);
    })
}
/// What our `kernel32` never says, but a program can call the kernel by itself. Behind these numbers is no list, so a call whose numbers are good is refused
/// for that.
#[test]
fn a_new_programs_description_is_looked_at_first() {
    alone(|| {
        const MOST: u64 = 1 << 20;
        const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        const REFUSED: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const NO_LIST: NtStatus = NtStatus::STATUS_INVALID_IMAGE_FORMAT;
        const TOO_LONG: NtStatus = NtStatus::STATUS_NO_MEMORY;
        // The first two handles that it makes. Only the first one is marked.
        const MARKED: u64 = 16;
        const OTHER: u64 = 20;
        const LISTS: u64 = BLOCKS + 6 * 8 * 16;
        let top = u64::MAX - 7;
        let all = [
            ([DATA, 64, 0, 0, 0, 0], NO_LIST, "nothing goes along"),
            (
                [DATA, MOST, 1, 0, 0, 0],
                NOWHERE,
                "the longest one, and its end isn't there",
            ),
            ([DATA, MOST + 1, 1, 0, 0, 0], TOO_LONG, "a byte too many"),
            (
                [DATA, u64::MAX, 1, 0, 0, 0],
                TOO_LONG,
                "as many as there are numbers",
            ),
            (
                [top, 64, 1, 0, 0, 0],
                NOWHERE,
                "it ends behind every address",
            ),
            ([1 << 47, 64, 1, 0, 0, 0], NOWHERE, "it's the kernel's"),
            ([DATA, 64, 3, 0, 0, 0], REFUSED, "a word without a meaning"),
            (
                [DATA, 64, 2, LISTS, 0, 0],
                NO_LIST,
                "a list without handles",
            ),
            ([DATA, 64, 2, LISTS, 1, 0], NO_LIST, "a list with one"),
            (
                [DATA, 64, 2, LISTS, 2, 0],
                REFUSED,
                "a list that names one twice",
            ),
            (
                [DATA, 64, 2, LISTS + 8, 2, 0],
                REFUSED,
                "the second one isn't marked",
            ),
            ([DATA, 64, 2, LISTS + 16, 1, 0], REFUSED, "it isn't marked"),
            (
                [DATA, 64, 2, 0, u64::MAX, 0],
                NOWHERE,
                "a list that is nowhere",
            ),
            (
                [DATA, 64, 2, top, 2, 0],
                NOWHERE,
                "a list behind every address",
            ),
            (
                [DATA, 64, 0, 0, 0, OTHER],
                NtStatus::STATUS_INVALID_HANDLE,
                "an event isn't a file",
            ),
            (
                [DATA, 64, 0, 0, 0, OTHER + 4],
                NtStatus::STATUS_INVALID_HANDLE,
                "nobody has this handle",
            ),
        ];
        let mut asked = vec![
            asks(NtServiceId::MakesEvent, [0, 0]),
            asks(NtServiceId::MakesEvent, [0, 0]),
            asks(NtServiceId::MarksHandle, [MARKED, 1]),
        ];
        let mut expected = vec![(NtStatus::STATUS_SUCCESS, "its handles"); 3];
        let mut blocks = vec![];
        for (its, status, what) in all {
            let at = BLOCKS + 8 * blocks.len() as u64;
            asked.push(asks(NtServiceId::StartsProgram, [at]));
            expected.push((status, what));
            blocks.extend(its)
        }
        asked.push(asks(NtServiceId::StartsProgram, [1 << 47]));
        expected.push((NOWHERE, "it isn't in the program"));
        assert_eq!(BLOCKS + 8 * blocks.len() as u64, LISTS);
        blocks.extend([MARKED, MARKED, OTHER]);
        let machine = machine(1);
        let its = found(&asked, run(&machine, calls_with(&asked, &blocks)));
        expect(&its, &expected);
        nothing_is_left(machine);
    })
}

const OVER: NtStatus = NtStatus::STATUS_ACCESS_DENIED;

/// The first new program sleeps until the caller ends it with a code. The second one ends by itself. The caller hears of both, and of their threads, and
/// nobody can end either once more.
#[test]
fn a_program_starts_and_ends_another() {
    alone(|| {
        let machine = machine(2);
        for (child, code) in [(vec![sleeps()], 5), (vec![], 77)] {
            let sleeps = !child.is_empty();
            let list = list_of(&child);
            let mut all = vec![starts()];
            if sleeps {
                all.push(ends(FIRST, code))
            }
            all.extend([
                waits_for(FIRST),
                asks(NtServiceId::TellsProcess, [FIRST]),
                asks(NtServiceId::TellsThread, [SECOND]),
                ends(FIRST, 9),
                asks(NtServiceId::TellsProcess, [FIRST]),
            ]);
            let mut output = run(&machine, with_a_list(&all, &list));
            // What the new program has found comes first, if it has got as far.
            if !sleeps {
                output.stderr.bytes.drain(..PAGE);
            }
            let its = found(&all, output);
            assert_eq!(its.end, DONE);
            assert_eq!(its.more[0], [FIRST, SECOND], "its handles");
            let from = usize::from(sleeps);
            let mut expected = vec![(GOOD_CALL, "it starts")];
            if sleeps {
                expected.push((GOOD_CALL, "it's ended"))
            }
            expected.extend([
                (GOOD_CALL, "somebody waits for ever"),
                (GOOD_CALL, "it has a code"),
                (GOOD_CALL, "so has its thread"),
                (OVER, "it's ended twice"),
                (GOOD_CALL, "it still has a code"),
            ]);
            expect(&its, &expected);
            assert_eq!(its.more[from + 2][0], code, "the program's code");
            assert_eq!(its.more[from + 3][0], code, "its thread's code");
            assert_eq!(its.more[from + 5][0], code, "a code stays");
        }
        nothing_is_left(machine);
    })
}
// It writes to one page after the other, for ever.
code!(takes_all, "2: mov [rcx], rcx", "add rcx, 0x1000", "jmp 2b");
/// The new program may have twice as many pages as the machine has, and writes to each. So there comes one for which there is no memory, and our kernel ends the program. That's no good end, and its maker
/// hears so, from the program and from its thread. Nobody has asked Windows, and the number is ours.
#[test]
fn a_program_without_memory_has_not_ended_well() {
    alone(|| {
        const MEMORY: u64 = 64 << 20;
        let machine = machine_with(2, MEMORY);
        let pages = usize::try_from(2 * MEMORY).expect("a length") / PAGE;
        let list = list_with_room(takes_all(), &[], Vec::new(), pages);
        let all = [
            starts(),
            waits_for(FIRST),
            asks(NtServiceId::TellsProcess, [FIRST]),
            asks(NtServiceId::TellsThread, [SECOND]),
        ];
        let its = found(&all, run(&machine, with_a_list(&all, &list)));
        assert_eq!(its.end, DONE, "its maker goes on");
        expect(&its, &[(GOOD_CALL, "it goes well"); 4]);
        let no_memory = u64::from(NtStatus::STATUS_NO_MEMORY.as_u32());
        assert_eq!(its.more[2][0], no_memory, "the program's code");
        assert_eq!(its.more[3][0], no_memory, "its thread's code");
        nothing_is_left(machine);
    })
}
/// It's loaded, and takes no step until somebody lets its first thread go (`start_rules.json`: "CREATE_SUSPENDED"). It can also be ended before.
#[test]
fn a_program_can_come_suspended() {
    alone(|| {
        let machine = machine(2);
        let later = |how| asks(NtServiceId::StartsProgram, [BLOCKS, how]);
        let list = list_of(&[]);
        let all = [
            later(2),
            later(1),
            asks(NtServiceId::WaitsForOne, [FIRST, 50]),
            asks(NtServiceId::LetsThreadGo, [SECOND]),
            waits_for(FIRST),
            asks(NtServiceId::TellsProcess, [FIRST]),
        ];
        let mut output = run(&machine, with_a_list(&all, &list));
        // What the new program has found comes first.
        output.stderr.bytes.drain(..PAGE);
        let its = found(&all, output);
        assert_eq!(its.more[3][0], 1, "how often it was suspended");
        let expected = [
            (
                NtStatus::STATUS_INVALID_PARAMETER,
                "a word that nobody knows",
            ),
            (GOOD_CALL, "it's loaded"),
            (NtStatus::STATUS_TIMEOUT, "it has run"),
            (GOOD_CALL, "it can go"),
            (GOOD_CALL, "somebody waits for ever"),
            (GOOD_CALL, "it has a code"),
        ];
        expect(&its, &expected);
        assert_eq!(its.more[5][0], 77);

        let all = [
            later(1),
            ends(FIRST, 5),
            waits_for(FIRST),
            asks(NtServiceId::TellsProcess, [FIRST]),
        ];
        let its = found(&all, run(&machine, with_a_list(&all, &list)));
        expect(&its, &[(GOOD_CALL, "it's ended before its first step"); 4]);
        assert_eq!(its.more[3][0], 5);
        nothing_is_left(machine);
    })
}
/// The list is good, and the caller's file is too short for it. That is found when the new program loads. The caller hears it from the call itself, and
/// has no handle more than before.
#[test]
fn a_program_that_cannot_load_never_was() {
    alone(|| {
        let machine = machine(2);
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
        let all = [
            starts(),
            asks(NtServiceId::MakesEvent, [0, 0]),
            asks(NtServiceId::MakesEvent, [0, 0]),
        ];
        let its = found(
            &all,
            run(&machine, with_a_list(&all, &with_parts(&[part], &[]))),
        );
        expect(
            &its,
            &[
                (
                    NtStatus::STATUS_INVALID_IMAGE_FORMAT,
                    "its file is too short",
                ),
                (GOOD_CALL, "an event"),
                (GOOD_CALL, "and another"),
            ],
        );
        assert_eq!([its.more[1][0], its.more[2][0]], [FIRST, SECOND]);
        nothing_is_left(machine);
    })
}
/// The new program alone has one end of a pipe: its caller has closed its own. Once somebody hears that the program is over, that end is closed. A read says so, and
/// would have waited otherwise. A write says so too, and would have gone well.
///
/// The program has 40 more handles, which take a while to go.
#[test]
fn a_pipe_is_over_with_its_program() {
    alone(|| {
        let machine = machine(2);
        const CHILD: u64 = 24;
        let child = vec![asks(NtServiceId::MakesEvent, [0, 0]); 40];
        let what = |its, mine, last: Asks| {
            [
                asks(NtServiceId::MarksHandle, [12, 0]),
                asks(NtServiceId::MakesPipe, [0]),
                asks(NtServiceId::MarksHandle, [its, 1]),
                starts(),
                asks(NtServiceId::NtClose, [its]),
                waits_for(CHILD),
                Asks {
                    first: [mine, 0, 0, 0],
                    ..last
                },
            ]
        };
        let write = Asks::write(0, ROOM + 3000, 1, ROOM + 3008);
        let read = Asks {
            number: NtServiceId::NtReadFile.as_u32().into(),
            ..write
        };
        for (all, says) in [
            (what(SECOND, FIRST, read), NtStatus::STATUS_PIPE_BROKEN),
            (what(FIRST, SECOND, write), NtStatus::STATUS_PIPE_CLOSING),
        ] {
            for _ in 0..20 {
                let output = run(&machine, with_a_list(&all, &list_of(&child)));
                let its = found(&all, output);
                assert_eq!(its.more[1], [FIRST, SECOND]);
                assert_eq!(its.more[3][0], CHILD, "the lowest that is free");
                let mut expected = vec![(GOOD_CALL, "it goes well"); 6];
                expected.push((says, "somebody still has the other end"));
                expect(&its, &expected);
            }
        }
        nothing_is_left(machine);
    })
}
/// Both programs have the end for writing, and its handle has the same number in both. The new one writes more than the pipe has room for. Once the caller has read
/// some of that, the write is under way for sure, and it can't end. Then the caller has nothing to cancel, and it doesn't wait as it closes its own handle.
#[test]
fn a_pipes_call_is_its_programs() {
    alone(|| {
        const CHILD: u64 = 24;
        let machine = machine(2);
        let child = [Asks::write(SECOND, DATA, 3 * PAGE as u64, ROOM + 3008)];
        let mut read = Asks::write(FIRST, ROOM + 3000, 1, ROOM + 3008);
        read.number = NtServiceId::NtReadFile.as_u32().into();
        let all = [
            asks(NtServiceId::MakesPipe, [1]),
            asks(NtServiceId::MarksHandle, [SECOND, 1]),
            starts(),
            read,
            asks(NtServiceId::CancelsCall, [SECOND]),
            asks(NtServiceId::NtClose, [SECOND]),
            asks(NtServiceId::NtClose, [FIRST]),
            waits_for(CHILD),
        ];
        let mut output = run(&machine, with_a_list(&all, &list_of(&child)));
        let page = output.stderr.bytes.drain(..PAGE).collect::<Vec<_>>();
        let its = found(&all, output);
        assert_eq!(its.more[0], [FIRST, SECOND]);
        assert_eq!(its.more[2][0], CHILD);
        let mut expected = vec![(GOOD_CALL, "it goes well"); all.len()];
        expected[4] = (NtStatus::STATUS_NOT_FOUND, "another program's call is over");
        expect(&its, &expected);
        let its = word(&page) as u32;
        assert_eq!(
            its,
            NtStatus::STATUS_PIPE_BROKEN.0,
            "the write has ended otherwise"
        );
        nothing_is_left(machine);
    })
}
/// Node's way: the caller has the server's side of a pipe with a name, and the new program gets the other one. Its bytes come, and once it's over, so is the pipe.
/// The new program finds the name too, and there is no other pipe for it.
#[test]
fn a_new_program_gets_its_side_of_a_named_pipe() {
    alone(|| {
        const CHILD: u64 = 24;
        const LETTER: u8 = b'p';
        let machine = machine(2);
        let mut code = makes_calls().to_vec();
        code.resize(code.len().next_multiple_of(8), 0);
        let at = CODE + code.len() as u64;
        let both = PipeRights::TO_READ.with(PipeRights::TO_WRITE);
        let name = at + size_of::<NewNamedPipe>() as u64;
        code.extend(bytes_of(&NewNamedPipe {
            name: GuestVa::new(name),
            units: 1,
            rights: both,
            goes_on: 0,
            is_first: 1,
            most: 1,
            patience: 50,
            to_server: 100,
            from_server: 100,
            unused: 0,
        }));
        code.extend([LETTER, 0]);
        let opens = |name| {
            asks(
                NtServiceId::OpensNamedPipe,
                [name, 1, both.as_u32().into(), 0],
            )
        };
        // The new program has the letter in its own data: the low half of a call's argument.
        let letter = asks(NtServiceId::NtClose, [u64::from(LETTER)]);
        let child = [
            letter,
            Asks::write(SECOND, DATA, 5, ROOM + 3008),
            asks(NtServiceId::TellsPipe, [SECOND]),
            opens(DATA + 16),
        ];
        let read = Asks {
            number: NtServiceId::NtReadFile.as_u32().into(),
            ..Asks::write(FIRST, ROOM + 3000, 8, ROOM + 3024)
        };
        let all = [
            asks(NtServiceId::MakesNamedPipe, [at]),
            opens(name),
            asks(NtServiceId::MarksHandle, [SECOND, 1]),
            starts(),
            asks(NtServiceId::NtClose, [SECOND]),
            read,
            waits_for(CHILD),
            read,
            asks(NtServiceId::TellsPipe, [FIRST]),
        ];
        let mut output = run(&machine, with_a_list_and(&code, 1, &all, &list_of(&child)));
        let page = output.stderr.bytes.drain(..PAGE).collect::<Vec<_>>();
        let its = found(&all, output);
        let mut expected = vec![(GOOD_CALL, "it goes well"); all.len()];
        expected[7] = (
            NtStatus::STATUS_PIPE_BROKEN,
            "somebody still has the other side",
        );
        expect(&its, &expected);
        assert_eq!([its.more[0], its.more[1]], [[FIRST, 0], [SECOND, 0]]);
        assert_eq!(its.block(ROOM + 3024), [0, 5], "the new program's bytes");
        let of_the_child = |nth: usize| [0, 8, 16].map(|more| word(&page[24 * nth + more..]));
        assert_eq!(of_the_child(1)[0], 0, "it can't write");
        let [is_good, comer, server] = of_the_child(2);
        assert_eq!([comer, server], its.more[8], "both hear the same");
        assert!(
            is_good == 0 && comer == server,
            "its caller has made both sides"
        );
        let taken = NtStatus::STATUS_PIPE_NOT_AVAILABLE.as_u32();
        assert_eq!(of_the_child(3)[0], u64::from(taken), "it finds the name");
        nothing_is_left(machine);
    })
}
/// The caller makes a mutex with a name, and the new program makes one with the same name. That one gets the caller's, and the name goes with the last handle of
/// both. Another container never finds it.
#[test]
fn a_name_is_known_to_all_programs_of_a_container() {
    alone(|| {
        let machine = machine(2);
        // The name's words are somewhere in both programs: the text of the calls' own numbers will do, and it's the same at the same place.
        let name = |at| asks(NtServiceId::MakesMutex, [0, at, 4, 0]);
        let at = CODE;
        let child = [name(at)];
        let all = [
            name(at),
            starts(),
            waits_for(SECOND),
            asks(NtServiceId::NtClose, [FIRST]),
            name(at),
        ];
        for _ in 0..2 {
            let mut output = run(&machine, with_a_list(&all, &list_of(&child)));
            let page = output.stderr.bytes.drain(..PAGE).collect::<Vec<_>>();
            assert_eq!(word(&page), 0, "the other program's mutex");
            assert_eq!(word(&page[16..]), 1, "the other program finds it");
            let its = found(&all, output);
            assert_eq!(its.more[0], [FIRST, 0], "nobody has it yet");
            assert_eq!(its.more[1][0], SECOND);
            assert_eq!(its.more[4], [FIRST, 0], "its last handle has gone");
        }
        nothing_is_left(machine);
    })
}
/// The caller marks its handle of a mutex, starts a program that sleeps, and closes its own. The name is there for as long as the new program is.
#[test]
fn a_name_stays_with_a_copied_handle() {
    alone(|| {
        let machine = machine(2);
        let name = asks(NtServiceId::MakesMutex, [0, CODE, 4, 0]);
        let close = asks(NtServiceId::NtClose, [FIRST]);
        let all = [
            name,
            asks(NtServiceId::MarksHandle, [FIRST, 1]),
            starts(),
            close,
            name,
            close,
            ends(SECOND, 5),
            waits_for(SECOND),
            name,
        ];
        let its = found(
            &all,
            run(&machine, with_a_list(&all, &list_of(&[sleeps()]))),
        );
        expect(&its, &[(GOOD_CALL, "it goes well"); 9]);
        let was_there = [0usize, 4, 8].map(|nth| its.more[nth]);
        assert_eq!(was_there[0], [FIRST, 0], "nobody has it yet");
        assert_eq!(was_there[1], [FIRST, 1], "the new program still has it");
        assert_eq!(was_there[2], [FIRST, 0], "its last handle has gone");
        nothing_is_left(machine);
    })
}
// The first instruction fails.
code!(fails, "ud2");
// It ends with 42, whatever has failed.
code!(
    ends_with_42,
    "mov r10, -1",
    "mov edx, 42",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// In the caller's memory something else is at that place, and in the new program nothing is where the caller goes on.
#[test]
fn a_new_program_has_its_own_place_for_failures() {
    alone(|| {
        let machine = machine(2);
        let all = [
            starts(),
            waits_for(FIRST),
            asks(NtServiceId::TellsProcess, [FIRST]),
        ];
        let list = list_that_hears(fails(), ends_with_42(), &[]);
        let its = found(&all, run(&machine, with_a_list(&all, &list)));
        expect(&its, &[(GOOD_CALL, "it goes well"); 3]);
        assert_eq!(its.more[2][0], 42, "it goes on where its own list says");
        nothing_is_left(machine);
    })
}
/// Two new programs, one after the other. All marked handles go along, and neither has the numbers under which its maker knows the first one.
#[test]
fn a_new_programs_handles_arent_marked() {
    alone(|| {
        const NOBODYS: u64 = NtStatus::STATUS_INVALID_HANDLE.0 as u64;
        let machine = machine(2);
        let child = [FIRST, SECOND].map(|its| asks(NtServiceId::NtClose, [its]));
        let all = [starts(), waits_for(FIRST), starts(), waits_for(24)];
        let mut output = run(&machine, with_a_list(&all, &list_of(&child)));
        assert_eq!(output.stderr.bytes.len(), 3 * PAGE);
        for of_a_child in output
            .stderr
            .bytes
            .drain(..2 * PAGE)
            .as_slice()
            .chunks(PAGE)
        {
            let answers = [word(of_a_child), word(&of_a_child[24..])];
            assert_eq!(answers, [NOBODYS; 2], "it has a handle of the first one");
        }
        let its = found(&all, output);
        expect(&its, &[(GOOD_CALL, "it goes well"); 4]);
        assert_eq!([its.more[0], its.more[2]], [[FIRST, SECOND], [24, 28]]);
        nothing_is_left(machine);
    })
}
/// A port has one handle only. The caller marks it, and can still use it after the new program has ended.
#[test]
fn a_port_stays_with_its_program() {
    alone(|| {
        let machine = machine(2);
        let child = [asks(NtServiceId::NtClose, [FIRST])];
        let all = [
            asks(NtServiceId::MakesPort, []),
            asks(NtServiceId::MarksHandle, [FIRST, 1]),
            starts(),
            waits_for(SECOND),
            asks(NtServiceId::PutsPacket, [FIRST, 1, 2, 3]),
        ];
        let mut output = run(&machine, with_a_list(&all, &list_of(&child)));
        let page = output.stderr.bytes.drain(..PAGE).collect::<Vec<_>>();
        assert_eq!(
            word(&page) as u32,
            NtStatus::STATUS_INVALID_HANDLE.0,
            "the new program has the port too"
        );
        let its = found(&all, output);
        expect(&its, &[(GOOD_CALL, "it goes well"); 5]);
        nothing_is_left(machine);
    })
}
/// The three handles that the caller began with are marked. The new program has none of them, so nobody ever sees what it writes.
#[test]
fn nothing_goes_along_unasked() {
    alone(|| {
        let machine = machine(2);
        let all = [starts(), waits_for(FIRST)];
        let output = run(
            &machine,
            with_a_list_and(makes_calls(), 0, &all, &list_of(&[])),
        );
        assert_eq!(
            output.stderr.bytes.len(),
            PAGE,
            "it has a handle that nobody has given it"
        );
        expect(&found(&all, output), &[(GOOD_CALL, "it goes well"); 2]);
        nothing_is_left(machine);
    })
}
// It has a CPU for a while, about a tenth of a second, and then goes on with what lies behind it.
code!(is_busy, "mov eax, 300000000", "2: dec eax", "jnz 2b");
/// The caller has had a CPU for a while, and the new program sleeps nearly at once. A program never had a CPU for longer than at its end.
#[test]
fn a_running_programs_times_are_its_own() {
    alone(|| {
        const TIMES: u64 = ROOM + 3000;
        let machine = machine(2);
        let tell = |of, nth: u64| asks(NtServiceId::TellsTimes, [of, TIMES + 32 * nth]);
        let all = [
            tell(u64::MAX, 0),
            starts(),
            tell(FIRST, 1),
            ends(FIRST, 5),
            waits_for(FIRST),
            tell(FIRST, 2),
        ];
        let code = [is_busy(), makes_calls()].concat();
        let its = found(
            &all,
            run(
                &machine,
                with_a_list_and(&code, 1, &all, &list_of(&[sleeps()])),
            ),
        );
        expect(&its, &[(GOOD_CALL, "it goes well"); 6]);
        let times = [0u64, 1, 2].map(|nth| {
            let at = TIMES + 32 * nth;
            let ([began, ended], [kernel, user]) = (its.block(at), its.block(at + 16));
            (began, ended, kernel + user)
        });
        let [own, running, over] = times;
        assert!(running.0 > own.0, "{times:?}: it began after its maker");
        assert_eq!((running.1, own.1), (0, 0), "both run");
        assert!(
            running.2 <= over.2,
            "{times:?}: it had a CPU for longer than in its whole life"
        );
        assert_eq!(over.0, running.0, "{times:?}: it began once");
        assert!(over.1 >= over.0, "{times:?}: it has ended");
        nothing_is_left(machine);
    })
}
/// The first thread of the new program, which its maker asks for while it runs and after its end.
#[test]
fn a_threads_times_are_its_own() {
    alone(|| {
        const TIMES: u64 = ROOM + 3000;
        const MYSELF: u64 = u64::MAX - 1;
        let machine = machine(2);
        let tell = |of, nth: u64| asks(NtServiceId::TellsThreadTimes, [of, TIMES + 40 * nth]);
        let all = [
            starts(),
            tell(MYSELF, 0),
            tell(SECOND, 1),
            ends(FIRST, 5),
            waits_for(FIRST),
            tell(SECOND, 2),
            tell(SECOND, 3),
            tell(FIRST, 4),
            tell(0, 4),
            tell(8, 4),
            asks(NtServiceId::TellsThreadTimes, [SECOND, 1 << 47]),
        ];
        let its = found(
            &all,
            run(&machine, with_a_list(&all, &list_of(&[sleeps()]))),
        );
        let mut expected = vec![(GOOD_CALL, "it goes well"); 7];
        expected.extend([
            (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "a program"),
            (NtStatus::STATUS_INVALID_HANDLE, "nothing"),
            (NtStatus::STATUS_OBJECT_TYPE_MISMATCH, "an output"),
            (NtStatus::STATUS_ACCESS_VIOLATION, "no place"),
        ]);
        expect(&its, &expected);
        let times = [0u64, 1, 2, 3, 4].map(|nth| {
            let at = TIMES + 40 * nth;
            let ([began, ended], [kernel, user]) = (its.block(at), its.block(at + 16));
            let [cycles, _] = its.block(at + 32);
            (began, ended, kernel + user, cycles)
        });
        let [own, running, over, again, untouched] = times;
        assert!(running.0 > own.0, "{times:?}: it began after its maker");
        assert_eq!((own.1, running.1), (0, 0), "{times:?}: both run");
        assert!(own.3 > 0 && running.3 > 0, "{times:?}: they had a CPU");
        assert_eq!(over.0, running.0, "{times:?}: it began once");
        assert!(over.1 >= over.0, "{times:?}: it has ended");
        assert!(running.2 <= over.2, "{times:?}: its times never go back");
        assert!(running.3 <= over.3, "{times:?}: its cycles never go back");
        assert_eq!(again, over, "after its end nothing changes");
        assert_eq!(untouched, (0, 0, 0, 0), "nothing is written for a no");
        nothing_is_left(machine);
    })
}
/// By their numbers a program finds itself and what it has started, and that only until it's over. The new one doesn't find its maker. And a program that is less
/// urgent than others hands that on.
/// Which libraries a program has only it may see. Whoever has started it hears that nobody has written the rest, and without the rights it hears that.
#[test]
fn a_program_sees_only_its_own_libraries() {
    alone(|| {
        const ITSELF: u64 = u64::MAX;
        const CHILD: u64 = FIRST;
        const COPIES: u64 = FIRST + 8;
        let unwritten = NtStatus::STATUS_NOT_IMPLEMENTED;
        let refused = NtStatus::STATUS_ACCESS_DENIED;
        let sees = |of| asks(NtServiceId::SeesProgram, [of]);
        let copies = |of, rights| asks(NtServiceId::CopiesHandle, [of, 0, 1, rights]);
        let cases = [
            (starts(), GOOD_CALL, "it starts"),
            (sees(ITSELF), GOOD_CALL, "its own list"),
            (sees(CHILD), unwritten, "its child's list"),
            (copies(CHILD, 0x10), GOOD_CALL, "one only to read"),
            (sees(COPIES), refused, "its child's, only to read"),
            (copies(CHILD, 0x1000), GOOD_CALL, "one only to ask"),
            (sees(COPIES + 4), refused, "its child's, only to ask"),
            (copies(ITSELF, 0x1010), GOOD_CALL, "one for both"),
            (sees(COPIES + 8), GOOD_CALL, "its own by a handle"),
            (ends(CHILD, 5), GOOD_CALL, "the child ends"),
            (waits_for(CHILD), GOOD_CALL, "it's over"),
            (sees(CHILD), unwritten, "the list of one that is over"),
            (
                sees(CHILD + 4),
                NtStatus::STATUS_OBJECT_TYPE_MISMATCH,
                "a thread",
            ),
            (sees(0), NtStatus::STATUS_INVALID_HANDLE, "no handle"),
        ];
        let all = cases.map(|(asks, ..)| asks);
        let machine = machine(2);
        let output = run(&machine, with_a_list(&all, &list_of(&[sleeps()])));
        expect(
            &found(&all, output),
            &cases.map(|(_, status, or)| (status, or)),
        );
        nothing_is_left(machine);
    })
}
#[test]
fn a_program_opens_each_one_of_its_container() {
    alone(|| {
        const NOBODY: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const REFUSED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
        const ITSELF: u64 = u64::MAX;
        const EVENT: u64 = FIRST;
        const CHILD: u64 = FIRST + 4;
        const ENDS: u64 = FIRST + 12;
        const ASKS: u64 = FIRST + 16;
        const IDLE: u64 = 0x40;
        const HIGH: u64 = 0x80;
        let open = |number, may| asks(NtServiceId::OpensProcess, [number, may]);
        let class = |of| asks(NtServiceId::TellsPriority, [of]);
        let becomes = |of, class| asks(NtServiceId::SetsPriority, [of, class]);
        // It waits until its maker says so.
        let both = |mine, its| {
            let child = [
                open(mine, 1),
                open(its, 1),
                waits_for(EVENT),
                asks(NtServiceId::TellsMaker, []),
            ];
            let all = vec![
                asks(NtServiceId::MakesEvent, [1, 0]),
                asks(NtServiceId::MarksHandle, [EVENT, 1]),
                becomes(ITSELF, IDLE),
                starts(),
                asks(NtServiceId::TellsProcess, [ITSELF]),
                asks(NtServiceId::TellsProcess, [CHILD]),
                open(its, 0x1),
                open(its, 0x400),
                class(CHILD),
                becomes(CHILD, HIGH),
                class(ASKS),
                class(ENDS),
                becomes(ASKS, IDLE),
                class(ITSELF),
                becomes(CHILD, 0),
                becomes(0, 0),
                becomes(0, HIGH),
                asks(NtServiceId::SetsEvent, [EVENT, 1]),
                waits_for(CHILD),
                class(ASKS),
                open(its, 0x1),
                open(its + 4, 0x1),
                open(mine, 0x1),
                open(mine + 3, 0x1),
            ];
            let list = list_of(&child);
            let mut output = run(&machine(2), with_a_list(&all, &list));
            let page = output.stderr.bytes.drain(..PAGE).collect::<Vec<_>>();
            let answers = [0, 24, 48].map(|at| NtStatus(word(&page[at..]) as u32));
            let started_by = word(&page[3 * 24 + 8..]);
            (found(&all, output), answers, started_by)
        };
        // The first programs of each machine have the same numbers.
        let (its, ..) = both(0, 0);
        let [mine, child] = [its.more[4][1], its.more[5][1]];
        let (its, [maker, itself, waited], started_by) = both(mine, child);
        assert_eq!(started_by, mine, "who has started it");
        assert_eq!(maker, GOOD_CALL, "it finds whoever has started it");
        assert_eq!([itself, waited], [GOOD_CALL; 2], "it finds itself");
        let mut expected = vec![(GOOD_CALL, "it goes well"); 11];
        expected.extend([
            (REFUSED, "a handle that ends it tells no class"),
            (REFUSED, "a handle that asks sets no class"),
            (GOOD_CALL, "its own"),
            (NOBODY, "no class"),
            (NOBODY, "no class, and no program"),
            (NtStatus::STATUS_INVALID_HANDLE, "no program"),
            (GOOD_CALL, "the new one goes on"),
            (GOOD_CALL, "it ends"),
            (GOOD_CALL, "its class is still known"),
            (NOBODY, "it's over"),
            (NOBODY, "nobody has that number"),
            (GOOD_CALL, "it finds itself"),
            (GOOD_CALL, "the lowest bits don't count"),
        ]);
        expect(&its, &expected);
        let classes = [8, 10, 13, 19].map(|nth| its.more[nth][0]);
        assert_eq!(classes, [IDLE, HIGH, IDLE, HIGH], "{:?}", its.more);
        assert_eq!([its.more[6][0], its.more[7][0]], [ENDS, ASKS]);
    })
}
/// Two containers in one machine, and a program in each. The numbers of both are known, and no other number is in between that somebody has.
#[test]
fn a_program_of_another_container_isnt_there() {
    alone(|| {
        const ITSELF: u64 = u64::MAX;
        let tells = asks(NtServiceId::TellsProcess, [ITSELF]);
        // The first two programs of each machine have the same numbers.
        let numbers = {
            let machine = machine(2);
            [(); 2].map(|()| found(&[tells], run(&machine, calls(&[tells]))).more[0][1])
        };
        let [first, second] = numbers;
        assert_ne!(first, second, "each has its own number");
        let machine = machine(2);
        let (running, neighbour) = waits_for_a_reader(&machine);
        let all: Vec<_> = (first..=second)
            .map(|number| asks(NtServiceId::OpensProcess, [number, 0]))
            .collect();
        let its = found(&all, run(&machine, calls(&all)));
        for (number, answer) in (first..=second).zip(&its.answers) {
            let right = if number == second {
                GOOD_CALL
            } else {
                NtStatus::STATUS_INVALID_PARAMETER
            };
            let who = if number == first {
                "of its neighbour"
            } else {
                ""
            };
            let status = NtStatus(*answer as u32);
            assert_eq!(status, right, "somebody has the number {number} {who}");
        }
        drop(neighbour);
        assert_eq!(running.wait().expect("it ends"), DONE);
        nothing_is_left(machine);
    })
}
/// A program is told to end, and at once somebody asks for its number. Whoever asks gets a good handle, which hears of the end, or none at all. After the end there is none.
///
/// Both answers are right, so the test needs neither of them to come.
#[test]
fn a_program_that_ends_just_now_is_there_or_not() {
    alone(|| {
        const ROUNDS: usize = 3;
        const NOBODY: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const CHILD: u64 = FIRST;
        const FROM_BEFORE: u64 = FIRST + 8;
        const FROM_THEN: u64 = FIRST + 12;
        let open = |number| asks(NtServiceId::OpensProcess, [number, 1]);
        let tells = |of| asks(NtServiceId::TellsProcess, [of]);
        let closes = |of| asks(NtServiceId::NtClose, [of]);
        let rounds = |numbers: [u64; ROUNDS]| {
            let all: Vec<_> = numbers
                .into_iter()
                .flat_map(|number| {
                    [
                        starts(),
                        tells(CHILD),
                        open(number),
                        ends(FROM_BEFORE, 7),
                        open(number),
                        waits_for(FROM_THEN),
                        tells(FROM_THEN),
                        waits_for(FROM_BEFORE),
                        tells(FROM_BEFORE),
                        open(number),
                        closes(CHILD),
                        closes(CHILD + 4),
                        closes(FROM_BEFORE),
                        closes(FROM_THEN),
                    ]
                })
                .collect();
            let machine = machine(2);
            let its = found(
                &all,
                run(&machine, with_a_list(&all, &list_of(&[sleeps()]))),
            );
            nothing_is_left(machine);
            its
        };
        // Each machine gives the same numbers. Here nobody ends its children by the handle that it doesn't get.
        let before = rounds([0; ROUNDS]);
        let steps = before.more.len() / ROUNDS;
        let numbers = core::array::from_fn(|nth| before.more[nth * steps + 1][1]);
        let its = rounds(numbers);
        let status: Vec<_> = its
            .answers
            .iter()
            .map(|its| NtStatus(*its as u32))
            .collect();
        let each = status.chunks(steps).zip(its.more.chunks(steps));
        for (nth, (status, more)) in each.enumerate() {
            assert_eq!(more[1][1], numbers[nth], "round {nth}: its number");
            assert_eq!(status[..4], [GOOD_CALL; 4], "round {nth}: it's there");
            let from_then = [status[4], status[5], status[6]];
            if status[4] == GOOD_CALL {
                assert_eq!(from_then, [GOOD_CALL; 3], "round {nth}: a good handle");
                assert_eq!(more[6][0], 7, "round {nth}: it hears how it ended");
            } else {
                let none = NtStatus::STATUS_INVALID_HANDLE;
                assert_eq!(from_then, [NOBODY, none, none], "round {nth}: no handle");
            }
            assert_eq!(
                status[7..9],
                [GOOD_CALL; 2],
                "round {nth}: the first one hears"
            );
            assert_eq!(more[8][0], 7, "round {nth}: how it ended");
            assert_eq!(status[9], NOBODY, "round {nth}: it's over");
        }
    })
}
/// Any byte of a list may be wrong. The new program is refused, or it does something else, and in the end it's gone. Its caller and a neighbour go on, and
/// at last a good list still starts a program.
#[test]
fn a_damaged_list_harms_nobody_else() {
    alone(|| {
        const IN_ONE_PROGRAM: u64 = 8;
        const PROGRAMS: u64 = 120;
        let machine = machine(2);
        let good = list_of(&[]);
        let len = good.len() as u64;
        let (mut refused, mut started) = (0, 0);
        let (running, mut neighbour) = waits_for_a_reader(&machine);
        let mut state = 1u64;
        let mut random = |below: u64| {
            // Any numbers will do, and they are the same each time.
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        for _ in 0..PROGRAMS {
            let mut lists = Vec::new();
            let mut blocks = Vec::new();
            let mut all = vec![asks(NtServiceId::MarksHandle, [12, 0])];
            for nth in 0..=IN_ONE_PROGRAM {
                let mut list = good.clone();
                if nth < IN_ONE_PROGRAM {
                    // Mostly in its head and its parts: what comes behind them is the new program's own matter.
                    for _ in 0..=random(3) {
                        let below = if random(4) == 0 { len } else { 400 };
                        list[random(below) as usize] = random(256) as u8
                    }
                }
                all.push(asks(NtServiceId::StartsProgram, [BLOCKS + nth * 48]));
                blocks.extend([LIST + nth * len, len, 1, 0, 0, 0]);
                lists.extend(list);
                if nth < IN_ONE_PROGRAM {
                    all.push(ends(FIRST, 1))
                }
                all.extend([
                    waits_for(FIRST),
                    asks(NtServiceId::NtClose, [FIRST]),
                    asks(NtServiceId::NtClose, [SECOND]),
                ])
            }
            let mut data = the_calls(&all);
            data.resize((BLOCKS - DATA) as usize, 0);
            data.extend(blocks.iter().flat_map(bytes_of));
            data.resize((LIST - DATA) as usize, 0);
            data.extend(lists);
            let output = run(&machine, program(makes_calls(), DATA, THREAD, &data));
            let its = found(&all, output);
            assert_eq!(its.end, DONE, "the caller goes on");
            let starts = its.answers[1..].iter().step_by(5);
            for answer in starts.take(IN_ONE_PROGRAM as usize) {
                if *answer == 0 {
                    started += 1
                } else {
                    refused += 1
                }
            }
            let last = its.answers.len() - 4;
            assert_eq!(its.answers[last..], [0; 4], "a good list starts a program");
        }
        assert!(
            refused > 100 && started > 100,
            "{refused} refused, {started} started"
        );
        let mut rest = Vec::new();
        neighbour.read_to_end(&mut rest).expect("its output");
        assert_eq!(rest.len(), UNREAD);
        assert_eq!(
            running.wait().expect("it ends"),
            DONE,
            "the neighbour goes on"
        );
        nothing_is_left(machine);
    })
}

const ROUNDS: u32 = 4000;
// So many new programs, one after the other, and it notes how much memory the machine has left. After as many more it looks again, until no more than 32 pages
// are missing: what an ended program had goes a moment after others hear of its end. After 5,000 looks it ends with 1,000 and the pages that are still missing,
// and with 7 if a call fails.
code!(
    starts_many,
    "mov rbx, rcx",
    "xor r14d, r14d",
    "mov r13d, 5000",
    "2: mov r12d, [rbx + 28]",
    "3: mov r10, [rbx]",
    // It doesn't come suspended.
    "xor edx, edx",
    "mov eax, [rbx + 8]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov rsi, rdx",
    "mov rdi, r8",
    "mov r10, rsi",
    "mov edx, 60000",
    "mov eax, [rbx + 12]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    "mov r10, rsi",
    "mov eax, [rbx + 16]",
    "syscall",
    "mov r10, rdi",
    "mov eax, [rbx + 16]",
    "syscall",
    "dec r12d",
    "jnz 3b",
    "test r14, r14",
    "jnz 5f",
    "mov eax, [rbx + 20]",
    "syscall",
    "mov r14, r8",
    "sub r14, 32 * 4096",
    "jmp 2b",
    // A millisecond, and it looks again.
    "5: mov eax, [rbx + 20]",
    "syscall",
    "cmp r8, r14",
    "jae 6f",
    "dec r13d",
    "jz 7f",
    "mov r10d, 1",
    "mov eax, [rbx + 24]",
    "syscall",
    "jmp 5b",
    "7: mov rdx, r14",
    "sub rdx, r8",
    "shr rdx, 12",
    "add edx, 1000",
    "jmp 8f",
    "6: mov edx, 77",
    "jmp 8f",
    "9: mov edx, 7",
    "8: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// `along` is 1 if the new ones get its handles.
fn starts_so_many(rounds: u32, along: u64) -> LaunchSpec {
    let list = list_of(&[]);
    let number = |its: NtServiceId| its.as_u32();
    let mut data: Vec<u8> = bytes_of(&BLOCKS).to_vec();
    data.extend(
        [
            NtServiceId::StartsProgram,
            NtServiceId::WaitsForOne,
            NtServiceId::NtClose,
            NtServiceId::TellsFreeMemory,
            NtServiceId::Sleeps,
        ]
        .map(number)
        .iter()
        .flat_map(bytes_of),
    );
    data.extend(bytes_of(&rounds));
    data.resize((BLOCKS - DATA) as usize, 0);
    data.extend(
        [LIST, list.len() as u64, along, 0, 0]
            .iter()
            .flat_map(bytes_of),
    );
    data.resize((LIST - DATA) as usize, 0);
    data.extend(&list);
    program(starts_many(), DATA, THREAD, &data)
}
/// The caller starts one program after another, and each says that it runs. Once so many have said so, the caller is ended. It is about to start the next one
/// then, or waits for one to load. It ends, and neither of the two leaves anything behind.
#[test]
fn a_caller_can_be_ended_while_it_waits() {
    alone(|| {
        let machine = machine(2);
        for nth in 1..=60 {
            let what = LaunchSpec {
                stderr: Stdio::Piped,
                ..starts_so_many(u32::MAX, 1)
            };
            let mut running = machine.run(what).expect("it starts");
            let mut says = running.take_stderr().expect("what they say");
            says.read_exact(&mut vec![0; nth * PAGE])
                .expect("so many have run");
            running.kill(ANSWERS.time()).expect("the machine is there");
            let end = running.wait().expect("the machine is there");
            assert_eq!(end.how, How::Killed, "{nth}: it ends by itself");
        }
        nothing_is_left(machine);
    })
}
/// Nothing of a program stays when it has ended and nobody has a handle of it, also while its caller goes on. The new programs get nothing of the caller's.
///
/// Each CPU keeps a few pages at hand, 16 as we have seen, however many programs there were. If each program left 64 bytes, that would be 62.
#[test]
fn programs_that_have_gone_leave_nothing() {
    alone(|| {
        let machine = machine(2);
        let output = run(&machine, starts_so_many(ROUNDS, 0));
        // 1,000 and the pages that are missing.
        let its = output.end;
        assert!(
            its.code < 1000,
            "{its:?}: not all pages have gone with the programs"
        );
        assert_eq!(
            output.end, DONE,
            "a new program doesn't start, or isn't over"
        );
        nothing_is_left(machine);
    })
}

// What its machine is called. It writes the name to its output, and ends with the sum of its letters. A program whose line has no word behind the name starts itself with one first, and ends with 77 if the
// new one has ended with the same sum. 1 to 4 say what went wrong.
file!(
    asks_for_the_name,
    [
        50 "LoadLibraryA",
        51 "GetProcAddress",
        52 "CreateProcessW",
        53 "ExitProcess",
        54 "GetStdHandle",
        55 "WriteFile",
        56 "WaitForSingleObject",
        57 "GetExitCodeProcess",
        58 "GetCommandLineW",
    ],
    "sub rsp, 0x448",
    "lea rcx, [rip + 7f]",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "mov rcx, rax",
    "lea rdx, [rip + 8f]",
    "call qword ptr [rip + 51f]",
    "mov ecx, 0x202",
    "lea rdx, [rsp + 0x100]",
    "call rax",
    "mov rcx, rbx",
    "lea rdx, [rip + 9f]",
    "call qword ptr [rip + 51f]",
    "lea rcx, [rsp + 0x100]",
    "mov edx, 256",
    "call rax",
    "mov ecx, 1",
    "test eax, eax",
    "jnz 6f",
    // R12 counts the letters, and R13 is their sum.
    "xor r12d, r12d",
    "xor r13d, r13d",
    "2: movzx eax, byte ptr [rsp + r12 + 0x100]",
    "test eax, eax",
    "jz 3f",
    "add r13d, eax",
    "inc r12d",
    "jmp 2b",
    "3: mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x100]",
    "mov r8d, r12d",
    "lea r9, [rsp + 0x50]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 55f]",
    "call qword ptr [rip + 58f]",
    "mov ecx, r13d",
    "cmp word ptr [rax + 2], 0",
    "jne 6f",
    "lea rdi, [rsp + 0x60]",
    "xor eax, eax",
    "mov ecx, 16",
    "rep stosq",
    "mov dword ptr [rsp + 0x60], 104",
    // "p x", which has to be where it can be changed.
    "mov rax, 0x7800200070",
    "mov [rsp + 0x100], rax",
    "lea rcx, [rip + 5f]",
    "lea rdx, [rsp + 0x100]",
    "xor r8d, r8d",
    "xor r9d, r9d",
    // It takes the handles along.
    "mov qword ptr [rsp + 0x20], 1",
    "mov [rsp + 0x28], r8",
    "mov [rsp + 0x30], r8",
    "mov [rsp + 0x38], r8",
    "lea rax, [rsp + 0x60]",
    "mov [rsp + 0x40], rax",
    "lea rax, [rsp + 0xe0]",
    "mov [rsp + 0x48], rax",
    "call qword ptr [rip + 52f]",
    "mov ecx, 2",
    "test eax, eax",
    "jz 6f",
    "mov rcx, [rsp + 0xe0]",
    "mov edx, -1",
    "call qword ptr [rip + 56f]",
    "mov rcx, [rsp + 0xe0]",
    "lea rdx, [rsp + 0x50]",
    "call qword ptr [rip + 57f]",
    "mov ecx, 3",
    "test eax, eax",
    "jz 6f",
    "mov ecx, 4",
    "cmp [rsp + 0x50], r13d",
    "jne 6f",
    "mov ecx, 77",
    "6: call qword ptr [rip + 53f]",
    "ud2",
    "7: .asciz \"ws2_32.dll\"",
    "8: .asciz \"WSAStartup\"",
    "9: .asciz \"gethostname\"",
    ".balign 2",
    "5: .word 'p', 'r', 'o', 'g', 'r', 'a', 'm', '.', 'e', 'x', 'e', 0",
);
/// Whoever starts a program gives its machine a name, and a program that this one starts has the same. Three of them are on one machine at once, and each hears its own.
#[test]
fn a_program_and_its_child_have_one_name() {
    alone(|| {
        let (file, mut files) = (asks_for_the_name(), Folder::default());
        files.file("program.exe", file).expect("a name");
        let program = Program::with_files(file, &files).expect("a program");
        let long = "n".repeat(63);
        let machine = machine(2);
        let all = [None, Some("build-7"), Some(&*long)].map(|name| {
            let mut told = Parameters {
                command_line: "p".into(),
                ..Parameters::default()
            };
            if let Some(name) = name {
                told.name = MachineName::new(name).expect("a name")
            }
            let what = LaunchSpec {
                stdout: ALL,
                ..program.launch(&told).expect("it can start")
            };
            let running = machine.run(what).expect("it starts");
            (name.unwrap_or("carrick"), running)
        });
        for (name, running) in all {
            let its = running.wait_with_output().expect("it ends");
            let said = String::from_utf8(its.stdout.bytes).expect("a text");
            // The child writes it too.
            assert_eq!(said, name.repeat(2), "the name that was given");
            let end = End {
                how: How::Exited,
                code: 77,
            };
            assert_eq!(its.end, end, "its child");
        }
        nothing_is_left(machine);
    })
}

//! A program that starts another one. `start_rules.json` and `child_rules.json` have what Windows says. The programs that asked there need files that they
//! can write, so here is one of our own that makes the same calls.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How};
use carrick_nt::{Folder, Parameters, Program};
use carrick_nt_abi::{NtServiceId, NtStatus};
use carrick_wire::Writer;
use common::*;
use ours::*;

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
    inherits: 0,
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

/// The errors of `CreateProcessW` for a wrong name, folder or environment, and for whatever nobody has written. A good call comes to the kernel, and there
/// nobody can start a program yet.
#[test]
fn a_program_hears_why_another_one_doesnt_start() {
    const COMES_TO_THE_KERNEL: u32 = 1;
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
    let all = [
        ("itself", GOOD, COMES_TO_THE_KERNEL),
        (
            "its name alone",
            name(Some("program.exe")),
            COMES_TO_THE_KERNEL,
        ),
        (
            "large letters",
            name(Some("PROGRAM.EXE")),
            COMES_TO_THE_KERNEL,
        ),
        (
            "a point and a slash",
            name(Some("./program.exe.")),
            COMES_TO_THE_KERNEL,
        ),
        ("a file that isn't there", name(Some("nobody.exe")), 2),
        ("a name without its end", name(Some("program")), 2),
        ("a folder that isn't there", name(Some(r"nobody\x.exe")), 3),
        ("an empty name", name(Some("")), 3),
        ("a folder", name(Some("sub")), 5),
        ("a text", name(Some("other.txt")), 193),
        (
            "words",
            environment("b=1\0A=2\0=C:=C:\\x\0a=\0"),
            COMES_TO_THE_KERNEL,
        ),
        ("no words", environment(""), COMES_TO_THE_KERNEL),
        ("a word without a value", environment("b=1\0a\0"), 87),
        (
            "a folder to begin in",
            folder(r"C:\sub\"),
            COMES_TO_THE_KERNEL,
        ),
        ("that isn't there", folder("nobody"), 267),
        ("that is a file", folder("other.txt"), 267),
        ("with an empty name", folder(""), 123),
        (
            "suspended",
            Call {
                flags: 0x8_0404,
                ..GOOD
            },
            1,
        ),
        ("a wrong length", Call { len: 104, ..GOOD }, 87),
        ("no name", name(None), 1),
        (
            "no list",
            Call {
                flags: 0x400,
                len: 104,
                ..GOOD
            },
            COMES_TO_THE_KERNEL,
        ),
    ];
    alone(move || {
        let mut files = Folder::default();
        for path in ["other.txt", "sub/inside.txt"] {
            files.file(path, b"text".as_slice()).expect("a name");
        }
        let machine = machine(1);
        for (what, call, error) in all {
            let program = Program::with_files(&call.file(), &files).expect("it can start");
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
/// What our `kernel32` never says, but a program can call the kernel by itself. A good one comes as far as the core, which can't start a program inside of a
/// container yet.
#[test]
fn a_new_programs_description_is_looked_at_first() {
    alone(|| {
        const MOST: u64 = 1 << 20;
        const NOWHERE: NtStatus = NtStatus::STATUS_ACCESS_VIOLATION;
        const REFUSED: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
        const UNWRITTEN: NtStatus = NtStatus::STATUS_NOT_IMPLEMENTED;
        const TOO_LONG: NtStatus = NtStatus::STATUS_NO_MEMORY;
        // The first two handles that it makes. Only the first one is marked.
        const MARKED: u64 = 16;
        const OTHER: u64 = 20;
        const LISTS: u64 = BLOCKS + 5 * 8 * 14;
        let top = u64::MAX - 7;
        let all = [
            ([DATA, 64, 0, 0, 0], UNWRITTEN, "nothing goes along"),
            (
                [DATA, MOST, 1, 0, 0],
                UNWRITTEN,
                "what is marked goes along",
            ),
            ([DATA, MOST + 1, 1, 0, 0], TOO_LONG, "a byte too many"),
            (
                [DATA, u64::MAX, 1, 0, 0],
                TOO_LONG,
                "as many as there are numbers",
            ),
            ([top, 64, 1, 0, 0], NOWHERE, "it ends behind every address"),
            ([1 << 47, 64, 1, 0, 0], NOWHERE, "it's the kernel's"),
            ([DATA, 64, 3, 0, 0], REFUSED, "a word without a meaning"),
            ([DATA, 64, 2, LISTS, 0], UNWRITTEN, "a list without handles"),
            ([DATA, 64, 2, LISTS, 1], UNWRITTEN, "a list with one"),
            (
                [DATA, 64, 2, LISTS, 2],
                REFUSED,
                "a list that names one twice",
            ),
            (
                [DATA, 64, 2, LISTS + 8, 2],
                REFUSED,
                "the second one isn't marked",
            ),
            ([DATA, 64, 2, LISTS + 16, 1], REFUSED, "it isn't marked"),
            (
                [DATA, 64, 2, 0, u64::MAX],
                NOWHERE,
                "a list that is nowhere",
            ),
            (
                [DATA, 64, 2, top, 2],
                NOWHERE,
                "a list behind every address",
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

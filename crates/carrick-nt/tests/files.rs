//! A program and the files that somebody has given it. What Windows says to the same questions, `windows/` compares.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{End, How, Machine};
use carrick_arch::PAGE;
use carrick_conformance_nt::programs::NODE_SMALL;
use carrick_nt::{BadProgram, Folder, Parameters, Program};
use carrick_nt_abi::{FileRights, Lists, NtServiceId, NtStatus, OpenOptions, Opens};
use carrick_wire::{Cursor, bytes_of};
use common::*;
use ours::*;

const OK: NtStatus = NtStatus::STATUS_SUCCESS;
/// The first handle that a program gets by itself.
const FIRST: u64 = 16;
const TO: u64 = DATA + 0x1_0000;

/// What a program wants of what it opens.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wants {
    /// To hear of a file.
    ToAsk,
    /// The same of a folder too.
    AFolderToo,
    ToRead,
    ToReadAFolderToo,
}
fn open(path: u64, units: usize, wants: Wants) -> Asks {
    let (rights, options) = match wants {
        Wants::ToAsk => (FileRights::TO_ASK, OpenOptions::NO_FOLDER),
        Wants::AFolderToo => (FileRights::TO_ASK, OpenOptions::NONE),
        Wants::ToRead => (FileRights::TO_READ, OpenOptions::NO_FOLDER),
        Wants::ToReadAFolderToo => (FileRights::TO_READ, OpenOptions::NONE),
    };
    opens_file(path, units as u64, rights, options)
}
fn read(handle: u64, to: u64, len: u64, from: u64) -> Asks {
    Asks {
        number: NtServiceId::NtReadFile.as_u32().into(),
        first: [handle, 0, 0, 0],
        more: [TO - 64, to, len, from, 0],
    }
}
/// A program that asks for each of these paths, one after the other.
fn opens(files: &Folder, all: &[(&str, Wants)]) -> Vec<NtStatus> {
    let mut words = vec![];
    let mut calls = vec![];
    for (path, how) in all {
        let mut units: Vec<u16> = path.encode_utf16().collect();
        let at = BLOCKS + 8 * words.len() as u64;
        calls.push(open(at, units.len(), *how));
        units.resize(units.len().next_multiple_of(4).max(4), 0);
        let bytes: Vec<u8> = units.iter().flat_map(bytes_of).copied().collect();
        words.extend(bytes.chunks(8).map(word));
    }
    let machine = machine(1);
    let found = found(
        &calls,
        run(&machine, calls_with_files(&calls, &words, files)),
    );
    nothing_is_left(machine);
    let status = |answer: &u64| NtStatus::from_raw(u32::try_from(*answer).expect("a status"));
    found.answers.iter().map(status).collect()
}
#[test]
fn a_path_goes_down_by_its_names() {
    alone(|| {
        let mut files = Folder::default();
        for path in ["a/b/Hello.txt", "a/hello.txt", "\u{e4}/\u{3c3}", "program"] {
            files.file(path, b"1".as_slice()).expect("a name");
        }
        let long = "n".repeat(255);
        files.file(&long, b"1".as_slice()).expect("a name");
        let [ask, folders] = [Wants::ToAsk, Wants::AFolderToo];
        let none = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
        let no_way = NtStatus::STATUS_OBJECT_PATH_NOT_FOUND;
        let no_name = NtStatus::STATUS_OBJECT_NAME_INVALID;
        let no_file = NtStatus::STATUS_FILE_IS_A_DIRECTORY;
        let no_folder = NtStatus::STATUS_NOT_A_DIRECTORY;
        let too_long = format!("{long}n");
        let all = [
            (r"a\b\hello.TXT", ask, OK, "another size of its letters"),
            (r"A\B\hello.txt", ask, OK, "the folders' too"),
            ("\u{c4}\\\u{3a3}", ask, OK, "letters that aren't ASCII"),
            (&long, ask, OK, "the longest name"),
            (&too_long, ask, none, "a longer one"),
            ("a", folders, OK, "a folder"),
            ("a\\", folders, OK, "a folder, with a backslash"),
            ("", folders, OK, "the drive"),
            ("a", ask, no_file, "a folder, and nobody wants one"),
            ("nobody", ask, none, "it isn't there"),
            (r"nobody\b", ask, no_way, "a folder on the way isn't there"),
            (r"a\hello.txt\b", ask, no_way, "a file on the way"),
            (r"a\hello.txt\", folders, no_folder, "a file as a folder"),
            (r"a\\b", folders, no_name, "a name without letters"),
            // Points are for kernel32. Windows' answers below a folder's handle are in `open_rules.json`.
            (r"..\program", ask, no_name, "out of the drive"),
            (r"a\..\a", folders, no_name, "two points"),
            (r"a\.\b", folders, no_way, "one point"),
            (r"program", ask, OK, "a file with the name of ours"),
        ];
        for some in all.chunks(9) {
            let paths: Vec<_> = some.iter().map(|(path, how, ..)| (*path, *how)).collect();
            for (is, (path, _, expected, or)) in opens(&files, &paths).iter().zip(some) {
                assert_eq!(is, expected, "{or}: {path:?}");
            }
        }
    })
}

/// Nothing is at the path's address. So whoever begins to read it says so, and a path that is too long is refused before that.
#[test]
fn a_path_has_a_longest_length() {
    alone(|| {
        const NOWHERE: u64 = 0x5000_0000;
        let all = [32_767, 32_768, 1_000_000, u32::MAX as usize]
            .map(|units| open(NOWHERE, units, Wants::ToAsk));
        let machine = machine(1);
        let files = Folder::default();
        let found = found(&all, run(&machine, calls_with_files(&all, &[], &files)));
        let too_long = (
            NtStatus::STATUS_OBJECT_NAME_INVALID,
            "a path without an end",
        );
        let nowhere = (NtStatus::STATUS_ACCESS_VIOLATION, "the longest path");
        expect(&found, &[nowhere, too_long, too_long, too_long]);
        nothing_is_left(machine);
    })
}

/// `NUL`: whatever goes there is gone, and nothing comes. Each handle of it does only what it was opened for.
#[test]
fn nul_takes_everything_and_has_nothing() {
    alone(|| {
        let null = |how: Opens| asks(NtServiceId::OpensNothing, [how.as_u32().into(), 0, 0]);
        let [both, writes, none] = [
            Opens::TO_READ.with(Opens::TO_WRITE),
            Opens::TO_WRITE,
            Opens::TO_ASK,
        ];
        let write = |handle| Asks::write(handle, BLOCKS, 5, BLOCKS + 64);
        let [first, second, third] = [FIRST, FIRST + 4, FIRST + 8];
        let denied = NtStatus::STATUS_ACCESS_DENIED;
        let end = NtStatus::STATUS_END_OF_FILE;
        let bad = NtStatus::STATUS_ACCESS_VIOLATION;
        let all = [
            (null(both), OK, "the device is always there"),
            (null(writes), OK, "once more"),
            (null(none), OK, "for nothing"),
            (read(first, TO, 8, 0), end, "a read"),
            (write(first), OK, "a write"),
            (
                read(second, TO, 8, 0),
                denied,
                "a read, but it's for writing",
            ),
            (write(second), OK, "a write to the second one"),
            (write(third), denied, "a write, but it's for nothing"),
            (
                Asks::write(first, 0x5000_0000, 5, BLOCKS + 64),
                bad,
                "from nowhere",
            ),
        ];
        let calls: Vec<_> = all.iter().map(|(ask, ..)| *ask).collect();
        let machine = machine(1);
        let files = Folder::default();
        let found = found(&calls, run(&machine, calls_with_files(&calls, &[], &files)));
        let expected: Vec<_> = all.iter().map(|(_, is, or)| (*is, *or)).collect();
        expect(&found, &expected);
        assert_eq!(found.block(BLOCKS + 64), [0, 5], "all of it has gone");
        nothing_is_left(machine);
    })
}

/// A read from a wrong place, or to one, takes nothing.
#[test]
fn a_wrong_read_moves_nothing() {
    alone(|| {
        const NOWHERE: u64 = 0x5000_0000;
        let mut files = Folder::default();
        files.file("n", b"abcdefgh".as_slice()).expect("a name");
        let both = Wants::ToRead;
        // Words that the program has at `BLOCKS`: the name, and two places in the file.
        let words = [u64::from(b'n'), 6, u64::MAX, 100];
        let place = |nth: u64| BLOCKS + 8 * nth;
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        let answer = |nth: u64| BLOCKS + 256 + 8 * nth;
        let all = [
            open(place(0), 1, both),
            read(FIRST, NOWHERE, 4, 0),
            read(FIRST, end - 2, 4, 0),
            read(FIRST, answer(0), 2, NOWHERE),
            read(FIRST, answer(0), 2, place(2)),
            read(FIRST, answer(0), 2, 0),
            read(FIRST, answer(1), 8, place(1)),
            read(FIRST, answer(2), 8, 0),
            asks(
                NtServiceId::MovesInFile,
                [FIRST, (-9i64).cast_unsigned(), 1],
            ),
            asks(
                NtServiceId::MovesInFile,
                [FIRST, (-7i64).cast_unsigned(), 1],
            ),
            read(FIRST, answer(3), 8, place(3)),
            read(FIRST, answer(4), 1, 0),
            open(place(0), 1, Wants::ToAsk),
            read(FIRST + 4, answer(5), 1, 0),
        ];
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with_files(&all, &words, &files)));
        let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
        let over = NtStatus::STATUS_END_OF_FILE;
        let wrong = NtStatus::STATUS_INVALID_PARAMETER;
        expect(
            &found,
            &[
                (OK, "it opens"),
                (nowhere, "to nowhere"),
                (nowhere, "only the first half has a place"),
                (nowhere, "its place in the file is nowhere"),
                (wrong, "before the beginning"),
                (OK, "the first two"),
                (OK, "the last two"),
                (over, "the end"),
                (wrong, "a move before the beginning"),
                (OK, "back"),
                (over, "from far behind the end"),
                (OK, "where it was"),
                (OK, "only to ask"),
                (NtStatus::STATUS_ACCESS_DENIED, "nobody may read it"),
            ],
        );
        let at = |nth: u64| usize::try_from(answer(nth) - ROOM).expect("a place");
        let come = |nth: u64| &found.room[at(nth)..at(nth) + 8];
        assert_eq!(come(0), b"ab\0\0\0\0\0\0", "a wrong read has taken some");
        assert_eq!(come(1), b"gh\0\0\0\0\0\0");
        assert_eq!(
            come(4),
            b"b\0\0\0\0\0\0\0",
            "a read from behind the end has moved it"
        );
        nothing_is_left(machine);
    })
}

/// A read looks at all of its buffer before it takes any of the file, also at what no byte will come to. Two handles of one opening share the
/// place, and each opening has its own (`what_follows.json`).
#[test]
fn what_follows_a_read_is_where_it_stopped() {
    alone(|| {
        let mut files = Folder::default();
        files.file("n", b"abcdefgh".as_slice()).expect("a name");
        let words = [u64::from(b'n')];
        let end = DATA + (DATA_PAGES * PAGE) as u64;
        // `MEM_COMMIT | MEM_RESERVE`, `PAGE_GUARD | PAGE_READWRITE` and `PAGE_READONLY`.
        let [guard, only_read] = [0x5000_0000, 0x5100_0000];
        let memory =
            |at, protection| asks(NtServiceId::AllocatesMemory, [at, 64, 0x3000, protection]);
        let answer = |nth: u64| BLOCKS + 256 + 8 * nth;
        let copies = |handle| asks(NtServiceId::CopiesHandle, [handle]);
        let closes = |handle| asks(NtServiceId::NtClose, [handle]);
        let all = [
            memory(guard, 0x104),
            memory(only_read, 2),
            open(BLOCKS, 1, Wants::ToRead),
            read(FIRST, only_read, 1, 0),
            read(FIRST, guard, 1, 0),
            read(FIRST, answer(0), 2, 0),
            copies(FIRST),
            open(BLOCKS, 1, Wants::ToRead),
            read(FIRST + 4, answer(1), 2, 0),
            closes(FIRST),
            read(FIRST + 4, answer(2), 2, 0),
            read(FIRST + 8, answer(3), 2, 0),
            // Two bytes are left, and two have a place.
            read(FIRST + 4, end - 2, 8, 0),
            read(FIRST + 4, answer(4), 8, 0),
            read(FIRST + 4, end - 2, 8, 0),
            read(FIRST + 4, answer(5), 8, 0),
        ];
        let machine = machine(1);
        let found = found(&all, run(&machine, calls_with_files(&all, &words, &files)));
        let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
        expect(
            &found,
            &[
                (OK, "a guard page"),
                (OK, "a page that is only for reading"),
                (OK, "it opens"),
                (nowhere, "nobody may write there"),
                (NtStatus::STATUS_GUARD_PAGE_VIOLATION, "an alarm"),
                (OK, "the first two"),
                (OK, "a second handle"),
                (OK, "it opens again"),
                (OK, "through the second handle"),
                (OK, "the first one goes"),
                (OK, "the second one stays"),
                (OK, "the other opening"),
                (nowhere, "only the two that are left have a place"),
                (OK, "the last two"),
                (nowhere, "at the end"),
                (NtStatus::STATUS_END_OF_FILE, "the end"),
            ],
        );
        let at = usize::try_from(answer(0) - ROOM).expect("a place");
        let come: Vec<_> = found.room[at..].chunks(8).take(6).collect();
        let right = [b"ab", b"cd", b"ef", b"ab", b"gh", b"\0\0"];
        for (is, right) in come.iter().zip(right) {
            assert_eq!(&is[..2], right, "another place in the file: {come:?}");
        }
        nothing_is_left(machine);
    })
}

/// So many words are in the file, each with its own place in it.
const WORDS: u64 = 4096;
// Two threads read it through one handle, a word at a time, until it's at its end. Then all words
// go to the output: the first thread's, and then the other's. `[rbx]` is the file's name.
code!(
    two_read_one_file,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    "mov r10, rbx",
    "mov edx, 1",
    // To read a file, and its calls wait. All is shared, and it has to be there.
    "movabs r8, 0x6000120089",
    "movabs r9, 0x10700000000",
    "mov eax, 41",
    "syscall",
    "mov r12, rdx",
    "lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, 11",
    "syscall",
    "mov r14, rdx",
    "lea r13, [rbx + 0x10000]",
    "lea r15, [rbx + 0x200]",
    "lea rbp, [rbx + 0x100]",
    "lea rdi, [rbx + 0x104]",
    "call 7f",
    // The other one's end.
    "mov r10, r14",
    "mov edx, -1",
    "mov eax, 14",
    "syscall",
    "lea r13, [rbx + 0x10000]",
    "call 8f",
    "lea r13, [rbx + 0x20000]",
    "call 8f",
    "mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
    // The other thread. Its handle is the first one that comes.
    "5: mov rbx, rcx",
    "sub rsp, 0x68",
    "mov r12d, 16",
    "lea r13, [rbx + 0x20000]",
    "lea r15, [rbx + 0x300]",
    "lea rbp, [rbx + 0x104]",
    "lea rdi, [rbx + 0x100]",
    "call 7f",
    "xor r10d, r10d",
    "xor edx, edx",
    "mov eax, 12",
    "syscall",
    "ud2",
    // Reads word after word to `r13`, with the status at `r15`. After its first one it says so at `rbp`, and waits until the other one has said so at
    // `rdi`. So each has a word, and both are in the middle of it.
    "7: sub rsp, 8",
    "3: call 6f",
    "test eax, eax",
    "jnz 4f",
    "add r13, 8",
    "mov dword ptr [rbp], 1",
    "9: pause",
    "cmp dword ptr [rdi], 0",
    "je 9b",
    "jmp 3b",
    "4: add rsp, 8",
    "ret",
    // One read. It puts its own five arguments where the kernel looks for them.
    "6: sub rsp, 0x58",
    "mov [rsp + 0x28], r15",
    "mov [rsp + 0x30], r13",
    "mov qword ptr [rsp + 0x38], 8",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10, r12",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 39",
    "syscall",
    "add rsp, 0x58",
    "ret",
    // Writes the 64 KiB at `r13`.
    "8: sub rsp, 0x58",
    "lea rax, [rbx + 0x400]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], r13",
    "mov qword ptr [rsp + 0x38], 0x10000",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 8",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "add rsp, 0x58",
    "ret",
);
/// Two threads that read through one handle have each byte once.
#[test]
fn two_threads_read_one_file() {
    alone(|| {
        let machine = machine(2);
        let mut files = Folder::default();
        let bytes: Vec<u8> = (1..=WORDS)
            .flat_map(|word| bytes_of(&word).to_vec())
            .collect();
        files.file("n", bytes).expect("a name");
        let hears = ends_with_its_code();
        let name = bytes_of(&u64::from(b'n')).to_vec();
        let what = program_with(
            two_read_one_file(),
            hears,
            DATA,
            THREAD,
            &name,
            DATA_PAGES,
            &files,
        );
        let output = run(&machine, what);
        assert_eq!(output.end, DONE);
        let mut all: Vec<u64> = output.stdout.bytes.chunks(8).map(word).collect();
        let (mine, others) = all.split_at(all.len() / 2);
        assert!(mine[0] != 0 && others[0] != 0, "both have read some");
        all.retain(|word| *word != 0);
        all.sort_unstable();
        let is_right = all.iter().copied().eq(1..=WORDS);
        assert!(
            is_right,
            "some bytes came twice, or never: {} words",
            all.len()
        );
        nothing_is_left(machine);
    })
}

// Opens a file, locks its first byte and closes it again, as often as `[rbx + 8]` says. `[rbx]` is its name. It ends with 77, or with 1 if something is wrong: it gets
// the same handle each time, because the one before is free again.
code!(
    opens_and_closes,
    "mov rbx, rcx",
    "sub rsp, 0x68",
    "mov r12, [rbx + 8]",
    "2: mov r10, rbx",
    "mov edx, 1",
    // To read a file, and its calls wait. All is shared, and it has to be there.
    "movabs r8, 0x6000120089",
    "movabs r9, 0x10700000000",
    "mov eax, 41",
    "syscall",
    "test eax, eax",
    "jnz 3f",
    "cmp rdx, 16",
    "jne 3f",
    "mov r13, rdx",
    // Its status block, where the part begins, how long it is, its key, at once, alone.
    "lea rax, [rbx + 0x100]",
    "mov [rsp + 0x28], rax",
    "lea rax, [rbx + 0x200]",
    "mov [rsp + 0x30], rax",
    "lea rax, [rbx + 0x208]",
    "mov qword ptr [rax], 1",
    "mov [rsp + 0x38], rax",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 1",
    "mov qword ptr [rsp + 0x50], 1",
    "mov r10, r13",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 114",
    "syscall",
    "test eax, eax",
    "jnz 3f",
    "mov r10, r13",
    "mov eax, 3",
    "syscall",
    "test eax, eax",
    "jnz 3f",
    "dec r12",
    "jnz 2b",
    "mov edx, 77",
    "jmp 4f",
    "3: mov edx, 1",
    "4: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
/// A closed file has gone, also while its program goes on, and so has its lock: otherwise a file would be full after 1,024 rounds.
#[test]
fn a_closed_file_leaves_nothing() {
    alone(|| {
        let mut files = Folder::default();
        files.file("n", b"1".as_slice()).expect("a name");
        let machine = machine(1);
        let words = [u64::from(b'n'), 2_000];
        let data: Vec<u8> = words.iter().flat_map(bytes_of).copied().collect();
        let hears = ends_with_its_code();
        let what = program_with(opens_and_closes(), hears, DATA, THREAD, &data, 1, &files);
        assert_eq!(run(&machine, what).end, DONE);
        nothing_is_left(machine);
    })
}

/// Opens these, as a program does it, and then makes the calls. Handle by handle they are [`FIRST`], and 4 more for each.
fn opened(files: &Folder, paths: &[&str], then: &[Asks]) -> Found {
    let how = Wants::ToReadAFolderToo;
    let mut words = vec![];
    let mut all = vec![];
    for path in paths {
        let mut units: Vec<u16> = path.encode_utf16().collect();
        all.push(open(BLOCKS + 8 * words.len() as u64, units.len(), how));
        units.resize(units.len().next_multiple_of(4).max(4), 0);
        let bytes: Vec<u8> = units.iter().flat_map(bytes_of).copied().collect();
        words.extend(bytes.chunks(8).map(word));
    }
    assert!(words.len() * 8 <= PATHS, "the answers begin behind them");
    all.extend(then);
    let machine = machine(1);
    let mut its = found(&all, run(&machine, calls_with_files(&all, &words, files)));
    nothing_is_left(machine);
    let opened = its.answers.drain(..paths.len());
    assert!(opened.eq(paths.iter().map(|_| u64::from(OK.as_u32()))));
    its.more.drain(..paths.len());
    its
}
/// So many bytes at [`BLOCKS`] are for paths.
const PATHS: usize = 256;
const ANSWERS: u64 = BLOCKS + PATHS as u64;
/// `FileAllInformation` has room for two letters of a name. Our kernel knows no more of it, and says so by its length.
#[test]
fn a_file_says_how_its_name_begins() {
    alone(|| {
        /// `FileAllInformation`, and how long it is with two letters.
        const ALL: (u64, u64) = (18, 104);
        let mut files = Folder::default();
        for name in ["a", "temp/one", "temp/two"] {
            files.file(name, b"some bytes".as_slice()).expect("a name");
        }
        let cut = NtStatus::STATUS_BUFFER_OVERFLOW;
        let expected = [
            ("", OK, "\\", 1),
            ("a", OK, "\\a", 2),
            ("temp", cut, "\\t", 5),
            ("temp\\", cut, "\\t", 5),
            ("temp\\two", cut, "\\t", 9),
        ];
        let paths = expected.map(|(path, ..)| path);
        let at = |nth: usize| ANSWERS + 128 * nth as u64;
        let handle = |nth: usize| FIRST + 4 * nth as u64;
        // One of them has given its list before. It has no place in bytes all the same.
        let mut then = vec![asks(NtServiceId::ListsFolder, [handle(2), TO, 4096, 0])];
        then.extend((0..paths.len()).map(|nth| Asks {
            first: [handle(nth), at(nth), at(nth) + 16, ALL.1],
            more: [ALL.0, 0, 0, 0, 0],
            ..asks(NtServiceId::TellsFile, [])
        }));
        let found = opened(&files, &paths, &then);
        for (nth, (path, status, begins, letters)) in expected.into_iter().enumerate() {
            let status = u64::from(status.as_u32());
            assert_eq!(
                found.answers[nth + 1],
                status,
                "a name of {letters}: `{path}`"
            );
            let head = 100;
            let len = head + 2 * (begins.len() as u64);
            assert_eq!(found.block(at(nth)), [status, len], "the block of `{path}`");
            let bytes = usize::try_from(at(nth) + 16 - ROOM).expect("in the room");
            let its = |from: usize| word(&found.room[bytes + from..]);
            assert_eq!(its(80), 0, "the place of `{path}`");
            let mut name = begins.encode_utf16().chain([0]);
            let mut unit = || u64::from(name.next().expect("two of them"));
            let expected = (2 * letters) | (unit() << 32) | (unit() << 48);
            assert_eq!(its(96), expected, "how the name of `{path}` begins");
        }
    })
}
/// A path is written only if all of it fits, and each name is as it is in its folder. The second file isn't the first one in the list.
#[test]
fn a_path_has_the_names_that_are_there() {
    alone(|| {
        let mut files = Folder::default();
        for name in ["Some Folder/First", "Some Folder/Second.txt", "\u{c4}/x"] {
            files.file(name, b"".as_slice()).expect("a name");
        }
        let expected = [
            ("", r"\", "the drive"),
            ("sOME fOLDER\\", r"\Some Folder", "a folder"),
            (
                r"some folder\FIRST",
                r"\Some Folder\First",
                "the first file",
            ),
            (
                r"some folder\second.TXT",
                r"\Some Folder\Second.txt",
                "the second file",
            ),
            ("\u{e4}", "\\\u{c4}", "a letter that isn't ASCII"),
        ];
        const EACH: u64 = 64;
        let at = |nth: usize| ANSWERS + EACH * nth as u64;
        let tells = |nth: usize, to, room: usize| {
            asks(
                NtServiceId::TellsPath,
                [FIRST + 4 * nth as u64, to, room as u64],
            )
        };
        let letters = |its: &str| its.encode_utf16().count();
        let mut then = vec![];
        for (nth, (_, path, _)) in expected.iter().enumerate() {
            then.push(tells(nth, at(nth), letters(path)));
        }
        let more = expected.len();
        then.push(tells(3, at(more), letters(expected[3].1) - 1));
        then.push(tells(3, at(more), 0));
        then.push(tells(3, TO + (1 << 40), 100));
        let found = opened(&files, &expected.map(|(path, ..)| path), &then);
        let written = |nth: usize| {
            let from = usize::try_from(at(nth) - ROOM).expect("in the room");
            let mut units = Cursor::new(&found.room[from..][..EACH as usize]);
            let units = core::iter::from_fn(|| units.take::<u16>().filter(|unit| *unit != 0));
            String::from_utf16(&units.collect::<Vec<_>>()).expect("a text")
        };
        let ok = u64::from(OK.as_u32());
        for (nth, (_, path, what)) in expected.into_iter().enumerate() {
            assert_eq!(found.answers[nth], ok, "{what}");
            assert_eq!(found.more[nth][0], letters(path) as u64, "{what}");
            assert_eq!(written(nth), path, "{what}");
        }
        let whole = letters(expected[3].1) as u64;
        assert_eq!(found.answers[more..more + 2], [ok; 2], "too little room");
        assert_eq!([found.more[more][0], found.more[more + 1][0]], [whole; 2]);
        assert_eq!(
            written(more),
            "",
            "a letter too little, and something is there"
        );
        let nowhere = u64::from(NtStatus::STATUS_ACCESS_VIOLATION.as_u32());
        assert_eq!(found.answers[more + 2], nowhere, "no place");
    })
}
/// More files make it larger, and nobody can write there.
#[test]
fn a_volume_is_as_large_as_its_files() {
    alone(|| {
        const SIZE: (u64, u64) = (7, 32);
        // An image is whole blocks of 2 MiB, so these are two of them more.
        const MORE: usize = 4 << 20;
        let says = |more: usize| {
            let mut files = Folder::default();
            files.file("a", vec![7; more]).expect("a name");
            let asks = Asks {
                first: [FIRST, ANSWERS, ANSWERS + 16, SIZE.1],
                more: [SIZE.0, 0, 0, 0, 0],
                ..asks(NtServiceId::TellsVolume, [])
            };
            let found = opened(&files, &["a"], &[asks]);
            assert_eq!(found.answers, [u64::from(OK.as_u32())]);
            let from = usize::try_from(ANSWERS + 16 - ROOM).expect("in the room");
            [0, 8, 16, 24].map(|at| word(&found.room[from + at..]))
        };
        let [few, many] = [0, MORE].map(says);
        for [_, free, free_in_all, unit] in [few, many] {
            assert_eq!([free, free_in_all], [0; 2], "something is free");
            assert_eq!(unit, 8 | 512 << 32, "a unit is a page");
        }
        assert!(few[0] > 0, "there is the program itself");
        assert_eq!(many[0] - few[0], (MORE / PAGE) as u64, "so much more");
    })
}
/// libuv has some room and asks again and again, until there are no more names. Each comes once.
#[test]
fn a_plain_list_goes_on_where_it_was_full() {
    alone(|| {
        const NAMES: [&str; 6] = ["a", "bcd", "efghijk", "l", "mnopqrstuvw", "xy"];
        /// For two short names, and never for three.
        const LEN: u64 = 160;
        let mut files = Folder::default();
        for name in NAMES {
            files
                .file(&format!("some/{name}"), b"".as_slice())
                .expect("a name");
        }
        let lists = |to, len| {
            let how = Lists::PLAIN.as_u32().into();
            asks(NtServiceId::ListsFolder, [FIRST, to, len, how])
        };
        // The first one has no room for even one name, and takes none away.
        let mut then = vec![lists(TO, 64)];
        then.extend((0..8).map(|nth| lists(ANSWERS + LEN * nth, LEN)));
        let found = opened(&files, &["some"], &then);
        let status = |its: NtStatus| u64::from(its.as_u32());
        let unwritten = status(NtStatus::STATUS_NOT_IMPLEMENTED);
        assert_eq!(found.answers[0], unwritten, "no room for a name");
        let mut names = vec![];
        let mut lists = 0;
        for (nth, answer) in found.answers[1..].iter().enumerate() {
            if *answer == status(NtStatus::STATUS_NO_MORE_FILES) {
                continue;
            }
            assert_eq!(*answer, status(OK), "list {nth}");
            assert_eq!(lists, nth, "a list behind the last one");
            lists += 1;
            let begins = ANSWERS - ROOM + LEN * nth as u64;
            let mut entry = &found.room[usize::try_from(begins).expect("in the room")..];
            loop {
                let next: u32 = Cursor::new(entry).take().expect("the next");
                let mut name = Cursor::starting(entry, 60).expect("a name");
                let len: u32 = name.take().expect("its length");
                let units = (0..len / 2).map(|_| name.take::<u16>().expect("a letter"));
                names.push(String::from_utf16(&units.collect::<Vec<_>>()).expect("a text"));
                if next == 0 {
                    break;
                }
                entry = &entry[next as usize..]
            }
        }
        assert!(lists > 3, "{lists} lists are no list in pieces");
        assert_eq!(names, [&[".", ".."], &NAMES[..]].concat(), "each once");
    })
}

// A search through a folder with `kernel32`: how many names there are, which it ends with. The first one that isn't in order ends it with 1.
file!(
    counts_names,
    [50 "FindFirstFileW", 51 "FindNextFileW", 52 "FindClose", 53 "ExitProcess"],
    "sub rsp, 0x2a8",
    "lea rcx, [rip + 9f]",
    "lea rdx, [rsp + 0x30]",
    "call qword ptr [rip + 50f]",
    "mov rbx, rax",
    "xor r12d, r12d",
    "cmp rax, -1",
    "je 3f",
    "2: inc r12d",
    "mov rcx, rbx",
    "lea rdx, [rsp + 0x30]",
    "call qword ptr [rip + 51f]",
    "test eax, eax",
    "jnz 2b",
    "mov rcx, rbx",
    "call qword ptr [rip + 52f]",
    "3: mov ecx, r12d",
    "call qword ptr [rip + 53f]",
    "ud2",
    // `C:\many\N*`
    "9: .word 'C', ':', 92, 'm', 'a', 'n', 'y', 92, 'N', '*', 0",
);
/// A list that is longer than any room for it comes in pieces, and each name once.
#[test]
fn a_long_folder_comes_in_pieces() {
    alone(|| {
        const MANY: u32 = 10_000;
        let mut files = Folder::default();
        for nth in 0..MANY {
            let path = format!("many/n{nth:05}");
            files.file(&path, b"".as_slice()).expect("a name");
        }
        files.file("many/other", b"".as_slice()).expect("a name");
        let program = Program::with_files(counts_names(), &files).expect("a program");
        let machine = machine(1);
        let what = program.launch(&Parameters::default()).expect("a launch");
        let is = run(&machine, what).end;
        let how = How::Exited;
        assert_eq!(is, End { how, code: MANY }, "how many names there are");
        nothing_is_left(machine);
    })
}

/// What `node_small.exe` makes for itself on Windows. Here somebody gives it along.
fn its_own_folder() -> Folder {
    let mut files = Folder::default();
    for path in ["here.txt", "folder/inner/here.txt"] {
        let path = format!("carrick_node_small/{path}");
        files.file(&path, b"".as_slice()).expect("a name");
    }
    files
}
/// The program that asks Windows where a new one begins. With an `s` behind its name it says so for itself, and with an `n` it starts itself once more, without a word
/// about a folder.
fn begins_in(machine: &Machine, folder: &str, word: &str) -> String {
    let mut files = its_own_folder();
    let itself = files.file("program.exe", NODE_SMALL.read());
    itself.expect("a name");
    let program = Program::with_files(&NODE_SMALL.read(), &files).expect("a program");
    let told = Parameters {
        command_line: format!("node_small {word}"),
        folder: folder.into(),
        ..Parameters::default()
    };
    let output = run(machine, program.launch(&told).expect("a launch"));
    let how = How::Exited;
    assert_eq!(output.end, End { how, code: 5 }, "{folder:?}");
    String::from_utf8(output.stdout.bytes).expect("a text")
}
/// And it finds a file there by its name alone, as Go's tests look for theirs in `testdata`.
#[test]
fn a_program_begins_where_somebody_says() {
    alone(|| {
        let machine = machine(1);
        let says = |path: &str, is_there: bool| {
            format!(
                "  it begins in [{path}], it needs a unit more true, here.txt is there {is_there}\r\n"
            )
        };
        for (folder, path, is_there) in [
            (r"C:\carrick_node_small", "", true),
            (
                r"C:\carrick_node_small\folder\inner",
                r"\folder\inner",
                true,
            ),
            (
                r"C:\carrick_node_small\folder\inner\",
                r"\folder\inner",
                true,
            ),
            ("carrick_node_small/FOLDER", r"\FOLDER", false),
            (&Parameters::default().folder, r"C:\", false),
        ] {
            let is = begins_in(&machine, folder, "s");
            assert_eq!(is, says(path, is_there), "it begins somewhere else");
        }
        // Its own one begins where it is.
        let both = begins_in(&machine, r"C:\carrick_node_small\folder", "n");
        let once = says(r"\folder", false);
        let expected = format!("{once}  the next one\r\n{once}  it ends with 5\r\n");
        assert_eq!(both, expected, "it begins somewhere else");
        nothing_is_left(machine);
    })
}
/// Whoever starts it hears that before there is a program.
#[test]
fn a_folder_that_isnt_there_starts_nothing() {
    let mut files = Folder::default();
    files.file("a/b.txt", b"".as_slice()).expect("a name");
    let program = Program::with_files(&NODE_SMALL.read(), &files).expect("a program");
    for folder in ["", r"C:\nobody", r"C:\a\b.txt", r"C:\a\nobody\", "NUL"] {
        let told = Parameters {
            folder: folder.into(),
            ..Parameters::default()
        };
        let path = folder.into();
        let why = program.launch(&told).map(drop);
        assert_eq!(
            why,
            Err(BadProgram::NoFolder { path }),
            "it can't begin there"
        );
    }
}

//! What a program hears that wants to change a file, its name or its times, and what the last of these programs has asked besides: one more handle by a handle, and searches. No file here can change yet, so where Windows does it the error is 5. Every other answer is that of `rename_rules.json`,
//! `time_rules.json` and `copy_rules.json`. Those programs make their own files, so they can't run here yet.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::Machine;
use carrick_nt::{Folder, Parameters, Program};
use carrick_wire::bytes_of;
use common::*;
use ours::*;
use std::iter::zip;

const RENAMES: &str = include_str!("../../../tests/oracle/receipts/rename_rules.json");
const TIMES: &str = include_str!("../../../tests/oracle/receipts/time_rules.json");
const COPIES: &str = include_str!("../../../tests/oracle/receipts/copy_rules.json");
/// All lines of the program, as it has written them.
fn lines(recorded: &str) -> Vec<String> {
    let (_, from) = recorded
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let lines = its.split("\\r\\n").map(|line| line.replace("\\\\", "\\"));
    lines.collect()
}
/// What stands behind this, in one line. `head` is the last line before it that has no spaces in front, or nothing if the line has none itself.
fn windows_answers(recorded: &str, head: &str, question: &str) -> String {
    let all = lines(recorded);
    let from = if head.is_empty() {
        0
    } else {
        let at = all.iter().position(|line| line == head);
        at.unwrap_or_else(|| panic!("nobody says `{head}`")) + 1
    };
    let mut its = all[from..]
        .iter()
        .take_while(|line| head.is_empty() || line.starts_with(' '));
    let answer = its.find_map(|line| line.trim_start().strip_prefix(question));
    let answer = answer.unwrap_or_else(|| panic!("nobody has asked `{question}`"));
    answer.to_owned()
}
/// The numbers in it.
fn windows_lists(recorded: &str, head: &str, question: &str) -> Vec<u64> {
    let answer = windows_answers(recorded, head, question);
    let numbers = answer.split(|its: char| !its.is_ascii_digit());
    let numbers = numbers.filter(|its| !its.is_empty());
    numbers.map(|its| its.parse().expect("a number")).collect()
}
/// The first of them.
fn windows_says(recorded: &str, head: &str, question: &str) -> u64 {
    windows_lists(recorded, head, question)[0]
}
/// What Windows does nobody can do here.
fn but_nobody_can(theirs: u64) -> u64 {
    if theirs == 0 { 5 } else { theirs }
}

// Reads what to do from `C:\table`, 128 bytes each time: which call, two numbers for it, and two texts of 24 units. It says how the call has ended, and the last error, which was 77 before. Those
// calls that want a handle have one of `C:\file.txt` that may read, or null, or an event, or the folder, by a third number.
file!(
    asks_a_table,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "MoveFileExW",
        54 "GetStdHandle",
        55 "SetLastError",
        56 "GetLastError",
        57 "ExitProcess",
        58 "CreateHardLinkW",
        59 "SetFileInformationByHandle",
        61 "SetFileTime",
        62 "CreateEventW",
        63 "ReOpenFile",
        64 "CopyFileW",
    ],
    "sub rsp, 0x148",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 7f]",
    "call 8f",
    "mov r13, rax",
    "lea rcx, [rip + 9f]",
    "call 8f",
    "mov [rsp + 0x100], rax",
    "xor ecx, ecx",
    "mov [rsp + 0x108], rcx",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call qword ptr [rip + 62f]",
    "mov [rsp + 0x110], rax",
    "lea rcx, [rip + 11f]",
    "call 8f",
    "mov [rsp + 0x118], rax",
    "2: mov rcx, r13",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 128",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 1",
    "test eax, eax",
    "jz 6f",
    "mov ecx, 77",
    "cmp dword ptr [rsp + 0x40], 128",
    "jne 6f",
    "call qword ptr [rip + 55f]",
    "mov eax, [rsp + 0x8c]",
    "mov r15, [rsp + 8 * rax + 0x100]",
    "mov eax, [rsp + 0x80]",
    "lea rcx, [rsp + 0x90]",
    "lea rdx, [rsp + 0xc0]",
    "mov r8d, [rsp + 0x84]",
    "mov r9d, [rsp + 0x88]",
    "cmp eax, 1",
    "je 3f",
    "cmp eax, 2",
    "je 4f",
    "cmp eax, 3",
    "je 5f",
    "cmp eax, 4",
    "je 22f",
    "cmp eax, 5",
    "je 23f",
    "call qword ptr [rip + 53f]",
    "jmp 21f",
    "3: xor r8d, r8d",
    "call qword ptr [rip + 58f]",
    "jmp 21f",
    "4: mov edx, r8d",
    "mov r8, rcx",
    "mov rcx, r15",
    "call qword ptr [rip + 59f]",
    "jmp 21f",
    "5: mov r9, rcx",
    "mov rcx, r15",
    "xor edx, edx",
    "xor r8d, r8d",
    "call qword ptr [rip + 61f]",
    "jmp 21f",
    "23: call qword ptr [rip + 64f]",
    "jmp 21f",
    // It's 0 if there is no handle. Each one stays open, and all of them share everything.
    "22: mov edx, r8d",
    "mov r8d, r9d",
    "mov r9d, [rcx]",
    "mov rcx, r15",
    "call qword ptr [rip + 63f]",
    "inc rax",
    "21: mov eax, eax",
    "mov [rsp + 0x50], rax",
    "call qword ptr [rip + 56f]",
    "mov eax, eax",
    "mov [rsp + 0x58], rax",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x50]",
    "mov r8d, 16",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "jmp 2b",
    "6: call qword ptr [rip + 57f]",
    "ud2",
    // Opens the file or the folder with this name to read it, and shares everything.
    "8: sub rsp, 0x48",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov qword ptr [rsp + 0x28], 0x02000000",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "add rsp, 0x48",
    "ret",
    ".balign 2",
    "7: .word 't', 'a', 'b', 'l', 'e', 0",
    "9: .word 'f', 'i', 'l', 'e', '.', 't', 'x', 't', 0",
    "11: .word 'f', 'o', 'l', 'd', 'e', 'r', 0",
);
/// One entry of that table.
#[derive(Clone, Copy, Debug)]
enum Step<'a> {
    /// From here to there, with these flags.
    Moves(&'a str, &'a str, u32),
    /// This new name for that file.
    Links(&'a str, &'a str),
    /// This class, with so many bytes that are all 0.
    Sets(u32, u32),
    /// The time of writing.
    Writes(u64),
    /// The same two, by this handle.
    SetsBy(By, u32, u32),
    WritesBy(By, u64),
    /// This file to that name, over what is there or only if nothing is.
    Copies(&'a str, &'a str, Over),
    /// `ReOpenFile` for this handle, with these rights, shares and flags.
    Again(By, u32, u32, u32),
}
#[derive(Clone, Copy, Debug)]
enum Over {
    It,
    Nothing,
}
/// The handle.
#[derive(Clone, Copy, Debug)]
enum By {
    Reader,
    Nobody,
    Event,
    Folder,
}
use Step::*;
fn text(its: &str) -> Vec<u8> {
    let mut units: Vec<u16> = its.encode_utf16().collect();
    assert!(units.len() < 24, "a long name");
    units.resize(24, 0);
    units.iter().flat_map(bytes_of).copied().collect()
}
impl Step<'_> {
    fn entry(self) -> Vec<u8> {
        let (words, texts) = match self {
            Moves(from, to, flags) => ([0, flags, 0, 0], [text(from), text(to)]),
            Copies(from, to, over) => ([5, over as u32, 0, 0], [text(from), text(to)]),
            Links(new, of) => ([1, 0, 0, 0], [text(new), text(of)]),
            Sets(class, len) => return SetsBy(By::Reader, class, len).entry(),
            Writes(time) => return WritesBy(By::Reader, time).entry(),
            SetsBy(by, class, len) => ([2, class, len, by as u32], [text(""), text("")]),
            Again(by, rights, shares, flags) => {
                let mut first = bytes_of(&flags).to_vec();
                first.resize(48, 0);
                ([4, rights, shares, by as u32], [first, text("")])
            }
            WritesBy(by, time) => {
                let mut first = bytes_of(&time).to_vec();
                first.resize(48, 0);
                ([3, 0, 0, by as u32], [first, text("")])
            }
        };
        let mut its: Vec<u8> = words.iter().flat_map(bytes_of).copied().collect();
        its.extend(texts.concat());
        its.resize(128, 0);
        its
    }
}
fn files() -> Folder {
    let mut files = Folder::default();
    for path in [
        "file.txt",
        "other.txt",
        "folder/file.txt",
        "another/file.txt",
    ] {
        files.file(path, b"bytes".as_slice()).expect("a name");
    }
    files
}
/// The last error of each that says no, or 0.
fn errors(machine: &Machine, steps: &[Step<'_>]) -> Vec<u64> {
    let mut files = files();
    let table: Vec<u8> = steps.iter().flat_map(|step| step.entry()).collect();
    files.file("table", table).expect("a name");
    let program = Program::with_files(asks_a_table(), &files).expect("a program");
    let told = Parameters {
        command_line: "p".into(),
        ..Parameters::default()
    };
    let output = run(machine, program.launch(&told).expect("it can start"));
    assert_eq!(output.end, DONE, "how the program ends");
    let words: Vec<u64> = output.stdout.bytes.chunks(8).map(word).collect();
    assert_eq!(words.len(), 2 * steps.len(), "an answer for each");
    let answers = words.chunks(2).zip(steps);
    answers
        .map(|(both, step)| {
            let is_open = both[0] != 0;
            assert!(!is_open || matches!(step, Again(..)), "{step:?} is a no");
            if is_open { 0 } else { both[1] }
        })
        .collect()
}
/// Each of these steps has this error.
fn all_say(machine: &Machine, wanted: &[(Step<'_>, u64)]) {
    let steps: Vec<_> = wanted.iter().map(|(step, _)| *step).collect();
    for ((step, theirs), ours) in wanted.iter().zip(errors(machine, &steps)) {
        assert_eq!(ours, *theirs, "{step:?}")
    }
}

#[test]
fn a_new_name_is_refused_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let mut wanted = vec![];
        for (from, called) in [
            (r"C:\file.txt", "a read-only file"),
            (r"C:\folder", "a folder with a file"),
        ] {
            for (to, onto) in [
                (r"C:\nothing", "nothing"),
                (r"C:\other.txt", "a read-only file"),
                (r"C:\another", "a folder with a file"),
            ] {
                let head = format!("{called} onto {onto}");
                for (flags, how) in [(0, "MoveFileExW: "), (1, "MoveFileExW replaces: ")] {
                    let theirs = windows_says(RENAMES, &head, how);
                    wanted.push((Moves(from, to, flags), but_nobody_can(theirs)));
                    // It may be copied, and it comes back once all is on the disk.
                    wanted.push((Moves(from, to, flags | 10), but_nobody_can(theirs)))
                }
            }
        }
        for (from, called, letters) in [
            (r"C:\file.txt", "a read-only file", "the same"),
            (r"C:\FILE.TXT", "a read-only file", "large"),
            (r"C:\folder", "a folder with a file", "the same"),
            (r"C:\FOLDER", "a folder with a file", "large"),
        ] {
            let head = format!("{called}, its own name in {letters} letters");
            let theirs = windows_says(RENAMES, &head, "MoveFileExW: ");
            wanted.push((Moves(from, from, 0), but_nobody_can(theirs)))
        }
        let head = "no such name, or no such folder";
        let theirs = windows_says(RENAMES, head, "MoveFileExW: ");
        wanted.push((Moves(r"C:\nothing", r"C:\other", 0), theirs));
        let question = "MoveFileExW: 2, and into a folder that isn't there ";
        let theirs = windows_says(RENAMES, head, question);
        wanted.push((Moves(r"C:\file.txt", r"C:\nowhere\file", 0), theirs));
        // Other flags than the one to replace change nothing. The old name comes first, also before a name that is none.
        let head = "flags of MoveFileExW, for a file onto nothing, and for nothing";
        for flags in [0, 2, 8, 0x20, 0x40, 0x8000_0000] {
            let theirs = windows_says(COPIES, head, &format!("{flags:#x}: "));
            wanted.push((
                Moves(r"C:\file.txt", r"C:\two", flags),
                but_nobody_can(theirs),
            ));
            let theirs = windows_says(
                COPIES,
                head,
                &format!("{flags:#x}: 0, two is in the list; "),
            );
            wanted.push((Moves(r"C:\nothing", r"C:\two", flags), theirs))
        }
        let onto = [r"C:\file.txt", r"C:\nowhere\file", r"C:\a|b"];
        let theirs = windows_lists(COPIES, "", "MoveFileExW of nothing onto a file: ");
        wanted.extend(zip(onto.map(|to| Moves(r"C:\nothing", to, 0)), theirs));
        // Nobody has asked Windows about these two: to wait for the next start, and one that is for later use.
        wanted.extend([4, 0x10].map(|flags| (Moves(r"C:\nothing", r"C:\other", flags), 87)));
        // Another error than Windows', which says 87 to both (`docs/windows.md`).
        let head = "a folder into itself, and a name in a file";
        assert_eq!(windows_says(RENAMES, head, "MoveFileExW: "), 87);
        let into_itself = Moves(r"C:\folder", r"C:\folder\in", 0);
        let in_a_file = Moves(r"C:\folder", r"C:\file.txt\in", 0);
        wanted.extend([(into_itself, 5), (in_a_file, 3)]);
        all_say(&machine, &wanted);
        nothing_is_left(machine);
    })
}
#[test]
fn a_second_name_is_refused_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let theirs = |head, question| windows_says(RENAMES, head, question);
        let names = "both names are open: called one and two";
        let over = theirs(
            "",
            "more names: a new file under `two` 0, a name in its place ",
        );
        let of_folder = theirs(
            "more names: a new file under `two` 0, a name in its place 183",
            "a new folder 0, a second name for it ",
        );
        let of_nobody = theirs(
            "more names: a new file under `two` 0, a name in its place 183",
            "a new folder 0, a second name for it 5, and for nobody ",
        );
        assert!(
            lines(RENAMES).iter().any(|line| line == names),
            "a file can have two"
        );
        let mut wanted = vec![
            (Links(r"C:\new", r"C:\file.txt"), 5),
            (Links(r"C:\other.txt", r"C:\file.txt"), over),
            (Links(r"C:\new", r"C:\folder"), of_folder),
            (Links(r"C:\new", r"C:\nothing"), of_nobody),
            // Nobody has asked Windows about this one.
            (Links(r"C:\nowhere\new", r"C:\file.txt"), 3),
        ];
        let new = [r"C:\file.txt", r"C:\nowhere\new", r"C:\a|b"];
        let theirs = windows_lists(COPIES, "", "CreateHardLinkW of nothing onto a file: ");
        wanted.extend(zip(new.map(|new| Links(new, r"C:\nothing")), theirs));
        all_say(&machine, &wanted);
        nothing_is_left(machine);
    })
}
#[test]
fn a_copy_is_refused_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let mut wanted = vec![];
        let files = [
            (r"C:\file.txt", "a read-only file"),
            (r"C:\folder", "a folder"),
            (r"C:\nothing", "nothing"),
        ];
        for (from, called) in files {
            for (to, onto) in [
                (r"C:\other.txt", "a read-only file"),
                (r"C:\another", "a folder"),
                (r"C:\new", "nothing"),
            ] {
                let head = format!("{called} onto {onto}");
                for (over, how) in [(Over::It, "over it: "), (Over::Nothing, "only a new one: ")] {
                    let theirs = windows_says(COPIES, &head, how);
                    wanted.push((Copies(from, to, over), but_nobody_can(theirs)))
                }
            }
            let question = format!("{called} into a folder that isn't there: ");
            let asked = [
                Copies(from, r"C:\nowhere\two", Over::It),
                Copies(from, from, Over::It),
                Copies(from, from, Over::Nothing),
            ];
            wanted.extend(zip(asked, windows_lists(COPIES, "", &question)))
        }
        let theirs = windows_lists(COPIES, "", "from a folder that isn't there: ");
        let asked = [
            (r"C:\nowhere\two", r"C:\new"),
            ("", r"C:\new"),
            (r"C:\file.txt", ""),
            (r"C:\file.txt", r"C:\file.txt\two"),
            (r"C:\file.txt\two", r"C:\new"),
        ];
        wanted.extend(zip(
            asked.map(|(from, to)| Copies(from, to, Over::It)),
            theirs,
        ));
        all_say(&machine, &wanted);
        nothing_is_left(machine);
    })
}
#[test]
fn a_handle_that_may_read_sets_no_time_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let theirs = |question| windows_says(TIMES, "", question);
        let time = theirs("a handle that may read: SetFileTime ");
        let basics = theirs("a handle that may read: SetFileTime 5, FileBasicInfo ");
        let mut wanted = vec![
            (Writes(130_000_000_000_000_000), time),
            (Sets(0, 40), basics),
        ];
        // Another name, a delete, a length, and the first two with flags. Each also with one byte too few.
        for (class, len) in [(0, 40), (3, 24), (4, 1), (6, 8), (21, 4), (22, 24)] {
            wanted.extend([(Sets(class, len), 5), (Sets(class, len - 1), 24)])
        }
        // A class that only asks, one that nobody has, and two that nobody has written.
        wanted.extend([
            (Sets(1, 64), 87),
            (Sets(99, 64), 87),
            (Sets(5, 8), 1),
            (Sets(12, 4), 1),
        ]);
        // Two mistakes at once: the class, then how long the record is, and then the handle.
        let head = "SetFileInformationByHandle, by which handle: no such class, one that only asks, one byte too few, all of them";
        for (by, who) in [
            (By::Reader, "it may read: "),
            (By::Nobody, "no handle: "),
            (By::Event, "an event: "),
        ] {
            let asked =
                [(200, 64), (1, 64), (0, 39), (0, 40)].map(|(class, len)| SetsBy(by, class, len));
            wanted.extend(zip(asked, windows_lists(COPIES, head, who)))
        }
        // With no time at all.
        let question = "SetFileTime without a time, by who may read ";
        let theirs = windows_lists(COPIES, "", question);
        wanted.extend([
            (WritesBy(By::Reader, 0), theirs[0]),
            (WritesBy(By::Nobody, 0), theirs[2]),
        ]);
        all_say(&machine, &wanted);
        nothing_is_left(machine);
    })
}
// Reads a byte of `C:\file.txt`, opens it once more by its handle, reads one there, and then one by the first handle again. It writes all three.
file!(
    reads_it_again,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "ReOpenFile",
        54 "GetStdHandle",
        57 "ExitProcess",
    ],
    "sub rsp, 0x68",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 9f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "mov rcx, r13",
    "call 8f",
    "mov rcx, r13",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "call qword ptr [rip + 53f]",
    "mov rcx, rax",
    "call 8f",
    "mov rcx, r13",
    "call 8f",
    "mov ecx, 77",
    "call qword ptr [rip + 57f]",
    "ud2",
    // One byte from there to the output.
    "8: sub rsp, 0x48",
    "lea rdx, [rsp + 0x38]",
    "mov r8d, 1",
    "lea r9, [rsp + 0x30]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x38]",
    "mov r8d, [rsp + 0x30]",
    "lea r9, [rsp + 0x30]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "add rsp, 0x48",
    "ret",
    ".balign 2",
    "9: .word 'C', ':', 92, 'f', 'i', 'l', 'e', '.', 't', 'x', 't', 0",
);
#[test]
fn a_handle_opens_its_file_again_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let (read, write) = (0x8000_0000, 0x4000_0000);
        let mut wanted = vec![];
        let all = [
            (read, "to read: "),
            (0, "to nothing: "),
            (write, "to write: "),
            (read | write, "to read and write: "),
            (0x80, "to read marks: "),
            (0x100, "to write marks: "),
            (0x1_0000, "to delete: "),
        ];
        let head = "a read-only file, and the first handle reads and shares all";
        for (rights, question) in all {
            let theirs = windows_says(COPIES, head, question);
            // Nobody can change a file here or delete one, and nobody gets a handle for that.
            let changes = rights & (write | 0x1_0100) != 0;
            let theirs = if changes {
                but_nobody_can(theirs)
            } else {
                theirs
            };
            wanted.push((Again(By::Reader, rights, 7, 0), theirs))
        }
        // `C:\file.txt` is open to read meanwhile, and shares it.
        let question = "to read: 0; it reads `h`, writes 5; and if it shares nothing ";
        let theirs = windows_says(COPIES, head, question);
        wanted.push((Again(By::Reader, read, 0, 0), theirs));
        let head = "flags, to read and all is shared";
        for (flags, question) in [
            (0, "none: "),
            (0x0200_0000, "for a backup: "),
            (0x4000_0000, "its calls go on: "),
            (0x80, "the mark for none: "),
            (1, "a mark: "),
            (0x0100_0000, "the names of POSIX: "),
            (0x0080_0000, "for a session: "),
            (0x0020_0000, "the link itself: "),
            (0x0010_0000, "nothing is fetched: "),
            (0x0040_0000, "a flag without a name: "),
        ] {
            wanted.push((
                Again(By::Reader, read, 7, flags),
                windows_says(COPIES, head, question),
            ))
        }
        // It would go with that handle, and nothing can go here.
        let theirs = windows_says(COPIES, head, "it goes with its handle: ");
        wanted.push((
            Again(By::Reader, read, 7, 0x0400_0000),
            but_nobody_can(theirs),
        ));
        let theirs = windows_lists(COPIES, "", "a share that nobody has: ");
        let asked = [(read, 8), (0x0800_0000, 7)];
        wanted.extend(zip(
            asked.map(|(rights, shares)| Again(By::Reader, rights, shares, 0)),
            theirs,
        ));
        let theirs = windows_lists(COPIES, "", "a folder: 5, for a backup ");
        let asked = [(read, 0x0200_0000), (0x100, 0), (0x100, 0x0200_0000)];
        wanted.extend(zip(
            asked.map(|(rights, flags)| Again(By::Folder, rights, 7, flags)),
            theirs,
        ));
        let theirs = windows_lists(COPIES, "", "an event: ");
        wanted.extend(zip(
            [By::Event, By::Nobody].map(|by| Again(by, read, 7, 0)),
            theirs,
        ));
        all_say(&machine, &wanted);

        let program = Program::with_files(reads_it_again(), &files()).expect("a program");
        let told = Parameters {
            command_line: "p".into(),
            ..Parameters::default()
        };
        let output = run(&machine, program.launch(&told).expect("it can start"));
        assert_eq!(output.end, DONE, "how the program ends");
        // Each handle has a place of its own (`copy_rules.json`, where the file has `hello` in it).
        assert!(
            lines(COPIES)
                .iter()
                .any(|line| line
                    == "ReOpenFile to read: 0; it reads `h`, and the first one then `e`")
        );
        assert_eq!(output.stdout.bytes, b"bby", "what the two have read");
        nothing_is_left(machine);
    })
}
// Reads what to look for from `C:\table`, 128 bytes each time: 0 for `FindFirstFileW`, 1 for the other one and 2 for that with a filter, then a level, an operation, flags and the name. It writes four
// numbers each time: files, folders, names that begin with a point, and the error.
file!(
    searches,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "FindFirstFileExW",
        54 "GetStdHandle",
        55 "FindFirstFileW",
        56 "GetLastError",
        57 "ExitProcess",
        58 "FindNextFileW",
        59 "FindClose",
    ],
    "sub rsp, 0x448",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 9f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "2: mov rcx, r13",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 128",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 77",
    "cmp dword ptr [rsp + 0x40], 128",
    "jne 6f",
    "mov qword ptr [rsp + 0x60], 0",
    "mov qword ptr [rsp + 0x68], 0",
    "lea rcx, [rsp + 0x90]",
    "mov eax, [rsp + 0x80]",
    "test eax, eax",
    "jz 3f",
    // The filter is any place, or null.
    "dec eax",
    "jz 12f",
    "lea rax, [rsp + 0x80]",
    "12: mov [rsp + 0x20], rax",
    "mov edx, [rsp + 0x84]",
    "lea r8, [rsp + 0x100]",
    "mov r9d, [rsp + 0x88]",
    "mov eax, [rsp + 0x8c]",
    "mov [rsp + 0x28], rax",
    "call qword ptr [rip + 53f]",
    "jmp 4f",
    "3: lea rdx, [rsp + 0x100]",
    "call qword ptr [rip + 55f]",
    "4: mov rbx, rax",
    "inc rax",
    "jnz 5f",
    "call qword ptr [rip + 56f]",
    "mov [rsp + 0x6c], eax",
    "jmp 7f",
    // The name is 44 bytes behind the marks.
    "5: mov eax, 2",
    "cmp word ptr [rsp + 0x12c], '.'",
    "je 8f",
    "mov eax, [rsp + 0x100]",
    "shr eax, 4",
    "and eax, 1",
    "8: inc dword ptr [rsp + 4 * rax + 0x60]",
    "mov rcx, rbx",
    "lea rdx, [rsp + 0x100]",
    "call qword ptr [rip + 58f]",
    "test eax, eax",
    "jnz 5b",
    "mov rcx, rbx",
    "call qword ptr [rip + 59f]",
    "7: mov rcx, r12",
    "lea rdx, [rsp + 0x60]",
    "mov r8d, 16",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "jmp 2b",
    "6: call qword ptr [rip + 57f]",
    "ud2",
    ".balign 2",
    "9: .word 'C', ':', 92, 't', 'a', 'b', 'l', 'e', 0",
);
/// One entry for that: which call, a level, an operation, flags and a name.
type Search<'a> = (u32, [i32; 2], u32, &'a str);
/// Files, folders, points and the error, as the recording says them.
fn found(answer: &str) -> [u32; 4] {
    let numbers = answer.split(|its: char| !its.is_ascii_digit());
    let numbers = numbers.filter(|its| !its.is_empty());
    let numbers: Vec<u32> = numbers.map(|its| its.parse().expect("a number")).collect();
    match numbers[..] {
        [error] if answer.starts_with("error") => [0, 0, 0, error],
        [files, folders, points] => [files, folders, points, 0],
        _ => panic!("`{answer}` is no answer"),
    }
}
#[test]
fn a_search_finds_and_refuses_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let everything = r"place\*";
        let says = |head: &str, question: &str| windows_answers(COPIES, head, question);
        let mut wanted: Vec<(Search<'_>, [u32; 4])> = vec![
            (
                (0, [0; 2], 0, everything),
                found(&says("", "FindFirstFileW: ")),
            ),
            (
                (2, [0; 2], 0, everything),
                found(&says("", "with a filter: ")),
            ),
        ];
        let head = "FindFirstFileExW with which level, operation and flags";
        for (level, op, flags) in [
            (0, 0, 0),
            (1, 0, 0),
            (2, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, 2, 0),
            (0, 3, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, 2),
            (0, 0, 4),
            (0, 0, 7),
            (0, 0, 8),
            (0, 0, 0x10),
            (1, 1, 2),
        ] {
            let theirs = says(head, &format!("{level}, {op}, {flags:#x}: "));
            wanted.push(((1, [level, op], flags, everything), found(&theirs)))
        }
        let head = "names, by FindFirstFileW and by FindFirstFileExW with 1, 0, 0x0";
        for (name, question) in [
            ("one", "a file: "),
            ("place", "a folder: "),
            ("ONE", "a file in large letters: "),
            (r"place\", "a folder and a backslash: "),
            (r"one\*", "in a file: "),
            ("two", "nothing: "),
            (r"place\n*", "nothing that fits: "),
            (r"nowhere\*", "in no folder: "),
            ("", "no name: "),
            ("a?b|c", "a wrong letter: "),
            (r"*\in", "a star in the folder: "),
        ] {
            let theirs = says(head, question);
            let (old, new) = theirs.split_once("; ").expect("two answers");
            wanted.push(((0, [0; 2], 0, name), found(old)));
            wanted.push(((1, [1, 0], 0, name), found(new)))
        }
        let theirs = says("", "in large letters, and they count (0x1): ");
        wanted.push(((1, [1, 0], 1, "ONE"), found(&theirs)));
        let question = "a level and no such folder: error ";
        let theirs = windows_lists(COPIES, "two mistakes at once", question);
        for ((how, flags), error) in zip([([2, 0], 0), ([0, 3], 0), ([0, 0], 8)], theirs) {
            let error = error.try_into().expect("an error");
            wanted.push(((1, how, flags, r"nowhere\two"), [0, 0, 0, error]))
        }

        let table = wanted
            .iter()
            .flat_map(|((which, [level, op], flags, name), _)| {
                let mut its =
                    bytes_of(&[*which, level.cast_unsigned(), op.cast_unsigned(), *flags]).to_vec();
                its.extend(text(name));
                its.resize(128, 0);
                its
            });
        let table: Vec<u8> = table.collect();
        let mut files = Folder::default();
        for (path, bytes) in [
            ("one", b"hello".as_slice()),
            (r"place/in", b"hello"),
            ("place/below/it", b""),
        ] {
            files.file(path, bytes).expect("a name");
        }
        files.file("table", table).expect("a name");
        let program = Program::with_files(searches(), &files).expect("a program");
        let told = Parameters {
            command_line: "p".into(),
            ..Parameters::default()
        };
        let output = run(&machine, program.launch(&told).expect("it can start"));
        assert_eq!(output.end, DONE, "how the program ends");
        let both = |its: &[u8]| {
            let its = word(its);
            [its as u32, (its >> 32) as u32]
        };
        let words: Vec<u32> = output.stdout.bytes.chunks(8).flat_map(both).collect();
        assert_eq!(words.len(), 4 * wanted.len(), "an answer for each");
        for ((asked, theirs), ours) in wanted.iter().zip(words.chunks(4)) {
            assert_eq!(
                ours, theirs,
                "files, folders, points and the error: {asked:?}"
            )
        }
        nothing_is_left(machine);
    })
}

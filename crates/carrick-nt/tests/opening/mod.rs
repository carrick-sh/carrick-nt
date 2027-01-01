//! What the tests of opening say to the kernel and to `kernel32`, and what Windows says (`open_rules.json`).
#![allow(dead_code, reason = "each of the tests needs some of it")]
use super::{common::*, ours::*};
use carrick::{LaunchSpec, Machine};
use carrick_arch::PAGE;
use carrick_nt::{Folder, Parameters, Program};
use carrick_nt_abi::{FileFacts, FileRights, NtServiceId as Of, NtStatus, OpenOptions};
use carrick_wire::{Cursor, bytes_of};

pub const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/open_rules.json");
/// All lines of the program, as it has written them.
pub fn lines() -> Vec<String> {
    lines_of(RECORDED)
}
/// The same for any recording.
fn lines_of(recorded: &str) -> Vec<String> {
    let (_, from) = recorded
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let lines = its.split("\\r\\n").map(|line| line.replace("\\\\", "\\"));
    lines.collect()
}
/// The answer to this question. It has to be there once.
pub fn windows_says(question: &str) -> String {
    let all = lines();
    let mut its = all.iter().filter_map(|line| line.strip_prefix(question));
    let answer = its
        .next()
        .unwrap_or_else(|| panic!("nobody has asked `{question}`"));
    assert_eq!(its.next(), None, "`{question}` is there twice");
    answer.to_owned()
}
/// Those below this line that begin with two spaces.
pub fn below(head: &str) -> Vec<String> {
    below_of(RECORDED, head)
}
pub fn below_of(recorded: &str, head: &str) -> Vec<String> {
    let all = lines_of(recorded);
    let at = all.iter().position(|line| line == head);
    let at = at.unwrap_or_else(|| panic!("nobody says `{head}`"));
    let its = all[at + 1..]
        .iter()
        .take_while(|line| line.starts_with("  "));
    its.map(|line| line.trim_start().to_owned()).collect()
}

pub const READS: u32 = 0x8000_0000;
pub const WRITES: u32 = 0x4000_0000;
pub const WAIT: u32 = 0x10_0000;
pub const WAITS: u32 = 0x20;
pub const ALL_SHARED: u32 = 7;
pub const ANY_CASE: u32 = 0x40;
pub const GOES_ALONG: u32 = 2;
pub const A_FOLDER: u32 = 1;
pub const NO_FOLDER: u32 = 0x40;
pub const UNTOUCHED: u64 = 77;
/// The handle of the drive's own folder. Each program here opens that first.
pub const ROOT: u64 = FIRST;
pub const NOBODYS: u64 = 0x7ff0;

/// What a program says to `NtCreateFile`.
#[derive(Clone, Copy)]
pub struct Open<'a> {
    pub root: u64,
    pub name: &'a [u16],
    pub len: Option<u16>,
    pub named: u32,
    pub rights: u32,
    pub marks: u32,
    pub shares: u32,
    pub how: u32,
    pub options: u32,
}
pub fn letters(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
impl<'a> Open<'a> {
    /// It reads, and shares everything.
    pub fn of(name: &'a [u16]) -> Open<'a> {
        Open {
            root: ROOT,
            name,
            len: None,
            named: ANY_CASE,
            rights: READS | WAIT,
            marks: 0x80,
            shares: ALL_SHARED,
            how: 1,
            options: WAITS,
        }
    }
    pub fn alone(name: &'a [u16]) -> Open<'a> {
        Open {
            shares: 0,
            ..Open::of(name)
        }
    }
}
/// What came of it, as the program with the questions says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Came {
    pub status: NtStatus,
    pub told: u64,
    pub handle: u64,
}
impl std::fmt::Display for Came {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:#x}, the block says {}",
            self.status.as_u32(),
            self.told
        )
    }
}
/// Where the names are, each with its two records.
pub const NAMES: u64 = DATA + 2 * PAGE as u64;
/// Three words for each open: its handle and its status block.
pub const ITS: u64 = 24;
/// The calls of one program.
pub struct Calls {
    pub all: Vec<Asks>,
    pub names: Vec<u8>,
    /// Which of the calls open something.
    pub opens: Vec<usize>,
}
impl Calls {
    pub fn new() -> Calls {
        let root = opens_file(NAMES, 0, FileRights::TO_ASK, OpenOptions::NONE);
        Calls {
            all: vec![root],
            names: vec![],
            opens: vec![],
        }
    }
    pub fn also(&mut self, call: Asks) {
        self.all.push(call)
    }
    pub fn open(&mut self, its: &Open<'_>) {
        let at = NAMES + self.names.len() as u64;
        let len = its.len.unwrap_or(its.name.len() as u16 * 2);
        let len = u64::from(len) | u64::from(len) << 16;
        let words = [48, its.root, at + 48, its.named.into(), 0, 0, len, at + 64];
        self.names.extend(words.iter().flat_map(bytes_of));
        self.names.extend(its.name.iter().flat_map(bytes_of));
        self.names.resize(self.names.len().next_multiple_of(8), 0);
        let to = BLOCKS + self.opens.len() as u64 * ITS;
        self.opens.push(self.all.len());
        self.all.push(Asks {
            number: Of::NtCreateFile.as_u32().into(),
            first: [to, its.rights.into(), at, to + 8],
            more: [
                0,
                its.marks.into(),
                its.shares.into(),
                its.how.into(),
                its.options.into(),
            ],
        })
    }
    pub fn data(&self) -> Vec<u8> {
        let mut data = the_calls(&self.all);
        data.resize((BLOCKS - DATA) as usize, 0);
        let blocks = self.opens.iter().flat_map(|_| [0, 0, UNTOUCHED]);
        data.extend(blocks.flat_map(|word: u64| bytes_of(&word).to_vec()));
        assert!(data.len() <= (NAMES - DATA) as usize, "too many files");
        data.resize((NAMES - DATA) as usize, 0);
        data.extend(&self.names);
        data
    }
    pub fn spec(&self, files: &Folder) -> LaunchSpec {
        let (hears, data) = (ends_with_its_code(), self.data());
        program_with(makes_calls(), hears, DATA, THREAD, &data, DATA_PAGES, files)
    }
    /// What came of each open, and all answers.
    pub fn run(&self, machine: &Machine, files: &Folder) -> (Vec<Came>, Found) {
        let found = found(&self.all, run(machine, self.spec(files)));
        assert_eq!(found.end, DONE, "how the program ends");
        let came = self.opens.iter().enumerate().map(|(nth, call)| {
            let at = BLOCKS + nth as u64 * ITS;
            let raw = u32::try_from(found.answers[*call]).expect("a status");
            Came {
                status: NtStatus::from_raw(raw),
                told: found.block(at + 8)[1],
                handle: found.block(at)[0],
            }
        });
        (came.collect(), found)
    }
}
/// Each of these alone, one after the other. There can be more than one program has room for.
pub fn come(machine: &Machine, files: &Folder, all: &[Open<'_>]) -> Vec<Came> {
    let some = |some: &[Open<'_>]| {
        let mut calls = Calls::new();
        for its in some {
            calls.open(its);
            // It has its own handle, if it has one, so nobody closes another one's.
            calls.also(asks(Of::NtClose, [ROOT + 4]))
        }
        calls.run(machine, files).0
    };
    all.chunks(24).flat_map(some).collect()
}
pub fn files() -> Folder {
    let mut files = Folder::default();
    for path in ["file.txt", "folder/file.txt"] {
        files.file(path, b"bytes".as_slice()).expect("a name");
    }
    files
}
pub const GOOD: NtStatus = NtStatus::STATUS_SUCCESS;
pub const DENIED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
pub const SHARING: NtStatus = NtStatus::STATUS_SHARING_VIOLATION;

/// What the kernel has said of files in a row from this place on, the nth of them.
pub fn facts_at(found: &Found, from: u64, nth: usize) -> FileFacts {
    let at = usize::try_from(from - ROOM).expect("in the room") + nth * size_of::<FileFacts>();
    let mut from = Cursor::starting(&found.room, at).expect("a place");
    let mut word = || from.take::<u64>().expect("a number");
    let [len, number, made, read, changed, touched, last] = [(); 7].map(|()| word());
    FileFacts {
        len,
        number,
        made,
        read,
        changed,
        touched,
        attributes: last as u32,
        links: (last >> 32) as u32,
    }
}

// Reads what to do from `C:\table`, 64 bytes each time, and writes two numbers for each to its output.
// `[rsp + 0x80]` is the access, then what is shared, how to open, the flags, and the name. The answer is the handle and the last error, which was 77 before.
// If the access is -2, it makes a folder with that name, with -3 it asks for its marks, with -4 it gives it those that are shared, with -5 the file goes, and with -6 the folder. With -7 it copies the file to the second name, which begins at the letter that stands where the shares are. With -8 it asks for one of its times, by where that is in the record. With -9 it opens once more what the entry with that number has opened: the rights stand where else it's how to open, and the shares are the name's only letter. If it's all ones, it closes the handle that came of the entry with that number, and says what `CloseHandle` says.
file!(
    opens_a_table,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "CloseHandle",
        54 "GetStdHandle",
        55 "SetLastError",
        56 "GetLastError",
        57 "ExitProcess",
        58 "CreateDirectoryW",
        59 "GetFileAttributesW",
        63 "SetFileAttributesW",
        61 "DeleteFileW",
        62 "RemoveDirectoryW",
        64 "CopyFileW",
        65 "GetFileAttributesExW",
        66 "ReOpenFile",
    ],
    "sub rsp, 0x2c8",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 7f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "xor ebx, ebx",
    "2: mov rcx, r13",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 64",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 1",
    "test eax, eax",
    "jz 6f",
    "mov ecx, 77",
    "cmp dword ptr [rsp + 0x40], 64",
    "jne 6f",
    "mov ecx, 77",
    "call qword ptr [rip + 55f]",
    "mov edx, [rsp + 0x80]",
    "mov r8d, [rsp + 0x84]",
    "cmp edx, -1",
    "je 3f",
    "lea rcx, [rsp + 0x90]",
    "cmp edx, -2",
    "je 31f",
    "cmp edx, -3",
    "je 32f",
    "cmp edx, -4",
    "je 33f",
    "cmp edx, -5",
    "je 34f",
    "cmp edx, -6",
    "je 35f",
    "cmp edx, -7",
    "je 36f",
    "cmp edx, -8",
    "je 37f",
    "cmp edx, -9",
    "je 38f",
    "xor r9d, r9d",
    "mov eax, [rsp + 0x88]",
    "mov [rsp + 0x20], rax",
    "mov eax, [rsp + 0x8c]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "jmp 4f",
    "31: xor edx, edx",
    "call qword ptr [rip + 58f]",
    "jmp 4f",
    "32: call qword ptr [rip + 59f]",
    "jmp 4f",
    "33: mov edx, r8d",
    "call qword ptr [rip + 63f]",
    "jmp 4f",
    "34: call qword ptr [rip + 61f]",
    "jmp 4f",
    "35: call qword ptr [rip + 62f]",
    "jmp 4f",
    "38: movzx eax, word ptr [rcx]",
    "mov rcx, [rsp + r8 * 8 + 0xc0]",
    "mov edx, [rsp + 0x88]",
    "mov r8d, eax",
    "mov r9d, [rsp + 0x8c]",
    "call qword ptr [rip + 66f]",
    "jmp 4f",
    "36: lea rdx, [rcx + 2 * r8]",
    "xor r8d, r8d",
    "call qword ptr [rip + 64f]",
    "jmp 4f",
    "37: mov ebp, r8d",
    "xor edx, edx",
    "lea r8, [rsp + 0x58]",
    "call qword ptr [rip + 65f]",
    "test eax, eax",
    "jz 4f",
    "mov rax, [rsp + rbp + 0x58]",
    "jmp 4f",
    "3: mov rcx, [rsp + r8 * 8 + 0xc0]",
    "call qword ptr [rip + 53f]",
    "4: mov [rsp + rbx * 8 + 0xc0], rax",
    "mov [rsp + 0x50], rax",
    "call qword ptr [rip + 56f]",
    "mov eax, eax",
    "mov [rsp + 0x58], rax",
    "inc ebx",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x50]",
    "mov r8d, 16",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "jmp 2b",
    "6: call qword ptr [rip + 57f]",
    "ud2",
    ".balign 2",
    "7: .word 'C', ':', 92, 't', 'a', 'b', 'l', 'e', 0",
);
/// One entry of that table.
pub struct Step<'a> {
    pub access: u32,
    pub shares: u32,
    pub how: u32,
    pub flags: u32,
    pub name: &'a str,
}
impl<'a> Step<'a> {
    pub fn opens(access: u32, shares: u32, name: &'a str) -> Step<'a> {
        Step {
            access,
            shares,
            how: 3,
            flags: BACKUP,
            name,
        }
    }
    /// Closes what the entry with this number has opened.
    pub fn closes(nth: usize) -> Step<'a> {
        Step::opens(u32::MAX, u32::try_from(nth).expect("a small number"), "")
    }
}
impl<'a> Step<'a> {
    /// `CreateDirectoryW`, which says 0 or 1.
    pub fn makes_a_folder(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 1, 0, name)
    }
    /// `GetFileAttributesW`.
    pub fn marks(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 2, 0, name)
    }
    /// `SetFileAttributesW`, which says 0 or 1.
    pub fn gets_marks(name: &'a str, marks: u32) -> Step<'a> {
        Step::opens(u32::MAX - 3, marks, name)
    }
    /// `DeleteFileW`, which says 0 or 1.
    pub fn goes(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 4, 0, name)
    }
    /// `RemoveDirectoryW`, which says 0 or 1.
    pub fn goes_as_a_folder(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 5, 0, name)
    }
    /// `CopyFileW`, over what is there, which says 0 or 1. The two names have a zero between them.
    pub fn copies(names: &'a str) -> Step<'a> {
        let second = names.find('\0').expect("two names") + 1;
        Step::opens(u32::MAX - 6, u32::try_from(second).expect("short"), names)
    }
    /// `ReOpenFile` for what the entry with this number has opened.
    pub fn again(nth: usize, rights: u32, shares: u32, flags: u32) -> Step<'a> {
        let letters = ["\0", "\x01", "\x02", "\x03", "\x04", "\x05", "\x06", "\x07"];
        Step {
            access: u32::MAX - 8,
            shares: u32::try_from(nth).expect("a small number"),
            how: rights,
            flags,
            name: letters[shares as usize],
        }
    }
    /// When it was read, from `GetFileAttributesExW`, or 0.
    pub fn was_read(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 7, 12, name)
    }
    /// The same for when it was written to.
    pub fn was_written(name: &'a str) -> Step<'a> {
        Step::opens(u32::MAX - 7, 20, name)
    }
}
pub const BACKUP: u32 = 0x0200_0000;
pub const NO_HANDLE: u64 = u64::MAX;
/// What `CreateFileW` gives back for each, and the last error. There is room for 64 of them.
pub fn by_kernel32(machine: &Machine, steps: &[Step<'_>]) -> Vec<(u64, u64)> {
    with_kernel32(machine, files(), steps)
}
/// The same, and it finds these files.
pub fn with_kernel32(machine: &Machine, mut files: Folder, steps: &[Step<'_>]) -> Vec<(u64, u64)> {
    assert!(steps.len() <= 64, "too many steps for one program");
    let mut table = vec![];
    for step in steps {
        let words = [step.access, step.shares, step.how, step.flags];
        table.extend(words.iter().flat_map(bytes_of));
        let mut name = letters(step.name);
        assert!(name.len() < 24, "a long name");
        name.resize(24, 0);
        table.extend(name.iter().flat_map(bytes_of));
    }
    files.file("table", table).expect("a name");
    let program = Program::with_files(opens_a_table(), &files).expect("a program");
    let told = Parameters {
        command_line: "p".into(),
        ..Parameters::default()
    };
    let output = run(machine, program.launch(&told).expect("it can start"));
    assert_eq!(output.end, DONE, "how the program ends");
    let words: Vec<u64> = output.stdout.bytes.chunks(8).map(word).collect();
    let its: Vec<_> = words.chunks(2).map(|both| (both[0], both[1])).collect();
    assert_eq!(its.len(), steps.len(), "an answer for each");
    its
}
/// Where the list for a new program is, and the four words that say so to the kernel. The names come before it.
pub const LISTS: u64 = DATA + 16 * PAGE as u64;
pub const SAYS: u64 = LISTS - 64;
/// The program has these calls, and starts others with this list. Handles that are marked go along.
pub fn with_a_child(calls: &Calls, files: &Folder, list: &[u8]) -> LaunchSpec {
    let mut data = calls.data();
    assert!(data.len() <= (SAYS - DATA) as usize, "too many names");
    data.resize((SAYS - DATA) as usize, 0);
    let words = [LISTS, list.len() as u64, 1, 0, 0];
    data.extend(words.iter().flat_map(bytes_of));
    data.resize((LISTS - DATA) as usize, 0);
    data.extend(list);
    let hears = ends_with_its_code();
    program_with(makes_calls(), hears, DATA, THREAD, &data, DATA_PAGES, files)
}
// The drive's own folder is the root of what comes next.
code!(
    opens_the_drive,
    "mov rbx, rcx",
    "mov r10, rcx",
    "xor edx, edx",
    // To ask, and its calls wait. All is shared, and it has to be there.
    "movabs r8, 0x2000100080",
    "movabs r9, 0x10700000000",
    "mov eax, 41",
    "syscall",
    "mov [rbx + 0x28], rdx",
    "mov rcx, rbx",
);

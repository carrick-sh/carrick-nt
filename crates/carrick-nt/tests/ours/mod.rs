//! Programs of a few instructions, without a file, and one of them that makes the calls it is told.
#![allow(dead_code, reason = "each file with tests uses some of it")]
use carrick::{End, How, LaunchSpec, Machine, Output, Running, Stdio};
use carrick_arch::{PAGE, Pages, Rights, UserVa, VaRange};
use carrick_nt::{Folder, Laid, launch_with};
use carrick_nt_abi::{FileRights, FileShares, NtServiceId, NtStatus, OpenOptions};
use carrick_nt_payload::{Image, Lie, Part, Region, Start, Stretch};
use carrick_nt_user::FileAsked;
use carrick_wire::{Cursor, bytes_of};
use std::io::{PipeReader, Read};

/// Where a program of ours has its code, its data and its stack. Each is far from the others.
pub const CODE: u64 = 0x1_0000;
pub const DATA: u64 = 0x1000_0000;
/// Where it goes on after a failed instruction.
const HEARS: u64 = 0x1_8000;
pub const STACK: u64 = 0x2_0000;
pub const FIRST_SP: u64 = STACK + 16 * PAGE as u64 - 40;
/// The first of [`DATA`] says what to do, and the second is all zero as it begins.
pub const ROOM: u64 = DATA + PAGE as u64;
pub const DATA_PAGES: usize = 128;

pub fn place(at: u64) -> UserVa {
    UserVa::new(at).expect("in a program's half")
}
pub fn pages(at: u64, pages: usize) -> VaRange {
    VaRange {
        start: place(at),
        pages: Pages(pages),
    }
}
const WRITE: Rights = Rights {
    write: true,
    execute: false,
};
/// A program with this code. It begins with `entry` as its argument, and its thread's block is at `thread`, which is a page of its
/// own that says where it is.
pub fn program(code: &[u8], entry: u64, thread: u64, data: &[u8]) -> LaunchSpec {
    program_of(code, entry, thread, data, DATA_PAGES)
}
/// The same, with so many pages at [`DATA`]. What isn't in `data` costs nothing until somebody touches it.
pub fn program_of(
    code: &[u8],
    entry: u64,
    thread: u64,
    data: &[u8],
    data_pages: usize,
) -> LaunchSpec {
    program_that_hears(code, ends_with_its_code(), entry, thread, data, data_pages)
}
/// The same, and `hears` is where it goes on after a failed instruction.
pub fn program_that_hears(
    code: &[u8],
    hears: &[u8],
    entry: u64,
    thread: u64,
    data: &[u8],
    data_pages: usize,
) -> LaunchSpec {
    let files = Folder::default();
    program_with(code, hears, entry, thread, data, data_pages, &files)
}
/// The same, and it finds these files on its drive.
pub fn program_with(
    code: &[u8],
    hears: &[u8],
    entry: u64,
    thread: u64,
    data: &[u8],
    data_pages: usize,
    files: &Folder,
) -> LaunchSpec {
    let its = pages(DATA, data_pages);
    program_at(code, hears, entry, thread, (its, data), files)
}
/// The same, and its data lies there.
pub fn program_at(
    code: &[u8],
    hears: &[u8],
    entry: u64,
    thread: u64,
    (its, data): (VaRange, &[u8]),
    files: &Folder,
) -> LaunchSpec {
    let block = [0u64, 0, 0, 0, 0, 0, thread];
    let part = |pages, bytes| Laid {
        pages,
        rights: Some(WRITE),
        begins: Some(Region::Own),
        bytes,
    };
    let of_the_thread = |pages, bytes| Laid {
        begins: Some(Region::Thread),
        ..part(pages, bytes)
    };
    let may_run = |pages, bytes| Laid {
        rights: Some(Rights {
            write: false,
            execute: true,
        }),
        ..part(pages, bytes)
    };
    let mut parts = [
        may_run(pages(CODE, 1), code),
        may_run(pages(HEARS, 1), hears),
        part(its, data),
        of_the_thread(pages(STACK, 16), &[]),
        of_the_thread(pages(thread, 1), bytes_of(&block)),
    ];
    parts.sort_by_key(|part| part.pages.start);
    let start = Start {
        pc: place(CODE),
        sp: place(FIRST_SP),
        entry: place(entry),
        thread: place(thread),
        exceptions: place(HEARS),
    };
    launch_with(start, &parts, files).expect("it can start")
}
pub const THREAD: u64 = 0x4_0000;

/// The instructions between two labels of an assembler text. They run wherever they lie.
#[macro_export]
macro_rules! code {
    ($name:ident, $($line:expr),+ $(,)?) => {
        ::std::arch::global_asm!(
            // Its own `.balign` lines count from here, wherever the compiler puts the text.
            ".balign 16",
            concat!(".globl ", stringify!($name), "_begins\n", stringify!($name), "_begins:"),
            $($line,)+
            concat!(".globl ", stringify!($name), "_ends\n", stringify!($name), "_ends:"),
        );
        pub fn $name() -> &'static [u8] {
            unsafe extern "C" {
                #[link_name = concat!(stringify!($name), "_begins")]
                static BEGINS: u8;
                #[link_name = concat!(stringify!($name), "_ends")]
                static ENDS: u8;
            }
            let (begins, ends) = (&raw const BEGINS, &raw const ENDS);
            assert!(begins.cast::<u128>().is_aligned(), "its `.balign` lines mean something else");
            // SAFETY: both labels are in the text above, one behind the other.
            #[expect(clippy::disallowed_methods, reason = "the assembler's bytes have no other type")]
            unsafe { std::slice::from_raw_parts(begins, ends.offset_from_unsigned(begins)) }
        }
    };
}

/// A whole program file: its heads, and one section with this code and the names of what it wants from `kernel32`. The code begins at its first
/// line. The address of each function is at the label that stands before its name.
#[macro_export]
macro_rules! file {
    ($name:ident, [$($at:literal $function:literal),+ $(,)?], $($line:literal),+ $(,)?) => {
        code!(
            $name,
            "10: .ascii \"MZ\"",
            ".org 10b + 60, 0",
            ".long 64",
            ".ascii \"PE\\0\\0\"",
            // x86-64, one section, the length of the optional heads, "it can run".
            ".word 0x8664, 1",
            ".long 0, 0, 0",
            ".word 240, 2",
            // PE32+.
            ".word 0x20b, 0",
            ".long 0, 0, 0",
            // Where it begins, where its code is, and where all of it wants to be.
            ".long 0x1000, 0x1000",
            ".quad 0x140000000",
            // A page in memory, a sector in the file.
            ".long 0x1000, 0x200",
            ".word 6, 0, 0, 0, 6, 0",
            ".long 0",
            // The whole length, the length of the heads, "console".
            ".long 0x2000, 0x200, 0",
            ".word 3, 0",
            // The stack and the heap.
            ".quad 0x100000, 0x1000, 0x100000, 0x1000",
            // Sixteen directories. The second says what it imports.
            ".long 0, 16",
            ".quad 0",
            ".long 0x1000 + (30f - 20f), 40",
            ".fill 14, 8, 0",
            // The section: it's read, and it runs.
            ".ascii \".text\\0\\0\\0\"",
            ".long 0x400, 0x1000, 0x400, 0x200, 0, 0, 0, 0x60000020",
            ".org 10b + 0x200, 0",
            "20:",
            $($line,)+
            ".balign 8",
            // One library: the names, the library's name, and the addresses. Then an empty entry.
            "30: .long 0x1000 + (40f - 20b), 0, 0, 0x1000 + (60f - 20b), 0x1000 + (49f - 20b)",
            ".long 0, 0, 0, 0, 0",
            "40:",
            $(concat!(".quad 0x1000 + (", stringify!($name), "_", $function, " - 20b)"),)+
            ".quad 0",
            "49:",
            $(concat!($at, ": .quad 0x1000 + (", stringify!($name), "_", $function, " - 20b)"),)+
            ".quad 0",
            "60: .asciz \"KERNEL32.dll\"",
            $(concat!(stringify!($name), "_", $function, ": .asciz \"\\0\\0", $function, "\""),)+
            ".org 10b + 0x600, 0",
        );
    };
}

// Nobody takes an exception, so the program ends with its code.
code!(
    ends_with_its_code,
    "mov r10d, [rcx]",
    "mov eax, 5",
    "syscall",
    "ud2",
);
/// A call as the program makes it: all 64 bits of each register, and the five arguments on the stack.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asks {
    pub number: u64,
    pub first: [u64; 4],
    pub more: [u64; 5],
}
impl Asks {
    /// `NtWriteFile` with nothing special in it. The status block is at `block`.
    pub fn write(handle: u64, buffer: u64, len: u64, block: u64) -> Asks {
        Asks {
            number: 2,
            first: [handle, 0, 0, 0],
            more: [block, buffer, len, 0, 0],
        }
    }
}
/// What the program found: what each call left in RAX, in RDX and in R8, and then all of the page at [`ROOM`] behind that.
pub struct Found {
    pub answers: Vec<u64>,
    /// What a call gives back beside its status.
    pub more: Vec<[u64; 2]>,
    pub room: Vec<u8>,
    pub end: End,
    pub stdout: Vec<u8>,
}
impl Found {
    /// A status block, by where it was. `None` if nobody wrote to it.
    pub fn block(&self, at: u64) -> [u64; 2] {
        [0, 8].map(|n| {
            let at = usize::try_from(at - ROOM).expect("a place in the room") + n;
            word(&self.room[at..])
        })
    }
}
/// The first 8 bytes of these, as the program had them in a register.
pub fn word(from: &[u8]) -> u64 {
    Cursor::new(from).take().expect("8 bytes")
}
/// The answers are in the first half of [`ROOM`], three words each.
const HALF: u64 = 2048;
const ANSWER: usize = 24;
pub const BLOCKS: u64 = ROOM + HALF;

// It makes one call after the other, and notes what each leaves in RAX, RDX and R8. Then it writes a page to its error output: the answers, and
// whatever the calls have left behind them. It ends with 77.
code!(
    makes_calls,
    "mov rbx, rcx",
    "mov r12, [rbx]",
    "lea r13, [rbx + 8]",
    "lea r14, [rbx + 0x1000]",
    "sub rsp, 0x68",
    "2: test r12, r12",
    "jz 3f",
    "mov rax, [r13 + 40]",
    "mov [rsp + 0x28], rax",
    "mov rax, [r13 + 48]",
    "mov [rsp + 0x30], rax",
    "mov rax, [r13 + 56]",
    "mov [rsp + 0x38], rax",
    "mov rax, [r13 + 64]",
    "mov [rsp + 0x40], rax",
    "mov rax, [r13 + 72]",
    "mov [rsp + 0x48], rax",
    "mov r10, [r13 + 8]",
    "mov rdx, [r13 + 16]",
    "mov r8, [r13 + 24]",
    "mov r9, [r13 + 32]",
    "mov rax, [r13]",
    "syscall",
    "mov [r14], rax",
    "mov [r14 + 8], rdx",
    "mov [r14 + 16], r8",
    "add r14, 24",
    "add r13, 80",
    "dec r12",
    "jmp 2b",
    "3: lea rax, [rsp + 0x50]",
    "mov [rsp + 0x28], rax",
    "lea rax, [rbx + 0x1000]",
    "mov [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x38], 0x1000",
    "mov qword ptr [rsp + 0x40], 0",
    "mov qword ptr [rsp + 0x48], 0",
    "mov r10d, 12",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "mov eax, 2",
    "syscall",
    "mov r10, -1",
    "mov edx, 77",
    "mov eax, 1",
    "syscall",
    "ud2",
);
pub fn calls(all: &[Asks]) -> LaunchSpec {
    calls_of(all, DATA_PAGES)
}
/// The same, and these words are at [`BLOCKS`] as it begins.
pub fn calls_with(all: &[Asks], blocks: &[u64]) -> LaunchSpec {
    let mut data = the_calls(all);
    data.resize(PAGE + HALF as usize, 0);
    data.extend(blocks.iter().flat_map(bytes_of));
    program(makes_calls(), DATA, THREAD, &data)
}
/// The same as [`calls_with`], and these files are on its drive.
pub fn calls_with_files(all: &[Asks], blocks: &[u64], files: &Folder) -> LaunchSpec {
    let mut data = the_calls(all);
    data.resize(PAGE + HALF as usize, 0);
    data.extend(blocks.iter().flat_map(bytes_of));
    let hears = ends_with_its_code();
    program_with(makes_calls(), hears, DATA, THREAD, &data, DATA_PAGES, files)
}
pub fn calls_of(all: &[Asks], data_pages: usize) -> LaunchSpec {
    program_of(makes_calls(), DATA, THREAD, &the_calls(all), data_pages)
}
pub fn the_calls(all: &[Asks]) -> Vec<u8> {
    let mut data = vec![all.len() as u64];
    for one in all {
        data.push(one.number);
        data.extend(one.first);
        data.extend(one.more)
    }
    let data: Vec<_> = data.iter().flat_map(bytes_of).copied().collect();
    assert!(data.len() <= PAGE && all.len() * ANSWER <= HALF as usize);
    data
}
pub fn found(all: &[Asks], output: Output) -> Found {
    let page = output.stderr.bytes;
    assert_eq!(
        page.len(),
        PAGE,
        "it hasn't said what it found: {:?}",
        output.end
    );
    let answers = page.chunks(ANSWER).take(all.len());
    let more = |answer: &[u8]| [word(&answer[8..]), word(&answer[16..])];
    Found {
        answers: answers.clone().map(word).collect(),
        more: answers.map(more).collect(),
        end: output.end,
        stdout: output.stdout.bytes,
        room: page,
    }
}
/// How a program ends that has made all of its [`calls`].
pub const DONE: End = End {
    how: How::Exited,
    code: 77,
};
/// A program in the middle of a write that is longer than what fits. Nobody reads it, so it is there until somebody does, or lets go of
/// the pipe. Then it's [`DONE`], after so many more bytes.
pub fn waits_for_a_reader(machine: &Machine) -> (Running, PipeReader) {
    let all = [Asks::write(8, DATA, UNREAD as u64 + 1, BLOCKS)];
    let what = LaunchSpec {
        stdout: Stdio::Piped,
        ..calls(&all)
    };
    let mut running = machine.run(what).expect("it starts");
    let mut its = running.take_stdout().expect("its output");
    its.read_exact(&mut [0]).expect("it has begun");
    (running, its)
}
pub const UNREAD: usize = DATA_PAGES * PAGE - 1;

/// The shortest stack, and what each is a multiple of.
pub const STEP: u64 = 64 << 10;
pub fn asks<const N: usize>(service: NtServiceId, of: [u64; N]) -> Asks {
    let mut first = [0; 4];
    first[..N].copy_from_slice(&of);
    Asks {
        number: service.as_u32().into(),
        first,
        ..Asks::default()
    }
}
/// Our `kernel32`'s own way to a file: its path below the drive, in units. Everybody shares it.
pub fn opens_file(path: u64, units: u64, rights: FileRights, options: OpenOptions) -> Asks {
    let options = options.with(OpenOptions::WAITS);
    let asked = FileAsked::to_open(rights, FileShares::ALL, options);
    let [first, second] = asked.words();
    asks(NtServiceId::OpensFile, [path, units, first, second])
}
/// It runs what lies behind the program that makes the calls.
pub fn make(words: [u64; 2]) -> Asks {
    make_at(behind(), words, STEP)
}
pub fn make_at(pc: u64, [first, second]: [u64; 2], stack: u64) -> Asks {
    asks(NtServiceId::MakesThread, [pc, first, second, stack])
}
thread_local! {
    static BEHIND: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// Where the thread's code is, for the program that [`beside`] puts together just now.
pub fn behind() -> u64 {
    BEHIND.with(std::cell::Cell::get)
}
/// A program that makes these calls, after `before`. Behind its code is that of a thread, which [`make`] starts.
pub fn beside(
    before: &[u8],
    thread: &[u8],
    all: impl FnOnce() -> Vec<Asks>,
) -> (LaunchSpec, Vec<Asks>) {
    beside_with(before, thread, &[], all)
}
/// The same, and these bytes are at [`BLOCKS`] and behind it as it begins.
pub fn beside_with(
    before: &[u8],
    thread: &[u8],
    blocks: &[u8],
    all: impl FnOnce() -> Vec<Asks>,
) -> (LaunchSpec, Vec<Asks>) {
    let mut code = [before, makes_calls()].concat();
    let behind = code.len().next_multiple_of(16);
    code.resize(behind, 0x90);
    code.extend(thread);
    BEHIND.set(CODE + behind as u64);
    let all = all();
    let mut data = the_calls(&all);
    data.resize(PAGE + HALF as usize, 0);
    data.extend(blocks);
    (program(&code, DATA, THREAD, &data), all)
}
/// Each status, with words that say what is wrong if it's another one.
pub fn expect(found: &Found, expected: &[(NtStatus, &str)]) {
    assert_eq!(found.answers.len(), expected.len());
    for (nth, (status, or)) in expected.iter().enumerate() {
        let answer = u32::try_from(found.answers[nth]).expect("a status");
        assert_eq!(NtStatus::from_raw(answer), *status, "{or} (call {nth})");
    }
}

/// A program that makes these calls, as the list that another one gives to the kernel. Nothing of it is in the caller's file.
pub fn list_of(all: &[Asks]) -> Vec<u8> {
    list_that_hears(makes_calls(), &[], all)
}
/// Where a new program has a page of its own for what `hears`. In [`program`] nothing is there.
pub const ITS_HEARS: u64 = CODE + 4 * PAGE as u64;
/// The same with other code, and `hears` is where it goes on after a failed instruction.
pub fn list_that_hears(code: &[u8], hears: &[u8], all: &[Asks]) -> Vec<u8> {
    list_with(code, hears, the_calls(all))
}
/// The same, and this is at [`DATA`]. It has four pages there.
pub fn list_with(code: &[u8], hears: &[u8], data: Vec<u8>) -> Vec<u8> {
    list_with_room(code, hears, data, 4)
}
/// The same, and it has so many pages at [`DATA`]. Those that `data` doesn't fill cost nothing until somebody touches them.
pub fn list_with_room(code: &[u8], hears: &[u8], data: Vec<u8>, data_pages: usize) -> Vec<u8> {
    assert!(data.len() <= data_pages * PAGE);
    let of_a_page = |mut bytes: Vec<u8>| {
        bytes.resize(bytes.len().next_multiple_of(PAGE), 0);
        bytes
    };
    let block = [0u64, 0, 0, 0, 0, 0, THREAD];
    let its = [
        (CODE, 1, false, of_a_page(code.to_vec())),
        (ITS_HEARS, 1, false, of_a_page([hears, &[0]].concat())),
        (STACK, 16, true, Vec::new()),
        (THREAD, 1, true, of_a_page(bytes_of(&block).to_vec())),
        (DATA, data_pages, true, of_a_page(data)),
    ];
    let mut own = Vec::new();
    let parts = its.map(|(at, count, write, bytes)| {
        let from = own.len() as u64;
        own.extend(&bytes);
        Part {
            pages: pages(at, count),
            rights: Some(Rights {
                write,
                execute: !write,
            }),
            begins: Some(Region::Own),
            bytes: Stretch::new(from, bytes.len() as u64).expect("a place in the list"),
            lie: if bytes.is_empty() {
                Lie::InTheFile
            } else {
                Lie::InTheLaunch
            },
        }
    });
    with_parts(&parts, &own)
}
pub fn with_parts(parts: &[Part], own: &[u8]) -> Vec<u8> {
    let start = Start {
        pc: place(CODE),
        sp: place(FIRST_SP),
        entry: place(DATA),
        thread: place(THREAD),
        exceptions: place(ITS_HEARS),
    };
    let mut all = vec![0; Image::len(parts, own).expect("a length")];
    Image::write(start, parts, own, &mut all).expect("a good list");
    all
}

/// The first two handles that a program gets, after its own three.
pub const FIRST: u64 = 16;
pub const SECOND: u64 = 20;
/// Where the caller has the list for the new program.
pub const LIST: u64 = DATA + 8 * PAGE as u64;
pub const WAITS_LONG: u64 = 60_000;
/// A program that makes these calls and has this list. Whoever starts the new one gives [`BLOCKS`] to the kernel: handles that are marked go along.
pub fn with_a_list(all: &[Asks], list: &[u8]) -> LaunchSpec {
    with_a_list_and(makes_calls(), 1, all, list)
}
/// The same with this code in front, and `along` says which handles go along.
pub fn with_a_list_and(code: &[u8], along: u64, all: &[Asks], list: &[u8]) -> LaunchSpec {
    program(code, DATA, THREAD, &data_with_a_list(along, all, list))
}
/// What such a program begins with, from [`DATA`] on.
pub fn data_with_a_list(along: u64, all: &[Asks], list: &[u8]) -> Vec<u8> {
    let mut data = the_calls(all);
    data.resize((BLOCKS - DATA) as usize, 0);
    data.extend(
        [LIST, list.len() as u64, along, 0, 0]
            .iter()
            .flat_map(bytes_of),
    );
    data.resize((LIST - DATA) as usize, 0);
    data.extend(list);
    data
}
pub fn starts() -> Asks {
    asks(NtServiceId::StartsProgram, [BLOCKS])
}
pub fn waits_for(handle: u64) -> Asks {
    asks(NtServiceId::WaitsForOne, [handle, WAITS_LONG])
}
pub fn ends(handle: u64, code: u64) -> Asks {
    asks(NtServiceId::NtTerminateProcess, [handle, code])
}
/// It never comes back: nobody sets a program's own end while it runs.
pub fn sleeps() -> Asks {
    asks(NtServiceId::WaitsForOne, [u64::MAX, u32::MAX.into()])
}
pub const GOOD_CALL: NtStatus = NtStatus::STATUS_SUCCESS;

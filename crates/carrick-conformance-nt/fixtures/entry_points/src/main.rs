//! Clean-room x86_64 Windows console fixture asking when a program's libraries hear of its start, of its threads and of its end, which file is taken for a name,
//! and what follows if a library says no, fails, is missing or is damaged.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: every program that isn't built in one piece, such as an ordinary Rust program. `docs/design/libraries-from-files.md` has the questions.
//!
//! **It makes each library and each program itself,** byte by byte as "PE Format" on Microsoft Learn says, in a folder for each question below the one for temporary files,
//! and takes them away again. So there is only one file to copy. All of them have the same few instructions, which are below. A library writes a line whenever
//! somebody calls it: its letter, whether that's its entry point or the function in its `.tls` list, the reason (1 the program starts, 2 a thread begins, 3 it ends,
//! 0 the program ends), whether the third argument is something, and the number of the thread. A program says that it begins, makes a thread, waits for it and
//! ends.
//!
//! All of that goes into a pipe, and this program reads it once the other one has ended. **It says only what the other's own two threads heard.** Windows has threads
//! of its own in a program, and libraries hear of these too. When a thread has gone, a later one can get its number. So of the lines with the number of the program's
//! own new thread, only those count that belong to the time in which it ran. The program says what it saw and never whether that is right.
//!
//! **It doesn't say in which order libraries hear that a thread begins,** and sorts those lines. There is no order that always holds, and no program can show that
//! without luck: in 19 of 20 runs, 40 starts of the same files had more than one order, and in one run all 40 had the same. Two questions ask forty times about the
//! orders at the program's start, at a thread's end and at the program's end. Those were the same each time.
//!
//! **It leaves out one number.** A program that returns lives until its last thread has gone, and it ends with that thread's number, as Microsoft's page says and
//! `last_one.exe` has shown for a program's own threads. Which one is the last is luck here. In 18 of 20 runs it was 8, which the program's first thread returns, and in
//! two it was 0, more than two minutes later. The program's own other thread had gone before, and it returns 9. So we conclude that the 0 was a thread's of Windows' own.
//! Nobody has seen that one. So for "the program returns" both of these numbers are one line, "it ends with the number of its last thread". Any other number is written as it is.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, SetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetCurrentProcessId, GetCurrentThreadId, GetExitCodeProcess,
    TerminateProcess, WaitForSingleObject, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

// The compiler may call these two, and there is no library that has them.
#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    core::arch::asm!("rep movsb", inout("rdi") to => _, inout("rsi") from => _, inout("rcx") len => _);
    to
}
#[no_mangle]
unsafe extern "C" fn memset(to: *mut u8, byte: i32, len: usize) -> *mut u8 {
    core::arch::asm!("rep stosb", inout("rdi") to => _, in("al") byte as u8, inout("rcx") len => _);
    to
}

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 512],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for &byte in text.as_bytes() {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        Ok(())
    }
}
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 512], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.bytes.as_ptr(),
            line.len as u32,
            &mut written,
            null_mut(),
        );
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;
/// For a program that lives until Windows' own threads have gone from it.
const AS_LONG_AS_IT_TAKES: u32 = 240_000;
/// What a program's first thread returns, if it returns: "mov eax, 8" below.
const FIRST_RETURNS: u32 = 8;
/// What a program ended with if it lived for minutes after that.
const WINDOWS_RETURNS: u32 = 0;
/// Starts of the same files. They aren't independent of each other: whatever decides an order can stay the same for all of them. The runs of this program are.
const OFTEN: u32 = 40;

global_asm!(
    ".globl all_begins",
    ".globl all_ends",
    ".globl its_letter",
    ".globl its_plan",
    ".globl library_entry",
    ".globl library_tls",
    ".globl program_entry",
    ".globl offers",
    ".balign 16",
    // Everything between the two names is copied into each file. It finds itself by its distance alone.
    "all_begins:",
    // Windows puts the addresses of six functions here, and a 0 is behind them: GetStdHandle, WriteFile, CreateThread, WaitForSingleObject, ExitProcess, GetCurrentThreadId.
    ".zero 56",
    "its_letter: .quad 0",
    // At which reason, and what then: 1 says no, 2 reads where nothing is. For a program: 1 returns.
    "its_plan: .long 9, 0",
    // Each line has 28 bytes. The last eight before its end are the thread's number.
    "20: .ascii \"x entry 0 third 0 00000000\\r\\n\"",
    "21: .ascii \"x tls   0 third 0 00000000\\r\\n\"",
    "22: .ascii \"x begin 0 third 0 00000000\\r\\n\"",
    "23: .ascii \"x runs  0 third 0 00000000\\r\\n\"",
    "24: .ascii \"x ends  0 third 0 00000000\\r\\n\"",
    ".balign 16",
    // Writes one line: its text at rax, the reason in edx, and the third argument in r8.
    "31:",
    "sub rsp, 0x68",
    "movups xmm0, [rax]",
    "movups [rsp + 0x30], xmm0",
    "movups xmm0, [rax + 12]",
    "movups [rsp + 0x3c], xmm0",
    "mov al, byte ptr [rip + its_letter]",
    "mov [rsp + 0x30], al",
    "add [rsp + 0x38], dl",
    "test r8, r8",
    "setnz al",
    "add [rsp + 0x40], al",
    "call qword ptr [rip + all_begins + 40]",
    "mov ecx, 7",
    "32: mov edx, eax",
    "and edx, 15",
    "cmp edx, 10",
    "jb 33f",
    "add edx, 39",
    "33: add edx, 48",
    "mov [rsp + rcx + 0x42], dl",
    "shr eax, 4",
    "dec ecx",
    "jns 32b",
    "mov ecx, -11",
    "call qword ptr [rip + all_begins]",
    "mov rcx, rax",
    "lea rdx, [rsp + 0x30]",
    "mov r8d, 28",
    "lea r9, [rsp + 0x50]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + all_begins + 8]",
    "add rsp, 0x68",
    "ret",
    "library_entry:",
    "push rbx",
    "sub rsp, 0x20",
    "mov ebx, edx",
    "lea rax, [rip + 20b]",
    "call 31b",
    "mov edx, ebx",
    "add rsp, 0x20",
    "pop rbx",
    // From here on it's a function that keeps nothing on the stack, so nobody needs unwind data for it.
    "mov eax, 1",
    "cmp edx, dword ptr [rip + its_plan]",
    "jne 2f",
    "cmp dword ptr [rip + its_plan + 4], 1",
    "jne 3f",
    "xor eax, eax",
    "2: ret",
    // No program has anything in its first 64 KiB: "null-pointer assignments" (`VirtualAlloc`).
    "3: mov ecx, 0x1000",
    "mov eax, [rcx]",
    "ret",
    "library_tls:",
    "sub rsp, 0x28",
    "lea rax, [rip + 21b]",
    "call 31b",
    "add rsp, 0x28",
    "ret",
    "40:",
    "sub rsp, 0x28",
    "lea rax, [rip + 23b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call 31b",
    "mov eax, 9",
    "add rsp, 0x28",
    "ret",
    "program_entry:",
    "sub rsp, 0x38",
    "lea rax, [rip + 22b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call 31b",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 40b]",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0",
    "call qword ptr [rip + all_begins + 16]",
    "mov rcx, rax",
    "mov edx, 10000",
    "call qword ptr [rip + all_begins + 24]",
    "lea rax, [rip + 24b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "call 31b",
    "cmp dword ptr [rip + its_plan + 4], 1",
    "je 5f",
    "mov ecx, 7",
    "call qword ptr [rip + all_begins + 32]",
    "5: mov eax, 8",
    "add rsp, 0x38",
    "offers:",
    "ret",
    "all_ends:",
);
extern "C" {
    static all_begins: u8;
    static all_ends: u8;
    static its_letter: u8;
    static its_plan: u8;
    static library_entry: u8;
    static library_tls: u8;
    static program_entry: u8;
    static offers: u8;
}

/// What a file does beside writing its lines.
#[derive(Clone, Copy)]
enum Plan {
    Nothing,
    /// It says no when it hears of this reason.
    No(u32),
    /// It reads where nothing is.
    Fails(u32),
    /// A program returns from its entry point, and doesn't call `ExitProcess`.
    Returns,
}
use Plan::*;
/// The file has a function in a `.tls` list, or none.
#[derive(Clone, Copy, PartialEq)]
enum Tls {
    With,
    Without,
}
/// Which part of a good file is there.
#[derive(Clone, Copy)]
enum Damage {
    None,
    Empty,
    Text,
    /// Only its heads.
    Cut,
    OtherMachine,
    /// It isn't marked as a library.
    NoLibrary,
}
/// A library, or the program, which has the letter `p`.
struct Made<'a> {
    name: &'a str,
    letter: u8,
    /// Which libraries it names, and one function of each.
    names: &'a [(&'a str, &'a str)],
    plan: Plan,
    tls: Tls,
    damage: Damage,
}
const fn library<'a>(name: &'a str, letter: u8, names: &'a [(&'a str, &'a str)]) -> Made<'a> {
    Made {
        name,
        letter,
        names,
        plan: Nothing,
        tls: Tls::Without,
        damage: Damage::None,
    }
}
const fn program<'a>(names: &'a [(&'a str, &'a str)]) -> Made<'a> {
    library(PROGRAM, b'p', names)
}
const PROGRAM: &str = "p.exe";
const OFFERS: &str = "says";

/// Where the one section begins, in the file and in memory.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0xa00;
// What lies where in the section. The instructions come first.
const LISTS: usize = 0x400;
const KERNEL_NAMES: usize = 0x480;
const PAIRS: usize = 0x4c0;
const TEXTS: usize = 0x560;
const EXPORTS: usize = 0x780;
const TLS: usize = 0x800;
const PLACES: usize = 0x880;
/// "PE Format": a file with one section.
struct File {
    bytes: [u8; IN_FILE + LONG],
    texts: usize,
}
/// The file in work. It's too long for a frame.
static mut FILE: File = File {
    bytes: [0; IN_FILE + LONG],
    texts: TEXTS,
};
impl File {
    fn put(&mut self, at: usize, its: &[u8]) {
        self.bytes[at..at + its.len()].copy_from_slice(its)
    }
    fn words(&mut self, at: usize, all: &[u32]) {
        for (nth, its) in all.iter().enumerate() {
            self.put(at + 4 * nth, &its.to_le_bytes())
        }
    }
    /// A place in the section, as a file says it.
    fn rva(at: usize) -> u32 {
        (IN_MEMORY + at) as u32
    }
    /// A name with a 0 behind it. Before the name of a function there are two bytes that say where to look first.
    fn text(&mut self, before: usize, its: &str) -> u32 {
        let at = self.texts;
        self.put(IN_FILE + at + before, its.as_bytes());
        self.texts = (at + before + its.len() + 2) & !1;
        Self::rva(at)
    }
    fn function(&mut self, at: usize, its: &str) {
        let name = self.text(2, its);
        self.words(IN_FILE + at, &[name, 0])
    }
    unsafe fn of(made: &Made) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.bytes.fill(0);
        its.texts = TEXTS;
        let begins = &raw const all_begins;
        let within = |at: *const u8| at as usize - begins as usize;
        let len = within(&raw const all_ends);
        if len > LISTS {
            ExitProcess(102)
        }
        for nth in 0..len {
            its.bytes[IN_FILE + nth] = *begins.add(nth)
        }
        its.bytes[IN_FILE + within(&raw const its_letter)] = made.letter;
        let (when, what) = match made.plan {
            Nothing => (9, 0),
            No(when) => (when, 1),
            Fails(when) => (when, 2),
            Returns => (9, 1),
        };
        its.words(IN_FILE + within(&raw const its_plan), &[when, what]);
        let is_program = made.letter == b'p';
        // Each library wants another place, so nobody has to move.
        let base = 0x1_4000_0000 + u64::from(made.letter) * 0x10_0000;
        its.lists(made);
        its.exports(made, within(&raw const offers));
        its.tls(base, within(&raw const library_tls));
        let entry = if is_program {
            &raw const program_entry
        } else {
            &raw const library_entry
        };
        its.heads(made, base, Self::rva(within(entry)), is_program);
        its
    }
    fn lists(&mut self, made: &Made) {
        for (nth, name) in [
            "GetStdHandle",
            "WriteFile",
            "CreateThread",
            "WaitForSingleObject",
            "ExitProcess",
            "GetCurrentThreadId",
        ]
        .iter()
        .enumerate()
        {
            self.function(KERNEL_NAMES + 8 * nth, name)
        }
        // Until the program starts, both lists say the same.
        self.bytes
            .copy_within(IN_FILE + KERNEL_NAMES..IN_FILE + KERNEL_NAMES + 56, IN_FILE);
        let name = self.text(0, "kernel32.dll");
        self.words(
            IN_FILE + LISTS,
            &[Self::rva(KERNEL_NAMES), 0, 0, name, Self::rva(0)],
        );
        for (nth, (from, function)) in made.names.iter().enumerate() {
            let pair = PAIRS + 32 * nth;
            self.function(pair, function);
            self.bytes
                .copy_within(IN_FILE + pair..IN_FILE + pair + 8, IN_FILE + pair + 16);
            let name = self.text(0, from);
            self.words(
                IN_FILE + LISTS + 20 * (nth + 1),
                &[Self::rva(pair), 0, 0, name, Self::rva(pair + 16)],
            )
        }
    }
    fn exports(&mut self, made: &Made, offered: usize) {
        let name = self.text(0, made.name);
        let offer = self.text(0, OFFERS);
        let at = |more| Self::rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[Self::rva(offered), offer, 0])
    }
    /// Eight bytes of data for each thread, a number, and a list with one function. The words that are addresses are in the list of places too.
    fn tls(&mut self, base: u64, function: usize) {
        let va = |at: usize| base + u64::from(Self::rva(at));
        let words = [
            va(TLS + 64),
            va(TLS + 72),
            va(TLS + 72),
            va(TLS + 40),
            0,
            va(function),
            0,
        ];
        for (nth, its) in words.iter().enumerate() {
            self.put(IN_FILE + TLS + 8 * nth, &its.to_le_bytes())
        }
        self.words(IN_FILE + PLACES, &[IN_MEMORY as u32, 8 + 2 * 6]);
        for (nth, word) in [0, 1, 2, 3, 5].iter().enumerate() {
            let place = 0xa000 | (TLS + 8 * word) as u16;
            self.put(IN_FILE + PLACES + 8 + 2 * nth, &place.to_le_bytes())
        }
    }
    fn heads(&mut self, made: &Made, base: u64, entry: u32, is_program: bool) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        let machine: u16 = match made.damage {
            Damage::OtherMachine => 0xaa64,
            _ => 0x8664,
        };
        self.put(PE + 4, &machine.to_le_bytes());
        self.put(PE + 6, &1u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        let is_library = !is_program && !matches!(made.damage, Damage::NoLibrary);
        let kind = 0x22 | if is_library { 0x2000u16 } else { 0 };
        self.put(PE + 20, &0xf0u16.to_le_bytes());
        self.put(PE + 22, &kind.to_le_bytes());
        self.put(OPTIONAL, &0x20bu16.to_le_bytes());
        self.words(OPTIONAL + 4, &[LONG as u32, 0, 0, entry, IN_MEMORY as u32]);
        self.put(OPTIONAL + 24, &base.to_le_bytes());
        // Alignment, versions, and lengths.
        self.words(
            OPTIONAL + 32,
            &[0x1000, 0x200, 6, 0, 6, 0, 0x2000, IN_FILE as u32, 0],
        );
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.put(OPTIONAL + 72 + 8 * nth, &its.to_le_bytes())
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        let mut directory = |nth: usize, at: usize, len: usize| {
            self.words(DIRECTORIES + 8 * nth, &[Self::rva(at), len as u32])
        };
        directory(0, EXPORTS, 52);
        directory(1, LISTS, 20 * (made.names.len() + 2));
        directory(5, PLACES, 20);
        if made.tls == Tls::With {
            directory(9, TLS, 40)
        }
        const SECTION: usize = DIRECTORIES + 128;
        self.put(SECTION, b".all");
        let its = [LONG, IN_MEMORY, LONG, IN_FILE, 0, 0, 0].map(|its| its as u32);
        self.words(SECTION + 8, &its);
        // It has code, and can be run, read and written.
        self.words(SECTION + 36, &[0xe000_0020])
    }
}

/// Which question it is.
static mut QUESTION: u32 = 0;
/// A path of at most so many units, and a 0.
struct Path([u16; 400], usize);
impl Path {
    fn add(mut self, more: &str) -> Path {
        for byte in more.bytes() {
            self.0[self.1] = u16::from(byte);
            self.1 += 1;
        }
        self
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
    unsafe fn folder() -> Path {
        let mut its = Path([0; 400], 0);
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its.add("carrick_entry_points_")
            .number(GetCurrentProcessId())
    }
    /// Each question has a folder of its own. So a file that Windows doesn't let go in time is in nobody's way.
    unsafe fn question() -> Path {
        Path::folder().add("\\").number(QUESTION)
    }
    /// Eight digits, hexadecimal.
    fn number(self, its: u32) -> Path {
        (0..8).rev().fold(self, |path, nth| {
            let digit = (its >> (4 * nth) & 15) as usize;
            path.add(&"0123456789abcdef"[digit..=digit])
        })
    }
    unsafe fn of(name: &str) -> Path {
        Path::question().add("\\").add(name)
    }
}
#[inline(never)]
unsafe fn writes(made: &Made) {
    let file = File::of(made);
    let bytes = match made.damage {
        Damage::Empty => &[][..],
        Damage::Text => b"This is no library.\r\n",
        Damage::Cut => &file.bytes[..IN_FILE],
        Damage::None | Damage::OtherMachine | Damage::NoLibrary => &file.bytes[..],
    };
    let path = Path::of(made.name);
    let to = CreateFileW(
        path.at(),
        GENERIC_WRITE,
        0,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    if to == INVALID_HANDLE_VALUE {
        return say!("  no file, error {}", GetLastError());
    }
    let mut written = 0;
    WriteFile(
        to,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut written,
        null_mut(),
    );
    CloseHandle(to);
}
/// Whatever is written while this is there. No program here writes as much as the pipe holds, so none waits for a reader.
struct Pipe {
    from: HANDLE,
    to: HANDLE,
}
static mut HEARD: [u8; 8192] = [0; 8192];
impl Pipe {
    unsafe fn new() -> Pipe {
        let mut its = Pipe {
            from: null_mut(),
            to: null_mut(),
        };
        let goes_along = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 1,
        };
        if CreatePipe(&mut its.from, &mut its.to, &goes_along, 65536) == 0 {
            say!("  no pipe, error {}", GetLastError())
        }
        its
    }
    /// All of it. Whoever wrote has ended.
    unsafe fn read(self) -> &'static [Heard] {
        CloseHandle(self.to);
        let room = &mut *addr_of_mut!(HEARD);
        let mut len = 0;
        while len < room.len() {
            let mut more = 0;
            let left = (room.len() - len) as u32;
            let at = room.as_mut_ptr().add(len);
            if ReadFile(self.from, at, left, &mut more, null_mut()) == 0 || more == 0 {
                break;
            }
            len += more as usize
        }
        CloseHandle(self.from);
        if len % size_of::<Heard>() != 0 {
            say!("  not only whole lines")
        }
        core::slice::from_raw_parts(room.as_ptr().cast(), len / size_of::<Heard>())
    }
}
/// One line, as a file here writes it.
#[repr(C)]
struct Heard {
    letter: u8,
    _space: u8,
    /// `entry`, `tls`, or a word of the program's own.
    what: [u8; 5],
    _one_more: u8,
    reason: u8,
    third: [u8; 8],
    _and: u8,
    thread: [u8; 8],
    _end: [u8; 2],
}
/// Which thread it was. Windows has threads of its own in a program, and how many there are and how long is luck.
#[derive(Clone, Copy, PartialEq)]
enum Who {
    First,
    /// The one that the program makes.
    Its,
    Another,
}
impl Heard {
    fn thread(&self) -> u32 {
        self.thread.iter().fold(0, |its, &digit| {
            its << 4 | u32::from(if digit > b'9' { digit - 87 } else { digit - 48 })
        })
    }
    /// The first thread is there from the first line to the last, so nobody else can have its number.
    fn who(&self, first: u32, all: &[Heard]) -> Who {
        let its = self.thread();
        if its == first {
            return Who::First;
        }
        let is = |line: &Heard, what: &Heard| core::ptr::eq(line, what);
        let runs = all.iter().position(|line| line.what[0] == b'r');
        let me = all.iter().position(|line| is(line, self));
        let (Some(runs), Some(me)) = (runs, me) else {
            return Who::Another;
        };
        if all[runs].thread() != its {
            return Who::Another;
        }
        // Between this line and the one that says "it runs", nobody with this number may have come to an end or begun anew.
        let of_its = |line: &&Heard| line.thread() == its;
        let is_its = if me <= runs {
            let mut between = all[me..runs].iter().filter(of_its);
            between.all(|line| line.reason == b'2')
        } else {
            let mut between = all[runs + 1..=me].iter().filter(of_its);
            between.all(|line| line.reason != b'2')
        };
        if is_its {
            Who::Its
        } else {
            Who::Another
        }
    }
    fn is_the_programs(&self) -> bool {
        // `begin`, `runs` and `ends`, and neither `entry` nor `tls`.
        matches!(self.what[2], b'g' | b'n' | b'd')
    }
    unsafe fn say(&self, who: &str) {
        let text = |its| core::str::from_utf8_unchecked(its);
        if self.is_the_programs() {
            return say!("  the program: {}", text(&self.what));
        }
        let [letter, reason] = [self.letter, self.reason].map(char::from);
        let third = char::from(self.third[7]);
        say!(
            "  {} {} {} third {}{}",
            letter,
            text(&self.what),
            reason,
            third,
            who
        )
    }
}
/// How much of a program's lines is an answer.
#[derive(Clone, Copy)]
enum Tells {
    /// What its own two threads heard. The libraries hear of a new thread in one order today and in another tomorrow, so these lines are sorted by letter.
    All,
    /// Only the number that it ends with.
    Code,
    /// It lives until the last thread has gone, and that may be one of Windows'. So: that number, and what was heard of the end by whomever.
    TheEnd,
}
unsafe fn tells(first: u32, all: &[Heard]) {
    let mut has_begun = false;
    for line in all {
        let name = match line.who(first, all) {
            Who::First => ", the first thread",
            Who::Its => ", its thread",
            Who::Another => continue,
        };
        if line.reason != b'2' {
            line.say(name)
        } else if !has_begun {
            has_begun = true;
            let its = |line: &&Heard| line.reason == b'2' && line.who(first, all) != Who::Another;
            for letter in b'a'..=b'p' {
                for line in all.iter().filter(its).filter(|line| line.letter == letter) {
                    line.say(name)
                }
            }
        }
    }
}
/// How it ended, and what it wrote.
struct Ended {
    wait: u32,
    code: u32,
    first: u32,
    heard: &'static [Heard],
}
/// A program of ours, and its folder is this one's.
unsafe fn starts(wait: u32) -> Result<Ended, u32> {
    let path = Path::of(PROGRAM);
    let pipe = Pipe::new();
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdOutput = pipe.to;
    let mut child: PROCESS_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let started = CreateProcessW(
        path.at(),
        null_mut(),
        null(),
        null(),
        1,
        0,
        null(),
        null(),
        &how,
        &mut child,
    );
    if started == 0 {
        let error = GetLastError();
        pipe.read();
        return Err(error);
    }
    CloseHandle(child.hThread);
    let mut its = Ended {
        wait: WaitForSingleObject(child.hProcess, wait),
        code: BEFORE,
        first: child.dwThreadId,
        heard: &[],
    };
    GetExitCodeProcess(child.hProcess, &mut its.code);
    if its.wait != 0 {
        TerminateProcess(child.hProcess, 1);
        WaitForSingleObject(child.hProcess, TOO_LONG);
    }
    CloseHandle(child.hProcess);
    its.heard = pipe.read();
    Ok(its)
}
/// Makes all of them in a folder for this question.
unsafe fn makes(question: &str, all: &[Made]) {
    say!("{}", question);
    QUESTION += 1;
    CreateDirectoryW(Path::question().at(), null());
    for its in all {
        writes(its)
    }
}
unsafe fn takes_away(all: &[Made]) {
    for its in all {
        DeleteFileW(Path::of(its.name).at());
    }
    RemoveDirectoryW(Path::question().at());
}
unsafe fn runs(question: &str, all: &[Made]) {
    asks(question, Tells::All, all)
}
/// Makes all of them, runs the program, and takes them away.
#[inline(never)]
unsafe fn asks(question: &str, what: Tells, all: &[Made]) {
    makes(question, all);
    let wait = match what {
        Tells::TheEnd => AS_LONG_AS_IT_TAKES,
        Tells::All | Tells::Code => TOO_LONG,
    };
    match starts(wait) {
        Err(error) => say!("  it doesn't start, error {}", error),
        Ok(its) => {
            match what {
                Tells::All => tells(its.first, its.heard),
                Tells::Code => {}
                Tells::TheEnd => {
                    let is = |line: &&Heard| line.reason == b'0' && !line.is_the_programs();
                    for line in its.heard.iter().filter(is) {
                        line.say("")
                    }
                }
            }
            match (what, its.code) {
                (Tells::TheEnd, FIRST_RETURNS | WINDOWS_RETURNS) => say!(
                    "  a wait {:#x}, and it ends with the number of its last thread",
                    its.wait
                ),
                (_, code) => say!("  a wait {:#x}, and it ends with {:#x}", its.wait, code),
            }
        }
    }
    takes_away(all)
}
/// Who heard of one reason, one after the other: a small letter for an entry point, and a large one for a function in a `.tls` list.
type Order = [u8; 16];
/// Starts the same program often, and says for each reason but one in which order the program's own two threads told the libraries, if that is always the same.
#[inline(never)]
unsafe fn often(question: &str, all: &[Made]) {
    // Not `2`: see above.
    const REASONS: [u8; 3] = *b"130";
    makes(question, all);
    let mut before: [Option<Order>; 3] = [None; 3];
    let mut same = [true; 3];
    for _ in 0..OFTEN {
        let its = match starts(TOO_LONG) {
            Ok(its) if its.wait == 0 => its,
            _ => return say!("  one doesn't start or end"),
        };
        for (nth, reason) in REASONS.iter().enumerate() {
            let is = |line: &&Heard| {
                line.reason == *reason
                    && !line.is_the_programs()
                    && line.who(its.first, its.heard) != Who::Another
            };
            let mut order = [b' '; 16];
            for (to, line) in order.iter_mut().zip(its.heard.iter().filter(is)) {
                *to = match line.what[0] {
                    b't' => line.letter.to_ascii_uppercase(),
                    _ => line.letter,
                }
            }
            same[nth] &= *before[nth].get_or_insert(order) == order
        }
    }
    for (nth, reason) in REASONS.iter().enumerate() {
        let order = before[nth].unwrap_or([b'?'; 16]);
        let order = match same[nth] {
            true => core::str::from_utf8_unchecked(&order).trim_end(),
            false => "not always in one order",
        };
        say!("  reason {}: {}", char::from(*reason), order)
    }
    takes_away(all)
}
/// This program loads the first one itself, and lets it go again.
#[inline(never)]
unsafe fn loads(question: &str, all: &[Made]) {
    makes(question, all);
    let path = Path::of(all[0].name);
    let pipe = Pipe::new();
    let ours = GetStdHandle(STD_OUTPUT_HANDLE);
    SetStdHandle(STD_OUTPUT_HANDLE, pipe.to);
    SetLastError(BEFORE);
    let its = LoadLibraryExW(path.at(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
    let error = GetLastError();
    let is_there = !its.is_null();
    let mut goes = 0;
    let mut after = 0;
    if is_there {
        SetLastError(BEFORE);
        goes = FreeLibrary(its);
        after = GetLastError()
    }
    SetStdHandle(STD_OUTPUT_HANDLE, ours);
    tells(GetCurrentThreadId(), pipe.read());
    say!("  loaded {} error {}", is_there, error);
    if is_there {
        say!("  it goes {} error {}", goes, after)
    }
    takes_away(all)
}

const A: (&str, &str) = ("carrick_a.dll", OFFERS);
const B: (&str, &str) = ("carrick_b.dll", OFFERS);
const C: (&str, &str) = ("carrick_c.dll", OFFERS);
#[inline(never)]
unsafe fn orders() {
    let a = |names| library(A.0, b'a', names);
    let b = |names| library(B.0, b'b', names);
    let c = || library(C.0, b'c', &[]);
    runs(
        "two, and both name a third",
        &[program(&[A, B]), a(&[C]), b(&[C]), c()],
    );
    runs(
        "the same in the other order",
        &[program(&[B, A]), a(&[C]), b(&[C]), c()],
    );
    runs(
        "the program names the third itself",
        &[program(&[C, A, B]), a(&[C]), b(&[C]), c()],
    );
    runs(
        "one names the next",
        &[program(&[A]), a(&[B]), b(&[C]), c()],
    );
    runs("two name each other", &[program(&[A]), a(&[B]), b(&[A])]);
    runs(
        "the same, and the program names both",
        &[program(&[B, A]), a(&[B]), b(&[A])],
    );
    let returns = Made {
        plan: Returns,
        ..program(&[A, B])
    };
    asks(
        "the program returns",
        Tells::TheEnd,
        &[returns, a(&[]), b(&[])],
    );
    often(
        "forty times: two, and both name a third",
        &[program(&[A, B]), a(&[C]), b(&[C]), c()],
    );
    let tls = |its| Made {
        tls: Tls::With,
        ..its
    };
    often(
        "forty times: one names the next, and all have a .tls list",
        &[tls(program(&[A])), tls(a(&[B])), tls(b(&[C])), tls(c())],
    );
}
#[inline(never)]
unsafe fn with_data() {
    let tls = |its| Made {
        tls: Tls::With,
        ..its
    };
    let a = || library(A.0, b'a', &[]);
    let b = || library(B.0, b'b', &[]);
    runs("one with a .tls list", &[program(&[A]), tls(a())]);
    runs(
        "two, and only the second has one",
        &[program(&[A, B]), a(), tls(b())],
    );
    runs(
        "the program and both have one",
        &[tls(program(&[A, B])), tls(a()), tls(b())],
    );
}
#[inline(never)]
unsafe fn answers() {
    let a = |plan| Made {
        plan,
        ..library(A.0, b'a', &[])
    };
    let b = |plan| Made {
        plan,
        ..library(B.0, b'b', &[])
    };
    let p = || program(&[A, B]);
    runs("the first one says no", &[p(), a(No(1)), b(Nothing)]);
    runs("the second one says no", &[p(), a(Nothing), b(No(1))]);
    runs("one says no to a thread", &[p(), a(No(2)), b(Nothing)]);
    runs(
        "one says no to a thread's end",
        &[p(), a(No(3)), b(Nothing)],
    );
    runs("one says no to the end", &[p(), a(No(0)), b(No(0))]);
    runs(
        "the first one fails as it starts",
        &[p(), a(Fails(1)), b(Nothing)],
    );
    runs(
        "the second one fails as it starts",
        &[p(), a(Nothing), b(Fails(1))],
    );
    // Who hears of it first is luck, and the others hear nothing any more.
    asks(
        "one fails as a thread begins",
        Tells::Code,
        &[p(), a(Fails(2)), b(Nothing)],
    );
    runs("one fails at the end", &[p(), a(Nothing), b(Fails(0))]);
}
#[inline(never)]
unsafe fn files() {
    for name in [
        "version.dll",
        "kernel32.dll",
        "ucrtbase.dll",
        "vcruntime140.dll",
        "api-ms-win-crt-runtime-l1-1-0.dll",
        "api-ms-win-core-file-l1-1-0.dll",
    ] {
        let names = [(name, OFFERS)];
        say!("our own {}", name);
        runs(
            "  beside the program",
            &[program(&names), library(name, b'a', &[])],
        );
    }
    let a = || library(A.0, b'a', &[]);
    runs(
        "a name without its end",
        &[program(&[("carrick_a", OFFERS)]), a()],
    );
    let large = [("CARRICK_A.DLL", OFFERS), B];
    runs(
        "one by two names",
        &[program(&large), a(), library(B.0, b'b', &[A])],
    );
}
const DAMAGES: [(&str, Damage); 5] = [
    ("an empty file", Damage::Empty),
    ("a text", Damage::Text),
    ("only its heads", Damage::Cut),
    ("it's for another CPU", Damage::OtherMachine),
    ("it isn't marked as a library", Damage::NoLibrary),
];
#[inline(never)]
unsafe fn misses() {
    let a = || library(A.0, b'a', &[]);
    let wrong = (B.0, "nothing");
    runs("a library isn't there", &[program(&[A, B]), a()]);
    runs(
        "one that a library names isn't there",
        &[program(&[A]), library(A.0, b'a', &[B])],
    );
    let b = || library(B.0, b'b', &[]);
    runs("a function isn't there", &[program(&[A, wrong]), a(), b()]);
    runs(
        "one that a library names isn't there",
        &[program(&[A]), library(A.0, b'a', &[wrong]), b()],
    );
    for (question, damage) in DAMAGES {
        runs(question, &[program(&[A, B]), a(), Made { damage, ..b() }]);
    }
}
#[inline(never)]
unsafe fn loaded() {
    say!("LoadLibraryExW");
    let a = || library(A.0, b'a', &[]);
    let with = |names| library(A.0, b'a', names);
    let b = || library(B.0, b'b', &[]);
    loads("a good one", &[a()]);
    loads("with one that it names", &[with(&[B]), b()]);
    loads("one that it names isn't there", &[with(&[B])]);
    loads("a function isn't there", &[with(&[(B.0, "nothing")]), b()]);
    loads("it says no", &[Made { plan: No(1), ..a() }]);
    loads(
        "it fails",
        &[Made {
            plan: Fails(1),
            ..a()
        }],
    );
    for (question, damage) in DAMAGES {
        loads(question, &[Made { damage, ..a() }]);
    }
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can answer a window. New programs inherit this.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        CreateDirectoryW(Path::folder().at(), null());
        orders();
        with_data();
        answers();
        files();
        misses();
        loaded();
        RemoveDirectoryW(Path::folder().at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

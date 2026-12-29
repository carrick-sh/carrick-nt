//! Small programs and libraries that a program of ours makes itself on real Windows, so our tool still copies only one file. Each is written with the instructions below, and says
//! in lines of 28 bytes what it hears.
//!
//! `fails_inside.exe` is the first to use this file. `entry_points.exe` and `ends_inside.exe` have a copy of their own, because they stay as they were recorded.
//!
//! Citations:
//! - Microsoft Learn: PE Format
use core::arch::global_asm;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::ptr::{addr_of_mut, null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, CreateThread, ExitProcess, ExitThread, GetCurrentProcessId, GetCurrentThreadId,
    GetExitCodeProcess, ResumeThread, TerminateProcess, WaitForSingleObject, CREATE_SUSPENDED,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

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
    ($($text:tt)*) => {
        $crate::made_files::says(format_args!($($text)*))
    };
}
pub unsafe fn says(text: core::fmt::Arguments) {
    let mut line = Line {
        bytes: [0; 512],
        len: 0,
    };
    let _ = line.write_fmt(text);
    let _ = line.write_str("\r\n");
    let mut written = 0u32;
    WriteFile(
        GetStdHandle(STD_OUTPUT_HANDLE),
        line.bytes.as_ptr(),
        line.len as u32,
        &mut written,
        null_mut(),
    );
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// So long a program may take.
pub const TOO_LONG: u32 = 20_000;

global_asm!(
    ".globl all_begins",
    ".globl all_ends",
    ".globl its_letter",
    ".globl its_plan",
    ".globl library_entry",
    ".globl tls_function",
    ".globl program_entry",
    ".globl offers",
    ".balign 16",
    // Everything between the two names is copied into each file. It finds itself by its distance alone.
    "all_begins:",
    // Windows puts the addresses of eight functions here, and a 0 is behind them: GetStdHandle, WriteFile, CreateThread, WaitForSingleObject, ExitProcess, GetCurrentThreadId,
    // ExitThread, ResumeThread.
    ".zero 72",
    "its_letter: .quad 0",
    // Who fails: 1 its function, 2 its entry point. And at which reason.
    "its_plan: .long 0, 9",
    // The number of the program's first own thread. Windows' threads and the second one hear of themselves too, and nobody fails for those.
    "its_thread: .long 0",
    ".balign 8",
    // Each line has 28 bytes. The last eight before its end are the thread's number.
    "20: .ascii \"x entry 0 third 0 00000000\\r\\n\"",
    "21: .ascii \"x tls   0 third 0 00000000\\r\\n\"",
    "22: .ascii \"x begin 0 third 0 00000000\\r\\n\"",
    "23: .ascii \"x runs  0 third 0 00000000\\r\\n\"",
    "24: .ascii \"x ends  0 third 0 00000000\\r\\n\"",
    "25: .ascii \"x makes 0 third 0 00000000\\r\\n\"",
    ".balign 16",
    // Writes one line: its text at rax, the reason in edx, the third argument in r8, and a thread's number in r9d, or 0 for this one.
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
    "mov eax, r9d",
    "test eax, eax",
    "jnz 34f",
    "call qword ptr [rip + all_begins + 40]",
    "34: mov ecx, 7",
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
    "tls_function:",
    "push rbx",
    "push rsi",
    "sub rsp, 0x28",
    "mov ebx, edx",
    "mov esi, 1",
    "lea rax, [rip + 21b]",
    "jmp 41f",
    "library_entry:",
    "push rbx",
    "push rsi",
    "sub rsp, 0x28",
    "mov ebx, edx",
    "mov esi, 2",
    "lea rax, [rip + 20b]",
    "41: xor r9d, r9d",
    "call 31b",
    "cmp esi, dword ptr [rip + its_plan]",
    "jne 44f",
    "cmp ebx, dword ptr [rip + its_plan + 4]",
    "jne 44f",
    "cmp ebx, 2",
    "jb 43f",
    "call qword ptr [rip + all_begins + 40]",
    "cmp eax, dword ptr [rip + its_thread]",
    "jne 44f",
    // It does so once, and keeps nothing on the stack then, so nobody needs unwind data for it. No program has anything in its first 64 KiB: "null-pointer
    // assignments" (`VirtualAlloc`).
    "43: mov dword ptr [rip + its_plan], 0",
    "add rsp, 0x28",
    "pop rsi",
    "pop rbx",
    "mov ecx, 0x1000",
    "mov eax, [rcx]",
    "ret",
    "44: mov eax, 1",
    "add rsp, 0x28",
    "pop rsi",
    "pop rbx",
    "ret",
    // What the program's own threads run.
    "40:",
    "sub rsp, 0x28",
    "lea rax, [rip + 23b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call 31b",
    "mov eax, 9",
    "add rsp, 0x28",
    "ret",
    "program_entry:",
    "push rbx",
    "push rsi",
    "sub rsp, 0x48",
    "lea rax, [rip + 22b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call 31b",
    // Two threads, one after the other.
    "mov esi, 2",
    "5: xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 40b]",
    "xor r9d, r9d",
    // "CREATE_SUSPENDED", so its number is known before anybody hears of it.
    "mov qword ptr [rsp + 0x20], 4",
    "lea rax, [rsp + 0x30]",
    "mov [rsp + 0x28], rax",
    "call qword ptr [rip + all_begins + 16]",
    "mov rbx, rax",
    "lea rax, [rip + 25b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "mov r9d, [rsp + 0x30]",
    "call 31b",
    // Both libraries know the first one. Their functions are the first ones behind their names: `PAIRS + 16`, and 32 bytes more for the second.
    "cmp esi, 2",
    "jne 6f",
    "mov ecx, [rsp + 0x30]",
    "call qword ptr [rip + all_begins + 0x4f0]",
    "mov ecx, [rsp + 0x30]",
    "call qword ptr [rip + all_begins + 0x510]",
    "6: mov rcx, rbx",
    "call qword ptr [rip + all_begins + 56]",
    "mov rcx, rbx",
    "mov edx, 5000",
    "call qword ptr [rip + all_begins + 24]",
    // Whether the wait was over in time stands where a function has its third argument.
    "mov r8d, eax",
    "lea rax, [rip + 24b]",
    "xor edx, edx",
    "xor r9d, r9d",
    "call 31b",
    "dec esi",
    "jnz 5b",
    "mov ecx, 7",
    "call qword ptr [rip + all_begins + 32]",
    "add rsp, 0x48",
    "pop rsi",
    "pop rbx",
    "ret",
    // The one function that a library offers: it's told a thread's number.
    "offers:",
    "mov dword ptr [rip + its_thread], ecx",
    "ret",
    "all_ends:",
);
extern "C" {
    static all_begins: u8;
    static all_ends: u8;
    static its_letter: u8;
    static its_plan: u8;
    static library_entry: u8;
    static tls_function: u8;
    static program_entry: u8;
    static offers: u8;
}

/// Who fails.
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Whose {
    Function = 1,
    EntryPoint,
}
/// What a file does beside writing its lines.
#[derive(Clone, Copy)]
pub enum Plan {
    Nothing,
    /// It reads where nothing is when it hears of this reason. For a thread's beginning and end it does so with the program's first own thread.
    Fails(u32, Whose),
}
/// A library, or the program, which has the letter `p`.
pub struct Made<'a> {
    pub name: &'a str,
    pub letter: u8,
    /// Which libraries it names, and one function of each.
    pub names: &'a [(&'a str, &'a str)],
    pub plan: Plan,
    pub has_list: bool,
}
pub const PROGRAM: &str = "p.exe";
pub const OFFERS: &str = "says";

/// Where the one section begins, in the file and in memory.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0xa00;
// What lies where in the section. The instructions come first.
const LISTS: usize = 0x400;
const KERNEL_NAMES: usize = 0x480;
const PAIRS: usize = 0x4e0;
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
        let plan = match made.plan {
            Plan::Nothing => [0, 9],
            Plan::Fails(reason, whose) => [whose as u32, reason],
        };
        its.words(IN_FILE + within(&raw const its_plan), &plan);
        let is_program = made.letter == b'p';
        // Each library wants another place, so nobody has to move.
        let base = 0x1_4000_0000 + u64::from(made.letter) * 0x10_0000;
        its.lists(made);
        its.exports(made, within(&raw const offers));
        its.tls(base, within(&raw const tls_function));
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
            "ExitThread",
            "ResumeThread",
        ]
        .iter()
        .enumerate()
        {
            self.function(KERNEL_NAMES + 8 * nth, name)
        }
        // Until the program starts, both lists say the same.
        self.bytes
            .copy_within(IN_FILE + KERNEL_NAMES..IN_FILE + KERNEL_NAMES + 72, IN_FILE);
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
        let machine = 0x8664u16;
        self.put(PE + 4, &machine.to_le_bytes());
        self.put(PE + 6, &1u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        let kind = 0x22 | if is_program { 0 } else { 0x2000u16 };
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
        if made.has_list {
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
pub struct Path([u16; 400], usize);
impl Path {
    fn add(mut self, more: &str) -> Path {
        for byte in more.bytes() {
            self.0[self.1] = u16::from(byte);
            self.1 += 1;
        }
        self
    }
    pub fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
    pub unsafe fn folder() -> Path {
        let mut its = Path([0; 400], 0);
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its.add("carrick_files_").number(GetCurrentProcessId())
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
        file.bytes.as_ptr(),
        file.bytes.len() as u32,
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
pub struct Heard {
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
impl Heard {
    fn thread(&self) -> u32 {
        self.thread.iter().fold(0, |its, &digit| {
            its << 4 | u32::from(if digit > b'9' { digit - 87 } else { digit - 48 })
        })
    }
    fn is(&self, word: &[u8; 5]) -> bool {
        self.what == *word
    }
    unsafe fn say(&self, who: &str) {
        let text = |its| core::str::from_utf8_unchecked(its);
        if self.is(b"ends ") {
            let is_over = self.third[7] == b'0';
            return say!("  the program: ends, and its thread is over: {is_over}");
        }
        if self.is(b"begin") || self.is(b"runs ") {
            return say!("  the program: {}", text(&self.what));
        }
        let [letter, reason, third] = [self.letter, self.reason, self.third[7]].map(char::from);
        say!(
            "  {letter} {} {reason} third {third}{who}",
            text(&self.what)
        )
    }
}
/// What its own three threads wrote, and who heard of the end in another one. Windows has threads of its own in a program, and nothing else of those counts.
///
/// The program keeps its threads' handles, so nobody else gets such a number after the line that says it. Windows has no fixed order in which several files hear that a
/// thread begins, so those lines come by letter.
pub unsafe fn tells(its: &Ended) {
    let mut own = [None; 2];
    let mut made = 0;
    for line in its.heard {
        let thread = line.thread();
        let who = if thread == its.first {
            ", the first thread"
        } else if own[0] == Some(thread) {
            ", its thread"
        } else if own[1] == Some(thread) {
            ", its second one"
        } else {
            ", another thread"
        };
        if line.is(b"makes") {
            own[made.min(1)] = Some(thread);
            made += 1
        } else if line.reason == b'2' {
            let same = |its: &&Heard| its.reason == b'2' && its.thread() == thread;
            let first = its.heard.iter().find(same);
            if own.contains(&Some(thread)) && first.is_some_and(|its| core::ptr::eq(its, line)) {
                for letter in [b'a', b'b', b'p'] {
                    for its in its.heard.iter().filter(same) {
                        if its.letter == letter {
                            its.say(who)
                        }
                    }
                }
            }
        } else if who != ", another thread" || line.reason == b'0' {
            line.say(who)
        }
    }
}
/// How it ended, and what it wrote.
pub struct Ended {
    pub wait: u32,
    pub code: u32,
    pub first: u32,
    pub heard: &'static [Heard],
}
/// A program of ours, and its folder is this one's.
pub unsafe fn starts(wait: u32) -> Result<Ended, u32> {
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
pub unsafe fn makes(question: &str, all: &[Made]) {
    say!("{}", question);
    QUESTION += 1;
    CreateDirectoryW(Path::question().at(), null());
    for its in all {
        writes(its)
    }
}
pub unsafe fn takes_away(all: &[Made]) {
    for its in all {
        DeleteFileW(Path::of(its.name).at());
    }
    RemoveDirectoryW(Path::question().at());
}

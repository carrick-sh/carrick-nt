//! Clean-room x86_64 Windows console fixture asking what follows if somebody ends a thread or the program from inside a function that hears of either, before all
//! others have heard, and who hears that a program ends if it only returns.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: every program with a library that has an entry point. `docs/design/libraries-from-files.md`, "One thread at a time", has a lock for these functions, and
//! somebody has to know who is the last thread and who has heard of the start.
//!
//! **It makes small programs and libraries,** as `entry_points.exe` does, starts them, and takes them away again. The code that makes the files is that
//! program's. In each question the program has a function in a `.tls` list, and so have the libraries unless it says otherwise. They hear in this order: a library's function, its
//! entry point, and the program's function last.
//!
//! - The program returns from its entry point, and has no other thread.
//! - Somebody calls `ExitProcess(6)` as the program starts, and the others behind it haven't heard of the start yet.
//! - Somebody calls `ExitThread(4)` as a thread begins or ends. Only one library is there, because several hear in no fixed order that a thread begins. A program that
//!   doesn't end within 10 seconds is ended, and its number is 259 then.
//!
//! **Each word is a part of it,** so a run is short: `returns`, `begins` and `ends` for a thread's beginning and end, and without a word the program's start. A thread that ends below a frame of
//! its own is in `ends_below.exe`.
//!
//! **Which thread is the last isn't left to luck.** In 14 of 20 runs of a first version, something else than the program's own thread was still there as it returned. The program lived more than
//! two minutes longer then, and its own `.tls` function heard of the end. In the other six it didn't. We think that this was a thread of Windows' own. So a program that hasn't ended after
//! three seconds is ended and started again, and only one whose own first thread told of the end is written down.
#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RtlUnwindEx, SetErrorMode, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess,
    GetCurrentProcessId, GetCurrentThreadId, GetExitCodeProcess, GetExitCodeThread, ResumeThread,
    SetEvent, Sleep, TerminateProcess, WaitForMultipleObjects, WaitForSingleObject,
    CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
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
/// So long a program may take.
const TOO_LONG: u32 = 10_000;
/// So long a program may take that only returns, and how often it's started again.
const RETURNS_IN: u32 = 3_000;
const TRIES: u32 = 40;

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
    // Who does something: 1 its function, 2 its entry point. At which reason, and what: 1 ends the program, 2 ends the thread. For a program's entry point: 3 returns at once.
    "its_plan: .long 0, 9, 0",
    // The number of the program's own thread. Windows' threads hear of themselves too, and nobody does anything for those.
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
    // It does so once. A function that hears of its own end isn't asked to end once more.
    "43: mov dword ptr [rip + its_plan], 0",
    "cmp dword ptr [rip + its_plan + 8], 1",
    "jne 42f",
    "mov ecx, 6",
    "call qword ptr [rip + all_begins + 32]",
    "42: mov ecx, 4",
    "call qword ptr [rip + all_begins + 48]",
    "44: mov eax, 1",
    "add rsp, 0x28",
    "pop rsi",
    "pop rbx",
    "ret",
    // The program's own thread.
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
    "sub rsp, 0x40",
    "lea rax, [rip + 22b]",
    "xor edx, edx",
    "xor r8d, r8d",
    "xor r9d, r9d",
    "call 31b",
    "cmp dword ptr [rip + its_plan + 8], 3",
    "je 5f",
    "xor ecx, ecx",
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
    // The first library and this file know which thread it is. That library's function is the first one behind its names: `PAIRS + 16`.
    "mov ecx, [rsp + 0x30]",
    "mov dword ptr [rip + its_thread], ecx",
    "call qword ptr [rip + all_begins + 0x4f0]",
    "mov rcx, rbx",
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
    "mov ecx, 7",
    "call qword ptr [rip + all_begins + 32]",
    "5: mov eax, 8",
    "add rsp, 0x40",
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

/// Who does something.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Whose {
    Function = 1,
    EntryPoint,
}
use Whose::*;
#[derive(Clone, Copy)]
#[repr(u32)]
enum Ends {
    TheProgram = 1,
    TheThread,
}
use Ends::*;
/// What a file does beside writing its lines.
#[derive(Clone, Copy)]
enum Plan {
    Nothing,
    /// When it hears of this reason.
    When(u32, Whose, Ends),
    /// A program returns from its entry point at once.
    Returns,
}
use Plan::*;
/// A library, or the program, which has the letter `p`.
struct Made<'a> {
    name: &'a str,
    letter: u8,
    /// Which libraries it names, and one function of each.
    names: &'a [(&'a str, &'a str)],
    plan: Plan,
    has_list: bool,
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
            Nothing => [0, 9, 0],
            When(reason, whose, what) => [whose as u32, reason, what as u32],
            Returns => [0, 9, 3],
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
        its.add("carrick_ends_inside_")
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
/// What its own two threads wrote, and who heard of the end in another one. Windows has threads of its own in a program, and nothing else of those counts.
///
/// The program keeps its thread's handle, so nobody else gets that one's number after the line that says it. A line before that is somebody else's.
unsafe fn tells(first: u32, all: &[Heard]) {
    let mut its = None;
    for line in all {
        let thread = line.thread();
        if line.is(b"makes") {
            its = Some(thread)
        } else if thread == first {
            line.say(", the first thread")
        } else if Some(thread) == its {
            line.say(", its thread")
        } else if line.reason == b'0' {
            line.say(", another thread")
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
/// Starts it until its own first thread is the last one, and tells of the end.
unsafe fn returns_alone() -> Result<Ended, u32> {
    for _ in 0..TRIES {
        let its = starts(RETURNS_IN)?;
        let mut ends = (its.heard.iter()).filter(|line| line.reason == b'0' && !line.is(b"begin"));
        if its.wait == 0 && ends.all(|line| line.thread() == its.first) {
            return Ok(its);
        }
    }
    say!("  its own thread is never the last");
    starts(RETURNS_IN)
}
#[inline(never)]
unsafe fn asks(question: &str, all: &[Made]) {
    makes(question, all);
    let its = if matches!(all[0].plan, Returns) {
        returns_alone()
    } else {
        starts(TOO_LONG)
    };
    match its {
        Err(error) => say!("  it doesn't start, error {error}"),
        Ok(its) => {
            tells(its.first, its.heard);
            say!("  a wait {:#x}, and it ends with {}", its.wait, its.code)
        }
    }
    takes_away(all)
}

const A: (&str, &str) = ("carrick_a.dll", OFFERS);
const B: (&str, &str) = ("carrick_b.dll", OFFERS);
const fn program<'a>(names: &'a [(&'a str, &'a str)], plan: Plan) -> Made<'a> {
    Made {
        name: PROGRAM,
        letter: b'p',
        names,
        plan,
        has_list: true,
    }
}
const fn a<'a>(plan: Plan) -> Made<'a> {
    Made {
        name: A.0,
        letter: b'a',
        names: &[],
        plan,
        has_list: true,
    }
}
const fn b<'a>(plan: Plan) -> Made<'a> {
    Made {
        name: B.0,
        letter: b'b',
        ..a(plan)
    }
}
const BEGINS: u32 = 1;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;
#[inline(never)]
unsafe fn returns() {
    let entry = Made {
        has_list: false,
        ..a(Nothing)
    };
    asks(
        "the program returns, and its library has only an entry point",
        &[program(&[A], Returns), entry],
    );
    asks(
        "the program returns, and its library has a list too",
        &[program(&[A], Returns), a(Nothing)],
    );
}
#[inline(never)]
unsafe fn at_the_start() {
    let p = |plan| program(&[A, B], plan);
    let ends = |whose| When(BEGINS, whose, TheProgram);
    asks(
        "the first library's function ends the program as it starts",
        &[p(Nothing), a(ends(Function)), b(Nothing)],
    );
    asks(
        "the first library's entry point",
        &[p(Nothing), a(ends(EntryPoint)), b(Nothing)],
    );
    asks(
        "the second library's function",
        &[p(Nothing), a(Nothing), b(ends(Function))],
    );
    asks(
        "the second library's entry point",
        &[p(Nothing), a(Nothing), b(ends(EntryPoint))],
    );
    asks(
        "the program's own function",
        &[p(ends(Function)), a(Nothing), b(Nothing)],
    );
}
#[inline(never)]
unsafe fn as_a_thread_begins() {
    let p = |plan| program(&[A], plan);
    let ends = |whose| When(THREAD_BEGINS, whose, TheThread);
    asks(
        "the library's function ends a thread as it begins",
        &[p(Nothing), a(ends(Function))],
    );
    asks(
        "the library's entry point",
        &[p(Nothing), a(ends(EntryPoint))],
    );
    asks(
        "the program's own function",
        &[p(ends(Function)), a(Nothing)],
    );
}
#[inline(never)]
unsafe fn as_a_thread_ends() {
    let p = |plan| program(&[A], plan);
    let ends = |whose| When(THREAD_ENDS, whose, TheThread);
    asks(
        "the library's function ends a thread as it ends",
        &[p(Nothing), a(ends(Function))],
    );
    asks(
        "the library's entry point",
        &[p(Nothing), a(ends(EntryPoint))],
    );
    asks(
        "the program's own function",
        &[p(ends(Function)), a(Nothing)],
    );
}

/// The first letter of the program's word, or 0.
unsafe fn word() -> u16 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return *line.add(at + 1);
        }
        at += 1
    }
    0
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can answer a window. New programs inherit this.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        CreateDirectoryW(Path::folder().at(), null());
        match word() {
            RETURNS => returns(),
            THREAD => as_a_thread_begins(),
            LEAVES => as_a_thread_ends(),
            _ => at_the_start(),
        }
        RemoveDirectoryW(Path::folder().at());
        ExitProcess(0)
    }
}
/// `returns`, `begins` and `ends`.
const RETURNS: u16 = b'r' as u16;
const THREAD: u16 = b'b' as u16;
const LEAVES: u16 = b'e' as u16;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

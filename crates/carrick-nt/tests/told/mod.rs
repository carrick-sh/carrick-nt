//! The small programs and libraries of `entry_points.exe`, which that program makes itself on real Windows. It can't run here before a program can start another
//! one, so a test makes the same files and starts them. What they write is the same, byte for byte.
//!
//! `ends_inside.exe` and `fails_inside.exe` make their files in the same way, with other instructions ([`Code`]).
//!
//! The instructions are those of the program's source (`fixtures/entry_points/src/main.rs`), and so is where each thing lies in a file.
#![allow(dead_code, reason = "each file with tests uses some of it")]
mod ends;
mod fails;
use carrick_wire::bytes_of;
use core::arch::global_asm;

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
unsafe extern "C" {
    static all_begins: u8;
    static all_ends: u8;
    static its_letter: u8;
    static its_plan: u8;
    static library_entry: u8;
    static library_tls: u8;
    static program_entry: u8;
    static offers: u8;
}
/// How far these places are behind the first instruction.
struct Places {
    begins: *const u8,
    len: usize,
    letter: usize,
    plan: usize,
    library: usize,
    tls: usize,
    program: usize,
    offers: usize,
}
fn places() -> Places {
    let begins = &raw const all_begins;
    let within = |at: *const u8| at.addr() - begins.addr();
    Places {
        begins,
        len: within(&raw const all_ends),
        letter: within(&raw const its_letter),
        plan: within(&raw const its_plan),
        library: within(&raw const library_entry),
        tls: within(&raw const library_tls),
        program: within(&raw const program_entry),
        offers: within(&raw const offers),
    }
}

/// What a file does beside writing its lines.
#[derive(Clone, Copy)]
pub enum Plan {
    Nothing,
    /// It says no when it hears of this reason.
    No(u32),
    /// It reads where nothing is.
    Fails(u32),
    /// A program returns from its entry point, and doesn't call `ExitProcess`.
    Returns,
    /// Somebody ends something when this reason is heard. Only [`Code::EndsInside`] has that.
    When(u32, Whose, Ends),
    /// Somebody reads where nothing is when this reason is heard for the first time. Only [`Code::FailsInside`] has that.
    FailsOnce(u32, Whose),
}
/// Who does something.
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Whose {
    Function = 1,
    EntryPoint,
}
#[derive(Clone, Copy)]
#[repr(u32)]
pub enum Ends {
    TheProgram = 1,
    TheThread,
}
/// Which program makes such a file.
#[derive(Clone, Copy, PartialEq)]
pub enum Code {
    EntryPoints,
    EndsInside,
    FailsInside,
}
/// Which part of a good file is there.
#[derive(Clone, Copy, PartialEq)]
pub enum Damage {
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
#[derive(Clone)]
pub struct Made {
    pub code: Code,
    pub name: String,
    pub letter: char,
    /// Which libraries it names, and one function of each.
    pub names: Vec<(String, &'static str)>,
    pub plan: Plan,
    pub has_tls: bool,
    pub damage: Damage,
}
pub const PROGRAM: &str = "p.exe";
pub const OFFERS: &str = "says";

// Where the one section begins, in the file and in memory, and how long it is. The file has room for four functions more than that of the program.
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
struct File {
    bytes: Vec<u8>,
    texts: usize,
}
fn rva(at: usize) -> u32 {
    (IN_MEMORY + at) as u32
}
impl File {
    fn put(&mut self, at: usize, its: &[u8]) {
        self.bytes[at..at + its.len()].copy_from_slice(its)
    }
    fn words(&mut self, at: usize, all: &[u32]) {
        for (nth, its) in all.iter().enumerate() {
            self.put(at + 4 * nth, bytes_of(its))
        }
    }
    /// A name with a 0 behind it. Before the name of a function there are two bytes that say where to look first.
    fn text(&mut self, before: usize, its: &str) -> u32 {
        let at = self.texts;
        self.put(IN_FILE + at + before, its.as_bytes());
        self.texts = (at + before + its.len() + 2) & !1;
        rva(at)
    }
    fn function(&mut self, at: usize, its: &str) {
        let name = self.text(2, its);
        self.words(IN_FILE + at, &[name, 0])
    }
    fn lists(&mut self, made: &Made) {
        let functions = match made.code {
            Code::EntryPoints => 6,
            Code::EndsInside | Code::FailsInside => 8,
        };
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
        .take(functions)
        {
            self.function(KERNEL_NAMES + 8 * nth, name)
        }
        // Until the program starts, both lists say the same.
        let list = IN_FILE + KERNEL_NAMES;
        self.bytes.copy_within(list..list + 8 * functions, IN_FILE);
        let name = self.text(0, "kernel32.dll");
        self.words(IN_FILE + LISTS, &[rva(KERNEL_NAMES), 0, 0, name, rva(0)]);
        for (nth, (from, function)) in made.names.iter().enumerate() {
            let pair = PAIRS + 32 * nth;
            self.function(pair, function);
            self.bytes
                .copy_within(IN_FILE + pair..IN_FILE + pair + 8, IN_FILE + pair + 16);
            let name = self.text(0, from);
            self.words(
                IN_FILE + LISTS + 20 * (nth + 1),
                &[rva(pair), 0, 0, name, rva(pair + 16)],
            )
        }
    }
    fn exports(&mut self, made: &Made, offered: usize) {
        let name = self.text(0, &made.name);
        let offer = self.text(0, OFFERS);
        let at = |more| rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[rva(offered), offer, 0])
    }
    /// Eight bytes of data for each thread, a number, and a list with one function. The words that are addresses are in the list of places too.
    fn tls(&mut self, base: u64, function: usize) {
        let va = |at: usize| base + u64::from(rva(at));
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
            self.put(IN_FILE + TLS + 8 * nth, bytes_of(its))
        }
        self.words(IN_FILE + PLACES, &[IN_MEMORY as u32, 8 + 2 * 6]);
        for (nth, word) in [0, 1, 2, 3, 5].iter().enumerate() {
            let place = 0xa000 | (TLS + 8 * word) as u16;
            self.put(IN_FILE + PLACES + 8 + 2 * nth, bytes_of(&place))
        }
    }
    fn heads(&mut self, made: &Made, base: u64, entry: u32) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        let is_other = made.damage == Damage::OtherMachine;
        let machine: u16 = if is_other { 0xaa64 } else { 0x8664 };
        self.put(PE + 4, bytes_of(&[machine, 1]));
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        let is_library = made.letter != 'p' && made.damage != Damage::NoLibrary;
        let kind = 0x22 | if is_library { 0x2000u16 } else { 0 };
        self.put(PE + 20, bytes_of(&[0xf0u16, kind]));
        self.put(OPTIONAL, bytes_of(&0x20bu16));
        self.words(OPTIONAL + 4, &[LONG as u32, 0, 0, entry, IN_MEMORY as u32]);
        self.put(OPTIONAL + 24, bytes_of(&base));
        // Alignment, versions, and lengths.
        self.words(
            OPTIONAL + 32,
            &[0x1000, 0x200, 6, 0, 6, 0, 0x2000, IN_FILE as u32, 0],
        );
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.put(OPTIONAL + 72 + 8 * nth, bytes_of(its))
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        let mut directory = |nth: usize, at: usize, len: usize| {
            self.words(DIRECTORIES + 8 * nth, &[rva(at), len as u32])
        };
        directory(0, EXPORTS, 52);
        directory(1, LISTS, 20 * (made.names.len() + 2));
        directory(5, PLACES, 20);
        if made.has_tls {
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
impl Made {
    pub fn file(&self) -> Vec<u8> {
        let its = match self.code {
            Code::EntryPoints => places(),
            Code::EndsInside => ends::places(),
            Code::FailsInside => fails::places(),
        };
        let mut file = File {
            bytes: vec![0; IN_FILE + LONG],
            texts: TEXTS,
        };
        assert!(its.len <= LISTS, "the instructions lie in the lists");
        // SAFETY: they lie between the two names, and nobody writes there.
        #[expect(clippy::disallowed_methods, reason = "it is a place and a length")]
        let all = unsafe { core::slice::from_raw_parts(its.begins, its.len) };
        file.put(IN_FILE, all);
        file.put(IN_FILE + its.letter, &[self.letter as u8]);
        let plan: &[u32] = match (self.code, self.plan) {
            (Code::EntryPoints, Plan::Nothing) => &[9, 0],
            (Code::EntryPoints, Plan::No(when)) => &[when, 1],
            (Code::EntryPoints, Plan::Fails(when)) => &[when, 2],
            (Code::EntryPoints, Plan::Returns) => &[9, 1],
            (Code::EndsInside, Plan::Nothing) => &[0, 9, 0],
            (Code::EndsInside, Plan::Returns) => &[0, 9, 3],
            (Code::EndsInside, Plan::When(when, whose, what)) => &[whose as u32, when, what as u32],
            (Code::FailsInside, Plan::Nothing) => &[0, 9],
            (Code::FailsInside, Plan::FailsOnce(when, whose)) => &[whose as u32, when],
            (Code::EntryPoints, Plan::When(..) | Plan::FailsOnce(..))
            | (Code::EndsInside, Plan::No(_) | Plan::Fails(_) | Plan::FailsOnce(..))
            | (Code::FailsInside, Plan::No(_) | Plan::Fails(_) | Plan::Returns | Plan::When(..)) => {
                panic!("these instructions have no such plan")
            }
        };
        file.words(IN_FILE + its.plan, plan);
        let base = 0x1_4000_0000 + u64::from(self.letter) * 0x10_0000;
        file.lists(self);
        file.exports(self, its.offers);
        file.tls(base, its.tls);
        let entry = if self.letter == 'p' {
            its.program
        } else {
            its.library
        };
        file.heads(self, base, rva(entry));
        match self.damage {
            Damage::Empty => file.bytes.clear(),
            Damage::Text => file.bytes = b"This is no library.\r\n".to_vec(),
            Damage::Cut => file.bytes.truncate(IN_FILE),
            Damage::None | Damage::OtherMachine | Damage::NoLibrary => {}
        }
        file.bytes
    }
}

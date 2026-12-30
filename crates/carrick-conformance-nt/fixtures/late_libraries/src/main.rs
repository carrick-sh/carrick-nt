//! Clean-room x86_64 Windows console fixture asking about libraries that a program loads while it runs: how they are counted, who hears of their start and of their
//! end, what others see while a library's `DllMain` still runs, what follows if one says no, and what happens to all that if the program ends meanwhile.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Node. It loads addons with `LoadLibraryExW` and `LOAD_WITH_ALTERED_SEARCH_PATH`, as libuv does in `uv_dlopen` (`src/win/dl.c`, MIT licence). An addon is
//! an ordinary library with a `.tls` list, and has libraries of its own.
//!
//! **It makes each library itself,** byte by byte as "PE Format" on Microsoft Learn says, in a folder of its own below the one for temporary files, and takes them away
//! again. So there is only one file to copy. A library has a few instructions, and they call a function of this program with the library's letter. That function notes who
//! was called, and does what the question wants: say no, wait, or make a thread.
//!
//! **It says only what its own threads heard, and those have names here.** Windows has threads of its own in a program, and libraries hear of these too. All threads with a
//! name keep their handles until the end, so nobody else gets such a number.
//!
//! It writes what one thread heard, in its order, and then what the next one heard. Between two threads there is no order that always holds.
//!
//! **While a `DllMain` runs, it runs until this program lets it go on.** Each call that is asked meanwhile has a thread of its own. One that isn't back after two seconds
//! counts as waiting, and then it has to come back once `DllMain` goes on. Nothing else here depends on time.
//!
//! **Where two threads go on from the same moment, no line says who was first.** So a thread that has loaded something stays until everybody else is done. If `DllMain` says no,
//! only the time counts at which `GetModuleHandle` and `GetProcAddress` come back. In 20 runs of an earlier version the second one sometimes still found its function and sometimes
//! didn't.
//!
//! **For the program's end it starts itself again,** three times, with a number behind its name. There each line is written at the moment in which a library hears of it.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetHandleInformation, SetLastError, GENERIC_WRITE,
    HANDLE, HANDLE_FLAG_INHERIT, HMODULE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Networking::WinSock::WSAGetLastError;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, RemoveDirectoryW, WriteFile,
    CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress, LoadLibraryExW,
    LoadLibraryW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcessId,
    GetCurrentThreadId, GetExitCodeProcess, ResetEvent, ResumeThread, SetEvent,
    WaitForSingleObject, CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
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
#[inline(never)]
unsafe fn says(text: core::fmt::Arguments) {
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
macro_rules! say {
    ($($text:tt)*) => { says(format_args!($($text)*)) };
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Whoever isn't back by then waits.
const A_WHILE: u32 = 2_000;
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;

/// What Windows says to a library.
const GOES: u32 = 0;
const STARTS: u32 = 1;
const THREAD_BEGINS: u32 = 2;

// What the libraries hear, and what they do then.

/// The function in its `.tls` list was called, and not its entry point.
const IN_LIST: u32 = 0x100;
/// What a library does when it hears that it starts.
const NOTHING: u32 = 0;
const SAYS_NO: u32 = 1;
/// It waits until somebody lets it go on.
const STAYS: u32 = 2;
const STAYS_AND_SAYS_NO: u32 = 3;
const MAKES_A_THREAD: u32 = 4;
/// It says that it's there, waits, and nobody lets it go on.
const STAYS_ALONE: u32 = 5;
const STAYS_ALONE_AND_SAYS_NO: u32 = 6;
static PLANS: [AtomicU32; 26] = [const { AtomicU32::new(NOTHING) }; 26];
fn plan(letter: u32) -> &'static AtomicU32 {
    &PLANS[(letter as usize & 0xff).wrapping_sub(97) % 26]
}
/// The library that `DllMain` runs for, or that ran last.
static ITS_HANDLE: AtomicUsize = AtomicUsize::new(0);
/// Each line is written at once. Only for the program's end.
static AT_ONCE: AtomicBool = AtomicBool::new(false);
/// Two words: the letter, the reason and whether the third argument is something; and the thread.
static HEARD: [[AtomicU32; 2]; 128] = [const { [const { AtomicU32::new(0) }; 2] }; 128];
static LINES: AtomicUsize = AtomicUsize::new(0);
static mut INSIDE: HANDLE = null_mut();
static mut GOES_ON: HANDLE = null_mut();
static mut LOADER_ENDS: HANDLE = null_mut();

unsafe extern "system" fn hears(
    module: usize,
    reason: u32,
    third: *const c_void,
    letter: u32,
) -> i32 {
    let me = GetCurrentThreadId();
    let what = letter << 8 | reason << 1 | u32::from(!third.is_null());
    if AT_ONCE.load(SeqCst) {
        tells(what, me)
    } else {
        let at = &HEARD[LINES.fetch_add(1, SeqCst) % HEARD.len()];
        at[1].store(me, SeqCst);
        at[0].store(what, SeqCst);
    }
    if reason != STARTS || letter & IN_LIST != 0 {
        return 1;
    }
    let plan = plan(letter).load(SeqCst);
    match plan {
        STAYS | STAYS_AND_SAYS_NO => {
            ITS_HANDLE.store(module, SeqCst);
            SetEvent(INSIDE);
            WaitForSingleObject(GOES_ON, TOO_LONG);
        }
        STAYS_ALONE | STAYS_ALONE_AND_SAYS_NO => {
            SetEvent(INSIDE);
            WaitForSingleObject(GOES_ON, A_WHILE);
            say!("  DllMain goes on")
        }
        MAKES_A_THREAD => NEW.begins(Does::Nothing),
        _ => {}
    }
    i32::from(!matches!(
        plan,
        SAYS_NO | STAYS_AND_SAYS_NO | STAYS_ALONE_AND_SAYS_NO
    ))
}
/// One line, if a thread with a name heard it. At the program's end somebody else may hear it.
unsafe fn tells(what: u32, thread: u32) {
    let letter = char::from((what >> 8) as u8);
    let reason = what >> 1 & 0x7f;
    let who = match thread {
        its if its == FIRST.load(SeqCst) => "the first thread",
        its if its == OLD.id.load(SeqCst) => "the old thread",
        its if its == NEW.id.load(SeqCst) => "the new thread",
        its if its == LOADER.id.load(SeqCst) => "the loader",
        _ if reason == GOES => "another thread",
        _ => return,
    };
    let whose = if what >> 8 & IN_LIST != 0 {
        "its list"
    } else {
        "DllMain"
    };
    let why = match reason {
        GOES => "it goes",
        STARTS => "it starts",
        THREAD_BEGINS => "a thread begins",
        _ => "a thread ends",
    };
    say!(
        "  {letter} hears in {whose}: {why}, third {}, {who}",
        what & 1
    )
}
/// Whatever was heard since the last time.
unsafe fn tells_all() {
    let all = LINES.load(SeqCst);
    if all > HEARD.len() {
        say!("  more was heard than there is room for")
    }
    let mut lines = 0;
    for name in [&FIRST, &LOADER.id, &OLD.id, &NEW.id] {
        for [what, thread] in HEARD.iter().take(all) {
            if thread.load(SeqCst) == name.load(SeqCst) {
                tells(what.load(SeqCst), thread.load(SeqCst));
                lines += 1
            }
        }
    }
    if lines == 0 {
        say!("  nobody hears anything")
    }
    LINES.store(0, SeqCst)
}
/// How often a library heard from this thread that it starts.
fn started_by(thread: &Thread) -> usize {
    let its = |[what, who]: &&[AtomicU32; 2]| {
        what.load(SeqCst) >> 1 & 0x7f == STARTS && who.load(SeqCst) == thread.id.load(SeqCst)
    };
    HEARD.iter().take(LINES.load(SeqCst)).filter(its).count()
}

// The threads.

/// One call, on a thread of its own.
#[derive(Clone, Copy)]
enum Does {
    Nothing,
    /// It waits until it's let go, and then it ends.
    Waits,
    Loads(&'static str),
    /// The same, and then it stays until [`LOADER_ENDS`]. So nothing depends on whether its end or somebody else's call comes first.
    LoadsAndStays(&'static str),
    /// `GetModuleHandleW`.
    Finds(&'static str),
    /// `GetModuleHandleExW`, which counts.
    Counts(&'static str),
    /// `GetProcAddress`.
    Asks(usize),
}
struct Thread {
    id: AtomicU32,
    is_new: AtomicBool,
    does: core::cell::UnsafeCell<Does>,
    handle: AtomicUsize,
    result: AtomicUsize,
    error: AtomicU32,
}
// SAFETY: `does` is written before its thread is there.
unsafe impl Sync for Thread {}
static FIRST: AtomicU32 = AtomicU32::new(0);
static OLD: Thread = Thread::NONE;
static NEW: Thread = Thread::NONE;
static LOADER: Thread = Thread::NONE;
static HELPERS: [Thread; 5] = [Thread::NONE; 5];
static mut ENDS: HANDLE = null_mut();
impl Thread {
    #[allow(clippy::declare_interior_mutable_const)]
    const NONE: Thread = Thread {
        id: AtomicU32::new(0),
        is_new: AtomicBool::new(false),
        does: core::cell::UnsafeCell::new(Does::Nothing),
        handle: AtomicUsize::new(0),
        result: AtomicUsize::new(0),
        error: AtomicU32::new(0),
    };
    unsafe fn begins(&'static self, does: Does) {
        *self.does.get() = does;
        self.is_new.store(true, SeqCst);
        self.result.store(0, SeqCst);
        let mut id = 0;
        let its = CreateThread(
            null(),
            0,
            Some(Thread::runs),
            self as *const Thread as *const c_void,
            CREATE_SUSPENDED,
            &mut id,
        );
        if its.is_null() {
            say!("  no thread, error {}", GetLastError());
            ExitProcess(9)
        }
        // The handle of the one before stays open, so its number stays its own.
        self.id.store(id, SeqCst);
        self.handle.store(its as usize, SeqCst);
        // It runs nothing before that, so everybody knows its number.
        ResumeThread(its);
    }
    unsafe extern "system" fn runs(this: *mut c_void) -> u32 {
        let this = &*(this as *const Thread);
        this.is_new.store(false, SeqCst);
        SetLastError(BEFORE);
        let result = match *this.does.get() {
            Does::Nothing => 0,
            Does::Waits => WaitForSingleObject(ENDS, TOO_LONG) as usize,
            Does::Loads(name) | Does::LoadsAndStays(name) => loads(name) as usize,
            Does::Finds(name) => GetModuleHandleW(Path::word(name).at()) as usize,
            Does::Counts(name) => {
                let mut its = null_mut();
                GetModuleHandleExW(0, Path::word(name).at(), &mut its);
                its as usize
            }
            Does::Asks(module) => {
                GetProcAddress(module as HMODULE, SAYS.as_ptr()).map_or(0, |its| its as usize)
            }
        };
        this.error.store(GetLastError(), SeqCst);
        this.result.store(result, SeqCst);
        if matches!(*this.does.get(), Does::LoadsAndStays(_)) {
            WaitForSingleObject(LOADER_ENDS, TOO_LONG);
        }
        0
    }
    unsafe fn is_over(&self, wait: u32) -> bool {
        WaitForSingleObject(self.handle.load(SeqCst) as HANDLE, wait) == 0
    }
    /// It has to end, or everything after it would be wrong.
    unsafe fn ends(&self) {
        if !self.is_over(TOO_LONG) {
            say!("  a thread doesn't end");
            ExitProcess(9)
        }
    }
}

// The files.

const SAYS: &[u8] = b"says\0";
const OWN: &[u8] = b"own\0";
struct Library {
    name: &'static str,
    letter: u8,
    /// Which libraries it names. It wants `says` of each.
    names: &'static [&'static str],
    has_list: bool,
}
const fn library(name: &'static str, letter: u8, names: &'static [&'static str]) -> Library {
    Library {
        name,
        letter,
        names,
        has_list: false,
    }
}
static ALL: [Library; 13] = [
    library("a.dll", b'a', &[]),
    library("b.dll", b'b', &[]),
    library("f.dll", b'f', &[]),
    library("g.dll", b'g', &[]),
    library("h.dll", b'h', &[]),
    library("d.dll", b'd', &["f.dll"]),
    library("e.dll", b'e', &["f.dll", "g.dll", "h.dll"]),
    library("m.dll", b'm', &["f.dll", "nobody.dll"]),
    library("p.dll", b'p', &[]),
    library("n.dll", b'n', &[]),
    Library {
        name: "t.dll",
        letter: b't',
        names: &[],
        has_list: true,
    },
    library("one\\same.dll", b'x', &[]),
    library("two\\same.dll", b'y', &[]),
];

/// Where the one section begins, in the file and in memory.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x600;
// What lies where in the section.
const ENTRY: usize = 0;
const TELLS: usize = 0x20;
const LIST: usize = 0x30;
const READS: usize = 0x50;
const LISTS: usize = 0x80;
const PAIRS: usize = 0x100;
const EXPORTS: usize = 0x180;
const TLS: usize = 0x200;
const PLACES: usize = 0x280;
const TEXTS: usize = 0x300;
/// "PE Format": a file with one section.
struct File {
    bytes: [u8; IN_FILE + LONG],
    texts: usize,
}
/// The file in work.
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
    unsafe fn of(made: &Library) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.bytes.fill(0);
        its.texts = TEXTS;
        its.code(u32::from(made.letter));
        its.lists(made);
        its.exports(made);
        // Each wants another place, so nobody has to move.
        let base = 0x1_8000_0000 + u64::from(made.letter) * 0x10_0000;
        its.tls(base);
        its.heads(made, base);
        its
    }
    fn code(&mut self, letter: u32) {
        // "mov r9d, letter", "mov rax, hears", "jmp rax". The three arguments stay where they are.
        let to = hears as *const () as u64;
        for (at, letter) in [(ENTRY, letter), (LIST, letter | IN_LIST)] {
            self.put(IN_FILE + at, &[0x41, 0xb9]);
            self.words(IN_FILE + at + 2, &[letter]);
            self.put(IN_FILE + at + 6, &[0x48, 0xb8]);
            self.put(IN_FILE + at + 8, &to.to_le_bytes());
            self.put(IN_FILE + at + 16, &[0xff, 0xe0]);
        }
        // "mov eax, letter", "ret".
        self.put(IN_FILE + TELLS, &[0xb8]);
        self.words(IN_FILE + TELLS + 1, &[letter]);
        self.put(IN_FILE + TELLS + 5, &[0xc3]);
        // A thread's own eight bytes: "mov eax, [its number]", "mov rcx, gs:[0x58]", "mov rax, [rcx + 8 * rax]", "mov rax, [rax]", "ret".
        self.put(IN_FILE + READS, &[0x8b, 0x05]);
        self.words(IN_FILE + READS + 2, &[(TLS + 72 - READS - 6) as u32]);
        let rest = [
            0x65, 0x48, 0x8b, 0x0c, 0x25, 0x58, 0, 0, 0, 0x48, 0x8b, 0x04, 0xc1, 0x48, 0x8b, 0,
            0xc3,
        ];
        self.put(IN_FILE + READS + 6, &rest);
    }
    fn lists(&mut self, made: &Library) {
        for (nth, from) in made.names.iter().enumerate() {
            let pair = PAIRS + 32 * nth;
            let name = self.text(2, "says");
            // Until the library starts, both lists say the same.
            self.words(IN_FILE + pair, &[name, 0]);
            self.words(IN_FILE + pair + 16, &[name, 0]);
            let name = self.text(0, from);
            self.words(
                IN_FILE + LISTS + 20 * nth,
                &[Self::rva(pair), 0, 0, name, Self::rva(pair + 16)],
            )
        }
    }
    fn exports(&mut self, made: &Library) {
        let name = self.text(0, made.name);
        let [own, says] = ["own", "says"].map(|its| self.text(0, its));
        let at = |more| Self::rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 2, 2, at(40), at(48), at(56)];
        self.words(IN_FILE + EXPORTS, &head);
        let rest = [Self::rva(READS), Self::rva(TELLS), own, says, 1 << 16];
        self.words(IN_FILE + EXPORTS + 40, &rest)
    }
    /// Eight bytes of data for each thread, a number, and a list with one function. The words that are addresses are in the list of places too.
    fn tls(&mut self, base: u64) {
        let va = |at: usize| base + u64::from(Self::rva(at));
        let words = [
            va(TLS + 64),
            va(TLS + 72),
            va(TLS + 72),
            va(TLS + 40),
            0,
            va(LIST),
            0,
            0,
            4711,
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
    fn heads(&mut self, made: &Library, base: u64) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        self.put(PE + 4, &0x8664u16.to_le_bytes());
        self.put(PE + 6, &1u16.to_le_bytes());
        self.put(PE + 20, &0xf0u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        self.put(PE + 22, &0x2022u16.to_le_bytes());
        self.put(OPTIONAL, &0x20bu16.to_le_bytes());
        self.words(
            OPTIONAL + 4,
            &[LONG as u32, 0, 0, Self::rva(ENTRY), IN_MEMORY as u32],
        );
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
        directory(0, EXPORTS, 64);
        if !made.names.is_empty() {
            directory(1, LISTS, 20 * (made.names.len() + 1))
        }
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

/// Text of at most so many units, and a 0.
struct Path([u16; 400], usize);
impl Path {
    const NONE: Path = Path([0; 400], 0);
    fn word(name: &str) -> Path {
        Path::NONE.add(name)
    }
    fn add(mut self, more: &str) -> Path {
        for byte in more.bytes() {
            if self.1 < self.0.len() - 1 {
                self.0[self.1] = u16::from(byte);
                self.1 += 1
            }
        }
        self
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
    /// Each process has its own.
    unsafe fn folder(process: u32) -> Path {
        let mut its = Path::NONE;
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its = its.add("carrick_late_");
        for nth in (0..8).rev() {
            let digit = (process >> (4 * nth) & 15) as usize;
            its = its.add(&"0123456789abcdef"[digit..=digit])
        }
        its
    }
    unsafe fn of(name: &str) -> Path {
        Path::folder(GetCurrentProcessId()).add("\\").add(name)
    }
}
unsafe fn makes_files() {
    CreateDirectoryW(Path::folder(GetCurrentProcessId()).at(), null());
    for folder in ["one", "two"] {
        CreateDirectoryW(Path::of(folder).at(), null());
    }
    for its in &ALL {
        writes(its)
    }
}
#[inline(never)]
unsafe fn writes(its: &Library) {
    let file = File::of(its);
    let to = CreateFileW(
        Path::of(its.name).at(),
        GENERIC_WRITE,
        0,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    if to == INVALID_HANDLE_VALUE {
        say!("no file, error {}", GetLastError());
        ExitProcess(9)
    }
    let (at, len) = (file.bytes.as_ptr(), file.bytes.len() as u32);
    let mut written = 0;
    WriteFile(to, at, len, &mut written, null_mut());
    CloseHandle(to);
}
#[inline(never)]
unsafe fn takes_away(process: u32) {
    for its in &ALL {
        DeleteFileW(Path::folder(process).add("\\").add(its.name).at());
    }
    for folder in ["\\one", "\\two", ""] {
        RemoveDirectoryW(Path::folder(process).add(folder).at());
    }
}

// The questions.

#[inline(never)]
unsafe fn loads(name: &str) -> HMODULE {
    SetLastError(BEFORE);
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
/// Loads one, and says what follows.
#[inline(never)]
unsafe fn load(name: &str) -> HMODULE {
    let its = loads(name);
    let error = GetLastError();
    if its.is_null() {
        say!("  {name}: not loaded, error {error}")
    } else {
        say!("  {name}: loaded")
    }
    tells_all();
    its
}
#[inline(never)]
unsafe fn free(name: &str, its: HMODULE) {
    SetLastError(BEFORE);
    let said = FreeLibrary(its);
    say!("  {name} is freed: {said} error {}", GetLastError());
    tells_all()
}
/// Whether that's the one that is meant.
unsafe fn which(its: HMODULE, meant: HMODULE) -> &'static str {
    if its.is_null() {
        "none"
    } else if its == meant {
        "the same handle"
    } else {
        "another handle"
    }
}
#[inline(never)]
unsafe fn find(name: &str, meant: HMODULE) {
    SetLastError(BEFORE);
    let its = GetModuleHandleW(Path::word(name).at());
    let error = GetLastError();
    say!(
        "  GetModuleHandle({name}): {} error {error}",
        which(its, meant)
    )
}
#[inline(never)]
unsafe fn find_ex(what: &str, flags: u32, at: *const u16, meant: HMODULE) {
    let mut its = 1 as HMODULE;
    SetLastError(BEFORE);
    let said = GetModuleHandleExW(flags, at, &mut its);
    let error = GetLastError();
    let its = if its as usize == 1 {
        "nothing is written"
    } else {
        which(its, meant)
    };
    say!("  GetModuleHandleEx({what}): {said} error {error}, {its}")
}
/// What its function says: the library's letter.
unsafe fn ask(its: HMODULE) {
    SetLastError(BEFORE);
    match GetProcAddress(its, SAYS.as_ptr()) {
        Some(found) => {
            let found: unsafe extern "system" fn() -> u32 = transmute(found);
            say!("  its function says {}", char::from(found() as u8))
        }
        None => say!("  it has no such function, error {}", GetLastError()),
    }
}
/// The eight bytes that this thread has of `t.dll`.
unsafe fn own(its: HMODULE) {
    if let Some(found) = GetProcAddress(its, OWN.as_ptr()) {
        let found: unsafe extern "system" fn() -> u64 = transmute(found);
        say!("  the first thread's own data is {}", found())
    }
}

#[inline(never)]
unsafe fn counts() {
    say!("a library is loaded twice and freed twice");
    let its = load("a.dll");
    load("a.dll");
    find("a.dll", its);
    find("a", its);
    find("A.DLL", its);
    ask(its);
    free("a.dll", its);
    ask(its);
    free("a.dll", its);
    find("a.dll", its);
    ask(its);
    free("a.dll", its);

    say!("GetModuleHandleEx counts, but for one flag");
    let its = load("a.dll");
    let name = Path::word("a.dll");
    let same = GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let by_address = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS;
    find_ex("0", 0, name.at(), its);
    find_ex("unchanged", same, name.at(), its);
    let within = GetProcAddress(its, SAYS.as_ptr()).map_or(null(), |its| its as *const u16);
    find_ex("from address", by_address, within, its);
    find_ex("from address, unchanged", by_address | same, within, its);
    // Nobody has anything in the first 64 KiB.
    let nowhere = 0x1000 as *const u16;
    find_ex("from address, nobody's", by_address | same, nowhere, its);
    let nobody = Path::word("nobody.dll");
    find_ex("0, nobody.dll", 0, nobody.at(), its);
    let program = GetModuleHandleW(null());
    find_ex("0, no name, for the program", 0, null(), program);
    free("a.dll", its);
    free("a.dll", its);
    free("a.dll", its);

    say!("a library that the program names itself is freed 70,000 times");
    WSAGetLastError();
    let its = GetModuleHandleW(Path::word("ws2_32.dll").at());
    let refused = (0..70_000).filter(|_| FreeLibrary(its) == 0).count();
    say!("  so often it said no: {refused}");
    find("ws2_32.dll", its);
    // It would end the program if the library had gone.
    WSAGetLastError();
    say!("  its function can be called")
}
/// Nobody can take such a library away again. So another process asks.
#[inline(never)]
unsafe fn pins() {
    say!("a library is pinned");
    let its = load("p.dll");
    let name = Path::word("p.dll");
    let pin = GET_MODULE_HANDLE_EX_FLAG_PIN;
    let same = GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    find_ex("pin, unchanged", pin | same, name.at(), its);
    find_ex("pin", pin, name.at(), its);
    for _ in 0..3 {
        free("p.dll", its)
    }
    find("p.dll", its)
}
unsafe fn says_no() {
    say!("DllMain says no");
    plan(b'n'.into()).store(SAYS_NO, SeqCst);
    load("n.dll");
    find("n.dll", null_mut());
    plan(b'n'.into()).store(NOTHING, SeqCst);
    let its = load("n.dll");
    free("n.dll", its);

    say!("the third of what it needs says no");
    plan(b'h'.into()).store(SAYS_NO, SeqCst);
    load("e.dll");
    for name in ["e.dll", "f.dll", "g.dll", "h.dll"] {
        find(name, null_mut())
    }
    say!("it's loaded once more, and one of them was there before");
    let its = load("g.dll");
    load("e.dll");
    find("g.dll", its);
    free("g.dll", its);
    plan(b'h'.into()).store(NOTHING, SeqCst);

    say!("a file that it needs isn't there");
    load("m.dll");
    find("f.dll", null_mut());
    say!("a file isn't there");
    load("nobody.dll");
}
unsafe fn needs() {
    say!("a library goes with what it needs");
    let its = load("e.dll");
    free("e.dll", its);
    say!("somebody else has loaded what it needs, before it");
    let first = load("f.dll");
    let its = load("d.dll");
    free("f.dll", first);
    find("f.dll", first);
    free("d.dll", its);
    say!("somebody else has loaded what it needs, after it");
    let its = load("d.dll");
    let first = load("f.dll");
    free("d.dll", its);
    find("f.dll", first);
    free("f.dll", first);
    say!("what it needs is freed too often");
    let its = load("d.dll");
    let first = GetModuleHandleW(Path::word("f.dll").at());
    free("f.dll", first);
    find("f.dll", first);
    free("d.dll", its);
    say!("LoadLibrary, with a whole path");
    SetLastError(BEFORE);
    let its = LoadLibraryW(Path::of("d.dll").at());
    let error = GetLastError();
    say!("  d.dll: loaded {} error {error}", !its.is_null());
    tells_all();
    if !its.is_null() {
        free("d.dll", its)
    }
}
unsafe fn threads() {
    for (name, has_list) in [("a.dll", false), ("t.dll", true)] {
        say!("{name} is loaded after one thread and before another one, and both end");
        ResetEvent(ENDS);
        OLD.begins(Does::Waits);
        // It runs, so nobody tells anybody any more that it begins.
        while OLD.is_new.load(SeqCst) {
            WaitForSingleObject(OLD.handle.load(SeqCst) as HANDLE, 1);
        }
        let its = load(name);
        if has_list {
            own(its)
        }
        NEW.begins(Does::Nothing);
        NEW.ends();
        tells_all();
        SetEvent(ENDS);
        OLD.ends();
        tells_all();
        free(name, its)
    }
    say!("DllMain makes a thread");
    plan(b'a'.into()).store(MAKES_A_THREAD, SeqCst);
    let its = loads("a.dll");
    NEW.ends();
    tells_all();
    free("a.dll", its);
    plan(b'a'.into()).store(NOTHING, SeqCst)
}
/// Another thread loads this one, and its `DllMain` stays until [`goes_on`].
unsafe fn stays(name: &'static str, letter: u8, how: u32) {
    ResetEvent(INSIDE);
    ResetEvent(GOES_ON);
    ResetEvent(LOADER_ENDS);
    plan(letter.into()).store(how, SeqCst);
    LOADER.begins(Does::LoadsAndStays(name));
    if WaitForSingleObject(INSIDE, TOO_LONG) != 0 {
        say!("  DllMain isn't called");
        ExitProcess(9)
    }
}
unsafe fn meanwhile() {
    say!("another thread begins while DllMain runs");
    stays("a.dll", b'a', STAYS);
    NEW.begins(Does::Nothing);
    let is_over = NEW.is_over(A_WHILE);
    let runs = !NEW.is_new.load(SeqCst);
    say!("  before DllMain goes on: the thread runs {runs}, and is over {is_over}");
    SetEvent(GOES_ON);
    NEW.ends();
    SetEvent(LOADER_ENDS);
    LOADER.ends();
    tells_all();
    let its = LOADER.result.load(SeqCst) as HMODULE;
    free("a.dll", its);

    for (what, how) in [
        ("others ask while DllMain runs", STAYS),
        (
            "others ask while DllMain runs, and then it says no",
            STAYS_AND_SAYS_NO,
        ),
    ] {
        say!("{what}");
        stays("a.dll", b'a', how);
        let meant = ITS_HANDLE.load(SeqCst);
        let all = [
            ("GetModuleHandle(a.dll)", Does::Finds("a.dll")),
            ("GetProcAddress", Does::Asks(meant)),
            ("LoadLibraryEx(b.dll)", Does::Loads("b.dll")),
            ("GetModuleHandleEx(a.dll)", Does::Counts("a.dll")),
            ("LoadLibraryEx(a.dll)", Does::Loads("a.dll")),
        ];
        // One after the other, and those that wait go on waiting. If it says no, nobody asks for something that counts: it couldn't be seen.
        let back = [0, 1, 2, 3, 4].map(|nth: usize| {
            if nth == 3 && how != STAYS {
                return false;
            }
            HELPERS[nth].begins(all[nth].1);
            HELPERS[nth].is_over(A_WHILE)
        });
        SetEvent(GOES_ON);
        for its in &HELPERS {
            if its.handle.load(SeqCst) != 0 {
                its.ends()
            }
        }
        SetEvent(LOADER_ENDS);
        LOADER.ends();
        for (nth, (what, _)) in all.iter().enumerate() {
            if nth == 3 && how != STAYS {
                continue;
            }
            let its = &HELPERS[nth];
            let when = if back[nth] {
                "at once"
            } else {
                "once DllMain goes on"
            };
            if nth < 2 && how != STAYS {
                // By then the library is there, gone, or there once more for the last of these calls. That is luck, so the answer isn't said.
                say!("  {what}: back {when}");
                continue;
            }
            let result = its.result.load(SeqCst);
            let found = match nth {
                1 | 2 if result != 0 => "found",
                _ => which(result as HMODULE, meant as HMODULE),
            };
            say!(
                "  {what}: back {when}, {found} error {}, and so often a DllMain began in it: {}",
                its.error.load(SeqCst),
                started_by(its)
            )
        }
        let its = LOADER.result.load(SeqCst) as HMODULE;
        let error = LOADER.error.load(SeqCst);
        say!(
            "  the loader: {} error {error}",
            which(its, meant as HMODULE)
        );
        tells_all();
        // As often as somebody has loaded it.
        for _ in 0..5 {
            if !GetModuleHandleW(Path::word("a.dll").at()).is_null() {
                free("a.dll", meant as HMODULE)
            }
        }
        free("b.dll", HELPERS[2].result.load(SeqCst) as HMODULE);
    }
    plan(b'a'.into()).store(NOTHING, SeqCst)
}
unsafe fn two_of_one_name() {
    say!("two files have one name, in two folders");
    let one = load("one\\same.dll");
    let two = load("two\\same.dll");
    say!("  the second one: {}", which(two, one));
    ask(one);
    ask(two);
    find("same.dll", one);
    SetLastError(BEFORE);
    let its = LoadLibraryW(Path::word("same.dll").at());
    let error = GetLastError();
    say!(
        "  LoadLibrary(same.dll) after the first: {} error {error}",
        which(its, one)
    );
    tells_all();
    if !its.is_null() {
        free("that one", its)
    }
    free("the first one", one);
    if two != one {
        find("same.dll", two)
    }
    free("the second one", two)
}

/// This program once more, for one way to end.
#[inline(never)]
unsafe fn starts(what: &str, which: &str) {
    say!("{what}");
    let mut path = Path::NONE;
    GetModuleFileNameW(null_mut(), path.0.as_mut_ptr(), 399);
    let mut line = Path::word("late_libraries ").add(which);
    let to = GetStdHandle(STD_OUTPUT_HANDLE);
    SetHandleInformation(to, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdOutput = to;
    let mut child: PROCESS_INFORMATION = zeroed();
    let started = CreateProcessW(
        path.at(),
        line.0.as_mut_ptr(),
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
        say!("  it doesn't start, error {}", GetLastError());
        ExitProcess(9)
    }
    let wait = WaitForSingleObject(child.hProcess, TOO_LONG);
    let mut code = BEFORE;
    GetExitCodeProcess(child.hProcess, &mut code);
    say!("  the wait for it: {wait}, and it ended with {code}");
    if wait != 0 {
        ExitProcess(9)
    }
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    takes_away(child.dwProcessId)
}
/// Which of them this one is, or none.
unsafe fn way_to_end() -> Option<u8> {
    let line = GetCommandLineW();
    let len = (0..).take_while(|&nth| *line.add(nth) != 0).count();
    let last = *line.add(len.checked_sub(1)?);
    (49..=51).contains(&last).then_some(last as u8 - 48)
}
unsafe fn ends(way: u8) -> ! {
    if way == 1 {
        pins();
        say!("the program ends with libraries that it has loaded");
        loads("a.dll");
        loads("e.dll");
        let its = loads("b.dll");
        FreeLibrary(its);
        loads("t.dll");
        OLD.begins(Does::Waits);
        while OLD.is_new.load(SeqCst) {
            WaitForSingleObject(OLD.handle.load(SeqCst) as HANDLE, 1);
        }
        AT_ONCE.store(true, SeqCst);
        ExitProcess(7)
    }
    loads("a.dll");
    let how = if way == 2 {
        STAYS_ALONE
    } else {
        STAYS_ALONE_AND_SAYS_NO
    };
    AT_ONCE.store(true, SeqCst);
    stays("e.dll", b'h', how);
    say!("  the first thread calls ExitProcess");
    ExitProcess(7)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        FIRST.store(GetCurrentThreadId(), SeqCst);
        // Nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        INSIDE = CreateEventW(null(), 1, 0, null());
        GOES_ON = CreateEventW(null(), 1, 0, null());
        LOADER_ENDS = CreateEventW(null(), 1, 0, null());
        ENDS = CreateEventW(null(), 1, 0, null());
        makes_files();
        if let Some(way) = way_to_end() {
            ends(way)
        }
        counts();
        says_no();
        needs();
        threads();
        meanwhile();
        two_of_one_name();
        starts("this program starts itself", "1");
        starts("the program ends while a DllMain runs", "2");
        starts(
            "the program ends while a DllMain runs, which would say no",
            "3",
        );
        takes_away(GetCurrentProcessId());
        AT_ONCE.store(true, SeqCst);
        say!("this one ends");
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking about the `.tls` list of a library that a program loads while it runs: who gets the library's own data, who hears of
//! what, and whether that depends on the program or on where the list lies in the file.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Node's addons. Each is an ordinary library with a `.tls` list, and Node loads it with `LoadLibraryExW`, as libuv does in `uv_dlopen` (`src/win/dl.c`,
//! MIT licence).
//!
//! Why it asks: in `late_libraries.json` nobody called the function in the list of a library that came late, and nobody gave the library a number for its data. In
//! `entry_points.json` a program's own library, which is there from the start, is called. The files are made alike.
//!
//! **It makes the libraries itself,** byte by byte as "PE Format" on Microsoft Learn says, in a folder of its own below the one for temporary files, and takes them away
//! again. `one.dll` has all in one section. `two.dll` has its list in a section called `.tls`, as a linker makes it. In both files the library's number is 4321, so it
//! shows whether Windows has written one. `none.dll` is like `one.dll`, but its list has no data, only the function.
//!
//! **It runs twice as somebody else:** once as it is, with a `.tls` list of its own, and once as a copy of its file in which the head doesn't name that list.
//!
//! **And one more question,** which needs the same files: `p.dll` needs `q.dll` and `r.dll`, and they begin in this order. While `q.dll` begins, it loads `r.dll`, or `s.dll`,
//! which needs `r.dll`, or `p.dll`. None of them has begun yet. Addons may load others as they begin, so our own loader needs an answer.
//!
//! Each thread waits until it's asked, so no line depends on time. A thread looks at its data only if Windows has given the library a number.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetHandleInformation, SetLastError, GENERIC_READ,
    GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT, HMODULE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcessId,
    GetCurrentThreadId, GetExitCodeProcess, ResumeThread, SetEvent, WaitForSingleObject,
    CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

// The compiler may call these two, and there is no library that has them.
#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    asm!("rep movsb", inout("rdi") to => _, inout("rsi") from => _, inout("rcx") len => _);
    to
}
#[no_mangle]
unsafe extern "C" fn memset(to: *mut u8, byte: i32, len: usize) -> *mut u8 {
    asm!("rep stosb", inout("rdi") to => _, in("al") byte as u8, inout("rcx") len => _);
    to
}

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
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
        bytes: [0; 256],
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
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;
/// Something couldn't be asked, so this is no recording.
unsafe fn stops(why: &str) -> ! {
    say!("{why}, error {}", GetLastError());
    ExitProcess(9)
}

// The program's own list.

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u64,
    ends: *const u64,
    index: *const AtomicU32,
    callbacks: *const [usize; 1],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
/// What each thread's data begins with. The program can change it.
#[link_section = ".data"]
static mut FIRST_DATA: u64 = 1234;
static INDEX: AtomicU32 = AtomicU32::new(IN_THE_FILE);
static CALLBACKS: [usize; 1] = [0];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: &raw const FIRST_DATA,
    ends: unsafe { (&raw const FIRST_DATA).add(1) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 4 << 20,
};
/// The number that a file has for its data. Windows gives none that is so large to a program with two libraries.
const IN_THE_FILE: u32 = 4321;
/// This thread's data for a number, if it has some.
unsafe fn data(number: u32) -> *mut u64 {
    let all: *const *mut u64;
    asm!("mov {}, gs:[0x58]", out(reg) all, options(nostack, readonly));
    if all.is_null() {
        null_mut()
    } else {
        *all.add(number as usize)
    }
}

// The libraries.

/// The function in its `.tls` list was called, and not its entry point.
const IN_LIST: u32 = 0x100;
/// Three words: the letter and whether it's the list; the reason; and the thread.
static HEARD: [[AtomicU32; 3]; 64] = [const { [const { AtomicU32::new(0) }; 3] }; 64];
static LINES: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn hears(_: usize, reason: u32, _: *const c_void, letter: u32) -> i32 {
    // Windows has threads of its own in a program, and nobody asks about those. The ones with a name never run at the same time.
    let me = GetCurrentThreadId();
    if ![&FIRST, &OLD.id, &NEW.id]
        .iter()
        .any(|its| its.load(SeqCst) == me)
    {
        return 1;
    }
    let at = &HEARD[LINES.fetch_add(1, SeqCst) % HEARD.len()];
    at[0].store(letter, SeqCst);
    at[1].store(reason, SeqCst);
    at[2].store(me, SeqCst);
    if letter == u32::from(b'q') && reason == 1 {
        if let Some(library) = IN_NEED.get(WANTED.load(SeqCst)) {
            hears(0, CALLS, null(), library.letter.into());
            SetLastError(BEFORE);
            let its = load(library.name);
            ERROR.store(GetLastError(), SeqCst);
            NESTED.store(its as usize, SeqCst);
            hears(0, COMES_BACK, null(), library.letter.into());
        }
    }
    1
}
// Not a reason of Windows', but what `q.dll` does: it begins to load the library with this letter, and comes back.
const CALLS: u32 = 10;
const COMES_BACK: u32 = 11;
/// Which of [`IN_NEED`] `q.dll` loads as it begins. Any other number is none.
static WANTED: AtomicUsize = AtomicUsize::new(NOBODY);
const NOBODY: usize = 9;
static NESTED: AtomicUsize = AtomicUsize::new(0);
static ERROR: AtomicU32 = AtomicU32::new(0);
unsafe fn load(name: &str) -> HMODULE {
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
/// Whatever the threads with a name have heard since the last time, one thread after the other.
unsafe fn tells_all() {
    let all = LINES.load(SeqCst);
    if all > HEARD.len() {
        stops("more was heard than there is room for")
    }
    let names = [
        (&FIRST, "the first thread"),
        (&OLD.id, "the old thread"),
        (&NEW.id, "the new thread"),
    ];
    let mut lines = 0;
    for (id, who) in names {
        for [letter, reason, thread] in HEARD.iter().take(all) {
            if thread.load(SeqCst) != id.load(SeqCst) {
                continue;
            }
            lines += 1;
            let letter = letter.load(SeqCst);
            match reason.load(SeqCst) {
                CALLS => {
                    say!("  q loads {}.dll in DllMain", char::from(letter as u8));
                    continue;
                }
                COMES_BACK => {
                    let its = NESTED.load(SeqCst) as HMODULE;
                    let error = ERROR.load(SeqCst);
                    let what = if its.is_null() {
                        "not loaded"
                    } else {
                        "loaded"
                    };
                    say!("  q is back in DllMain: {what}, error {error}");
                    continue;
                }
                _ => {}
            }
            let whose = if letter & IN_LIST != 0 {
                "its list"
            } else {
                "DllMain"
            };
            let why = match reason.load(SeqCst) {
                0 => "it goes",
                1 => "it starts",
                2 => "a thread begins",
                _ => "a thread ends",
            };
            say!(
                "  {} hears in {whose}: {why}, {who}",
                char::from(letter as u8)
            )
        }
    }
    if lines == 0 {
        say!("  nobody hears anything")
    }
    LINES.store(0, SeqCst)
}

struct Library {
    name: &'static str,
    letter: u8,
    list: List,
    /// Which libraries it names. It wants `says` of each.
    names: &'static [&'static str],
}
#[derive(Clone, Copy, PartialEq)]
enum List {
    None,
    WithData,
    /// The same in a section of its own.
    Apart,
    /// Only the function.
    WithoutData,
}
const fn library(
    name: &'static str,
    letter: u8,
    list: List,
    names: &'static [&'static str],
) -> Library {
    Library {
        name,
        letter,
        list,
        names,
    }
}
static WITH_LISTS: [Library; 3] = [
    library("one.dll", b'o', List::WithData, &[]),
    library("two.dll", b't', List::Apart, &[]),
    library("none.dll", b'n', List::WithoutData, &[]),
];
static IN_NEED: [Library; 4] = [
    library("p.dll", b'p', List::None, &["q.dll", "r.dll"]),
    library("q.dll", b'q', List::None, &[]),
    library("r.dll", b'r', List::None, &[]),
    library("s.dll", b's', List::None, &["r.dll"]),
];
/// Where the first section begins, in the file and in memory, and how long it is in both.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x600;
// What lies where in it.
const ENTRY: usize = 0;
const TELLS: usize = 0x20;
const LIST: usize = 0x30;
const LISTS: usize = 0x80;
const PAIRS: usize = 0x100;
const EXPORTS: usize = 0x180;
const TLS: usize = 0x200;
const PLACES: usize = 0x280;
const TEXTS: usize = 0x300;
/// What each thread's data begins with.
const OF_THE_FILE: u64 = 4711;
impl Library {
    /// Where its list begins, in memory.
    const fn tls(&self) -> usize {
        if matches!(self.list, List::Apart) {
            2 * IN_MEMORY
        } else {
            IN_MEMORY + TLS
        }
    }
    /// The number that Windows has given it, or not.
    unsafe fn number(&self, its: HMODULE) -> u32 {
        ((its as usize + self.tls() + 72) as *const u32).read_volatile()
    }
}
/// "PE Format": a file with one section or two.
struct File {
    bytes: [u8; IN_FILE + 2 * LONG],
    texts: usize,
}
static mut FILE: File = File {
    bytes: [0; IN_FILE + 2 * LONG],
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
    /// A place in the first section, as a file says it.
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
    fn lists(&mut self, made: &Library) {
        for (nth, from) in made.names.iter().enumerate() {
            let pair = PAIRS + 32 * nth;
            let name = self.text(2, "says");
            // Until the library starts, both lists say the same.
            self.words(IN_FILE + pair, &[name, 0]);
            self.words(IN_FILE + pair + 16, &[name, 0]);
            let name = self.text(0, from);
            let its = [Self::rva(pair), 0, 0, name, Self::rva(pair + 16)];
            self.words(IN_FILE + LISTS + 20 * nth, &its)
        }
    }
    fn exports(&mut self, made: &Library) {
        let name = self.text(0, made.name);
        let says = self.text(0, "says");
        let at = |more| Self::rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[Self::rva(TELLS), says, 0])
    }
    unsafe fn of(made: &Library) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.bytes.fill(0);
        its.texts = TEXTS;
        its.code(made.letter.into());
        its.lists(made);
        its.exports(made);
        // Each wants another place, so nobody has to move.
        let base = 0x1_8000_0000 + u64::from(made.letter) * 0x10_0000;
        its.tls(made, base);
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
    }
    /// Eight bytes of data for each thread, a number, and a list with one function. The words that are addresses are in the list of places too.
    fn tls(&mut self, made: &Library, base: u64) {
        let va = |more: usize| base + (made.tls() + more) as u64;
        let end = if made.list == List::WithoutData {
            64
        } else {
            72
        };
        let words = [
            va(64),
            va(end),
            va(72),
            va(40),
            0,
            base + (IN_MEMORY + LIST) as u64,
            0,
            0,
            OF_THE_FILE,
            IN_THE_FILE.into(),
        ];
        let in_file = if made.list == List::Apart {
            IN_FILE + LONG
        } else {
            IN_FILE + TLS
        };
        for (nth, its) in words.iter().enumerate() {
            self.put(in_file + 8 * nth, &its.to_le_bytes())
        }
        let page = made.tls() & !0xfff;
        self.words(IN_FILE + PLACES, &[page as u32, 8 + 2 * 6]);
        for (nth, word) in [0, 1, 2, 3, 5].iter().enumerate() {
            let place = 0xa000 | (made.tls() - page + 8 * word) as u16;
            self.put(IN_FILE + PLACES + 8 + 2 * nth, &place.to_le_bytes())
        }
    }
    fn heads(&mut self, made: &Library, base: u64) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        const SECTION: usize = DIRECTORIES + 128;
        let sections = 1 + usize::from(made.list == List::Apart);
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        self.put(PE + 4, &0x8664u16.to_le_bytes());
        self.put(PE + 6, &(sections as u16).to_le_bytes());
        self.put(PE + 20, &0xf0u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        self.put(PE + 22, &0x2022u16.to_le_bytes());
        self.put(OPTIONAL, &0x20bu16.to_le_bytes());
        let entry = (IN_MEMORY + ENTRY) as u32;
        let its = [LONG as u32, 0, 0, entry, IN_MEMORY as u32];
        self.words(OPTIONAL + 4, &its);
        self.put(OPTIONAL + 24, &base.to_le_bytes());
        // Alignment, versions, and lengths.
        let long = ((1 + sections) * IN_MEMORY) as u32;
        let its = [0x1000, 0x200, 6, 0, 6, 0, long, IN_FILE as u32, 0];
        self.words(OPTIONAL + 32, &its);
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.put(OPTIONAL + 72 + 8 * nth, &its.to_le_bytes())
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        self.words(DIRECTORIES, &[Self::rva(EXPORTS), 52]);
        if !made.names.is_empty() {
            let long = 20 * (made.names.len() + 1);
            self.words(DIRECTORIES + 8, &[Self::rva(LISTS), long as u32])
        }
        self.words(DIRECTORIES + 8 * 5, &[Self::rva(PLACES), 20]);
        if made.list != List::None {
            self.words(DIRECTORIES + 8 * 9, &[made.tls() as u32, 40])
        }
        // The first has code, and can be run, read and written. The second one is data.
        let all: [(&[u8], u32); 2] = [(b".all", 0xe000_0020), (b".tls", 0xc000_0040)];
        for (nth, (name, kind)) in all.iter().take(sections).enumerate() {
            let at = SECTION + 40 * nth;
            self.put(at, name);
            let (memory, file) = ((1 + nth) * IN_MEMORY, IN_FILE + nth * LONG);
            let its = [LONG, memory, LONG, file, 0, 0, 0].map(|its| its as u32);
            self.words(at + 8, &its);
            self.words(at + 36, &[*kind])
        }
    }
}

// The files.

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
        its = its.add("carrick_data_");
        for nth in (0..8).rev() {
            let digit = (process >> (4 * nth) & 15) as usize;
            its = its.add(&"0123456789abcdef"[digit..=digit])
        }
        its
    }
    unsafe fn of(name: &str) -> Path {
        Path::folder(GetCurrentProcessId()).add("\\").add(name)
    }
    unsafe fn of_this_program() -> Path {
        let mut its = Path::NONE;
        GetModuleFileNameW(null_mut(), its.0.as_mut_ptr(), 399);
        its
    }
}
#[inline(never)]
unsafe fn writes(name: &str, bytes: *const u8, len: usize) {
    let to = CreateFileW(
        Path::of(name).at(),
        GENERIC_WRITE,
        0,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    if to == INVALID_HANDLE_VALUE {
        stops("no file")
    }
    let mut written = 0;
    if WriteFile(to, bytes, len as u32, &mut written, null_mut()) == 0 || written as usize != len {
        stops("a file isn't written")
    }
    CloseHandle(to);
}
unsafe fn makes(library: &Library) {
    let sections = 1 + usize::from(library.list == List::Apart);
    writes(
        library.name,
        File::of(library).bytes.as_ptr(),
        IN_FILE + sections * LONG,
    )
}
const COPY: &str = "without.exe";
static mut OWN: [u8; 0x1_0000] = [0; 0x1_0000];
/// This program's own file, but for the entry "TLS Table" in its head.
unsafe fn makes_a_copy() {
    let from = CreateFileW(
        Path::of_this_program().at(),
        GENERIC_READ,
        FILE_SHARE_READ,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    if from == INVALID_HANDLE_VALUE {
        stops("its own file can't be opened")
    }
    let own = &mut *addr_of_mut!(OWN);
    let mut read = 0;
    ReadFile(
        from,
        own.as_mut_ptr(),
        own.len() as u32,
        &mut read,
        null_mut(),
    );
    CloseHandle(from);
    let len = read as usize;
    if len < 0x400 || len == own.len() {
        stops("its own file has another length than it should")
    }
    let head = usize::from(u16::from_le_bytes([own[0x3c], own[0x3d]]));
    let entry = &mut own[head + 24 + 112 + 8 * 9..][..8];
    if entry[4..] != 40u32.to_le_bytes() {
        stops("its own file has no list")
    }
    entry.fill(0);
    writes(COPY, addr_of!(OWN).cast(), len)
}

// The threads.

/// It does one thing each time it's asked: it looks at its data twice, and then it ends.
struct Thread {
    id: AtomicU32,
    handle: AtomicUsize,
    asked: [AtomicUsize; 3],
    answered: [AtomicUsize; 3],
}
static FIRST: AtomicU32 = AtomicU32::new(0);
static OLD: Thread = Thread::NONE;
static NEW: Thread = Thread::NONE;
/// The three libraries, for the threads.
static HANDLES: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
impl Thread {
    #[allow(clippy::declare_interior_mutable_const)]
    const NONE: Thread = Thread {
        id: AtomicU32::new(0),
        handle: AtomicUsize::new(0),
        asked: [const { AtomicUsize::new(0) }; 3],
        answered: [const { AtomicUsize::new(0) }; 3],
    };
    /// It's there once this comes back, and has heard whatever a thread hears at its start.
    unsafe fn begins(&'static self) {
        for its in self.asked.iter().chain(&self.answered) {
            its.store(CreateEventW(null(), 1, 0, null()) as usize, SeqCst)
        }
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
            stops("no thread")
        }
        self.id.store(id, SeqCst);
        self.handle.store(its as usize, SeqCst);
        ResumeThread(its);
        waits(&self.answered[0]);
    }
    unsafe extern "system" fn runs(this: *mut c_void) -> u32 {
        let this = &*(this as *const Thread);
        SetEvent(this.answered[0].load(SeqCst) as HANDLE);
        for nth in 1..3 {
            waits(&this.asked[nth]);
            if nth == 1 {
                looks()
            }
            SetEvent(this.answered[nth].load(SeqCst) as HANDLE);
        }
        0
    }
    /// It says what it sees.
    unsafe fn looks(&self, who: &str) {
        say!("  {who}:");
        SetEvent(self.asked[1].load(SeqCst) as HANDLE);
        waits(&self.answered[1])
    }
    unsafe fn ends(&self) {
        SetEvent(self.asked[2].load(SeqCst) as HANDLE);
        waits(&self.handle)
    }
}
unsafe fn waits(on: &AtomicUsize) {
    if WaitForSingleObject(on.load(SeqCst) as HANDLE, TOO_LONG) != 0 {
        stops("a wait doesn't end")
    }
}
/// The data that this thread has of each library. Then it writes there, so that nobody else can have the same.
#[inline(never)]
unsafe fn looks() {
    for (nth, library) in WITH_LISTS.iter().enumerate() {
        let handle = HANDLES[nth].load(SeqCst);
        if handle == 0 {
            continue;
        }
        let name = library.name;
        let number = library.number(handle as HMODULE);
        if number == IN_THE_FILE {
            say!("    {name}: it has no number, so nobody looks");
            continue;
        }
        let its = data(number);
        if its.is_null() {
            say!("    {name}: no data")
        } else {
            if library.list == List::WithoutData {
                say!("    {name}: there is a place, and nothing belongs there");
                continue;
            }
            say!("    {name}: {}", its.read_volatile());
            its.write_volatile(5)
        }
    }
}

// The questions.

unsafe fn loads(nth: usize) {
    let library = &WITH_LISTS[nth];
    SetLastError(BEFORE);
    let its = load(library.name);
    let error = GetLastError();
    if its.is_null() {
        say!("  {}: not loaded, error {error}", library.name)
    } else {
        let number = library.number(its);
        let what = if number == IN_THE_FILE {
            "the number in its file"
        } else if number == INDEX.load(SeqCst) {
            "the same number as the program"
        } else {
            "another number than the program and the file"
        };
        say!("  {}: loaded, and it has {what}", library.name)
    }
    HANDLES[nth].store(its as usize, SeqCst);
    tells_all()
}
unsafe fn frees(nth: usize) {
    let its = HANDLES[nth].swap(0, SeqCst) as HMODULE;
    if !its.is_null() {
        SetLastError(BEFORE);
        let said = FreeLibrary(its);
        let error = GetLastError();
        say!("  {} is freed: {said} error {error}", WITH_LISTS[nth].name);
        tells_all()
    }
}
#[inline(never)]
unsafe fn asks() {
    let number = INDEX.load(SeqCst);
    if number == IN_THE_FILE {
        say!("  the program has no data of its own")
    } else {
        let its = data(number);
        say!("  the program's own data is {}", its.read_volatile())
    }
    OLD.begins();
    LINES.store(0, SeqCst);
    say!("  the old thread is there");
    for (nth, library) in WITH_LISTS.iter().enumerate() {
        makes(library);
        loads(nth)
    }
    say!("  the first thread:");
    looks();
    OLD.looks("the old thread");
    NEW.begins();
    NEW.looks("the new thread");
    NEW.ends();
    say!("  the new thread has ended");
    tells_all();
    OLD.ends();
    say!("  the old thread has ended");
    tells_all();
    say!("  the first thread once more:");
    looks();
    frees(1);
    loads(1);
    say!("  the first thread:");
    looks();
    frees(0);
    frees(1);
    frees(2);
    if number != IN_THE_FILE {
        say!(
            "  the program's own data is {}",
            data(number).read_volatile()
        )
    }
    let folder = Path::folder(GetCurrentProcessId());
    for library in &WITH_LISTS {
        DeleteFileW(Path::of(library.name).at());
    }
    RemoveDirectoryW(folder.at());
}
/// One begins, and loads another one that has to wait for it.
#[inline(never)]
unsafe fn in_need() {
    for library in &IN_NEED {
        makes(library)
    }
    // First `q.dll` loads nothing, then `r.dll`, `s.dll` and `p.dll`.
    for wanted in [NOBODY, 2, 3, 0] {
        WANTED.store(wanted, SeqCst);
        NESTED.store(0, SeqCst);
        match IN_NEED.get(wanted) {
            None => say!("p.dll is loaded, and needs q.dll and r.dll"),
            Some(other) => say!("the same, and q loads {} as it begins", other.name),
        }
        SetLastError(BEFORE);
        let its = load("p.dll");
        let error = GetLastError();
        if its.is_null() {
            say!("  p.dll: not loaded, error {error}")
        } else {
            say!("  p.dll: loaded")
        }
        tells_all();
        for (what, its) in [
            ("what q has loaded", NESTED.load(SeqCst) as HMODULE),
            ("p.dll", its),
        ] {
            if !its.is_null() {
                SetLastError(BEFORE);
                let said = FreeLibrary(its);
                say!("  {what} is freed: {said} error {}", GetLastError());
                tells_all()
            }
        }
    }
    for library in &IN_NEED {
        DeleteFileW(Path::of(library.name).at());
    }
}
/// This program once more, or its copy.
#[inline(never)]
unsafe fn starts(what: &str, path: Path) {
    say!("{what}");
    let mut line = Path::word("late_data asks");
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
        stops("  it doesn't start")
    }
    let wait = WaitForSingleObject(child.hProcess, 2 * TOO_LONG);
    let mut code = BEFORE;
    GetExitCodeProcess(child.hProcess, &mut code);
    say!("  the wait for it: {wait}, and it ended with {code}");
    if wait != 0 || code != 0 {
        ExitProcess(9)
    }
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
}
/// Whether this one is there to ask, and not to start the others.
unsafe fn is_one_that_asks() -> bool {
    let line = GetCommandLineW();
    let len = (0..).take_while(|&nth| *line.add(nth) != 0).count();
    len >= 5
        && b" asks"
            .iter()
            .rev()
            .zip(1..)
            .all(|(byte, back)| *line.add(len - back) == u16::from(*byte))
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        FIRST.store(GetCurrentThreadId(), SeqCst);
        // Nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        CreateDirectoryW(Path::folder(GetCurrentProcessId()).at(), null());
        if is_one_that_asks() {
            asks();
            ExitProcess(0)
        }
        makes_a_copy();
        starts("a program with a .tls list", Path::of_this_program());
        starts("a program without one", Path::of(COPY));
        in_need();
        DeleteFileW(Path::of(COPY).at());
        RemoveDirectoryW(Path::folder(GetCurrentProcessId()).at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

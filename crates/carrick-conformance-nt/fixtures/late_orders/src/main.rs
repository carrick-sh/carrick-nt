//! Clean-room x86_64 Windows console fixture asking in which order libraries begin and go if one of them loads another one as it begins, and somebody says no.
//!
//! `late_data.exe` asked it for libraries that all say yes. There a library that waits for the one which is just beginning is passed over, and the load says yes all the same.
//!
//! - **`q.dll` loads `p.dll`, which needs `q.dll` itself, and hears yes.** Then `q.dll` says no. So `p.dll` never begins. What does the first load say, who hears of an end, and is the handle
//!   that `q.dll` got still good for something? The same with an inner load that fails, because `r.dll` says no.
//! - **What does an inner load begin?** Only what it wants, or also what is still to do for the load further out?
//! - **A library that needs `p.dll`,** and `q.dll` loads that one. Nobody further out knows it, so who begins it?
//! - **`GetProcAddress` for a function that another library has.** The text says `a.b.says`: is that `b.says` in `a.dll`, or `says` in `a.b.dll`? Both are there.
//!
//! With the word `exits` it asks one more thing: a thread loads a library that takes its time to begin, and the first thread ends the program meanwhile.
//!
//! It makes the libraries itself. Each names a few others in its list, and does what this program does for it.
//!
//! Who needs it: Node's addons, which libuv loads with `LoadLibraryExW` in `uv_dlopen` (`src/win/dl.c`, Node v26.15.1). An addon may load others as it begins.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, GENERIC_WRITE, HANDLE, HMODULE,
    INVALID_HANDLE_VALUE,
};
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
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcessId, GetCurrentThread,
    GetCurrentThreadId, ResumeThread, SetEvent, WaitForSingleObject, CREATE_SUSPENDED,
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

// The libraries.

/// What a library does as it begins. The first thread writes it down before each load.
struct Plan {
    /// Which of [`LIBRARIES`] `q.dll` loads. Any other number is none.
    q_loads: AtomicUsize,
    /// The letter of the one that says no.
    says_no: AtomicU32,
}
static PLAN: Plan = Plan {
    q_loads: AtomicUsize::new(NOBODY),
    says_no: AtomicU32::new(0),
};
const NOBODY: usize = 99;
/// Two words: the letter, and the reason or one of ours.
static HEARD: [[AtomicU32; 2]; 64] = [const { [const { AtomicU32::new(0) }; 2] }; 64];
static LINES: AtomicUsize = AtomicUsize::new(0);
/// `q.dll` begins to load the library with this letter, and comes back with it or without.
const CALLS: u32 = 10;
const COMES_BACK: u32 = 11;
const HAS_NOTHING: u32 = 12;
const SAYS_NO: u32 = 13;
/// What `q.dll` has loaded, and the error.
static NESTED: AtomicUsize = AtomicUsize::new(0);
static ERROR: AtomicU32 = AtomicU32::new(0);
/// The threads that this program knows. Windows can have others in it.
static FIRST: AtomicU32 = AtomicU32::new(0);
static SECOND: AtomicU32 = AtomicU32::new(0);
/// With the word `exits`, the library says at once what it hears, because nobody is there to tell it later. This event says that it has begun to begin.
static STARTS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn hears(_: usize, reason: u32, _: *const c_void, letter: u32) -> i32 {
    let me = GetCurrentThreadId();
    if ![&FIRST, &SECOND].iter().any(|its| its.load(SeqCst) == me) {
        return 1;
    }
    let starts = STARTS.load(SeqCst) as HANDLE;
    if !starts.is_null() {
        match reason {
            1 => {
                say!("  the library begins");
                SetEvent(starts);
                // Nobody sets a thread that is still running, so this is always 3 seconds. The program ends as soon as it hears of the event. If that waits for the library, the next line is
                // there, however busy the machine is. If it doesn't, the program is over long before this wait.
                WaitForSingleObject(GetCurrentThread(), 3000);
                say!("  the library has begun")
            }
            0 => say!("  the library hears that the program ends"),
            _ => {}
        }
        return 1;
    }
    notes(letter, reason);
    if reason != 1 {
        return 1;
    }
    if letter == u32::from(b'q') {
        if let Some(library) = LIBRARIES.get(PLAN.q_loads.load(SeqCst)) {
            notes(library.letter.into(), CALLS);
            SetLastError(BEFORE);
            let its = load(library.name);
            ERROR.store(GetLastError(), SeqCst);
            NESTED.store(its as usize, SeqCst);
            let came = if its.is_null() {
                HAS_NOTHING
            } else {
                COMES_BACK
            };
            notes(library.letter.into(), came)
        }
    }
    if letter == PLAN.says_no.load(SeqCst) {
        notes(letter, SAYS_NO);
        return 0;
    }
    1
}
unsafe fn notes(letter: u32, reason: u32) {
    let at = &HEARD[LINES.fetch_add(1, SeqCst) % HEARD.len()];
    at[0].store(letter, SeqCst);
    at[1].store(reason, SeqCst)
}
unsafe fn load(name: &str) -> HMODULE {
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
/// Whatever has been heard since the last time.
#[inline(never)]
unsafe fn tells_all() {
    let all = LINES.swap(0, SeqCst);
    if all > HEARD.len() {
        stops("more was heard than there is room for")
    }
    if all == 0 {
        say!("  nobody hears anything")
    }
    for [letter, reason] in HEARD.iter().take(all) {
        let letter = char::from(letter.load(SeqCst) as u8);
        match reason.load(SeqCst) {
            0 => say!("  {letter} hears that it goes"),
            1 => say!("  {letter} hears that it starts"),
            CALLS => say!("  q loads {letter}.dll"),
            COMES_BACK => say!("  q has {letter}.dll, error {}", ERROR.load(SeqCst)),
            HAS_NOTHING => say!("  q hasn't got {letter}.dll, error {}", ERROR.load(SeqCst)),
            SAYS_NO => say!("  {letter} says no"),
            _ => say!("  {letter} hears of a thread"),
        }
    }
}
struct Library {
    name: &'static str,
    letter: u8,
    /// Which libraries it names. It wants `says` of each.
    names: &'static [&'static str],
    /// What it calls its function.
    offers: &'static str,
    /// If its function is another library's: the text that says so.
    elsewhere: Option<&'static str>,
}
const fn library(name: &'static str, letter: u8, names: &'static [&'static str]) -> Library {
    Library {
        name,
        letter,
        names,
        offers: "says",
        elsewhere: None,
    }
}
static LIBRARIES: [Library; 8] = [
    library("p.dll", b'p', &["q.dll", "r.dll"]),
    library("q.dll", b'q', &[]),
    library("r.dll", b'r', &[]),
    // Nobody else needs it.
    library("s.dll", b's', &[]),
    // It needs the one that waits.
    library("w.dll", b'w', &["p.dll"]),
    // These have points in their names, or what looks like it.
    Library {
        offers: "b.says",
        ..library("a.dll", b'a', &[])
    },
    library("a.b.dll", b'b', &[]),
    Library {
        elsewhere: Some("a.b.says"),
        ..library("f.dll", b'f', &[])
    },
];
const P: usize = 0;
const Q: usize = 1;
const S: usize = 3;
const W: usize = 4;
const A: usize = 5;
const A_B: usize = 6;
const F: usize = 7;
/// Where the first section begins, in the file and in memory, and how long it is in both.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x600;
// What lies where in it.
const ENTRY: usize = 0;
const TELLS: usize = 0x20;
const LISTS: usize = 0x80;
const PAIRS: usize = 0x100;
const EXPORTS: usize = 0x180;
const PLACES: usize = 0x280;
const TEXTS: usize = 0x300;
/// "PE Format": a file with one section.
struct File {
    bytes: [u8; IN_FILE + LONG],
    texts: usize,
    exports_len: u32,
}
static mut FILE: File = File {
    bytes: [0; IN_FILE + LONG],
    texts: TEXTS,
    exports_len: 0,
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
        let says = self.text(0, made.offers);
        // A place inside the list itself isn't a function, but a text that names one.
        let function = match made.elsewhere {
            Some(text) => self.text(0, text),
            None => Self::rva(TELLS),
        };
        let long = if made.elsewhere.is_some() {
            LONG - EXPORTS
        } else {
            52
        };
        self.exports_len = long as u32;
        let at = |more| Self::rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[function, says, 0])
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
        its.places();
        its.heads(made, base);
        its
    }
    fn code(&mut self, letter: u32) {
        // "mov r9d, letter", "mov rax, hears", "jmp rax". The three arguments stay where they are.
        let to = hears as *const () as u64;
        self.put(IN_FILE + ENTRY, &[0x41, 0xb9]);
        self.words(IN_FILE + ENTRY + 2, &[letter]);
        self.put(IN_FILE + ENTRY + 6, &[0x48, 0xb8]);
        self.put(IN_FILE + ENTRY + 8, &to.to_le_bytes());
        self.put(IN_FILE + ENTRY + 16, &[0xff, 0xe0]);
        // "mov eax, letter", "ret".
        self.put(IN_FILE + TELLS, &[0xb8]);
        self.words(IN_FILE + TELLS + 1, &[letter]);
        self.put(IN_FILE + TELLS + 5, &[0xc3]);
    }
    /// No word has to change if it lies elsewhere. The list of places says so with one entry that means nothing.
    fn places(&mut self) {
        self.words(IN_FILE + PLACES, &[IN_MEMORY as u32, 12, 0])
    }
    fn heads(&mut self, made: &Library, base: u64) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        const SECTION: usize = DIRECTORIES + 128;
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        self.put(PE + 4, &0x8664u16.to_le_bytes());
        self.put(PE + 6, &1u16.to_le_bytes());
        self.put(PE + 20, &0xf0u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        self.put(PE + 22, &0x2022u16.to_le_bytes());
        self.put(OPTIONAL, &0x20bu16.to_le_bytes());
        let entry = (IN_MEMORY + ENTRY) as u32;
        let its = [LONG as u32, 0, 0, entry, IN_MEMORY as u32];
        self.words(OPTIONAL + 4, &its);
        self.put(OPTIONAL + 24, &base.to_le_bytes());
        // Alignment, versions, and lengths.
        let long = (2 * IN_MEMORY) as u32;
        let its = [0x1000, 0x200, 6, 0, 6, 0, long, IN_FILE as u32, 0];
        self.words(OPTIONAL + 32, &its);
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.put(OPTIONAL + 72 + 8 * nth, &its.to_le_bytes())
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        self.words(DIRECTORIES, &[Self::rva(EXPORTS), self.exports_len]);
        if !made.names.is_empty() {
            let long = 20 * (made.names.len() + 1);
            self.words(DIRECTORIES + 8, &[Self::rva(LISTS), long as u32])
        }
        self.words(DIRECTORIES + 8 * 5, &[Self::rva(PLACES), 12]);
        // It has code, and can be run, read and written.
        self.put(SECTION, b".all");
        let its = [LONG, IN_MEMORY, LONG, IN_FILE, 0, 0, 0].map(|its| its as u32);
        self.words(SECTION + 8, &its);
        self.words(SECTION + 36, &[0xe000_0020])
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
        its = its.add("carrick_orders_");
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
    writes(
        library.name,
        File::of(library).bytes.as_ptr(),
        IN_FILE + LONG,
    )
}

// The questions.

/// Which of them are there, by their names alone.
unsafe fn who_is_there() {
    for library in &LIBRARIES[..5] {
        let its = GetModuleHandleW(Path::word(library.name).at());
        if !its.is_null() {
            say!("  {} is there", library.name)
        }
    }
}
unsafe fn frees(what: &str, its: HMODULE) {
    SetLastError(BEFORE);
    let said = FreeLibrary(its);
    say!("  {what} is freed: {said} error {}", GetLastError());
    tells_all()
}
/// The program loads `p.dll`, and `q.dll` loads one of the others as it begins. One of them may say no.
#[inline(never)]
unsafe fn asks(q_loads: usize, says_no: u8) {
    let which = &LIBRARIES[q_loads];
    if says_no == 0 {
        say!("q loads {} as it begins", which.name)
    } else {
        say!(
            "q loads {} as it begins, and {} says no",
            which.name,
            char::from(says_no)
        )
    }
    PLAN.q_loads.store(q_loads, SeqCst);
    PLAN.says_no.store(says_no.into(), SeqCst);
    NESTED.store(0, SeqCst);
    SetLastError(BEFORE);
    let its = load(LIBRARIES[P].name);
    let error = GetLastError();
    if its.is_null() {
        say!("  p.dll: not loaded, error {error}")
    } else {
        say!("  p.dll: loaded")
    }
    tells_all();
    who_is_there();
    let nested = NESTED.load(SeqCst) as HMODULE;
    if !nested.is_null() {
        // If it's the address of nothing, this says so.
        frees("what q has loaded", nested)
    }
    if !its.is_null() {
        frees("p.dll", its)
    }
    who_is_there();
}
/// `f.dll` says that its function is `a.b.says`.
#[inline(never)]
unsafe fn sent_on() {
    PLAN.q_loads.store(NOBODY, SeqCst);
    PLAN.says_no.store(0, SeqCst);
    for (what, there) in [
        ("both", &[A, A_B][..]),
        ("only a.dll", &[A]),
        ("only a.b.dll", &[A_B]),
    ] {
        say!("a.b.says, and {what} is there");
        let mut all = [null_mut(); 3];
        for (to, nth) in all.iter_mut().zip(there.iter().chain(&[F])) {
            *to = load(LIBRARIES[*nth].name);
            if to.is_null() {
                stops("one doesn't load")
            }
        }
        LINES.store(0, SeqCst);
        let f = all[there.len()];
        SetLastError(BEFORE);
        let its = GetProcAddress(f, b"says\0".as_ptr());
        let error = GetLastError();
        match its {
            None => say!("  nothing, error {error}"),
            Some(its) => {
                let whose = char::from(its() as u8);
                say!("  it's the function of the one with the letter {whose}")
            }
        }
        tells_all();
        for its in all.into_iter().rev().filter(|its| !its.is_null()) {
            FreeLibrary(its);
        }
        // Whatever came along for this is still there, and would be for the next one.
        for nth in [A, A_B] {
            let its = GetModuleHandleW(Path::word(LIBRARIES[nth].name).at());
            if !its.is_null() {
                say!("  {} is still there", LIBRARIES[nth].name);
                FreeLibrary(its);
            }
        }
        LINES.store(0, SeqCst)
    }
}
unsafe extern "system" fn loads_one(_: *mut c_void) -> u32 {
    // It says nothing after that: the program may be over first or not.
    load(LIBRARIES[S].name);
    0
}
/// The library's folder stays, because nobody is there to take it away.
#[inline(never)]
unsafe fn exits() -> ! {
    say!("the program ends while a library begins");
    makes(&LIBRARIES[S]);
    let starts = CreateEventW(null(), 1, 0, null());
    STARTS.store(starts as usize, SeqCst);
    let mut id = 0;
    let its = CreateThread(
        null(),
        0,
        Some(loads_one),
        null(),
        CREATE_SUSPENDED,
        &mut id,
    );
    if its.is_null() {
        stops("no thread")
    }
    SECOND.store(id, SeqCst);
    ResumeThread(its);
    if WaitForSingleObject(starts, TOO_LONG) != 0 {
        stops("it doesn't begin")
    }
    ExitProcess(40)
}
/// Whether the program was started with a word. There is only one.
unsafe fn has_a_word() -> bool {
    let line = GetCommandLineW();
    let len = (0..).take_while(|&nth| *line.add(nth) != 0).count();
    len >= 6
        && b" exits"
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
        let folder = Path::folder(GetCurrentProcessId());
        CreateDirectoryW(folder.at(), null());
        if has_a_word() {
            exits()
        }
        for library in &LIBRARIES {
            makes(library)
        }
        // First everybody says yes.
        for q_loads in [S, W] {
            asks(q_loads, 0)
        }
        for (q_loads, says_no) in [
            (P, b'q'),
            (W, b'q'),
            (P, b'r'),
            (S, b'r'),
            (S, b's'),
            (S, b'q'),
        ] {
            asks(q_loads, says_no)
        }
        sent_on();
        for library in &LIBRARIES {
            DeleteFileW(Path::of(library.name).at());
        }
        RemoveDirectoryW(folder.at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

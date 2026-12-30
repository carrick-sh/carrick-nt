//! Clean-room x86_64 Windows console fixture asking four things about libraries that a program loads while it runs. Each question has a case beside it whose answer is known, so an answer of "no" means something.
//!
//! - **What can a library still do when it hears that the program ends?** It frees another library, loads a new one, loads one that is there, and asks for one and for its function. The other
//!   library has heard of the end before it, or hasn't yet. One time it does nothing.
//! - **Who waits while a library begins in another thread?** `late_libraries.exe` knows that `GetProcAddress` waits for the library itself. This asks for other libraries, and with other functions. A
//!   load of a new library must wait, and `GetLastError` can't.
//! - **A place whose eight bytes lie on two pages.** Its file says that this word has to move with the library. "PE Format" lists such places page by page, and doesn't say whether one may
//!   reach into the next. The case beside it is a word that lies on one page.
//! - **`GetProcAddress` for a function that another library has.** `late_orders.exe` had the text `a.b.says`, and Windows found nothing, with an `a.dll` that has `b.says` as well as with an
//!   `a.b.dll` that has `says`. It never tried a plain `a.says`, so its file could have been wrong. This one does. A file `a.b` without an ending is new too.
//!
//! For the first question it starts itself again with two words, once for each case. It makes the libraries itself.
//!
//! Who needs it: Node's addons, which libuv loads with `LoadLibraryExW` in `uv_dlopen` (`src/win/dl.c`, Node v26.15.1). An addon hears of the end of the program that has loaded it, and Node has several
//! threads.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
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
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, GetProcAddress, LoadLibraryExW,
    LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_RESERVE, PAGE_NOACCESS};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcessId,
    GetCurrentThreadId, GetExitCodeProcess, ResetEvent, ResumeThread, SetEvent, TerminateProcess,
    WaitForSingleObject, CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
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
const TOO_LONG: u32 = 30_000;
/// Something couldn't be asked, so this is no recording.
unsafe fn stops(why: &str) -> ! {
    say!("{why}, error {}", GetLastError());
    ExitProcess(9)
}

// The libraries.

/// The threads that this program knows. Windows can have others in it.
static FIRST: AtomicU32 = AtomicU32::new(0);
static SECOND: AtomicU32 = AtomicU32::new(0);
/// Where the libraries lie: the folder of the process with this number.
static FOLDER_OF: AtomicU32 = AtomicU32::new(0);
/// What `p.dll` does when it hears that the program ends: a letter, or 0.
static AT_THE_END: AtomicU32 = AtomicU32::new(0);
/// The library that it does this with.
static OTHER: AtomicUsize = AtomicUsize::new(0);
/// `s.dll` says with the first event that it has begun to begin, and waits for the second one.
static BEGINS: AtomicUsize = AtomicUsize::new(0);
static ANSWERED: AtomicUsize = AtomicUsize::new(0);
/// Where `s.dll` lies, as it hears it itself. Nobody else knows it until it has begun.
static ITSELF: AtomicUsize = AtomicUsize::new(0);
/// What its wait said.
static WAITED: AtomicU32 = AtomicU32::new(0);
/// Long enough for any busy machine to answer a call that doesn't wait. One that waits for the library never answers before this is over.
const WHILE_IT_BEGINS: u32 = 10_000;

unsafe extern "system" fn hears(at: usize, reason: u32, third: *const c_void, letter: u32) -> i32 {
    let me = GetCurrentThreadId();
    if ![&FIRST, &SECOND].iter().any(|its| its.load(SeqCst) == me) {
        return 1;
    }
    let ends = AT_THE_END.load(SeqCst);
    let name = char::from(letter as u8);
    if ends != 0 {
        let third = if third.is_null() { 0 } else { 1 };
        match reason {
            0 => say!("  {name} hears that it goes, third {third}"),
            1 => say!("  {name} hears that it starts, third {third}"),
            _ => {}
        }
        if reason == 0 && letter == u32::from(b'p') {
            does_at_the_end(ends as u8)
        }
    } else if letter == u32::from(b's') && reason == 1 {
        ITSELF.store(at, SeqCst);
        SetEvent(BEGINS.load(SeqCst) as HANDLE);
        let its = WaitForSingleObject(ANSWERED.load(SeqCst) as HANDLE, WHILE_IT_BEGINS);
        WAITED.store(its, SeqCst)
    }
    1
}
unsafe fn load(name: &str) -> HMODULE {
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
/// What `q.dll` has, or whoever has the letter.
unsafe fn whose(its: HMODULE, name: *const u8) -> Option<char> {
    GetProcAddress(its, name).map(|its| char::from(its() as u8))
}
#[inline(never)]
unsafe fn does_at_the_end(what: u8) {
    let q = OTHER.load(SeqCst) as HMODULE;
    SetLastError(BEFORE);
    match what {
        b'f' => {
            let said = FreeLibrary(q);
            say!("  p frees q.dll: {said}, error {}", GetLastError());
            is_there()
        }
        b'a' => {
            let its = load("q.dll");
            let error = GetLastError();
            say!(
                "  p loads q.dll again: the same {}, error {error}",
                its == q
            )
        }
        b'g' => {
            // One time for the program's load, and then nobody wants it any more.
            let said = FreeLibrary(q);
            say!("  p frees q.dll: {said}, error {}", GetLastError());
            SetLastError(BEFORE);
            let its = load("q.dll");
            let error = GetLastError();
            say!("  p loads q.dll again: {}, error {error}", !its.is_null())
        }
        b'n' => {
            let its = load("n.dll");
            let error = GetLastError();
            say!("  p loads n.dll: {}, error {error}", !its.is_null())
        }
        b'w' => {
            is_there();
            SetLastError(BEFORE);
            let its = GetProcAddress(q, b"says\0".as_ptr());
            let error = GetLastError();
            // Nobody calls it: this asks only whether Windows still finds it.
            say!(
                "  p finds q.dll's function: {}, error {error}",
                its.is_some()
            )
        }
        _ => say!("  p does nothing"),
    }
}
unsafe fn is_there() {
    SetLastError(BEFORE);
    let its = GetModuleHandleW(Path::word("q.dll").at());
    let error = GetLastError();
    say!("  q.dll is there: {}, error {error}", !its.is_null())
}
struct Library {
    name: &'static str,
    letter: u8,
    /// What it calls its function. Two names are for the same one, and stand in the order of the alphabet.
    offers: &'static [&'static str],
    /// If its function is another library's: the text that says so.
    elsewhere: Option<&'static str>,
    /// Which places in its section hold an address that moves with it.
    moves: &'static [u16],
}
const fn library(name: &'static str, letter: u8) -> Library {
    Library {
        name,
        letter,
        offers: &["says"],
        elsewhere: None,
        moves: &[],
    }
}
/// So far from the beginning of the section, and so of its page. The second reaches four bytes into the next one.
const ON_ONE_PAGE: u16 = 0xff0;
const ON_TWO_PAGES: u16 = 0xffc;
static LIBRARIES: [Library; 11] = [
    // This one does something at the end.
    library("p.dll", b'p'),
    library("q.dll", b'q'),
    library("n.dll", b'n'),
    // This one takes its time to begin.
    library("s.dll", b's'),
    Library {
        moves: &[ON_ONE_PAGE],
        ..library("one.dll", b'1')
    },
    Library {
        moves: &[ON_TWO_PAGES],
        ..library("two.dll", b'2')
    },
    Library {
        offers: &["b.says", "says"],
        ..library("a.dll", b'a')
    },
    library("a.b.dll", b'b'),
    library("a.b", b'c'),
    Library {
        elsewhere: Some("a.says"),
        ..library("f.dll", b'f')
    },
    Library {
        elsewhere: Some("a.b.says"),
        ..library("g.dll", b'g')
    },
];
/// Where the first section begins, in the file and in memory, and how long it is in both. It has two pages.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x2000;
// What lies where in it.
const ENTRY: usize = 0;
const TELLS: usize = 0x20;
const EXPORTS: usize = 0x180;
const PLACES: usize = 0x280;
const TEXTS: usize = 0x300;
/// "PE Format": a file with one section.
struct File {
    bytes: [u8; IN_FILE + LONG],
    texts: usize,
    exports_len: u32,
    places_len: u32,
}
static mut FILE: File = File {
    bytes: [0; IN_FILE + LONG],
    texts: TEXTS,
    exports_len: 0,
    places_len: 0,
};
impl Library {
    fn base(&self) -> u64 {
        0x1_8000_0000 + u64::from(self.letter) * 0x10_0000
    }
}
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
    fn exports(&mut self, made: &Library) {
        let name = self.text(0, made.name);
        let count = made.offers.len();
        // A place inside the list itself isn't a function, but a text that names one.
        let function = match made.elsewhere {
            Some(text) => self.text(0, text),
            None => Self::rva(TELLS),
        };
        let long = if made.elsewhere.is_some() {
            LONG - EXPORTS
        } else {
            56
        };
        self.exports_len = long as u32;
        // The functions, their names, and which name is for which function: always the first.
        let at = |more| Self::rva(EXPORTS + more);
        let names = count as u32;
        let head = [0, 0, 0, name, 1, 1, names, at(40), at(44), at(52)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[function]);
        for (nth, its) in made.offers.iter().enumerate() {
            let its = self.text(0, its);
            self.words(IN_FILE + EXPORTS + 44 + 4 * nth, &[its])
        }
    }
    unsafe fn of(made: &Library) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.bytes.fill(0);
        its.texts = TEXTS;
        its.code(made.letter.into());
        its.exports(made);
        // Each wants another place, so nobody has to move.
        let base = made.base();
        its.places(made, base);
        its.heads(base);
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
    /// Each word that moves holds the address of its own function. The list says where these words are, two bytes for each, and a 0 is behind them. Eight bytes stand before them: the page, and
    /// how long the list is.
    fn places(&mut self, made: &Library, base: u64) {
        let len = 8 + 4 * made.moves.len().max(1);
        self.words(IN_FILE + PLACES, &[IN_MEMORY as u32, len as u32]);
        for (nth, &at) in made.moves.iter().enumerate() {
            let its = base + u64::from(Self::rva(TELLS));
            self.put(IN_FILE + usize::from(at), &its.to_le_bytes());
            // "IMAGE_REL_BASED_DIR64" is 10.
            self.words(IN_FILE + PLACES + 8 + 4 * nth, &[0xa000 | u32::from(at)])
        }
        self.places_len = len as u32
    }
    fn heads(&mut self, base: u64) {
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
        let long = (IN_MEMORY + LONG) as u32;
        let its = [0x1000, 0x200, 6, 0, 6, 0, long, IN_FILE as u32, 0];
        self.words(OPTIONAL + 32, &its);
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.put(OPTIONAL + 72 + 8 * nth, &its.to_le_bytes())
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        self.words(DIRECTORIES, &[Self::rva(EXPORTS), self.exports_len]);
        self.words(DIRECTORIES + 8 * 5, &[Self::rva(PLACES), self.places_len]);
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
        its = its.add("carrick_ends_");
        for nth in (0..8).rev() {
            its = its.digit(process >> (4 * nth))
        }
        its
    }
    fn digit(self, its: u32) -> Path {
        let its = (its & 15) as usize;
        self.add(&"0123456789abcdef"[its..=its])
    }
    unsafe fn of(name: &str) -> Path {
        Path::folder(FOLDER_OF.load(SeqCst)).add("\\").add(name)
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

// A program that ends.

/// Each case is a program of its own. The first letter says what `p.dll` does, and the second whether `q.dll` came before it or after it. Whoever came last hears of the end first.
const CASES: [(&str, &str); 11] = [
    ("xb", "p does nothing, and q came before it"),
    ("fb", "p frees q, which came before it"),
    ("fa", "p frees q, which came after it"),
    ("ab", "p loads q again, which came before it"),
    ("aa", "p loads q again, which came after it"),
    ("gb", "p frees q and loads it again, and it came before p"),
    ("ga", "p frees q and loads it again, and it came after p"),
    ("wb", "p asks for q and its function, and q came before it"),
    ("wa", "p asks for q and its function, and q came after it"),
    ("nb", "p loads a new one, and q came before it"),
    ("na", "p loads a new one, and q came after it"),
];
/// How the program ends if nothing goes wrong.
const ENDS: u32 = 40;
#[inline(never)]
unsafe fn ends_programs() {
    for (word, what) in CASES {
        say!("at the end, {what}");
        let mut name = Path::NONE;
        name.1 = GetModuleFileNameW(null_mut(), name.0.as_mut_ptr(), 300) as usize;
        if name.1 == 0 || name.1 >= 300 {
            stops("the program has no name")
        }
        // The two letters, and whose folder it is.
        let mut line = Path::word("late_ends.exe ").add(word);
        for nth in (0..8).rev() {
            line = line.digit(GetCurrentProcessId() >> (4 * nth))
        }
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        how.dwFlags = STARTF_USESTDHANDLES;
        how.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        how.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
        how.hStdError = GetStdHandle(STD_ERROR_HANDLE);
        let mut its: PROCESS_INFORMATION = zeroed();
        let started = CreateProcessW(
            name.at(),
            line.0.as_mut_ptr(),
            null(),
            null(),
            1,
            0,
            null(),
            null(),
            &how,
            &mut its,
        );
        if started == 0 {
            stops("it doesn't start again")
        }
        CloseHandle(its.hThread);
        if WaitForSingleObject(its.hProcess, TOO_LONG) == 0 {
            let mut code = BEFORE;
            GetExitCodeProcess(its.hProcess, &mut code);
            say!("  the program ended with {code:#x}")
        } else {
            TerminateProcess(its.hProcess, 1);
            WaitForSingleObject(its.hProcess, TOO_LONG);
            say!("  the program doesn't end")
        }
        CloseHandle(its.hProcess);
    }
}
unsafe fn loads_p() {
    if load("p.dll").is_null() {
        stops("p.dll doesn't load")
    }
}
#[inline(never)]
unsafe fn ends(what: u8, order: u8) -> ! {
    // `q.dll` comes before `p.dll`, or after it.
    let before = order == b'b';
    if !before {
        loads_p()
    }
    let q = load("q.dll");
    if q.is_null() {
        stops("q.dll doesn't load")
    }
    OTHER.store(q as usize, SeqCst);
    if before {
        loads_p()
    }
    AT_THE_END.store(what.into(), SeqCst);
    ExitProcess(ENDS)
}

// A library that takes its time.

unsafe extern "system" fn loads_s(_: *mut c_void) -> u32 {
    let its = load("s.dll");
    if its.is_null() {
        stops("s.dll doesn't load")
    }
    0
}
#[derive(Clone, Copy)]
enum Call {
    Error,
    KernelFunction,
    OtherFunction,
    OtherByName,
    OtherAgain,
    OtherFreed,
    ItselfByName,
    ItsFunction,
    New,
}
/// This thread does something while the other one is inside `s.dll`, which begins.
#[inline(never)]
unsafe fn meanwhile(what: &str, call: Call) {
    let [begins, answered] = [&BEGINS, &ANSWERED].map(|its| its.load(SeqCst) as HANDLE);
    ResetEvent(begins);
    ResetEvent(answered);
    let [q, kernel] = [Path::word("q.dll"), Path::word("kernel32.dll")];
    let s = Path::word("s.dll");
    let kernel = GetModuleHandleW(kernel.at());
    let other = load("q.dll");
    if other.is_null() || kernel.is_null() {
        stops("a library isn't there")
    }
    let mut id = 0;
    let its = CreateThread(null(), 0, Some(loads_s), null(), CREATE_SUSPENDED, &mut id);
    if its.is_null() {
        stops("no thread")
    }
    SECOND.store(id, SeqCst);
    ResumeThread(its);
    if WaitForSingleObject(begins, TOO_LONG) != 0 {
        stops("it doesn't begin")
    }
    SetLastError(BEFORE);
    let mut new = null_mut();
    let said = match call {
        Call::Error => GetLastError() == BEFORE,
        Call::KernelFunction => GetProcAddress(kernel, b"Sleep\0".as_ptr()).is_some(),
        Call::OtherFunction => GetProcAddress(other, b"says\0".as_ptr()).is_some(),
        Call::OtherByName => GetModuleHandleW(q.at()) == other,
        Call::OtherAgain => load("q.dll") == other,
        Call::OtherFreed => FreeLibrary(other) != 0,
        Call::ItselfByName => !GetModuleHandleW(s.at()).is_null(),
        Call::ItsFunction => {
            GetProcAddress(ITSELF.load(SeqCst) as HMODULE, b"says\0".as_ptr()).is_some()
        }
        Call::New => {
            new = load("n.dll");
            !new.is_null()
        }
    };
    let error = GetLastError();
    SetEvent(answered);
    if WaitForSingleObject(its, TOO_LONG) != 0 {
        stops("it doesn't end")
    }
    CloseHandle(its);
    SECOND.store(0, SeqCst);
    let when = match WAITED.load(SeqCst) {
        0 => "while the library begins",
        258 => "only when the library has begun",
        _ => stops("a wait went wrong"),
    };
    say!("  {what}: {said}, error {error}, {when}");
    // Nobody is left for the next one.
    if !new.is_null() {
        FreeLibrary(new);
    }
    FreeLibrary(GetModuleHandleW(s.at()));
    for _ in 0..3 {
        let its = GetModuleHandleW(q.at());
        if !its.is_null() {
            FreeLibrary(its);
        }
    }
    for its in [&q, &s] {
        if !GetModuleHandleW(its.at()).is_null() {
            stops("one is still there")
        }
    }
}
#[inline(never)]
unsafe fn who_waits() {
    say!("a library begins in another thread");
    for its in [&BEGINS, &ANSWERED] {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            stops("no event")
        }
        its.store(event as usize, SeqCst)
    }
    for (what, call) in [
        ("GetLastError", Call::Error),
        ("a load of a new one", Call::New),
        ("kernel32.dll's function", Call::KernelFunction),
        ("another one's function", Call::OtherFunction),
        ("another one by its name", Call::OtherByName),
        ("a load of another one that is there", Call::OtherAgain),
        ("another one is freed", Call::OtherFreed),
        ("the library by its name", Call::ItselfByName),
        ("the library's function", Call::ItsFunction),
    ] {
        meanwhile(what, call)
    }
}

// A word on two pages.

#[inline(never)]
unsafe fn moves(library: &Library) {
    let Some(&at) = library.moves.first() else {
        stops("nothing moves")
    };
    say!("an address at {at:#x} of a page");
    // Somebody is at the place that it wants, so it has to move.
    let base = library.base();
    if VirtualAlloc(base as *const c_void, 0x1_0000, MEM_RESERVE, PAGE_NOACCESS).is_null() {
        say!("  its place is taken already, error {}", GetLastError())
    }
    SetLastError(BEFORE);
    let its = load(library.name);
    if its.is_null() {
        return say!("  not loaded, error {}", GetLastError());
    }
    let word = (its as *const u8)
        .add(IN_MEMORY + usize::from(at))
        .cast::<u64>()
        .read_unaligned();
    let tells = u64::from(File::rva(TELLS));
    let its = its as u64;
    let what = if its == base {
        "the library hasn't moved"
    } else if word == its + tells {
        "it has moved with the library"
    } else if word == base + tells {
        "it says what the file says"
    } else if word as u32 == (its + tells) as u32 {
        "only the four bytes on the first page have moved"
    } else {
        "it says something else"
    };
    say!("  {what}")
}

// A function that another library has.

/// The one that is asked has nothing itself, and names another one.
#[inline(never)]
unsafe fn sent_on(text: &str, asked: &str, there: &str) {
    say!("{text}, and {there} is there");
    let other = load(there);
    let its = load(asked);
    if other.is_null() || its.is_null() {
        stops("one doesn't load")
    }
    SetLastError(BEFORE);
    let whose = whose(its, b"says\0".as_ptr());
    let error = GetLastError();
    match whose {
        None => say!("  nothing, error {error}"),
        Some(letter) => say!("  the function of the one with the letter {letter}"),
    }
    FreeLibrary(its);
    FreeLibrary(other);
    for name in ["a.dll", "a.b.dll", "a.b."] {
        // A point at the end says that a name has no ending.
        let its = GetModuleHandleW(Path::word(name).at());
        if !its.is_null() {
            say!("  {name} is still there");
            FreeLibrary(its);
        }
    }
}

/// Behind the program's name: two letters and eight digits, or nothing.
unsafe fn words() -> Option<([u8; 2], u32)> {
    let line = GetCommandLineW();
    let len = (0..).take_while(|&nth| *line.add(nth) != 0).count();
    let at = |back: usize| *line.add(len - back) as u8;
    if len < 11 || at(11) != b' ' {
        return None;
    }
    let mut folder = 0;
    for back in (1..=8).rev() {
        let digit = (at(back) as char).to_digit(16)?;
        folder = folder << 4 | digit
    }
    Some(([at(10), at(9)], folder))
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        FIRST.store(GetCurrentThreadId(), SeqCst);
        // Nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        if let Some(([what, order], folder)) = words() {
            FOLDER_OF.store(folder, SeqCst);
            ends(what, order)
        }
        FOLDER_OF.store(GetCurrentProcessId(), SeqCst);
        let folder = Path::folder(GetCurrentProcessId());
        CreateDirectoryW(folder.at(), null());
        for library in &LIBRARIES {
            makes(library)
        }
        ends_programs();
        who_waits();
        for library in LIBRARIES.iter().filter(|its| !its.moves.is_empty()) {
            moves(library)
        }
        sent_on("a.says", "f.dll", "a.dll");
        for there in ["a.dll", "a.b.dll", "a.b"] {
            sent_on("a.b.says", "g.dll", there)
        }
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

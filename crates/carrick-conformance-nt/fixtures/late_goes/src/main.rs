//! Clean-room x86_64 Windows console fixture asking what is still known of a library while it goes, and what the program itself is as a library. Each question has a case beside it whose answer
//! is known, so an answer of "no" means something.
//!
//! - **What can a library learn about itself when it hears that it goes?** It asks for itself by its name and by an address inside of it, for its own function, and for the name of its file. It asks the
//!   same as it begins, and the program asks while the library is there and when it has gone.
//! - **What does another thread hear meanwhile?** The last `FreeLibrary` runs in a second thread. The library waits inside until the first thread has its answer, or for ten seconds. `GetLastError` can't
//!   wait, and a load of a new library must.
//! - **Is the program a library?** It loads itself, by its name alone and by its whole path, and frees itself. `GetModuleHandleW` without a name says where it is, and a file that isn't there says how a
//!   "no" looks.
//!
//! It makes the libraries itself.
//!
//! Who needs it: Node's addons, which libuv loads with `LoadLibraryExW` and frees with `FreeLibrary` (`src/win/dl.c`, Node v26.15.1). An addon is linked with C++ code whose destructors run when it goes, and
//! Node has several threads.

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
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW, GetProcAddress, LoadLibraryExW,
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcessId, GetCurrentThreadId, ResetEvent,
    ResumeThread, SetEvent, WaitForSingleObject, CREATE_SUSPENDED,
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
/// Whether `x.dll` asks for itself as it hears something.
static ASKS: AtomicU32 = AtomicU32::new(0);
/// `x.dll` says with the first event that it goes, and waits for the second one. Null, and it does neither.
static GOES: AtomicUsize = AtomicUsize::new(0);
static ANSWERED: AtomicUsize = AtomicUsize::new(0);
/// What its wait said.
static WAITED: AtomicU32 = AtomicU32::new(0);
/// How often `x.dll` has heard that it begins.
static BEGUN: AtomicU32 = AtomicU32::new(0);
/// Long enough for any busy machine to answer a call that doesn't wait. One that waits for the library never answers before this is over.
const WHILE_IT_GOES: u32 = 10_000;

unsafe extern "system" fn hears(at: usize, reason: u32, third: *const c_void, letter: u32) -> i32 {
    let me = GetCurrentThreadId();
    let known = [&FIRST, &SECOND].iter().any(|its| its.load(SeqCst) == me);
    if !known || letter != u32::from(b'x') {
        return 1;
    }
    if reason == 1 {
        BEGUN.fetch_add(1, SeqCst);
    }
    if ASKS.load(SeqCst) != 0 && reason <= 1 {
        let what = if reason == 1 { "begins" } else { "goes" };
        say!("the library {what}, third {}", u32::from(!third.is_null()));
        asks(at as HMODULE);
        its_function(at as HMODULE);
    }
    let goes = GOES.load(SeqCst) as HANDLE;
    if reason == 0 && !goes.is_null() {
        SetEvent(goes);
        let its = WaitForSingleObject(ANSWERED.load(SeqCst) as HANDLE, WHILE_IT_GOES);
        WAITED.store(its, SeqCst)
    }
    1
}
const X: &str = "x.dll";
const Q: &str = "q.dll";
const N: &str = "n.dll";
/// Whom these two are about.
fn whose(its: HMODULE, meant: HMODULE) -> &'static str {
    if its.is_null() {
        "nobody"
    } else if its == meant {
        "the same"
    } else {
        "another one"
    }
}
/// Which library an address belongs to. Nobody counts that.
unsafe fn by_address(at: *const u8) -> HMODULE {
    let mut its = null_mut();
    let how = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    if GetModuleHandleExW(how, at.cast(), &mut its) == 0 {
        return null_mut();
    }
    its
}
/// For `x.dll`, by everything but its function. The library may have gone.
#[inline(never)]
unsafe fn asks(x: HMODULE) {
    SetLastError(BEFORE);
    let its = GetModuleHandleW(Path::word(X).at());
    let error = GetLastError();
    say!("  by its name: {}, error {error}", whose(its, x));
    SetLastError(BEFORE);
    let its = by_address((x as *const u8).wrapping_add(IN_MEMORY + TELLS));
    let error = GetLastError();
    say!("  by an address: {}, error {error}", whose(its, x));
    SetLastError(BEFORE);
    let mut name = Path::NONE;
    let len = GetModuleFileNameW(x, name.0.as_mut_ptr(), 300);
    let error = GetLastError();
    say!(
        "  its file: {}, error {error}",
        if len == 0 {
            "no name"
        } else if name.is(&Path::of(X)) {
            "its path"
        } else {
            "another path"
        }
    )
}
/// Only while it's in memory.
#[inline(never)]
unsafe fn its_function(x: HMODULE) {
    SetLastError(BEFORE);
    let its = GetProcAddress(x, b"says\0".as_ptr());
    let error = GetLastError();
    let is_its = its.map(|its| its as usize) == Some(x as usize + IN_MEMORY + TELLS);
    say!("  its function: {is_its}, error {error}")
}
unsafe fn load(name: &str) -> HMODULE {
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
struct Library {
    name: &'static str,
    letter: u8,
}
const fn library(name: &'static str, letter: u8) -> Library {
    Library { name, letter }
}
static LIBRARIES: [Library; 3] = [library(X, b'x'), library(Q, b'q'), library(N, b'n')];
/// Where the first section begins, in the file and in memory, and how long it is in both.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x1000;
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
    /// One function, one name, and which is for which.
    fn exports(&mut self, made: &Library) {
        let (name, says) = (self.text(0, made.name), self.text(0, "says"));
        self.exports_len = 50;
        let at = |more| Self::rva(EXPORTS + more);
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        self.words(IN_FILE + EXPORTS, &head);
        self.words(IN_FILE + EXPORTS + 40, &[Self::rva(TELLS), says])
    }
    unsafe fn of(made: &Library) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.bytes.fill(0);
        its.texts = TEXTS;
        its.code(made.letter.into());
        its.exports(made);
        // Each wants another place, so nobody has to move.
        let base = made.base();
        its.places();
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
    /// No word moves with the file: twice such a filler. Eight bytes stand before them: the page, and how long the list is.
    fn places(&mut self) {
        self.words(IN_FILE + PLACES, &[IN_MEMORY as u32, 12, 0]);
        self.places_len = 12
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
    /// Letters are the same if they differ only in their size.
    fn is(&self, other: &Path) -> bool {
        let small = |its: &u16| match *its {
            its @ 65..=90 => its + 32,
            its => its,
        };
        self.0.iter().map(small).eq(other.0.iter().map(small))
    }
    /// Each process has its own.
    unsafe fn folder() -> Path {
        let process = GetCurrentProcessId();
        let mut its = Path::NONE;
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its = its.add("carrick_goes_");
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
        Path::folder().add("\\").add(name)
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

/// One thread does it all.
#[inline(never)]
unsafe fn alone() {
    ASKS.store(1, SeqCst);
    let x = load(X);
    if x.is_null() {
        stops("x.dll doesn't load")
    }
    say!("the library is there");
    asks(x);
    its_function(x);
    SetLastError(BEFORE);
    let said = FreeLibrary(x);
    let error = GetLastError();
    say!("the library has gone: {said}, error {error}");
    // Nobody may read its memory now, so nobody asks for its function.
    asks(x);
    ASKS.store(0, SeqCst)
}
unsafe extern "system" fn frees_x(x: *mut c_void) -> u32 {
    FreeLibrary(x) as u32
}
#[derive(Clone, Copy)]
enum Call {
    Error,
    New,
    OtherFunction,
    ByName,
    ByAddress,
    ItsFile,
    ItsFunction,
    Again,
    FreedAgain,
}
/// This thread does something while the other one is inside `x.dll`, which goes.
#[inline(never)]
unsafe fn meanwhile(what: &str, call: Call) {
    let [goes, answered] = [&GOES, &ANSWERED].map(|its| {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            stops("no event")
        }
        its.store(event as usize, SeqCst);
        event
    });
    let [other, x] = [load(Q), load(X)];
    if other.is_null() || x.is_null() {
        stops("a library doesn't load")
    }
    let mut id = 0;
    let its = CreateThread(null(), 0, Some(frees_x), x, CREATE_SUSPENDED, &mut id);
    if its.is_null() {
        stops("no thread")
    }
    SECOND.store(id, SeqCst);
    ResumeThread(its);
    if WaitForSingleObject(goes, TOO_LONG) != 0 {
        stops("it doesn't go")
    }
    let begun = BEGUN.load(SeqCst);
    let mut name = Path::NONE;
    let mut new = null_mut();
    SetLastError(BEFORE);
    let said = match call {
        Call::Error => "nothing",
        Call::New => {
            new = load(N);
            if new.is_null() {
                "not loaded"
            } else {
                "loaded"
            }
        }
        Call::OtherFunction => {
            let its = GetProcAddress(other, b"says\0".as_ptr());
            found(its.is_some())
        }
        Call::ByName => whose(GetModuleHandleW(Path::word(X).at()), x),
        Call::ByAddress => {
            let its = by_address((x as *const u8).wrapping_add(IN_MEMORY + TELLS));
            whose(its, x)
        }
        Call::ItsFile => found(GetModuleFileNameW(x, name.0.as_mut_ptr(), 300) != 0),
        Call::ItsFunction => found(GetProcAddress(x, b"says\0".as_ptr()).is_some()),
        Call::Again => {
            new = load(X);
            // Where it lies then is a matter of luck.
            if new.is_null() {
                "not loaded"
            } else {
                "loaded"
            }
        }
        Call::FreedAgain => {
            if FreeLibrary(x) == 0 {
                "refused"
            } else {
                "it says yes"
            }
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
        0 => "while the library goes",
        258 => "only when its function has ended",
        _ => stops("a wait went wrong"),
    };
    say!("  {what}: {said}, error {error}, {when}");
    if BEGUN.load(SeqCst) != begun {
        say!("  the library has begun once more")
    }
    // Nobody is left for the next one, and nobody waits any more.
    for its in [&GOES, &ANSWERED] {
        CloseHandle(its.swap(0, SeqCst) as HANDLE);
    }
    if !new.is_null() {
        FreeLibrary(new);
    }
    FreeLibrary(other);
    for its in [X, Q, N] {
        if !GetModuleHandleW(Path::word(its).at()).is_null() {
            say!("  {its} is still there");
            FreeLibrary(GetModuleHandleW(Path::word(its).at()));
        }
    }
}
fn found(its: bool) -> &'static str {
    if its {
        "found"
    } else {
        "nothing"
    }
}
#[inline(never)]
unsafe fn from_another_thread() {
    say!("a library goes in another thread");
    for (what, call) in [
        ("GetLastError", Call::Error),
        ("a load of a new one", Call::New),
        ("another one's function", Call::OtherFunction),
        ("the library by its name", Call::ByName),
        ("the library by an address", Call::ByAddress),
        ("the library's file", Call::ItsFile),
        ("the library is loaded again", Call::Again),
        ("the library is freed again", Call::FreedAgain),
        // The last one: if it reads the library's memory after that has gone, the program ends here.
        ("the library's function", Call::ItsFunction),
    ] {
        meanwhile(what, call)
    }
}
const THIS: &str = "late_goes.exe";
/// The program as a library.
#[inline(never)]
unsafe fn itself() {
    let this = GetModuleHandleW(null());
    let mut path = Path::NONE;
    path.1 = GetModuleFileNameW(null_mut(), path.0.as_mut_ptr(), 300) as usize;
    if path.1 == 0 || path.1 >= 300 {
        stops("the program has no name")
    }
    let own = Path::word(THIS);
    say!("the program is asked for");
    SetLastError(BEFORE);
    let its = GetModuleHandleW(own.at());
    let error = GetLastError();
    say!("  by its name: {}, error {error}", whose(its, this));
    SetLastError(BEFORE);
    let its = by_address(mainCRTStartup as *const u8);
    let error = GetLastError();
    say!("  by an address: {}, error {error}", whose(its, this));
    let nobody = Path::word("nobody.exe");
    for (what, name, how) in [
        ("a file that isn't there", &nobody, 0),
        ("its name alone", &own, 0),
        ("its whole path", &path, LOAD_WITH_ALTERED_SEARCH_PATH),
    ] {
        SetLastError(BEFORE);
        let its = LoadLibraryExW(name.at(), null_mut(), how);
        let error = GetLastError();
        say!("  loaded by {what}: {}, error {error}", whose(its, this));
        if !its.is_null() {
            SetLastError(BEFORE);
            let said = FreeLibrary(its);
            let error = GetLastError();
            say!("  and freed: {said}, error {error}")
        }
    }
    // Once more than it was loaded. It's there all the same, because it says so itself.
    SetLastError(BEFORE);
    let said = FreeLibrary(this);
    let error = GetLastError();
    say!("  freed once more: {said}, error {error}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        FIRST.store(GetCurrentThreadId(), SeqCst);
        // Nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let folder = Path::folder();
        CreateDirectoryW(folder.at(), null());
        for library in &LIBRARIES {
            makes(library)
        }
        alone();
        itself();
        from_another_thread();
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

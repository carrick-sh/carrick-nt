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
//! shows whether Windows has written one.
//!
//! **It runs twice as somebody else:** once as it is, with a `.tls` list of its own, and once as a copy of its file in which the head doesn't name that list.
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
    let at = &HEARD[LINES.fetch_add(1, SeqCst) % HEARD.len()];
    at[0].store(letter, SeqCst);
    at[1].store(reason, SeqCst);
    at[2].store(GetCurrentThreadId(), SeqCst);
    1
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
    /// Whether its list has a section of its own.
    apart: bool,
}
static ALL: [Library; 2] = [
    Library {
        name: "one.dll",
        letter: b'o',
        apart: false,
    },
    Library {
        name: "two.dll",
        letter: b't',
        apart: true,
    },
];
/// Where the first section begins, in the file and in memory, and how long it is in both.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x200;
// What lies where in it.
const ENTRY: usize = 0;
const LIST: usize = 0x20;
const PLACES: usize = 0x80;
const TLS: usize = 0x100;
/// What each thread's data begins with.
const OF_THE_FILE: u64 = 4711;
impl Library {
    /// Where its list begins, in memory.
    const fn tls(&self) -> usize {
        if self.apart {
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
struct File([u8; IN_FILE + 2 * LONG]);
static mut FILE: File = File([0; IN_FILE + 2 * LONG]);
impl File {
    fn put(&mut self, at: usize, its: &[u8]) {
        self.0[at..at + its.len()].copy_from_slice(its)
    }
    fn words(&mut self, at: usize, all: &[u32]) {
        for (nth, its) in all.iter().enumerate() {
            self.put(at + 4 * nth, &its.to_le_bytes())
        }
    }
    unsafe fn of(made: &Library) -> &'static File {
        let its = &mut *addr_of_mut!(FILE);
        its.0.fill(0);
        its.code(made.letter.into());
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
    }
    /// Eight bytes of data for each thread, a number, and a list with one function. The words that are addresses are in the list of places too.
    fn tls(&mut self, made: &Library, base: u64) {
        let va = |more: usize| base + (made.tls() + more) as u64;
        let words = [
            va(64),
            va(72),
            va(72),
            va(40),
            0,
            base + (IN_MEMORY + LIST) as u64,
            0,
            0,
            OF_THE_FILE,
            IN_THE_FILE.into(),
        ];
        let in_file = if made.apart {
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
        let sections = 1 + usize::from(made.apart);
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
        self.words(DIRECTORIES + 8 * 5, &[(IN_MEMORY + PLACES) as u32, 20]);
        self.words(DIRECTORIES + 8 * 9, &[made.tls() as u32, 40]);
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
/// The two libraries, for the threads.
static HANDLES: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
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
    for (nth, library) in ALL.iter().enumerate() {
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
            say!("    {name}: {}", its.read_volatile());
            its.write_volatile(5)
        }
    }
}

// The questions.

unsafe fn loads(nth: usize) {
    let library = &ALL[nth];
    SetLastError(BEFORE);
    let its = LoadLibraryExW(
        Path::of(library.name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    );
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
        say!("  {} is freed: {said} error {error}", ALL[nth].name);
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
    for (nth, library) in ALL.iter().enumerate() {
        writes(
            library.name,
            File::of(library).0.as_ptr(),
            IN_FILE + 2 * LONG,
        );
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
    if number != IN_THE_FILE {
        say!(
            "  the program's own data is {}",
            data(number).read_volatile()
        )
    }
    let folder = Path::folder(GetCurrentProcessId());
    for library in &ALL {
        DeleteFileW(Path::of(library.name).at());
    }
    RemoveDirectoryW(folder.at());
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
        DeleteFileW(Path::of(COPY).at());
        RemoveDirectoryW(Path::folder(GetCurrentProcessId()).at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

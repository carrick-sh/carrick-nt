//! Clean-room x86_64 Windows console fixture asking what a library's file needs so that Windows takes care of its `.tls` list when a program loads it while it runs.
//!
//! "PE Format" says in "The .tls Section": "starting with Windows Vista, improvements were made to the Windows loader to better support the dynamic loading of DLLs with static
//! TLS". `late_data.exe` made three such files by hand, and Windows gave none of them a number. So something is missing in those files, and this program finds out what.
//!
//! **`linked.dll` is this program's own file.** A compiler and a linker have made it, with the `.tls` list, and it has never been touched by hand but for three things: the head says
//! that it's a library, it begins at `dll_main`, and one word says where it tells what it hears. `apart.dll` is the same without a list of imports.
//!
//! **The others are made by hand,** byte by byte. `plain.dll` is as `one.dll` was. Each of the rest differs from it in one thing, and `all.dll` in all of them.
//!
//! For each: whether it gets a number, whether its own list is called, and what three threads see as its data. One of them is there before the load, one comes after it. Each waits until
//! it's asked, so no line depends on time.
//!
//! Who needs it: Node's addons, which libuv loads with `LoadLibraryExW` in `uv_dlopen` (`src/win/dl.c`, Node v26.15.1).

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    HMODULE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcessId, GetCurrentThreadId, ResumeThread,
    SetEvent, WaitForSingleObject, CREATE_SUSPENDED,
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

// What the program has, and its copy too.

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u64,
    ends: *const u64,
    index: *const AtomicU32,
    callbacks: *const [Option<Hears>; 2],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
/// What each thread's data begins with.
#[link_section = ".data"]
static FIRST_DATA: u64 = OF_THE_FILE;
const OF_THE_FILE: u64 = 4711;
/// The number that a file has for its data. Windows gives none that is so large to a program with two libraries.
const IN_THE_FILE: u32 = 4321;
static INDEX: AtomicU32 = AtomicU32::new(IN_THE_FILE);
static CALLBACKS: [Option<Hears>; 2] = [Some(in_the_list), None];
type Hears = unsafe extern "system" fn(usize, u32, *const c_void);
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: &FIRST_DATA,
    ends: unsafe { (&raw const FIRST_DATA).add(1) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 4 << 20,
};
/// Where the copy tells what it hears: at [`hears`] of the program. The program writes that into the copy's file. Its own stays as it is, and then nobody is told.
#[link_section = ".data"]
#[used]
static TELLS: AtomicUsize = AtomicUsize::new(1);
#[inline(always)]
unsafe fn tells(image: usize, reason: u32, third: *const c_void, letter: u32) {
    let to = TELLS.load(SeqCst);
    if to != 1 {
        let to: unsafe extern "system" fn(usize, u32, *const c_void, u32) -> i32 =
            core::mem::transmute(to);
        to(image, reason, third, letter);
    }
}
unsafe extern "system" fn in_the_list(image: usize, reason: u32, third: *const c_void) {
    tells(image, reason, third, IN_LIST)
}
/// Where the copy begins. It calls nobody but the program, so it needs no imports.
unsafe extern "system" fn dll_main(image: usize, reason: u32, third: *const c_void) -> i32 {
    tells(image, reason, third, 0);
    1
}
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

// What is heard.

/// The function in its `.tls` list was called, and not its entry point.
const IN_LIST: u32 = 1;
/// Three words: whether it's the list; the reason; and the thread.
static HEARD: [[AtomicU32; 3]; 64] = [const { [const { AtomicU32::new(0) }; 3] }; 64];
static LINES: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn hears(_: usize, reason: u32, _: *const c_void, list: u32) -> i32 {
    // Windows has threads of its own in a program, and nobody asks about those. The ones with a name never run at the same time.
    let me = GetCurrentThreadId();
    if ![&FIRST, &OLD.id, &NEW.id]
        .iter()
        .any(|its| its.load(SeqCst) == me)
    {
        return 1;
    }
    let at = &HEARD[LINES.fetch_add(1, SeqCst) % HEARD.len()];
    at[0].store(list, SeqCst);
    at[1].store(reason, SeqCst);
    at[2].store(me, SeqCst);
    1
}
/// Whatever the threads with a name have heard since the last time, one thread after the other.
unsafe fn tells_all() {
    let all = LINES.swap(0, SeqCst);
    if all > HEARD.len() {
        stops("more was heard than there is room for")
    }
    let names = [
        (&FIRST, "the first thread"),
        (&OLD.id, "the old thread"),
        (&NEW.id, "the new thread"),
    ];
    for (id, who) in names {
        for [list, reason, thread] in HEARD.iter().take(all) {
            if thread.load(SeqCst) != id.load(SeqCst) {
                continue;
            }
            let whose = if list.load(SeqCst) == IN_LIST {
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
            say!("  {whose} hears: {why}, {who}")
        }
    }
}

// The libraries.

/// How a file made by hand differs from `plain.dll`.
#[derive(Clone, Copy)]
struct Differs {
    /// It imports one function of `kernel32.dll`, and never calls it.
    imports: bool,
    /// Its number is 0 in the file.
    has_zero: bool,
    /// The list of places is in a section called `.reloc`.
    places_apart: bool,
    /// The `.tls` list and its data are in a section called `.data`, and nobody can write into the code.
    data_apart: bool,
    /// The list says that its data lies at a multiple of 8.
    is_aligned: bool,
}
const PLAIN: Differs = Differs {
    imports: false,
    has_zero: false,
    places_apart: false,
    data_apart: false,
    is_aligned: false,
};
enum Made {
    /// The linker has made it. With its list of imports, or without.
    Linked(bool),
    ByHand(Differs),
}
struct Library {
    name: &'static str,
    is: &'static str,
    made: Made,
}
const fn by_hand(name: &'static str, is: &'static str, its: Differs) -> Library {
    Library {
        name,
        is,
        made: Made::ByHand(its),
    }
}
static LIBRARIES: [Library; 9] = [
    Library {
        name: "linked.dll",
        is: "a linker has made it",
        made: Made::Linked(true),
    },
    Library {
        name: "apart.dll",
        is: "the same without a list of imports",
        made: Made::Linked(false),
    },
    by_hand("plain.dll", "made by hand", PLAIN),
    by_hand(
        "imports.dll",
        "it imports something",
        Differs {
            imports: true,
            ..PLAIN
        },
    ),
    by_hand(
        "zero.dll",
        "its number is 0 in the file",
        Differs {
            has_zero: true,
            ..PLAIN
        },
    ),
    by_hand(
        "reloc.dll",
        "its places have a section",
        Differs {
            places_apart: true,
            ..PLAIN
        },
    ),
    by_hand(
        "data.dll",
        "its data has a section",
        Differs {
            data_apart: true,
            ..PLAIN
        },
    ),
    by_hand(
        "aligned.dll",
        "its list says where data lies",
        Differs {
            is_aligned: true,
            ..PLAIN
        },
    ),
    by_hand(
        "all.dll",
        "all five at once",
        Differs {
            imports: true,
            has_zero: true,
            places_apart: true,
            data_apart: true,
            is_aligned: true,
        },
    ),
];
/// How long one section is, in the file and in memory. In the file each has the place behind the one before.
const LONG: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
/// The sections: code, data, places.
const CODE: usize = 0;
const DATA: usize = 1;
const PLACES: usize = 2;
// What lies where in the first one.
const ENTRY: usize = 0;
const LIST: usize = 0x20;
const LISTS: usize = 0x80;
const PAIRS: usize = 0x100;
const EXPORTS: usize = 0x180;
const TEXTS: usize = 0x300;
// And where these begin, whichever section they are in.
const TLS: usize = 0x200;
const ALL_PLACES: usize = 0x280;
const HEADS: usize = 0x400;
/// Room for any of the files.
static mut FILE: [u8; 0x1_0000] = [0; 0x1_0000];
/// "PE Format": a file.
struct File {
    bytes: &'static mut [u8],
    len: usize,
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
    fn word(&self, at: usize) -> usize {
        let its = &self.bytes[at..at + 4];
        u32::from_le_bytes([its[0], its[1], its[2], its[3]]) as usize
    }
}
impl Differs {
    /// Where a place is that lies in this section, in memory. What has no section of its own is with the code.
    fn rva(&self, section: usize, at: usize) -> usize {
        let has_its_own = match section {
            DATA => self.data_apart,
            PLACES => self.places_apart,
            _ => false,
        };
        (1 + if has_its_own { section } else { CODE }) * IN_MEMORY + at
    }
    /// The same place in the file.
    fn at(&self, section: usize, at: usize) -> usize {
        HEADS + (self.rva(section, at) / IN_MEMORY - 1) * LONG + at
    }
    fn file(&self, to: &mut File) {
        const BASE: u64 = 0x1_8000_0000;
        let code = |at| self.rva(CODE, at) as u32;
        // "mov r9d, list", "mov rax, hears", "jmp rax". The three arguments stay where they are.
        for (at, list) in [(ENTRY, 0), (LIST, IN_LIST)] {
            let at = self.at(CODE, at);
            to.put(at, &[0x41, 0xb9]);
            to.words(at + 2, &[list]);
            to.put(at + 6, &[0x48, 0xb8]);
            to.put(at + 8, &(hears as *const () as u64).to_le_bytes());
            to.put(at + 16, &[0xff, 0xe0])
        }
        to.put(
            self.at(CODE, TEXTS),
            b"all.dll\0says\0\0\0\0GetCurrentThreadId\0kernel32.dll\0",
        );
        let text = |at| code(TEXTS + at);
        let exports = [
            0,
            0,
            0,
            text(0),
            1,
            1,
            1,
            code(EXPORTS + 40),
            code(EXPORTS + 44),
            code(EXPORTS + 48),
        ];
        to.words(self.at(CODE, EXPORTS), &exports);
        to.words(self.at(CODE, EXPORTS + 40), &[code(ENTRY), text(8), 0]);
        // Until the library starts, both lists say the same: a number of two bytes, and then the name.
        to.words(self.at(CODE, PAIRS), &[text(14), 0, 0, 0, text(14), 0]);
        to.words(
            self.at(CODE, LISTS),
            &[code(PAIRS), 0, 0, text(35), code(PAIRS + 16)],
        );

        // The `.tls` list, and behind it a list with one function, eight bytes of data, and the number.
        let va = |at| BASE + self.rva(DATA, TLS + at) as u64;
        let number = if self.has_zero { 0 } else { IN_THE_FILE };
        let kind = if self.is_aligned { 4 << 20 } else { 0 };
        let words = [
            va(64),
            va(72),
            va(72),
            va(40),
            kind << 32,
            BASE + u64::from(code(LIST)),
            0,
            0,
            OF_THE_FILE,
            number.into(),
        ];
        for (nth, its) in words.iter().enumerate() {
            to.put(self.at(DATA, TLS) + 8 * nth, &its.to_le_bytes())
        }
        let page = self.rva(DATA, 0);
        let places = self.at(PLACES, ALL_PLACES);
        to.words(places, &[page as u32, 8 + 2 * 6]);
        for (nth, word) in [0, 1, 2, 3, 5].iter().enumerate() {
            let place = 0xa000 | (TLS + 8 * word) as u16;
            to.put(places + 8 + 2 * nth, &place.to_le_bytes())
        }

        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        const SECTION: usize = DIRECTORIES + 128;
        to.put(0, b"MZ");
        to.words(0x3c, &[PE as u32]);
        to.put(PE, b"PE\0\0");
        // For x86-64, with three sections. Whatever has none of its own leaves that one empty but for zeros.
        to.words(PE + 4, &[3 << 16 | 0x8664]);
        // The optional head's length. "IMAGE_FILE_EXECUTABLE_IMAGE", "IMAGE_FILE_LARGE_ADDRESS_AWARE" and "IMAGE_FILE_DLL".
        to.words(PE + 20, &[0x2022 << 16 | 0xf0]);
        to.words(
            OPTIONAL,
            &[0x20b, LONG as u32, 2 * LONG as u32, 0, code(ENTRY), code(0)],
        );
        to.put(OPTIONAL + 24, &BASE.to_le_bytes());
        // Alignment, versions, and lengths.
        let its = [
            0x1000,
            0x200,
            6,
            0,
            6,
            0,
            4 * IN_MEMORY as u32,
            HEADS as u32,
            0,
        ];
        to.words(OPTIONAL + 32, &its);
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        to.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        to.words(
            OPTIONAL + 72,
            &[0x10_0000, 0, 0x1000, 0, 0x10_0000, 0, 0x1000, 0],
        );
        to.words(OPTIONAL + 104, &[0, 16]);
        to.words(DIRECTORIES, &[code(EXPORTS), 52]);
        if self.imports {
            to.words(DIRECTORIES + 8, &[code(LISTS), 40]);
            to.words(DIRECTORIES + 8 * 12, &[code(PAIRS + 16), 16])
        }
        to.words(
            DIRECTORIES + 8 * 5,
            &[self.rva(PLACES, ALL_PLACES) as u32, 20],
        );
        to.words(DIRECTORIES + 8 * 9, &[self.rva(DATA, TLS) as u32, 40]);
        // What the sections are for: code that can be run and read, and also written if the data is there; data; and places that nobody needs later.
        let kind = if self.data_apart {
            0x6000_0020
        } else {
            0xe000_0020
        };
        let all: [(&[u8], u32); 3] = [
            (b".text", kind),
            (b".data", 0xc000_0040),
            (b".reloc", 0x4200_0040),
        ];
        for (nth, (name, kind)) in all.iter().enumerate() {
            let at = SECTION + 40 * nth;
            to.put(at, name);
            let its = [LONG, (1 + nth) * IN_MEMORY, LONG, HEADS + nth * LONG];
            to.words(at + 8, &its.map(|its| its as u32));
            to.words(at + 36, &[*kind])
        }
        to.len = HEADS + 3 * LONG
    }
}
/// This program's own file, as a library.
unsafe fn linked(to: &mut File, has_imports: bool) {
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
    let mut read = 0;
    ReadFile(
        from,
        to.bytes.as_mut_ptr(),
        to.bytes.len() as u32,
        &mut read,
        null_mut(),
    );
    CloseHandle(from);
    to.len = read as usize;
    if to.len < 0x400 || to.len == to.bytes.len() {
        stops("its own file has another length than it should")
    }
    let pe = to.word(0x3c);
    let its = to.word(pe + 20);
    to.words(pe + 20, &[its as u32 | 0x2000 << 16]);
    let entry = own_rva(dll_main as *const () as usize);
    to.words(pe + 24 + 16, &[entry as u32]);
    if !has_imports {
        to.words(pe + 24 + 112 + 8, &[0, 0]);
        to.words(pe + 24 + 112 + 8 * 12, &[0, 0])
    }
    if to.word(pe + 24 + 112 + 8 * 9 + 4) != 40 {
        stops("its own file has no list")
    }
    // Where the word is in the file, the list of sections says.
    let tells = own_rva(&raw const TELLS as usize);
    let sections = to.word(pe + 4) >> 16;
    let mut is_told = false;
    for nth in 0..sections {
        let at = pe + 24 + 240 + 40 * nth;
        let (memory, long, file) = (to.word(at + 12), to.word(at + 16), to.word(at + 20));
        if (memory..memory + long).contains(&tells) {
            let hears = hears as *const () as u64;
            to.put(file + tells - memory, &hears.to_le_bytes());
            is_told = true
        }
    }
    if !is_told {
        stops("its own file has no place for the word")
    }
}
unsafe fn own_rva(at: usize) -> usize {
    at - GetModuleHandleW(null()) as usize
}
impl Library {
    #[inline(never)]
    unsafe fn makes(&self) {
        let bytes: &'static mut [u8] = &mut *addr_of_mut!(FILE);
        bytes.fill(0);
        let mut to = File { bytes, len: 0 };
        match &self.made {
            Made::Linked(has_imports) => linked(&mut to, *has_imports),
            Made::ByHand(its) => its.file(&mut to),
        }
        writes(self.name, to.bytes.as_ptr(), to.len)
    }
    /// The number that Windows has given it, if it has. No library has 0, because the program itself has a number too.
    unsafe fn number(&self, its: HMODULE) -> Option<u32> {
        let (at, in_file) = match &self.made {
            Made::Linked(_) => (own_rva(&raw const INDEX as usize), IN_THE_FILE),
            Made::ByHand(its) => {
                let in_file = if its.has_zero { 0 } else { IN_THE_FILE };
                (its.rva(DATA, TLS + 72), in_file)
            }
        };
        let number = ((its as usize + at) as *const u32).read_volatile();
        (number != in_file).then_some(number)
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
        its = its.add("carrick_linked_");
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

// The threads.

/// It looks at its data each time it's asked, and ends if there is nothing to look at.
struct Thread {
    id: AtomicU32,
    handle: AtomicUsize,
    asked: AtomicUsize,
    answered: AtomicUsize,
}
static FIRST: AtomicU32 = AtomicU32::new(0);
static OLD: Thread = Thread::NONE;
static NEW: Thread = Thread::NONE;
/// The number of the library that everybody looks at, or [`NOTHING`].
static NUMBER: AtomicU32 = AtomicU32::new(NOTHING);
const NOTHING: u32 = u32::MAX;
impl Thread {
    #[allow(clippy::declare_interior_mutable_const)]
    const NONE: Thread = Thread {
        id: AtomicU32::new(0),
        handle: AtomicUsize::new(0),
        asked: AtomicUsize::new(0),
        answered: AtomicUsize::new(0),
    };
    /// It's there once this comes back, and has heard whatever a thread hears at its start.
    unsafe fn begins(&'static self) {
        for its in [&self.asked, &self.answered] {
            if its.load(SeqCst) == 0 {
                its.store(CreateEventW(null(), 0, 0, null()) as usize, SeqCst)
            }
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
        waits(&self.answered);
    }
    unsafe extern "system" fn runs(this: *mut c_void) -> u32 {
        let this = &*(this as *const Thread);
        loop {
            SetEvent(this.answered.load(SeqCst) as HANDLE);
            waits(&this.asked);
            if NUMBER.load(SeqCst) == NOTHING {
                return 0;
            }
            looks()
        }
    }
    unsafe fn looks(&self, who: &str) {
        say!("  {who}:");
        SetEvent(self.asked.load(SeqCst) as HANDLE);
        waits(&self.answered)
    }
    unsafe fn ends(&self) {
        NUMBER.store(NOTHING, SeqCst);
        SetEvent(self.asked.load(SeqCst) as HANDLE);
        waits(&self.handle);
        CloseHandle(self.handle.load(SeqCst) as HANDLE);
    }
}
unsafe fn waits(on: &AtomicUsize) {
    if WaitForSingleObject(on.load(SeqCst) as HANDLE, TOO_LONG) != 0 {
        stops("a wait doesn't end")
    }
}
/// The data that this thread has. Then it writes there, so that nobody else can have the same.
#[inline(never)]
unsafe fn looks() {
    let its = data(NUMBER.load(SeqCst));
    if its.is_null() {
        say!("    no data")
    } else {
        say!("    {}", its.read_volatile());
        its.write_volatile(5)
    }
}

// The questions.

#[inline(never)]
unsafe fn asks(library: &Library) {
    say!("{}: {}", library.name, library.is);
    library.makes();
    SetLastError(BEFORE);
    let path = Path::of(library.name);
    let its = LoadLibraryExW(path.at(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
    let error = GetLastError();
    if its.is_null() {
        say!("  not loaded, error {error}")
    } else {
        let number = library.number(its);
        match number {
            None => say!("  loaded, and it has no number"),
            Some(_) => say!("  loaded, and it has a number"),
        }
        tells_all();
        NEW.begins();
        if let Some(number) = number {
            NUMBER.store(number, SeqCst);
            say!("  the first thread:");
            looks();
            OLD.looks("the old thread");
            NEW.looks("the new thread");
            say!("  the first thread once more:");
            looks()
        }
        NEW.ends();
        say!("  the new thread has ended");
        tells_all();
        let said = FreeLibrary(its);
        say!("  it's freed: {said}");
        tells_all()
    }
    DeleteFileW(path.at());
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        FIRST.store(GetCurrentThreadId(), SeqCst);
        // Nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let folder = Path::folder(GetCurrentProcessId());
        CreateDirectoryW(folder.at(), null());
        if INDEX.load(SeqCst) == IN_THE_FILE {
            stops("the program has no number itself")
        }
        OLD.begins();
        for library in &LIBRARIES {
            asks(library)
        }
        OLD.ends();
        RemoveDirectoryW(folder.at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

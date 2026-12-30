//! Clean-room x86_64 Windows console fixture asking what Windows does with a list of delayed imports ("Delay-Load Import Tables" in "PE Format"), and with an import that names the program itself.
//!
//! Microsoft's page "Understand the delay load helper function" says that a function inside of the file loads the library at the first call. So Windows may have nothing to do with the list when it loads
//! the file. Nobody has asked it yet. Each question has cases beside it whose answer is known:
//!
//! - **The library that is named isn't there,** or hasn't such a function. In a plain list of imports that is an error, and in a delayed one it may be none.
//! - **The library is there.** A plain list brings it, and puts the function's address into the file's slot. Does a delayed one?
//! - **The list itself is wrong:** it lies nowhere, or the name does.
//! - **The same in a program's file** instead of a library's.
//! - **The import names the program that loads the file.** `GetProcAddress` finds that function in the program, so it's there.
//!
//! It makes the files itself, below the folder for temporary files, and takes them away again.
//!
//! Who needs it: Node's addons. `node-gyp` links them so that they name `node.exe` in a delayed list (`src/win_delay_load_hook.cc` in node-gyp), and libuv loads them with `LoadLibraryExW`.

#![no_std]
#![no_main]

use core::arch::asm;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, GENERIC_WRITE, HMODULE,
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
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetCurrentProcessId, GetExitCodeProcess, TerminateProcess,
    WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW,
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
/// What this program offers to the files that it loads. The linker reads the text.
#[no_mangle]
pub extern "system" fn tells() -> u32 {
    11
}
#[used]
#[link_section = ".drectve"]
static OFFERS: [u8; 15] = *b" /EXPORT:tells ";
const THIS: &str = "late_delayed.exe";

// The files.

/// What a file wants of another one.
#[derive(Clone, Copy)]
enum Wants {
    Nothing,
    /// In its list of imports.
    Plain,
    /// In its list of delayed imports, as the linker makes one.
    Delayed,
    /// The heads say that the delayed list lies behind the end of the file.
    ListNowhere,
    /// The delayed list says that the library's name lies there.
    NameNowhere,
}
struct File {
    /// A program if its ending begins with an `e`. That one ends with 7.
    name: &'static str,
    wants: Wants,
    library: &'static str,
    function: &'static str,
}
const fn file(
    name: &'static str,
    wants: Wants,
    library: &'static str,
    function: &'static str,
) -> File {
    File {
        name,
        wants,
        library,
        function,
    }
}
use Wants::*;
const KERNEL: &str = "kernel32.dll";
const NOBODY: &str = "nobody.dll";
const OTHER: &str = "other.dll";
const OTHER_TOO: &str = "nothing.dll";
static FILES: [File; 18] = [
    file(OTHER_TOO, Nothing, "", ""),
    file(OTHER, Nothing, "", ""),
    file("p_there.dll", Plain, KERNEL, "Sleep"),
    file("d_there.dll", Delayed, KERNEL, "Sleep"),
    file("p_nobody.dll", Plain, NOBODY, "says"),
    file("d_nobody.dll", Delayed, NOBODY, "says"),
    file("p_nothing.dll", Plain, KERNEL, "NobodyHasThis"),
    file("d_nothing.dll", Delayed, KERNEL, "NobodyHasThis"),
    file("p_other.dll", Plain, OTHER, "says"),
    file("d_other.dll", Delayed, OTHER, "says"),
    file("list.dll", ListNowhere, NOBODY, "says"),
    file("name.dll", NameNowhere, NOBODY, "says"),
    file("p_this.dll", Plain, THIS, "tells"),
    file("d_this.dll", Delayed, THIS, "tells"),
    file("nothing.exe", Nothing, "", ""),
    file("p_nobody.exe", Plain, NOBODY, "says"),
    file("d_nobody.exe", Delayed, NOBODY, "says"),
    file("list.exe", ListNowhere, NOBODY, "says"),
];
/// Where the only section begins, in the file and in memory, and how long it is in both.
const IN_FILE: usize = 0x400;
const IN_MEMORY: usize = 0x1000;
const LONG: usize = 0x1000;
// What lies where in it.
const CODE: usize = 0;
const EXPORTS: usize = 0x100;
const PLACES: usize = 0x180;
const LIST: usize = 0x200;
const NAMES: usize = 0x300;
/// Here the function's address goes. In a delayed list the linker lets it say another place in the file until then, and that is an address that moves with the file.
const SLOT: usize = 0x380;
const HANDLE: usize = 0x3c0;
const TEXTS: usize = 0x400;
/// Where the files want to lie. Somebody is there already as a library comes, so each has to move.
const BASE: u64 = 0x1_8000_0000;
/// Behind the end of every file.
const NOWHERE: u32 = 0x0100_0000;
struct Bytes([u8; IN_FILE + LONG]);
static mut BYTES: Bytes = Bytes([0; IN_FILE + LONG]);
fn rva(at: usize) -> u32 {
    (IN_MEMORY + at) as u32
}
impl Bytes {
    fn put(&mut self, at: usize, its: &[u8]) {
        self.0[at..at + its.len()].copy_from_slice(its)
    }
    fn words(&mut self, at: usize, all: &[u32]) {
        for (nth, its) in all.iter().enumerate() {
            self.put(at + 4 * nth, &its.to_le_bytes())
        }
    }
    fn long(&mut self, at: usize, its: u64) {
        self.put(at, &its.to_le_bytes())
    }
    /// The same for a place in the section.
    fn inside(&mut self, at: usize, all: &[u32]) {
        self.words(IN_FILE + at, all)
    }
    unsafe fn of(file: &File) -> &'static Bytes {
        let its = &mut *addr_of_mut!(BYTES);
        its.0.fill(0);
        // "mov eax, 7", "ret".
        its.put(IN_FILE + CODE, &[0xb8, 7, 0, 0, 0, 0xc3]);
        // It offers `says`: one function, one name, and which is for which.
        let at = |more| rva(EXPORTS + more);
        let (name, says) = (rva(TEXTS), rva(TEXTS + 32));
        its.put(IN_FILE + TEXTS, file.name.as_bytes());
        its.put(IN_FILE + TEXTS + 32, b"says");
        let head = [0, 0, 0, name, 1, 1, 1, at(40), at(44), at(48)];
        its.inside(EXPORTS, &head);
        its.inside(EXPORTS + 40, &[rva(CODE), says]);
        // One page, and one place in it: "IMAGE_REL_BASED_DIR64" is 10. The other half of the word is 0, and fills up. If the slot has no address there is none, but twice such a filler.
        let moves = matches!(file.wants, Delayed | ListNowhere | NameNowhere);
        let place = if moves { 0xa000 | SLOT as u32 } else { 0 };
        its.inside(PLACES, &[IN_MEMORY as u32, 12, place]);
        its.wants(file, moves);
        its.heads(file);
        its
    }
    fn wants(&mut self, file: &File, moves: bool) {
        let (library, function) = (TEXTS + 64, TEXTS + 96);
        self.put(IN_FILE + library, file.library.as_bytes());
        // Two bytes before it say where to look first.
        self.put(IN_FILE + function + 2, file.function.as_bytes());
        let name = u64::from(rva(function));
        match file.wants {
            Nothing => {}
            // Where the names are, twice nothing, whose they are, and the slots. Nothing but zeros ends the list.
            Plain => {
                self.inside(LIST, &[rva(NAMES), 0, 0, rva(library), rva(SLOT)]);
                self.long(IN_FILE + NAMES, name);
                self.long(IN_FILE + SLOT, name)
            }
            // "RvaBased", the library, where its handle goes, the slots and the names.
            Delayed | ListNowhere | NameNowhere => {
                let library = match file.wants {
                    NameNowhere => NOWHERE,
                    _ => rva(library),
                };
                let its = [1, library, rva(HANDLE), rva(SLOT), rva(NAMES)];
                self.inside(LIST, &its);
                self.long(IN_FILE + NAMES, name)
            }
        }
        if moves {
            self.long(IN_FILE + SLOT, BASE + u64::from(rva(CODE)))
        }
    }
    fn heads(&mut self, file: &File) {
        const PE: usize = 0x40;
        const OPTIONAL: usize = PE + 24;
        const DIRECTORIES: usize = OPTIONAL + 112;
        const SECTION: usize = DIRECTORIES + 128;
        let is_program = file.name.as_bytes()[file.name.len() - 3] == b'e';
        self.put(0, b"MZ");
        self.words(0x3c, &[PE as u32]);
        self.put(PE, b"PE\0\0");
        self.put(PE + 4, &0x8664u16.to_le_bytes());
        self.put(PE + 6, &1u16.to_le_bytes());
        self.put(PE + 20, &0xf0u16.to_le_bytes());
        // "IMAGE_FILE_EXECUTABLE_IMAGE" and "IMAGE_FILE_LARGE_ADDRESS_AWARE", and "IMAGE_FILE_DLL".
        let kind = if is_program { 0x22u16 } else { 0x2022 };
        self.put(PE + 22, &kind.to_le_bytes());
        self.put(OPTIONAL, &0x20bu16.to_le_bytes());
        // A library has no function of its own that hears anything.
        let entry = if is_program { rva(CODE) } else { 0 };
        let its = [LONG as u32, 0, 0, entry, IN_MEMORY as u32];
        self.words(OPTIONAL + 4, &its);
        self.long(OPTIONAL + 24, BASE);
        // Alignment, versions, and lengths.
        let long = (IN_MEMORY + LONG) as u32;
        let its = [0x1000, 0x200, 6, 0, 6, 0, long, IN_FILE as u32, 0];
        self.words(OPTIONAL + 32, &its);
        // A console, and "it can be moved", "with 64 bits" and "data isn't run".
        self.words(OPTIONAL + 68, &[3 | 0x160 << 16]);
        for (nth, its) in [0x10_0000u64, 0x1000, 0x10_0000, 0x1000].iter().enumerate() {
            self.long(OPTIONAL + 72 + 8 * nth, *its)
        }
        self.words(OPTIONAL + 104, &[0, 16]);
        self.words(DIRECTORIES, &[rva(EXPORTS), 50]);
        self.words(DIRECTORIES + 8 * 5, &[rva(PLACES), 12]);
        match file.wants {
            Nothing => {}
            Plain => self.words(DIRECTORIES + 8, &[rva(LIST), 40]),
            Delayed | NameNowhere => self.words(DIRECTORIES + 8 * 13, &[rva(LIST), 64]),
            ListNowhere => self.words(DIRECTORIES + 8 * 13, &[NOWHERE, 64]),
        }
        // It has code, and can be run, read and written.
        self.put(SECTION, b".all");
        let its = [LONG, IN_MEMORY, LONG, IN_FILE, 0, 0, 0].map(|its| its as u32);
        self.words(SECTION + 8, &its);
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
    unsafe fn folder() -> Path {
        let process = GetCurrentProcessId();
        let mut its = Path::NONE;
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its = its.add("carrick_delayed_");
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

// The questions.

unsafe fn load(name: &str) -> HMODULE {
    LoadLibraryExW(
        Path::of(name).at(),
        null_mut(),
        LOAD_WITH_ALTERED_SEARCH_PATH,
    )
}
/// Loads one, says what is in its slot and who has come with it, and takes it away.
#[inline(never)]
unsafe fn loads(what: &str, name: &str, meant: u64) {
    say!("a library with {what}");
    let place = VirtualAlloc(BASE as *const _, 0x1_0000, MEM_RESERVE, PAGE_NOACCESS);
    if place.is_null() {
        stops("somebody is where the files want to lie")
    }
    SetLastError(BEFORE);
    let its = load(name);
    let error = GetLastError();
    if its.is_null() {
        say!("  not loaded, error {error}")
    } else {
        let other = GetModuleHandleW(Path::word(OTHER).at()) as u64;
        // Each of our files has its function at the same place.
        let its_function = other + u64::from(rva(CODE));
        say!("  loaded, error {error}");
        let base = its as u64;
        let word = |at: u32| ((base + u64::from(at)) as *const u64).read();
        let slot = word(rva(SLOT));
        let what = if slot == 0 {
            "nothing"
        } else if slot == meant || other != 0 && slot == its_function {
            "the function"
        } else if slot == base + u64::from(rva(CODE)) {
            "the place in the file that the linker has put there, moved with the file"
        } else if slot == BASE + u64::from(rva(CODE)) {
            "the place in the file that the linker has put there, not moved"
        } else {
            "something else"
        };
        say!(
            "  its slot has {what}, and the word for the handle is {:#x}",
            word(rva(HANDLE))
        )
    }
    let other = GetModuleHandleW(Path::word(OTHER).at());
    say!("  other.dll is there: {}", !other.is_null());
    if !its.is_null() && FreeLibrary(its) == 0 {
        stops("it isn't freed")
    }
    if !GetModuleHandleW(Path::word(OTHER).at()).is_null() {
        stops("other.dll stays")
    }
    if VirtualFree(place, 0, MEM_RELEASE) == 0 {
        stops("the place isn't given back")
    }
}
#[inline(never)]
unsafe fn starts(what: &str, name: &str) {
    say!("a program with {what}");
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut its: PROCESS_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let started = CreateProcessW(
        Path::of(name).at(),
        null_mut(),
        null(),
        null(),
        0,
        0,
        null(),
        null(),
        &how,
        &mut its,
    );
    if started == 0 {
        return say!("  it doesn't start, error {}", GetLastError());
    }
    CloseHandle(its.hThread);
    if WaitForSingleObject(its.hProcess, TOO_LONG) == 0 {
        let mut code = BEFORE;
        GetExitCodeProcess(its.hProcess, &mut code);
        say!("  it ended with {code:#x}")
    } else {
        TerminateProcess(its.hProcess, 1);
        WaitForSingleObject(its.hProcess, TOO_LONG);
        say!("  it doesn't end")
    }
    CloseHandle(its.hProcess);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody is there to close a window. The programs that this one starts have the same.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let folder = Path::folder();
        CreateDirectoryW(folder.at(), null());
        for file in &FILES {
            writes(file.name, Bytes::of(file).0.as_ptr(), IN_FILE + LONG)
        }
        let kernel = GetModuleHandleW(Path::word(KERNEL).at());
        let sleep = GetProcAddress(kernel, b"Sleep\0".as_ptr());
        let sleep = sleep.map_or(0, |its| its as usize as u64);
        // The program's own function, as a file that it loads would find it.
        let this = GetModuleHandleW(null());
        let named = GetModuleHandleW(Path::word(THIS).at());
        let own = GetProcAddress(this, b"tells\0".as_ptr());
        let own = own.map_or(0, |its| its as usize as u64);
        say!(
            "the program by its name: {}, and its function: {}",
            if named == this {
                "the same"
            } else if named.is_null() {
                "nobody"
            } else {
                "another one"
            },
            if own == tells as *const () as u64 {
                "found"
            } else {
                "not found"
            }
        );
        loads("nothing", OTHER_TOO, 1);
        for (what, name, meant) in [
            ("an import that is there", "p_there.dll", sleep),
            ("a delayed import that is there", "d_there.dll", sleep),
            (
                "an import from a library that isn't there",
                "p_nobody.dll",
                1,
            ),
            (
                "a delayed import from a library that isn't there",
                "d_nobody.dll",
                1,
            ),
            (
                "an import of a function that isn't there",
                "p_nothing.dll",
                1,
            ),
            (
                "a delayed import of a function that isn't there",
                "d_nothing.dll",
                1,
            ),
            ("an import from a library beside it", "p_other.dll", 1),
            (
                "a delayed import from a library beside it",
                "d_other.dll",
                1,
            ),
            ("a list of delayed imports that lies nowhere", "list.dll", 1),
            (
                "a delayed import whose library has its name nowhere",
                "name.dll",
                1,
            ),
            ("an import from the program", "p_this.dll", own),
            ("a delayed import from the program", "d_this.dll", own),
        ] {
            loads(what, name, meant)
        }
        for (what, name) in [
            ("nothing", "nothing.exe"),
            ("an import from a library that isn't there", "p_nobody.exe"),
            (
                "a delayed import from a library that isn't there",
                "d_nobody.exe",
            ),
            ("a list of delayed imports that lies nowhere", "list.exe"),
        ] {
            starts(what, name)
        }
        for file in &FILES {
            DeleteFileW(Path::of(file.name).at());
        }
        RemoveDirectoryW(folder.at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking what Windows takes for a good
//! program file: relocations at unusual places, lists that end with their section,
//! sizes that aren't right.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! It writes small files of its own making, `images.rs` has them, into the directory
//! for temporary files. Another process of this program loads each one as a library
//! and looks into it, because Windows itself may fail while it reads such a file, and
//! then only that process ends. Then the file is started as a program, which looks at
//! itself. Both say what they saw with their exit code.
//!
//! Each line of output is `question: answer`. The program says what it saw and never
//! whether that is right: the recording from Windows is the answer.
//!
//! One file, as a program, isn't recorded: Windows doesn't always end it in the same
//! way. With the word `watch` this program starts only that one, and `watch.rs` says
//! what it looks at.

#![no_std]
#![no_main]

mod images;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use images::{Image, Kind, Moved, Question, Seen, LEAST_ADDRESS, PREFERRED, WORD};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DeleteFileW, GetTempPathW, WriteFile, CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    ReadProcessMemory, SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryW};
use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_RESERVE, PAGE_NOACCESS};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetCurrentProcess, GetExitCodeProcess, TerminateProcess,
    WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW,
};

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

macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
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

mod watch;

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

/// The file in work.
static mut IMAGE: Image = Image::EMPTY;
unsafe fn make(question: Question, kind: Kind) -> &'static Image {
    let image = &mut *addr_of_mut!(IMAGE);
    image.make(question, kind);
    image
}

/// A path as Windows wants it: UTF-16 with a 0 at its end.
struct Path {
    units: [u16; 320],
    len: usize,
}
impl Path {
    const EMPTY: Path = Path {
        units: [0; 320],
        len: 0,
    };
    /// The directory for temporary files.
    unsafe fn temporary() -> Path {
        let mut path = Path::EMPTY;
        path.len = GetTempPathW(261, path.units.as_mut_ptr()) as usize;
        path
    }
}
impl Write for Path {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for unit in text.encode_utf16() {
            // The last one stays 0.
            if self.len + 1 < self.units.len() {
                self.units[self.len] = unit;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Whether the file is there now.
unsafe fn write_file(path: &Path, bytes: &[u8]) -> bool {
    let to = path.units.as_ptr();
    let file = CreateFileW(to, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
    if file == INVALID_HANDLE_VALUE {
        say!("  no file: error {}", GetLastError());
        return false;
    }
    let mut written = 0u32;
    let len = bytes.len() as u32;
    let done = WriteFile(file, bytes.as_ptr(), len, &mut written, null_mut()) != 0;
    CloseHandle(file);
    done && written == len
}

/// A word of our own memory, or `None` if nothing is there.
unsafe fn read(at: u64) -> Option<u64> {
    let mut word = 0u64;
    let into = (&raw mut word).cast::<c_void>();
    let done = ReadProcessMemory(
        GetCurrentProcess(),
        at as *const c_void,
        into,
        8,
        null_mut(),
    );
    (done != 0).then_some(word)
}

unsafe fn look(image: &Image, base: u64) -> Seen {
    let at = |place: images::Rva| base + u64::from(place.0);
    let mut functions = 0;
    for slot in &image.slots[..image.functions] {
        if read(at(*slot)).is_some_and(|address| address >= LEAST_ADDRESS) {
            functions += 1;
        }
    }
    let cell = read(at(image.cell));
    Seen {
        moved: cell.map_or(Moved::Lost, |word| Moved::of(word, image.cell, base)),
        functions,
        word: image
            .word
            .is_some_and(|place| read(at(place)) == Some(WORD)),
    }
}

unsafe fn say_seen(who: &str, image: &Image, seen: Seen) {
    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    let _ = match seen.moved {
        Moved::Times(times) => write!(line, "moved {times} times"),
        Moved::Lost => write!(line, "the place has something else"),
        Moved::NoNeed => write!(line, "it lies where it wants to"),
    };
    let _ = write!(
        line,
        ", {} of {} functions",
        seen.functions, image.functions
    );
    if image.word.is_some() {
        let _ = write!(line, ", the last section's word: {}", seen.word);
    }
    let text = core::str::from_utf8(&line.bytes[..line.len]).unwrap_or("?");
    say!("  as a {}: {}", who, text);
}

unsafe fn library_path(number: usize) -> Path {
    let mut path = Path::temporary();
    let _ = write!(path, "image_rules_{number}.dll");
    path
}
unsafe fn as_a_library(question: Question, number: usize) {
    let image = make(question, Kind::Library);
    let path = library_path(number);
    if !write_file(&path, image.file()) {
        return;
    }
    let mut own = Path::EMPTY;
    GetModuleFileNameW(null_mut(), own.units.as_mut_ptr(), 319);
    let mut command = Path::EMPTY;
    let _ = write!(command, "image_rules.exe {number}");
    start("library", image, &own, Some(command));
    DeleteFileW(path.units.as_ptr());
}
/// The process that loads a library ends with this if it couldn't, and the error is in
/// the lower half. Windows' own codes don't begin so.
const NOT_LOADED: u32 = 0x2e00_0000;
/// The library could lie where it wants to, and then it says nothing about relocations.
const NOT_TAKEN: u32 = 0x2d00_0000;
/// What that process does.
unsafe fn loads(number: usize) -> ! {
    if !takes_the_place() {
        ExitProcess(NOT_TAKEN);
    }
    let Some((question, _)) = images::ALL.get(number) else {
        ExitProcess(NOT_LOADED);
    };
    // The file is there. This only says again where to look in it.
    let image = make(*question, Kind::Library);
    let library = LoadLibraryW(library_path(number).units.as_ptr());
    if library.is_null() {
        ExitProcess(NOT_LOADED | GetLastError() & 0xffff);
    }
    let seen = look(image, library as u64);
    FreeLibrary(library);
    ExitProcess(seen.exit_code())
}
/// Whether the program was started with the word `watch`.
unsafe fn watches() -> bool {
    let mut at = GetCommandLineW();
    let mut len = 0;
    while *at.add(len) != 0 {
        len += 1;
    }
    let word = " watch";
    if len < word.len() {
        return false;
    }
    at = at.add(len - word.len());
    word.encode_utf16()
        .enumerate()
        .all(|(index, unit)| *at.add(index) == unit)
}
/// The number behind the program's name, if there is one.
unsafe fn told() -> Option<usize> {
    let mut at = GetCommandLineW();
    let mut last = None;
    // Only the digits at the end count, so the name may be a path.
    let mut before = 0;
    while *at != 0 {
        match u8::try_from(*at) {
            Ok(digit @ b'0'..=b'9') if last.is_some() || before == u16::from(b' ') => {
                last = Some(last.unwrap_or(0) * 10 + usize::from(digit - b'0'));
            }
            _ => last = None,
        }
        before = *at;
        at = at.add(1);
    }
    last
}
/// So no library can lie where it wants to.
unsafe fn takes_the_place() -> bool {
    let at = PREFERRED as *const c_void;
    VirtualAlloc(at, 0x10_0000, MEM_RESERVE, PAGE_NOACCESS) as u64 == PREFERRED
}

/// Far more than such a program needs, and it is only for one that never ends.
const LONG_ENOUGH: u32 = 10_000;

unsafe fn as_a_program(question: Question, number: usize) {
    if question == Question::NamesEndTheImage {
        say!("  as a program: not recorded, because it isn't always the same");
        return;
    }
    let image = make(question, Kind::Program);
    let mut path = Path::temporary();
    let _ = write!(path, "image_rules_{number}.exe");
    if !write_file(&path, image.file()) {
        return;
    }
    start("program", image, &path, None);
    DeleteFileW(path.units.as_ptr());
}
/// Starts a program and says what it has seen of `image`.
unsafe fn start(who: &str, image: &Image, path: &Path, command: Option<Path>) {
    let mut command = command;
    let command = match &mut command {
        Some(command) => command.units.as_mut_ptr(),
        None => null_mut(),
    };
    let mut how: STARTUPINFOW = core::mem::zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut its: PROCESS_INFORMATION = core::mem::zeroed();
    let started = CreateProcessW(
        path.units.as_ptr(),
        command,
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
        say!("  as a {}: error {}", who, GetLastError());
    } else {
        if WaitForSingleObject(its.hProcess, LONG_ENOUGH) != 0 {
            say!("  as a {}: it doesn't end", who);
            TerminateProcess(its.hProcess, 0);
            WaitForSingleObject(its.hProcess, LONG_ENOUGH);
        } else {
            let mut code = 0u32;
            GetExitCodeProcess(its.hProcess, &mut code);
            match Seen::from_exit_code(code) {
                Some(seen) => say_seen(who, image, seen),
                None if code & 0xffff_0000 == NOT_LOADED => {
                    say!("  as a {}: error {}", who, code & 0xffff)
                }
                None if code == NOT_TAKEN => say!("  as a {}: the place is free", who),
                None => say!("  as a {}: it ends with {:#010x}", who, code),
            }
        }
        CloseHandle(its.hThread);
        CloseHandle(its.hProcess);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can click on a window here. The programs that it starts inherit this.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        if let Some(number) = told() {
            loads(number);
        }
        if watches() {
            watch::watch();
            ExitProcess(0);
        }
        for (number, (question, name)) in images::ALL.into_iter().enumerate() {
            say!("{}", name);
            as_a_library(question, number);
            as_a_program(question, number);
        }
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

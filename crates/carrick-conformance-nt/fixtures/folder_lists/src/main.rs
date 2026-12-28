//! Clean-room x86_64 Windows console fixture asking the names of a folder through its handle, as `os.ReadDir` of a Go program does it, and what a handle
//! says of its volume.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.
//!
//! It works in a folder of its own, below the folder for temporary files, and takes that away again. Times and numbers are different each time, so it says
//! only how they fit together.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{offset_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, FileFullDirectoryInfo,
    FileFullDirectoryRestartInfo, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetTempPathW,
    GetVolumeInformationByHandleW, RemoveDirectoryW, WriteFile, BY_HANDLE_FILE_INFORMATION,
    CREATE_NEW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FULL_DIR_INFO, FILE_ID_BOTH_DIR_INFO,
    FILE_INFO_BY_HANDLE_CLASS, FILE_READ_ATTRIBUTES, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::SetCurrentDirectoryW;
use windows_sys::Win32::System::Threading::ExitProcess;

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
impl Line {
    unsafe fn goes(&self) {
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            self.bytes.as_ptr(),
            self.len as u32,
            &mut written,
            null_mut(),
        );
    }
}
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 512], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        line.goes()
    }};
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
const SHARES_ALL: u32 = 7;

unsafe fn opens(name: *const u16, access: u32, how: u32) -> HANDLE {
    let flags = FILE_FLAG_BACKUP_SEMANTICS;
    let its = CreateFileW(name, access, SHARES_ALL, null(), how, flags, null_mut());
    if its as isize == -1 {
        say!("it doesn't open: {}", GetLastError());
        ExitProcess(3)
    }
    its
}

#[repr(C, align(8))]
struct Room([u8; 4096]);
const NOTHING: u8 = 0x2d;
/// Longer than what a program without a C library may have on its stack. There is one thread.
static mut ROOM: Room = Room([0; 4096]);

/// One call for more of the list, and what has come. Whoever goes on gets the next part.
unsafe fn lists(question: &str, its: HANDLE, class: FILE_INFO_BY_HANDLE_CLASS, len: u32) -> i32 {
    let room = &mut *(&raw mut ROOM);
    room.0.fill(NOTHING);
    SetLastError(BEFORE);
    let done = GetFileInformationByHandleEx(its, class, room.0.as_mut_ptr().cast(), len);
    let error = GetLastError();
    let is_touched = room.0.iter().any(|byte| *byte != NOTHING);
    say!("{question}, room for {len}: {done} error {error}, something came {is_touched}");
    if done == 0 {
        return done;
    }
    let has_numbers = class == FileIdBothDirectoryInfo || class == FileIdBothDirectoryRestartInfo;
    let mut at = 0usize;
    loop {
        let entry = room.0.as_ptr().add(at);
        // Up to the length of the attributes, both begin with the same.
        let first = entry.cast::<FILE_FULL_DIR_INFO>().read();
        let (from, number, short) = if has_numbers {
            let its = entry.cast::<FILE_ID_BOTH_DIR_INFO>().read();
            let name = offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
            (name, its.FileId != 0, i32::from(its.ShortNameLength))
        } else {
            (offset_of!(FILE_FULL_DIR_INFO, FileName), false, 0)
        };
        let units = entry.add(from).cast::<u16>();
        let count = first.FileNameLength as usize / 2;
        let mut line = Line {
            bytes: [0; 512],
            len: 0,
        };
        let _ = write!(line, "  `");
        for nth in 0..count {
            let unit = units.add(nth).read_unaligned();
            let _ = match char::from_u32(unit.into()) {
                Some(letter) if unit > 32 && unit < 127 => line.write_char(letter),
                _ => write!(line, "<{unit:04x}>"),
            };
        }
        // A folder's length depends on the volume.
        let is_folder = first.FileAttributes & 0x10 != 0;
        let bytes = if is_folder { 0 } else { first.EndOfFile };
        let _ = write!(
            line,
            "` begins at {at}, modulo 8 {}, attributes {:#x}, length {bytes}, more {}, index {}, a time {}, with a number {number}, a short name {short}\r\n",
            at % 8,
            first.FileAttributes,
            first.EaSize,
            first.FileIndex,
            first.LastWriteTime != 0,
        );
        line.goes();
        if first.NextEntryOffset == 0 {
            break;
        }
        at += first.NextEntryOffset as usize;
    }
    done
}
/// Calls until it says no. No folder here has so many names.
unsafe fn lists_all(question: &str, its: HANDLE, class: FILE_INFO_BY_HANDLE_CLASS, len: u32) {
    for _ in 0..20 {
        if lists(question, its, class, len) == 0 {
            return;
        }
    }
    say!("  it never ends")
}

unsafe fn volume(question: &str, its: HANDLE) {
    let mut about: BY_HANDLE_FILE_INFORMATION = zeroed();
    GetFileInformationByHandle(its, &mut about);
    let mut name = [0x2du16; 64];
    let mut system = [0x2du16; 64];
    let (mut number, mut longest, mut flags) = (0u32, 0u32, 0u32);
    SetLastError(BEFORE);
    let done = GetVolumeInformationByHandleW(
        its,
        name.as_mut_ptr(),
        64,
        &mut number,
        &mut longest,
        &mut flags,
        system.as_mut_ptr(),
        64,
    );
    let error = GetLastError();
    let same = number == about.dwVolumeSerialNumber;
    say!("the volume of {question}: {done} error {error}, the same number as the file says {same}");
    if done == 0 {
        return;
    }
    let len = system.iter().position(|unit| *unit == 0).unwrap_or(64);
    let mut line = Line {
        bytes: [0; 512],
        len: 0,
    };
    let _ = write!(line, "  the longest name {longest}, its system `");
    for unit in &system[..len] {
        let _ = line.write_char(char::from_u32((*unit).into()).unwrap_or('?'));
    }
    let _ = write!(line, "`, flags {flags:#x}\r\n");
    line.goes();
    SetLastError(BEFORE);
    let done = GetVolumeInformationByHandleW(
        its,
        null_mut(),
        0,
        &mut number,
        null_mut(),
        &mut flags,
        null_mut(),
        0,
    );
    say!(
        "  only its number and flags, as Go asks: {done} error {}",
        GetLastError()
    );
    SetLastError(BEFORE);
    let done = GetVolumeInformationByHandleW(
        its,
        null_mut(),
        0,
        null_mut(),
        null_mut(),
        null_mut(),
        null_mut(),
        0,
    );
    say!("  nothing at all: {done} error {}", GetLastError());
    SetLastError(BEFORE);
    let done = GetVolumeInformationByHandleW(
        its,
        null_mut(),
        0,
        null_mut(),
        null_mut(),
        null_mut(),
        system.as_mut_ptr(),
        2,
    );
    say!(
        "  room for one letter of its system: {done} error {}",
        GetLastError()
    );
}

unsafe fn questions() {
    // Neither in the order of the alphabet, nor of their bytes.
    for (name, text) in [
        (w!("b"), "1"),
        (w!("C"), "22"),
        (w!("a1"), "333"),
        (w!("a10"), "4444"),
        (w!("_"), ""),
        (w!("\u{e4}"), "55555"),
        (w!("a name that is longer than the others.text"), "666666"),
    ] {
        let its = opens(name, GENERIC_WRITE, CREATE_NEW);
        let mut written = 0u32;
        WriteFile(
            its,
            text.as_ptr(),
            text.len() as u32,
            &mut written,
            null_mut(),
        );
        CloseHandle(its);
    }
    CreateDirectoryW(w!("d"), null());

    let folder = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
    lists_all("all names", folder, FileFullDirectoryInfo, 4096);
    lists("once more", folder, FileFullDirectoryInfo, 4096);
    lists(
        "from the beginning",
        folder,
        FileFullDirectoryRestartInfo,
        200,
    );
    lists("it goes on", folder, FileFullDirectoryInfo, 200);
    lists("too little for the next", folder, FileFullDirectoryInfo, 72);
    lists("and then enough", folder, FileFullDirectoryInfo, 4096);
    lists(
        "from the beginning again",
        folder,
        FileFullDirectoryRestartInfo,
        4096,
    );
    lists("behind that", folder, FileFullDirectoryInfo, 4096);
    CloseHandle(folder);

    // `.` needs 70 bytes, and `..` 72. The record without a name has 68, and 72 with what a C compiler puts behind it.
    for len in [0, 8, 67, 68, 70, 71, 72, 143, 144] {
        let folder = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
        lists("the first call", folder, FileFullDirectoryInfo, len);
        lists("  the second", folder, FileFullDirectoryInfo, 160);
        CloseHandle(folder);
    }

    let folder = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
    lists_all(
        "with their numbers",
        folder,
        FileIdBothDirectoryRestartInfo,
        0,
    );
    lists_all("with their numbers", folder, FileIdBothDirectoryInfo, 4096);
    CloseHandle(folder);

    let folder = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
    let second = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
    lists("one handle", folder, FileFullDirectoryInfo, 160);
    lists(
        "another handle of the same folder",
        second,
        FileFullDirectoryInfo,
        160,
    );
    CloseHandle(second);
    CloseHandle(folder);

    let empty = opens(w!("d"), GENERIC_READ, OPEN_EXISTING);
    lists_all("an empty folder", empty, FileFullDirectoryInfo, 4096);
    CloseHandle(empty);
    let file = opens(w!("b"), GENERIC_READ, OPEN_EXISTING);
    lists("a file", file, FileFullDirectoryInfo, 4096);
    volume("a file", file);
    CloseHandle(file);
    let asks = opens(w!("."), FILE_READ_ATTRIBUTES, OPEN_EXISTING);
    lists(
        "a handle that may only ask",
        asks,
        FileFullDirectoryInfo,
        4096,
    );
    volume("a handle that may only ask", asks);
    CloseHandle(asks);
    let folder = opens(w!("."), GENERIC_READ, OPEN_EXISTING);
    volume("a folder", folder);
    CloseHandle(folder);
    lists("no handle", null_mut(), FileFullDirectoryInfo, 4096);
    volume("no handle", null_mut());

    // What is in the drive is the machine's own. Only how its list begins is a rule.
    let drive = opens(w!("C:\\"), GENERIC_READ, OPEN_EXISTING);
    let room = &mut *(&raw mut ROOM);
    let len = room.0.len() as u32;
    let to = room.0.as_mut_ptr();
    let done = GetFileInformationByHandleEx(drive, FileFullDirectoryInfo, to.cast(), len);
    let first = to
        .add(offset_of!(FILE_FULL_DIR_INFO, FileName))
        .cast::<u16>()
        .read_unaligned();
    say!(
        "the drive's own folder: {done}, its list begins with a point {}",
        first == u16::from(b'.')
    );
    CloseHandle(drive);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut path = [0u16; 512];
        let len = GetTempPathW(400, path.as_mut_ptr()) as usize;
        for (to, from) in path[len..].iter_mut().zip(b"carrick_folder_lists") {
            *to = u16::from(*from)
        }
        CreateDirectoryW(path.as_ptr(), null());
        if SetCurrentDirectoryW(path.as_ptr()) == 0 {
            ExitProcess(2)
        }
        questions();
        for name in [
            w!("b"),
            w!("C"),
            w!("a1"),
            w!("a10"),
            w!("_"),
            w!("\u{e4}"),
            w!("a name that is longer than the others.text"),
        ] {
            DeleteFileW(name);
        }
        RemoveDirectoryW(w!("d"));
        SetCurrentDirectoryW(w!("C:\\"));
        let done = RemoveDirectoryW(path.as_ptr());
        say!("the folder goes: {}", done);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking how files behave: names
//! without case, sharing, deleting and renaming what is open, and a handle that
//! deletes at its end.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//! 0 is success, and any other number is what `GetLastError` said.
//!
//! It works in a new directory below the one for temporary files, and removes
//! it at the end. The file system there is part of the question: record on the
//! container's own one (NTFS below a filter), and say so in the notes.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, FindClose, FindFirstFileW, FindNextFileW,
    GetFileAttributesW, GetFinalPathNameByHandleW, GetTempPathW, MoveFileExW, ReadFile,
    RemoveDirectoryW, WriteFile, CREATE_ALWAYS, CREATE_NEW, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    MOVEFILE_REPLACE_EXISTING, OPEN_ALWAYS, OPEN_EXISTING, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::SetCurrentDirectoryW;
use windows_sys::Win32::System::Threading::ExitProcess;

const DELETE: u32 = 0x0001_0000;
const ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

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

/// A name as Windows wants it: UTF-16 with a 0 at its end.
struct Name([u16; 80]);

impl Name {
    fn of(text: &str) -> Self {
        let mut units = [0u16; 80];
        for (unit, letter) in units.iter_mut().zip(text.encode_utf16().take(79)) {
            *unit = letter;
        }
        Self(units)
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
}

/// UTF-16 for a line of output. Whatever isn't ASCII is a number.
struct Units<'a>(&'a [u16]);

impl core::fmt::Display for Units<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for &unit in self.0.iter().take_while(|unit| **unit != 0) {
            match u8::try_from(unit) {
                Ok(byte) if (0x20..0x7f).contains(&byte) => f.write_char(byte as char)?,
                _ => write!(f, "<{unit:04x}>")?,
            }
        }
        Ok(())
    }
}

/// 0, or why it failed. To be called at once.
unsafe fn why(result: i32) -> u32 {
    if result == 0 {
        GetLastError()
    } else {
        0
    }
}

unsafe fn open(name: &str, access: u32, share: u32, how: u32, flags: u32) -> Result<HANDLE, u32> {
    let name = Name::of(name);
    let file = CreateFileW(name.at(), access, share, null(), how, flags, null_mut());
    if file == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(file)
    }
}

/// Opens and closes again: 0, or why it can't be opened.
unsafe fn try_open(name: &str, access: u32, share: u32, how: u32) -> u32 {
    match open(name, access, share, how, 0) {
        Ok(file) => {
            CloseHandle(file);
            0
        }
        Err(why) => why,
    }
}

/// A new file with a few bytes in it.
unsafe fn make(name: &str, bytes: &[u8]) -> u32 {
    match open(name, GENERIC_WRITE, 0, CREATE_ALWAYS, 0) {
        Ok(file) => {
            let mut written = 0u32;
            WriteFile(
                file,
                bytes.as_ptr(),
                bytes.len() as u32,
                &mut written,
                null_mut(),
            );
            CloseHandle(file);
            0
        }
        Err(why) => why,
    }
}

unsafe fn delete(name: &str) -> u32 {
    why(DeleteFileW(Name::of(name).at()))
}

unsafe fn rename(from: &str, to: &str, flags: u32) -> u32 {
    why(MoveFileExW(Name::of(from).at(), Name::of(to).at(), flags))
}

/// Says all names that fit `pattern`, in the order in which they come.
unsafe fn list(question: &str, pattern: &str) {
    say!("{}:", question);
    let mut found: WIN32_FIND_DATAW = core::mem::zeroed();
    let search = FindFirstFileW(Name::of(pattern).at(), &mut found);
    if search == INVALID_HANDLE_VALUE {
        say!("  none, {}", GetLastError());
        return;
    }
    loop {
        say!("  {}", Units(&found.cFileName));
        if FindNextFileW(search, &mut found) == 0 {
            say!("  end, {}", GetLastError());
            break;
        }
    }
    FindClose(search);
}

unsafe fn names() {
    let read = |name: &str| try_open(name, GENERIC_READ, ALL, OPEN_EXISTING);
    say!("make Hello.TXT: {}", make("Hello.TXT", b"hello"));
    say!("open hello.txt: {}", read("hello.txt"));
    say!(
        "make HELLO.txt, only if new: {}",
        try_open("HELLO.txt", GENERIC_WRITE, 0, CREATE_NEW)
    );
    say!("make HELLO.txt over it: {}", make("HELLO.txt", b"other"));
    list("its name after that", "hello.*");
    say!(
        "rename it to hello.txt: {}",
        rename("Hello.TXT", "hello.txt", 0)
    );
    list("its name after that", "hello.*");
    if let Ok(file) = open("HELLO.TXT", GENERIC_READ, ALL, OPEN_EXISTING, 0) {
        let mut path = [0u16; 260];
        // FILE_NAME_NORMALIZED | VOLUME_NAME_NONE is 4.
        let count = GetFinalPathNameByHandleW(file, path.as_mut_ptr(), 260, 4) as usize;
        let last = path[..count.min(260)]
            .rsplit(|unit| *unit == u16::from(b'\\'))
            .next();
        say!("the name behind the handle: {}", Units(last.unwrap_or(&[])));
        CloseHandle(file);
    }

    say!("make \u{e4}: {}", make("\u{e4}", b""));
    say!("  open its capital: {}", read("\u{c4}"));
    say!("make \u{3c3}: {}", make("\u{3c3}", b""));
    say!("  open its capital: {}", read("\u{3a3}"));
    say!("  open the form for the end of a word: {}", read("\u{3c2}"));
    say!("make \u{131}: {}", make("\u{131}", b""));
    say!("  open I: {}", read("I"));
    say!("make k: {}", make("k", b""));
    say!("  open the Kelvin sign: {}", read("\u{212a}"));
    say!("make \u{10428}: {}", make("\u{10428}", b""));
    say!("  open its capital: {}", read("\u{10400}"));

    for name in [
        "dot.", "space ", "a?b", "a:b", "nul", "nul.txt", "a/b", "tab\t",
    ] {
        say!("make '{}': {}", Units(&Name::of(name).0), make(name, b"x"));
    }
    for name in ["b", "_", "C", "a1", "A0", "a10", "a2", "\u{e9}", "z"] {
        make(name, b"");
    }
    list("everything, in the order in which it comes", "*");
    list("a pattern in the other case", "A?");
}

/// One row for each way to open the first time, one column for each way to open
/// the second. `.` works, `s` is a sharing violation (32), `d` is "access
/// denied" (5).
unsafe fn sharing() {
    make("shared", b"shared");
    let access = [GENERIC_READ, GENERIC_WRITE, DELETE];
    let shares = [0, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_SHARE_DELETE, ALL];
    say!("columns: read, write, delete, each sharing nothing, r, w, d, all");
    for (first, name) in access.iter().zip(["read", "write", "delete"]) {
        for (share, shown) in shares.iter().zip(["nothing", "r", "w", "d", "all"]) {
            let Ok(held) = open("shared", *first, *share, OPEN_EXISTING, 0) else {
                say!("  {} sharing {}: can't open", name, shown);
                continue;
            };
            let mut row = [b' '; 17];
            for (n, second) in access.iter().enumerate() {
                for (m, share) in shares.iter().enumerate() {
                    row[n * 6 + m] = match try_open("shared", *second, *share, OPEN_EXISTING) {
                        0 => b'.',
                        32 => b's',
                        5 => b'd',
                        _ => b'?',
                    };
                }
            }
            let row = core::str::from_utf8(&row).unwrap_or("");
            say!("  {} sharing {}: {}", name, shown, row);
            CloseHandle(held);
        }
    }
    let Ok(held) = open("shared", 0, 0, OPEN_EXISTING, 0) else {
        return;
    };
    let second = try_open("shared", GENERIC_WRITE, 0, OPEN_EXISTING);
    say!("held without any access, sharing nothing: {}", second);
    CloseHandle(held);
}

unsafe fn read_some(file: HANDLE) -> (u32, u32) {
    let (mut bytes, mut count) = ([0u8; 16], 0u32);
    let result = ReadFile(file, bytes.as_mut_ptr(), 16, &mut count, null_mut());
    (why(result), count)
}

unsafe fn deleting() {
    make("gone", b"gone");
    if let Ok(held) = open("gone", GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING, 0) {
        say!(
            "delete what is open and not shared for it: {}",
            delete("gone")
        );
        CloseHandle(held);
    }
    if let Ok(held) = open("gone", GENERIC_READ, ALL, OPEN_EXISTING, 0) {
        say!("delete what is open and shared for it: {}", delete("gone"));
        say!(
            "  open it: {}",
            try_open("gone", GENERIC_READ, ALL, OPEN_EXISTING)
        );
        let attributes = GetFileAttributesW(Name::of("gone").at());
        say!("  its attributes: {:#x}", attributes);
        say!(
            "  make a new one: {}",
            try_open("gone", GENERIC_WRITE, ALL, CREATE_NEW)
        );
        let (error, count) = read_some(held);
        say!("  read the old one: {} bytes {}", error, count);
        CloseHandle(held);
    }
    say!(
        "  open it after the close: {}",
        try_open("gone", GENERIC_READ, ALL, OPEN_EXISTING)
    );

    let once = FILE_FLAG_DELETE_ON_CLOSE;
    if let Ok(first) = open("once", GENERIC_READ | DELETE, ALL, OPEN_ALWAYS, once) {
        say!("a file that goes with its handle:");
        let plain = try_open("once", GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING);
        say!("  open it, not shared for deleting: {}", plain);
        let second = open("once", GENERIC_READ, ALL, OPEN_EXISTING, 0);
        say!("  open it, shared for all: {}", second.err().unwrap_or(0));
        CloseHandle(first);
        let third = try_open("once", GENERIC_READ, ALL, OPEN_EXISTING);
        say!("  the first handle closed, open it: {}", third);
        if let Ok(second) = second {
            let (error, count) = read_some(second);
            say!("  read the second handle: {} bytes {}", error, count);
            CloseHandle(second);
        }
        let last = try_open("once", GENERIC_READ, ALL, OPEN_EXISTING);
        say!("  both closed, open it: {}", last);
    }
}

unsafe fn renaming() {
    make("from", b"from");
    make("to", b"to");
    say!("rename onto a file: {}", rename("from", "to", 0));
    let replace = MOVEFILE_REPLACE_EXISTING;
    if let Ok(held) = open("to", GENERIC_READ, ALL, OPEN_EXISTING, 0) {
        say!(
            "replace a file that is open and shared for all: {}",
            rename("from", "to", replace)
        );
        CloseHandle(held);
    }
    make("from", b"from");
    if let Ok(held) = open("from", GENERIC_READ, FILE_SHARE_READ, OPEN_EXISTING, 0) {
        say!(
            "rename what is open and not shared for it: {}",
            rename("from", "new", 0)
        );
        CloseHandle(held);
    }
    if let Ok(held) = open("from", GENERIC_READ, ALL, OPEN_EXISTING, 0) {
        say!(
            "rename what is open and shared for all: {}",
            rename("from", "new", 0)
        );
        CloseHandle(held);
    }
    let folder = Name::of("folder");
    CreateDirectoryW(folder.at(), null());
    make("folder\\file", b"x");
    say!(
        "open a directory: {}",
        try_open("folder", GENERIC_READ, ALL, OPEN_EXISTING)
    );
    say!(
        "remove a directory with a file: {}",
        why(RemoveDirectoryW(folder.at()))
    );
    if let Ok(held) = open("folder\\file", GENERIC_READ, ALL, OPEN_EXISTING, 0) {
        say!(
            "rename the directory of an open file: {}",
            rename("folder", "other", 0)
        );
        rename("other", "folder", 0);
        CloseHandle(held);
    }
    delete("folder\\file");
    let flags = FILE_FLAG_BACKUP_SEMANTICS;
    if let Ok(held) = open("folder", GENERIC_READ, ALL, OPEN_EXISTING, flags) {
        say!(
            "remove a directory that is open: {}",
            why(RemoveDirectoryW(folder.at()))
        );
        let again = why(CreateDirectoryW(folder.at(), null()));
        say!("  make it again: {}", again);
        CloseHandle(held);
    }
    RemoveDirectoryW(folder.at());
}

/// Removes every file here. The directory is ours and has no others left.
unsafe fn sweep() {
    let mut found: WIN32_FIND_DATAW = core::mem::zeroed();
    let search = FindFirstFileW(Name::of("*").at(), &mut found);
    if search == INVALID_HANDLE_VALUE {
        return;
    }
    loop {
        DeleteFileW(found.cFileName.as_ptr());
        if FindNextFileW(search, &mut found) == 0 {
            break;
        }
    }
    FindClose(search);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut temporary = [0u16; 261];
        GetTempPathW(261, temporary.as_mut_ptr());
        let mine = Name::of("carrick-file-rules");
        let there = why(SetCurrentDirectoryW(temporary.as_ptr()));
        let made = why(CreateDirectoryW(mine.at(), null()));
        let inside = why(SetCurrentDirectoryW(mine.at()));
        say!("a directory of our own: {} {} {}", there, made, inside);
        if made != 0 || inside != 0 {
            ExitProcess(2);
        }
        names();
        sharing();
        deleting();
        renaming();
        sweep();
        SetCurrentDirectoryW(temporary.as_ptr());
        say!("the directory goes: {}", why(RemoveDirectoryW(mine.at())));
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

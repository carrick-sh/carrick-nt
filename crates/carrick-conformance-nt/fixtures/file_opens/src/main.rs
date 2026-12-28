//! Clean-room x86_64 Windows console fixture asking opening and reading a file, as `os.Open`, `os.ReadFile`,
//! `os.Stat` and `os.ReadDir` of a Go program do it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! It works in a folder of its own, below the folder for temporary files, and takes that away again. Times, numbers of files and of volumes are
//! different each time, so it says only how they fit together.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, FileAttributeTagInfo, FileBasicInfo,
    FileStandardInfo, FlushFileBuffers, GetFileAttributesExW, GetFileAttributesW,
    GetFileExInfoStandard, GetFileInformationByHandle, GetFileInformationByHandleEx, GetFileSizeEx,
    GetFileType, GetFullPathNameW, GetTempPathW, ReadFile, RemoveDirectoryW, SetFileAttributesW,
    SetFilePointerEx, WriteFile, BY_HANDLE_FILE_INFORMATION, CREATE_NEW, FILE_ATTRIBUTE_TAG_INFO,
    FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES,
    FILE_STANDARD_INFO, OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::SetCurrentDirectoryW;
use windows_sys::Win32::System::Threading::{CreateEventW, ExitProcess};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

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

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// `FILE_ATTRIBUTE_READONLY` and `FILE_ATTRIBUTE_NORMAL`.
const READ_ONLY: u32 = 1;
const NORMAL: u32 = 0x80;
const SHARES_ALL: u32 = 7;

unsafe fn opens(question: &str, name: *const u16, access: u32, how: u32, flags: u32) -> HANDLE {
    SetLastError(BEFORE);
    let its = CreateFileW(name, access, SHARES_ALL, null(), how, flags, null_mut());
    say!(
        "{}: there {}, error {}",
        question,
        is_there(its),
        GetLastError()
    );
    its
}
fn is_there(its: HANDLE) -> bool {
    its as isize != -1 && !its.is_null()
}
unsafe fn closes(its: HANDLE) {
    if is_there(its) {
        CloseHandle(its);
    }
}
unsafe fn reads(question: &str, its: HANDLE, len: u32, at: Option<u64>) {
    let mut bytes = [0x2du8; 16];
    let mut count = 99u32;
    let mut place: OVERLAPPED = zeroed();
    place.Anonymous.Anonymous.Offset = at.unwrap_or(0) as u32;
    place.Anonymous.Anonymous.OffsetHigh = (at.unwrap_or(0) >> 32) as u32;
    let to = if at.is_some() {
        &raw mut place
    } else {
        null_mut()
    };
    SetLastError(BEFORE);
    let done = ReadFile(its, bytes.as_mut_ptr(), len, &mut count, to);
    let error = GetLastError();
    let text = core::str::from_utf8(&bytes).unwrap_or("?");
    say!(
        "{}: {} error {} count {} `{}`",
        question,
        done,
        error,
        count,
        text
    );
    if at.is_some() {
        say!(
            "  its status {:#x} and count {}",
            place.Internal,
            place.InternalHigh
        );
    }
}
unsafe fn moves(question: &str, its: HANDLE, by: i64, from: u32) {
    let mut now = -99i64;
    SetLastError(BEFORE);
    let done = SetFilePointerEx(its, by, &mut now, from);
    say!(
        "{}: {} error {} it's at {}",
        question,
        done,
        GetLastError(),
        now
    );
}
/// What a handle says of its file.
unsafe fn says_all(question: &str, its: HANDLE) {
    say!("{}: kind {}", question, GetFileType(its));
    let mut len = -99i64;
    SetLastError(BEFORE);
    let done = GetFileSizeEx(its, &mut len);
    say!("  its length: {} error {} {}", done, GetLastError(), len);
    let mut all: BY_HANDLE_FILE_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let done = GetFileInformationByHandle(its, &mut all);
    let error = GetLastError();
    say!(
        "  all of it: {} error {} attributes {:#x} length {} links {}, it has a number {}, a volume {}, a time {}",
        done,
        error,
        all.dwFileAttributes,
        all.nFileSizeLow,
        all.nNumberOfLinks,
        all.nFileIndexLow | all.nFileIndexHigh != 0,
        all.dwVolumeSerialNumber != 0,
        all.ftLastWriteTime.dwHighDateTime != 0
    );
    let mut basic: FILE_BASIC_INFO = zeroed();
    let len = size_of::<FILE_BASIC_INFO>() as u32;
    let done = GetFileInformationByHandleEx(its, FileBasicInfo, (&raw mut basic).cast(), len);
    let time = u64::from(all.ftLastWriteTime.dwHighDateTime) << 32
        | u64::from(all.ftLastWriteTime.dwLowDateTime);
    say!(
        "  basic: {} attributes {:#x}, the same time {}",
        done,
        basic.FileAttributes,
        basic.LastWriteTime as u64 == time
    );
    let mut standard: FILE_STANDARD_INFO = zeroed();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    let to = (&raw mut standard).cast();
    let done = GetFileInformationByHandleEx(its, FileStandardInfo, to, len);
    say!(
        "  standard: {} length {} links {} it's a folder {} it's going away {}",
        done,
        standard.EndOfFile,
        standard.NumberOfLinks,
        standard.Directory != 0,
        standard.DeletePending != 0
    );
    let mut tag: FILE_ATTRIBUTE_TAG_INFO = zeroed();
    let len = size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32;
    let done = GetFileInformationByHandleEx(its, FileAttributeTagInfo, (&raw mut tag).cast(), len);
    say!(
        "  tag: {} attributes {:#x} tag {:#x}",
        done,
        tag.FileAttributes,
        tag.ReparseTag
    );
    SetLastError(BEFORE);
    let done = GetFileInformationByHandleEx(its, FileBasicInfo, (&raw mut basic).cast(), 8);
    say!(
        "  too little room for it: {} error {}",
        done,
        GetLastError()
    );
}
/// What a name says, without a handle.
unsafe fn attributes(question: &str, name: *const u16) {
    SetLastError(BEFORE);
    let its = GetFileAttributesW(name);
    let error = GetLastError();
    let mut all: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
    SetLastError(BEFORE);
    let done = GetFileAttributesExW(name, GetFileExInfoStandard, (&raw mut all).cast());
    say!(
        "{}: {:#x} error {}, and with more {} error {} attributes {:#x} length {}",
        question,
        its,
        error,
        done,
        GetLastError(),
        all.dwFileAttributes,
        all.nFileSizeLow
    );
}
unsafe fn whole_path(question: &str, name: *const u16) {
    let mut path = [0u16; 128];
    let mut file = null_mut();
    SetLastError(BEFORE);
    let len = GetFullPathNameW(name, 128, path.as_mut_ptr(), &mut file);
    let error = GetLastError();
    let mut text = [0u8; 128];
    for (to, from) in text.iter_mut().zip(path) {
        *to = if from < 0x80 { from as u8 } else { b'?' };
    }
    let end = path.iter().position(|one| *one == 0).unwrap_or(0);
    let text = core::str::from_utf8(&text[..end]).unwrap_or("?");
    let last = if file.is_null() {
        -1
    } else {
        file.offset_from(path.as_ptr())
    };
    say!(
        "{}: {} error {} `{}`, the last name is at {}",
        question,
        len,
        error,
        text,
        last
    );
}

const HELLO: *const u16 = w!("hello.txt");
const FOLDER: *const u16 = w!("folder");
unsafe fn questions() {
    let its = opens("make a file", HELLO, GENERIC_WRITE, CREATE_NEW, NORMAL);
    let mut count = 0;
    WriteFile(its, b"twelve bytes".as_ptr(), 12, &mut count, null_mut());
    reads("read what is open for writing", its, 4, None);
    closes(its);
    CreateDirectoryW(FOLDER, null());

    for (question, name) in [
        ("a name that nobody has", w!("nobody.txt")),
        ("a folder that nobody has", w!("nobody\\hello.txt")),
        ("a file as a folder", w!("hello.txt\\more")),
        ("a file with a backslash behind it", w!("hello.txt\\")),
        ("no name", w!("")),
        ("another drive", w!("q:\\hello.txt")),
        ("with a star", w!("*.txt")),
        ("a folder", FOLDER),
        (
            "with slashes, points and other letters",
            w!("./FOLDER/../Hello.TXT"),
        ),
        ("with a point behind it", w!("hello.txt.")),
    ] {
        closes(opens(question, name, GENERIC_READ, OPEN_EXISTING, NORMAL));
        let and_folders = NORMAL | FILE_FLAG_BACKUP_SEMANTICS;
        closes(opens(
            "  or a folder",
            name,
            GENERIC_READ,
            OPEN_EXISTING,
            and_folders,
        ));
        attributes("  its attributes", name);
    }
    closes(opens(
        "a folder, to write",
        FOLDER,
        GENERIC_WRITE,
        OPEN_EXISTING,
        NORMAL,
    ));
    closes(opens(
        "open or make what is there",
        HELLO,
        GENERIC_READ,
        OPEN_ALWAYS,
        NORMAL,
    ));
    closes(opens(
        "make what is there",
        HELLO,
        GENERIC_READ,
        CREATE_NEW,
        NORMAL,
    ));
    closes(opens(
        "empty it, without the right to write",
        HELLO,
        GENERIC_READ,
        TRUNCATE_EXISTING,
        NORMAL,
    ));
    closes(opens(
        "a way to open that nobody has",
        HELLO,
        GENERIC_READ,
        9,
        NORMAL,
    ));

    let its = opens(
        "a file, to read",
        HELLO,
        GENERIC_READ,
        OPEN_EXISTING,
        NORMAL,
    );
    says_all("  what it is", its);
    reads("  4 bytes", its, 4, None);
    reads("  16 bytes, and 8 are left", its, 16, None);
    reads("  at its end", its, 4, None);
    reads("  no bytes at its end", its, 0, None);
    moves("  back to 2", its, 2, 0);
    reads("  4 bytes", its, 4, None);
    reads("  4 bytes from 8, with a place", its, 4, Some(8));
    moves("  where is it then", its, 0, 1);
    reads("  from its end, with a place", its, 4, Some(12));
    reads("  far behind its end", its, 4, Some(1 << 33));
    moves("  where is it then", its, 0, 1);
    moves("  5 behind its end", its, 5, 2);
    reads("  4 bytes there", its, 4, None);
    moves("  before its beginning", its, -1, 0);
    moves("  from nowhere", its, 0, 3);
    let mut count = 99;
    SetLastError(BEFORE);
    let done = WriteFile(its, b"x".as_ptr(), 1, &mut count, null_mut());
    say!(
        "  write to it: {} error {} count {}",
        done,
        GetLastError(),
        count
    );
    SetLastError(BEFORE);
    let done = FlushFileBuffers(its);
    say!("  flush it: {} error {}", done, GetLastError());
    closes(its);

    let its = opens(
        "only its attributes",
        HELLO,
        FILE_READ_ATTRIBUTES,
        OPEN_EXISTING,
        NORMAL,
    );
    says_all("  what it is", its);
    reads("  4 bytes", its, 4, None);
    closes(its);
    let its = opens("without any right", HELLO, 0, OPEN_EXISTING, NORMAL);
    says_all("  what it is", its);
    closes(its);
    let flags = NORMAL | FILE_FLAG_BACKUP_SEMANTICS;
    let its = opens(
        "a folder, to read",
        FOLDER,
        GENERIC_READ,
        OPEN_EXISTING,
        flags,
    );
    says_all("  what it is", its);
    reads("  4 bytes", its, 4, None);
    closes(its);

    let flags = NORMAL | FILE_FLAG_OVERLAPPED;
    let its = opens(
        "a file that doesn't wait",
        HELLO,
        GENERIC_READ,
        OPEN_EXISTING,
        flags,
    );
    reads("  4 bytes without a place", its, 4, None);
    for (question, from) in [("  4 bytes from 2", 2), ("  from its end", 12)] {
        let mut bytes = [0x2du8; 4];
        let mut place: OVERLAPPED = zeroed();
        place.Anonymous.Anonymous.Offset = from;
        place.hEvent = CreateEventW(null(), 1, 0, null());
        SetLastError(BEFORE);
        let done = ReadFile(its, bytes.as_mut_ptr(), 4, null_mut(), &mut place);
        let error = GetLastError();
        // It may be done at once or later, and both are right.
        say!(
            "{}: at once or later {}",
            question,
            done != 0 || error == 997 || error == 38
        );
        let mut count = 99;
        SetLastError(BEFORE);
        let done = GetOverlappedResult(its, &place, &mut count, 1);
        let text = core::str::from_utf8(&bytes).unwrap_or("?");
        say!(
            "  in the end: {} error {} count {} `{}`",
            done,
            GetLastError(),
            count,
            text
        );
        CloseHandle(place.hEvent);
    }
    closes(its);

    SetFileAttributesW(HELLO, READ_ONLY);
    attributes("a file that is only for reading", HELLO);
    closes(opens(
        "  to read",
        HELLO,
        GENERIC_READ,
        OPEN_EXISTING,
        NORMAL,
    ));
    closes(opens(
        "  to write",
        HELLO,
        GENERIC_WRITE,
        OPEN_EXISTING,
        NORMAL,
    ));
    SetLastError(BEFORE);
    let done = DeleteFileW(HELLO);
    say!("  delete it: {} error {}", done, GetLastError());
    SetFileAttributesW(HELLO, NORMAL);

    for (question, name) in [
        ("the whole path of C:\\a\\..\\b.txt", w!("C:\\a\\..\\b.txt")),
        ("of c:/a/./b/", w!("c:/a/./b/")),
        ("of C:\\..\\..\\x", w!("C:\\..\\..\\x")),
        ("of C:\\a. .\\b. ", w!("C:\\a. .\\b. ")),
        ("of C:\\nul", w!("C:\\nul")),
        ("of nul", w!("nul")),
        ("of \\\\?\\C:\\a\\..\\b", w!("\\\\?\\C:\\a\\..\\b")),
        (
            "of \\\\server\\share\\..\\x",
            w!("\\\\server\\share\\..\\x"),
        ),
        ("of nothing", w!("")),
    ] {
        whole_path(question, name)
    }
    closes(opens(
        "open nul",
        w!("nul"),
        GENERIC_READ,
        OPEN_EXISTING,
        NORMAL,
    ));
    attributes("the drive", w!("C:\\"));
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut path = [0u16; 512];
        let len = GetTempPathW(400, path.as_mut_ptr()) as usize;
        for (to, from) in path[len..].iter_mut().zip(b"carrick_file_opens") {
            *to = u16::from(*from)
        }
        CreateDirectoryW(path.as_ptr(), null());
        if SetCurrentDirectoryW(path.as_ptr()) == 0 {
            ExitProcess(2)
        }
        questions();
        DeleteFileW(HELLO);
        RemoveDirectoryW(FOLDER);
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

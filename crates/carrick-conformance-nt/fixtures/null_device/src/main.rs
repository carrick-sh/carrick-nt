//! Clean-room x86_64 Windows console fixture asking about the device that takes everything and has nothing, `NUL`: which names mean it, how it's opened,
//! and what each call says of it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It makes no file, and it opens nothing else but for reading.
//!
//! Who needs it: in Go's own packages, `os/exec` opens `os.DevNull` for each child without a file of its own, and the tests of `html/template` and `os`
//! read it. The functions are those that these packages call for such a file (Go 1.27.5, BSD licence):
//! - `syscall`: `CreateFileW` (`Open`), `SetFilePointerEx` (`Seek`), `FlushFileBuffers` (`Fsync`), `ReadFile` and `WriteFile`.
//! - `os`: `GetFileType`, `GetConsoleMode`, `GetFileAttributesW` and `DeleteFileW` (`Remove`), `GetFileAttributesExW` (`Stat`), `GetFullPathNameW`,
//!   `GetFinalPathNameByHandleW` (`Readlink`), `GetFileInformationByHandleEx`.
//! - `internal/poll`: `GetFileInformationByHandle`, `GetFileSizeEx`, and the overlapped calls.

#![no_std]
#![no_main]

use core::fmt::{Display, Formatter, Write};
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DeleteFileW, FileStandardInfo, FlushFileBuffers, GetFileAttributesExW,
    GetFileAttributesW, GetFileExInfoStandard, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetFileSizeEx, GetFileType, GetFinalPathNameByHandleW,
    GetFullPathNameW, ReadFile, SetFilePointerEx, WriteFile, BY_HANDLE_FILE_INFORMATION,
    CREATE_ALWAYS, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN, FILE_CURRENT, FILE_END,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_STANDARD_INFO, OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::{CreateEventW, ExitProcess};
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetOverlappedResult, GetQueuedCompletionStatus, OVERLAPPED,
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

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;
/// Units up to the first zero. What isn't a plain letter is its number.
struct Units<'a>(&'a [u16]);
impl Display for Units<'_> {
    fn fmt(&self, to: &mut Formatter<'_>) -> core::fmt::Result {
        for &unit in self.0.iter().take_while(|unit| **unit != 0) {
            match u8::try_from(unit) {
                Ok(byte @ 0x20..=0x7e) => to.write_char(byte.into())?,
                _ => write!(to, "<{unit:x}>")?,
            }
        }
        Ok(())
    }
}

unsafe fn opens(question: &str, name: *const u16, access: u32, how: u32, flags: u32) -> HANDLE {
    SetLastError(BEFORE);
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    let its = CreateFileW(name, access, share, null(), how, flags, null_mut());
    let error = GetLastError();
    let there = its != INVALID_HANDLE_VALUE;
    let kind = if there { GetFileType(its) } else { 0 };
    say!(
        "{}: there {} error {} kind {}",
        question,
        there,
        error,
        kind
    );
    its
}
unsafe fn reads(question: &str, from: HANDLE, len: u32) {
    let (mut to, mut count) = ([b'-'; 8], 77);
    SetLastError(BEFORE);
    let done = ReadFile(from, to.as_mut_ptr(), len, &mut count, null_mut());
    let error = GetLastError();
    let same = to == [b'-'; 8];
    say!(
        "{}: {} error {} count {}, nothing written {}",
        question,
        done,
        error,
        count,
        same
    );
}
unsafe fn writes(question: &str, to: HANDLE, len: u32) {
    let mut count = 77;
    SetLastError(BEFORE);
    let done = WriteFile(to, b"12345678".as_ptr(), len, &mut count, null_mut());
    say!(
        "{}: {} error {} count {}",
        question,
        done,
        GetLastError(),
        count
    );
}
unsafe fn done(question: &str, does: impl FnOnce() -> i32) {
    SetLastError(BEFORE);
    let said = does();
    say!("{}: {} error {}", question, said, GetLastError());
}

/// Which names mean it. Whatever opens is only opened for reading, and nothing new is made.
unsafe fn names() {
    for (question, name) in [
        ("NUL", w!("NUL")),
        ("nul", w!("nul")),
        ("NUL:", w!("NUL:")),
        ("NUL and a space", w!("NUL ")),
        ("NUL.txt", w!("NUL.txt")),
        ("NULL", w!("NULL")),
        (r"\\.\NUL", w!(r"\\.\NUL")),
        (r"\\.\nul", w!(r"\\.\nul")),
        (r"\\?\NUL", w!(r"\\?\NUL")),
        ("//./NUL", w!("//./NUL")),
        (r".\NUL", w!(r".\NUL")),
        (r"C:\NUL", w!(r"C:\NUL")),
        (r"C:\Windows\NUL", w!(r"C:\Windows\NUL")),
        (r"C:\nobody\NUL", w!(r"C:\nobody\NUL")),
    ] {
        let its = opens(question, name, GENERIC_READ, OPEN_EXISTING, 0);
        CloseHandle(its);
        let mut path = [0; 40];
        SetLastError(BEFORE);
        let len = GetFullPathNameW(name, 40, path.as_mut_ptr(), null_mut());
        // A name without a folder would say which one the program is in.
        let ours = path[1] == u16::from(b':') && !question.contains(':');
        let path = if ours { &[][..] } else { &path[..] };
        say!(
            "  its whole path: error {} `{}` {}",
            GetLastError(),
            Units(path),
            !ours && len != 0
        );
        SetLastError(BEFORE);
        let its = GetFileAttributesW(name);
        say!("  its attributes: {:#x} error {}", its, GetLastError());
    }
}
/// Whatever somebody wants, the device is there already.
unsafe fn ways() {
    for (question, how) in [
        ("a new one", CREATE_NEW),
        ("always a new one", CREATE_ALWAYS),
        ("open or make", OPEN_ALWAYS),
        ("open and empty", TRUNCATE_EXISTING),
    ] {
        let its = opens(question, w!("NUL"), BOTH, how, FILE_ATTRIBUTE_NORMAL);
        CloseHandle(its);
    }
    for (question, access, flags) in [
        ("for nothing", 0, 0),
        ("for writing", GENERIC_WRITE, 0),
        ("as a folder", GENERIC_READ, FILE_FLAG_BACKUP_SEMANTICS),
    ] {
        let its = opens(question, w!("NUL"), access, OPEN_EXISTING, flags);
        reads("  a read", its, 8);
        writes("  a write", its, 5);
        CloseHandle(its);
    }
}
unsafe fn reads_and_writes() {
    let its = opens("for both", w!("NUL"), BOTH, OPEN_EXISTING, 0);
    reads("  a read", its, 8);
    reads("  a read of nothing", its, 0);
    writes("  a write", its, 5);
    writes("  a write of nothing", its, 0);
    reads("  a read after that", its, 8);
    for (question, by, from) in [
        ("  to 100", 100, FILE_BEGIN),
        ("  7 further", 7, FILE_CURRENT),
        ("  the end", 0, FILE_END),
        ("  before the beginning", -1, FILE_BEGIN),
    ] {
        let mut now = -77;
        SetLastError(BEFORE);
        let done = SetFilePointerEx(its, by, &mut now, from);
        say!(
            "{}: {} error {} now {}",
            question,
            done,
            GetLastError(),
            now
        );
    }
    let mut size = -77;
    done("  its size", || GetFileSizeEx(its, &mut size));
    say!("    {}", size);
    done("  all is written", || FlushFileBuffers(its));
    let mut mode = 77;
    done("  a console's mode", || GetConsoleMode(its, &mut mode));
    say!("    {}", mode);
    let mut about: BY_HANDLE_FILE_INFORMATION = zeroed();
    done("  about it", || GetFileInformationByHandle(its, &mut about));
    say!(
        "    attributes {:#x} links {}",
        about.dwFileAttributes,
        about.nNumberOfLinks
    );
    let mut more: FILE_STANDARD_INFO = zeroed();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    let to = (&raw mut more).cast();
    done("  more", || {
        GetFileInformationByHandleEx(its, FileStandardInfo, to, len)
    });
    say!(
        "    end {} links {} folder {}",
        more.EndOfFile,
        more.NumberOfLinks,
        more.Directory as u8
    );
    let mut path = [0; 40];
    SetLastError(BEFORE);
    let len = GetFinalPathNameByHandleW(its, path.as_mut_ptr(), 40, 0);
    say!(
        "  its last path: {} error {} `{}`",
        len,
        GetLastError(),
        Units(&path)
    );
    done("  it's closed", || CloseHandle(its));
    let mut its: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
    let to = (&raw mut its).cast();
    done("attributes and more", || {
        GetFileAttributesExW(w!("NUL"), GetFileExInfoStandard, to)
    });
    say!("  {:#x} length {}", its.dwFileAttributes, its.nFileSizeLow);
    done("delete it", || DeleteFileW(w!("NUL")));
}
/// With an event, and then with a port. Nothing here has to wait: a device with nothing in it answers at once.
unsafe fn overlapped() {
    let its = opens(
        "overlapped",
        w!("NUL"),
        BOTH,
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
    );
    let event = CreateEventW(null(), 1, 0, null());
    for is_read in [true, false] {
        let mut about: OVERLAPPED = zeroed();
        about.hEvent = event;
        let (mut bytes, mut count) = ([b'-'; 8], 77);
        SetLastError(BEFORE);
        let said = if is_read {
            ReadFile(its, bytes.as_mut_ptr(), 8, &mut count, &mut about)
        } else {
            WriteFile(its, bytes.as_ptr(), 8, &mut count, &mut about)
        };
        let what = if is_read { "a read" } else { "a write" };
        say!(
            "  {}: {} error {} count {}",
            what,
            said,
            GetLastError(),
            count
        );
        let mut count = 77;
        SetLastError(BEFORE);
        let said = GetOverlappedResult(its, &about, &mut count, 0);
        say!(
            "    in the end: {} error {} count {}",
            said,
            GetLastError(),
            count
        );
        say!(
            "    status {:#x} length {}",
            about.Internal,
            about.InternalHigh
        );
    }
    SetLastError(BEFORE);
    let port = CreateIoCompletionPort(its, null_mut(), 5, 1);
    say!(
        "  with a port: {} error {}",
        !port.is_null(),
        GetLastError()
    );
    for is_read in [true, false] {
        let mut about: OVERLAPPED = zeroed();
        let mut bytes = [b'-'; 8];
        SetLastError(BEFORE);
        let said = if is_read {
            ReadFile(its, bytes.as_mut_ptr(), 8, null_mut(), &mut about)
        } else {
            WriteFile(its, bytes.as_ptr(), 8, null_mut(), &mut about)
        };
        let what = if is_read { "a read" } else { "a write" };
        say!("  {}: {} error {}", what, said, GetLastError());
        let (mut count, mut key, mut which) = (77, 77, null_mut());
        SetLastError(BEFORE);
        // The packet is there before the call comes back, if there is one.
        let got = GetQueuedCompletionStatus(port, &mut count, &mut key, &mut which, 0);
        let error = GetLastError();
        let is_ours = which == &raw mut about;
        say!(
            "    a packet: {} error {} count {} key {} ours {}",
            got,
            error,
            count,
            key,
            is_ours
        );
    }
    CloseHandle(its);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        names();
        ways();
        reads_and_writes();
        overlapped();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

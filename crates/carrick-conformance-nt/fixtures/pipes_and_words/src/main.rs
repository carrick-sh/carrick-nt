//! Clean-room x86_64 Windows console fixture asking what an ordinary program needs after its first
//! line: reading from a pipe, how a file was opened, the current folder, and the words for an error.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - `NtQueryInformationFile` is on Microsoft Learn among the pages for drivers: "NtQueryInformationFile function (ntifs.h)",
//!   "FILE_MODE_INFORMATION structure (ntifs.h)", and "FILE_INFORMATION_CLASS enumeration (wdm.h)" with the number 16.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right. The words for an error are Microsoft's, so it only says whether there are any, how many
//! characters they have and how they end.
//!
//! A read that would never end is made on a thread of its own, and the program says that it still waits.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    FormatMessageW, FORMAT_MESSAGE_ALLOCATE_BUFFER, FORMAT_MESSAGE_ARGUMENT_ARRAY,
    FORMAT_MESSAGE_FROM_STRING, FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS,
};
use windows_sys::Win32::System::Environment::{GetCurrentDirectoryW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, WaitForSingleObject,
};

/// `IO_STATUS_BLOCK`. A status is 4 bytes, and the first member is as long as a pointer.
#[repr(C)]
struct StatusBlock {
    status: u32,
    rest: u32,
    information: u64,
}
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryInformationFile(
        file: HANDLE,
        status: *mut StatusBlock,
        to: *mut c_void,
        length: u32,
        class: u32,
    ) -> u32;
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
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;

struct Pipe {
    reads: HANDLE,
    writes: HANDLE,
}
unsafe fn pipe() -> Pipe {
    let (mut reads, mut writes) = (null_mut(), null_mut());
    if CreatePipe(&mut reads, &mut writes, null(), 0) == 0 {
        ExitProcess(1)
    }
    Pipe { reads, writes }
}
unsafe fn put(pipe: &Pipe, bytes: &[u8]) {
    let mut written = 0;
    WriteFile(
        pipe.writes,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut written,
        null_mut(),
    );
}
/// `ReadFile` for so many bytes. It says what is in the buffer behind them too.
unsafe fn reads(question: &str, from: HANDLE, len: u32) {
    let mut bytes = *b"--------";
    let mut count = BEFORE;
    SetLastError(BEFORE);
    let done = ReadFile(from, bytes.as_mut_ptr(), len, &mut count, null_mut());
    say!(
        "{}: {} error {} count {} `{}`",
        question,
        done,
        GetLastError(),
        count,
        core::str::from_utf8(&bytes).unwrap_or("?")
    );
}

unsafe fn reading() {
    let its = pipe();
    put(&its, b"abcdefg");
    reads("read fewer bytes than there are", its.reads, 3);
    reads("  no bytes", its.reads, 0);
    reads("  more than there are", its.reads, 8);
    put(&its, b"ab");
    put(&its, b"cd");
    reads("two writes, one read", its.reads, 8);

    put(&its, b"xyz");
    let mut count = BEFORE;
    let nowhere = NOWHERE as *mut u8;
    SetLastError(BEFORE);
    let done = ReadFile(its.reads, nowhere, 3, &mut count, null_mut());
    say!(
        "to a place that isn't there: {} error {} count {}",
        done,
        GetLastError(),
        count
    );
    put(&its, b"!");
    reads("  what is left then", its.reads, 8);

    reads("the end for writing", its.writes, 3);
    let event = CreateEventW(null(), 1, 0, null());
    reads("an event", event, 3);
    CloseHandle(event);
    reads("a closed handle", event, 3);
    reads("null", null_mut(), 3);

    put(&its, b"last");
    CloseHandle(its.writes);
    reads("nobody writes any more", its.reads, 3);
    reads("  the rest", its.reads, 8);
    reads("  the end", its.reads, 8);
    reads("  once more", its.reads, 8);
    reads("  no bytes", its.reads, 0);
    CloseHandle(its.reads);
}

static COUNT: AtomicU32 = AtomicU32::new(BEFORE);
static ERROR: AtomicU32 = AtomicU32::new(BEFORE);
static LEN: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn reads_alone(from: *mut c_void) -> u32 {
    let mut bytes = [0; 8];
    let mut count = BEFORE;
    let len = LEN.load(SeqCst);
    let done = ReadFile(from, bytes.as_mut_ptr(), len, &mut count, null_mut());
    COUNT.store(count, SeqCst);
    ERROR.store(GetLastError(), SeqCst);
    done as u32
}
/// A thread reads where there is nothing yet, and then `then` happens.
unsafe fn waits(question: &str, len: u32, then: &str, does: unsafe fn(&Pipe)) {
    let its = pipe();
    LEN.store(len, SeqCst);
    let thread = CreateThread(null(), 0, Some(reads_alone), its.reads, 0, null_mut());
    let still = WaitForSingleObject(thread, 300) != 0;
    say!("{}: it waits {}", question, still);
    does(&its);
    // It ends at once, or it never does.
    let still = WaitForSingleObject(thread, 3000) != 0;
    if still {
        say!("  {}: it still waits", then);
        // Now it ends in any case.
        put(&its, b"end");
        WaitForSingleObject(thread, 10_000);
    } else {
        say!(
            "  {}: count {} error {}",
            then,
            COUNT.load(SeqCst),
            ERROR.load(SeqCst)
        );
    }
    CloseHandle(thread);
}
unsafe fn waiting() {
    waits(
        "read where there is nothing yet",
        8,
        "2 bytes come",
        |its| put(its, b"ab"),
    );
    waits("the same", 8, "nobody writes any more", |its| {
        CloseHandle(its.writes);
    });
    waits("the same", 8, "0 bytes are written", |its| put(its, b""));
    waits(
        "read 0 bytes where there is nothing yet",
        0,
        "2 bytes come",
        |its| put(its, b"ab"),
    );
}

/// `FileModeInformation`.
const MODE: u32 = 16;
unsafe fn mode(question: &str, of: HANDLE, len: u32, class: u32) {
    let mut block = StatusBlock {
        status: 0xaaaa_aaaa,
        rest: 0,
        information: 0xaaaa_aaaa,
    };
    let mut to = [0xaaaa_aaaau32; 4];
    let its = &raw mut block;
    let answer = NtQueryInformationFile(of, its, (&raw mut to).cast(), len, class);
    say!(
        "{}: {:#x} block {:#x} {:#x} mode {:#x} behind it {:#x}",
        question,
        answer,
        (&raw const block.status).read_volatile(),
        (&raw const block.information).read_volatile(),
        (&raw const to[0]).read_volatile(),
        (&raw const to[1]).read_volatile()
    );
}
unsafe fn modes() {
    let its = pipe();
    mode("the mode of a pipe that is read", its.reads, 4, MODE);
    mode("  of the other end", its.writes, 4, MODE);
    mode("  with too little room", its.reads, 3, MODE);
    mode("  with no room", its.reads, 0, MODE);
    mode("  with more room", its.reads, 8, MODE);
    mode("  with a number that nothing has", its.reads, 4, 9999);
    mode("  with 0 as that number", its.reads, 4, 0);
    let mut block = StatusBlock {
        status: 0,
        rest: 0,
        information: 0,
    };
    let nowhere = NOWHERE as *mut c_void;
    let answer = NtQueryInformationFile(its.reads, &mut block, nowhere, 4, MODE);
    say!("  to a place that isn't there: {:#x}", answer);
    let answer =
        NtQueryInformationFile(its.reads, nowhere.cast(), (&raw mut block).cast(), 4, MODE);
    say!("  with no place for the block: {:#x}", answer);
    CloseHandle(its.writes);
    mode("  when nobody writes any more", its.reads, 4, MODE);
    CloseHandle(its.reads);
    mode("  of a closed handle", its.reads, 4, MODE);
    mode("  of null", null_mut(), 4, MODE);
    let event = CreateEventW(null(), 1, 0, null());
    mode("  of an event", event, 4, MODE);
    CloseHandle(event);
    mode("  of my output", GetStdHandle(STD_OUTPUT_HANDLE), 4, MODE);
    for (question, how) in [
        ("  of NUL", 0),
        ("  of NUL, overlapped", FILE_FLAG_OVERLAPPED),
    ] {
        let file = CreateFileW(
            w!("NUL"),
            GENERIC_READ | GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            how,
            null_mut(),
        );
        mode(question, file, 4, MODE);
        CloseHandle(file);
    }
}

const ROOM: usize = 1024;
/// Too long for the stack. Only the first thread uses it.
static mut TEXT: [u16; ROOM] = [0; ROOM];
/// Its first characters, if all of them are ASCII.
unsafe fn text(len: u32) -> Line {
    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    let all = &*(&raw const TEXT);
    for unit in all.iter().take(len as usize) {
        let byte = u8::try_from(*unit).ok().filter(u8::is_ascii);
        let _ = line.write_char(byte.map_or('?', char::from));
    }
    line
}
unsafe fn folder() {
    let to = &raw mut TEXT as *mut u16;
    let answers = |question: &str, room: u32, to: *mut u16| {
        SetLastError(BEFORE);
        let got = GetCurrentDirectoryW(room, to);
        say!("{}: {} error {}", question, got, GetLastError());
        got
    };
    let whole = answers("the current folder", ROOM as u32, to);
    let its = text(whole);
    say!(
        "  it is `{}`",
        core::str::from_utf8(&its.bytes[..its.len]).unwrap_or("?")
    );
    answers("  with no room", 0, null_mut());
    (*to) = 0x2d;
    answers("  with one too few", whole, to);
    say!("  what is there then: {:#x}", *to);
    answers("  with just enough", whole + 1, to);
    for (question, path) in [
        ("go to a folder that isn't there", w!("C:\\no such folder")),
        ("go to no name", w!("")),
        ("go to one with a bad name", w!("C:\\a|b")),
    ] {
        SetLastError(BEFORE);
        let done = SetCurrentDirectoryW(path);
        say!("{}: {} error {}", question, done, GetLastError());
    }
    let after = answers("the current folder after that", ROOM as u32, to);
    say!("  as long as before: {}", after == whole);
}

/// What `FormatMessageW` says of one error, and never the words.
unsafe fn words(question: &str, how: u32, code: u32, language: u32, room: u32) {
    let to = &raw mut TEXT as *mut u16;
    *to = 0x2d;
    SetLastError(BEFORE);
    let got = FormatMessageW(how, null(), code, language, to, room, null());
    let error = GetLastError();
    if got == 0 {
        say!(
            "{} {}: none, error {}, there is {:#x}",
            question,
            code,
            error,
            *to
        );
        return;
    }
    let all = &*(&raw const TEXT);
    let last = |back: u32| got.checked_sub(back).map_or(0, |at| all[at as usize]);
    say!(
        "{} {}: {} characters, error {}, the last three are {:#x} {:#x} {:#x}, behind them {:#x}",
        question,
        code,
        got,
        error,
        last(3),
        last(2),
        last(1),
        all[got as usize]
    );
}
unsafe fn errors() {
    const SYSTEM: u32 = FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS;
    // What Go passes: `src/syscall/syscall_windows.go`.
    const LIKE_GO: u32 = SYSTEM | FORMAT_MESSAGE_ARGUMENT_ARRAY;
    const ENGLISH: u32 = 0x409;
    let all = ROOM as u32;
    for code in [
        0, 1, 2, 3, 5, 6, 8, 38, 50, 87, 109, 120, 122, 126, 127, 183, 232, 258, 487, 998, 1067,
        1460, 9999, 99_999,
    ] {
        words("in English, error", LIKE_GO, code, ENGLISH, all);
    }
    for code in [2, 9999] {
        words("in any language, error", LIKE_GO, code, 0, all);
        words("in German, error", LIKE_GO, code, 0x407, all);
        words(
            "in a language that nobody has, error",
            LIKE_GO,
            code,
            0x3ff,
            all,
        );
    }
    words("a status, error", LIKE_GO, 0xc000_0005, ENGLISH, all);
    words("an HRESULT, error", LIKE_GO, 0x8007_0002, ENGLISH, all);
    words("with little room, error", LIKE_GO, 2, ENGLISH, 5);
    words("with no room, error", LIKE_GO, 2, ENGLISH, 0);
    words("on one line, error", LIKE_GO | 0xff, 2, ENGLISH, all);
    words(
        "from nowhere, error",
        FORMAT_MESSAGE_IGNORE_INSERTS,
        2,
        ENGLISH,
        all,
    );

    let mut made: *mut u16 = null_mut();
    SetLastError(BEFORE);
    let got = FormatMessageW(
        SYSTEM | FORMAT_MESSAGE_ALLOCATE_BUFFER,
        null(),
        2,
        ENGLISH,
        (&raw mut made).cast(),
        0,
        null(),
    );
    say!(
        "in memory of its own, error 2: {} characters, there {}, error {}, given back {}",
        got,
        !made.is_null(),
        GetLastError(),
        LocalFree(made.cast()).is_null()
    );

    // These words are our own.
    let to = &raw mut TEXT as *mut u16;
    let numbers = [7usize, 0x2a];
    let from_us = FORMAT_MESSAGE_FROM_STRING | FORMAT_MESSAGE_ARGUMENT_ARRAY;
    for (question, how, from) in [
        ("two numbers put in", from_us, w!("%2!x! and %1!u!%%")),
        (
            "nothing put in",
            from_us | FORMAT_MESSAGE_IGNORE_INSERTS,
            w!("%2!x! and %1!u!%%"),
        ),
        ("a line", from_us, w!("one%ntwo%0 three")),
    ] {
        SetLastError(BEFORE);
        let got = FormatMessageW(
            how,
            from as *const c_void,
            0,
            0,
            to,
            all,
            numbers.as_ptr().cast(),
        );
        let error = GetLastError();
        let its = text(got);
        say!(
            "{}: {} characters, error {}, `{}`",
            question,
            got,
            error,
            core::str::from_utf8(&its.bytes[..its.len])
                .unwrap_or("?")
                .escape_debug()
        );
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        reading();
        waiting();
        modes();
        folder();
        errors();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

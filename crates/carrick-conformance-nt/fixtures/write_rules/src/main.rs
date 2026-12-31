//! Clean-room x86_64 Windows console fixture asking about writing to a file: at the handle's place, at one that the call says, and at the end; far behind the
//! end; with the wrong right or a wrong buffer; and what a cut does to other handles.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1 (`deps/uv/src/win/fs.c`), Go 1.27.5 (`src/...`), and SQLite, which is a part of Node
//! (`deps/sqlite/sqlite3.c`).
//! - `CreateFileW` with the right to append and not to write: libuv in `fs__open`, line 494. Go in `syscall/syscall_windows.go`, line 385, and with `O_TRUNC`
//!   it asks for the right to write too.
//! - `WriteFile` without a place: `fs__write`, line 1104, for `fs.write` and `fs.appendFile`. Go's `Write` in `internal/poll/fd_windows.go`, line 877.
//! - `WriteFile` with a place: `fs__write` too, if the program says one. Go's `Pwrite`, line 977. SQLite in `winWrite`. The first two keep the handle's place
//!   and put it back (`SetFilePointerEx`, lines 1085 and 1114, and Go's line 969).
//! - `SetFilePointerEx` for `Seek`: Go in `syscall/syscall_windows.go`, line 565.
//! - A new length by `NtSetInformationFile` with `FileEndOfFileInformation`: `fs__ftruncate`, line 2393. By `SetFileInformationByHandle` with
//!   `FileEndOfFileInfo`: Go's `Ftruncate`, line 669. By `SetEndOfFile`: only SQLite, in `winHandleTruncate`, line 51260.
//! - `FlushFileBuffers`: `fs__sync_impl`, line 2349, and Go's `Fsync`, line 755.
//! - `FILE_FLAG_OVERLAPPED` for a file: a Go program can say it in the flags of `os.OpenFile`.
//!
//! With a letter behind its name (`write_rules a`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. What is in a file it reads with a handle of its own,
//! and a point stands for a zero. Known already are a write in the middle, a read with a place (`file_opens.json`), and a write by one thread alone.
//!
//! It works in a new folder of its own below the one for temporary files, and takes its two files and the folder away again, also if something goes wrong. No
//! line has a path. No file is longer than 300,000 bytes.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Wdk::Storage::FileSystem::{FileEndOfFileInformation, NtSetInformationFile};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, GENERIC_READ,
    GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, FileEndOfFileInfo, FlushFileBuffers, GetFileSizeEx,
    GetTempPathW, ReadFile, RemoveDirectoryW, SetEndOfFile, SetFileInformationByHandle,
    SetFilePointerEx, WriteFile, CREATE_ALWAYS, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL,
    FILE_BEGIN, FILE_CURRENT, FILE_END, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
    GetExitCodeThread, SetEvent, SwitchToThread, WaitForSingleObject,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, IO_STATUS_BLOCK, OVERLAPPED};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 320],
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
unsafe fn writes_line(text: core::fmt::Arguments<'_>) {
    let mut line = Line {
        bytes: [0; 320],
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
    ($($text:tt)*) => { writes_line(format_args!($($text)*)) };
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 30_000;

/// The folder below which the program makes its own.
static mut ABOVE: [u16; 512] = [0; 512];
static mut FOLDER: [u16; 512] = [0; 512];
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
const FILE: *const u16 = w!("file.txt");
const LINES: *const u16 = w!("lines.txt");
/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let folder = (&raw mut FOLDER).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        folder.add(at).write(above.add(at).read())
    }
    for its in b"carrick-write_rules-" {
        folder.add(len).write(u16::from(*its));
        len += 1
    }
    let mut number = GetCurrentProcessId();
    while number > 0 {
        folder
            .add(len)
            .write(u16::from(b'0') + (number % 10) as u16);
        len += 1;
        number /= 10
    }
    needs("a folder", CreateDirectoryW(folder, null()) != 0);
    IS_THERE.store(1, SeqCst);
    needs("the way into it", SetCurrentDirectoryW(folder) != 0);
}
/// Takes away what the program has made, by its names, and nothing else.
unsafe fn cleans() -> bool {
    if IS_THERE.swap(0, SeqCst) == 0 {
        return true;
    }
    // The names have no path, so they are only deleted inside this folder.
    let folder = (&raw const FOLDER).cast::<u16>();
    if SetCurrentDirectoryW(folder) != 0 {
        DeleteFileW(FILE);
        DeleteFileW(LINES);
    }
    SetCurrentDirectoryW((&raw const ABOVE).cast());
    RemoveDirectoryW(folder) != 0
}
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        cleans();
        ExitProcess(9)
    }
}

/// The rights as libuv says them. Go's `GENERIC_WRITE` means the same as the second one.
const READS: u32 = FILE_GENERIC_READ;
const WRITES: u32 = FILE_GENERIC_WRITE;
/// `O_APPEND` for both: all but the right to write anywhere.
const APPENDS: u32 = FILE_GENERIC_WRITE & !FILE_WRITE_DATA | FILE_APPEND_DATA;
/// A handle for a file, closed when it goes.
struct File(HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
unsafe fn opens_as(name: *const u16, rights: u32, how: u32, flags: u32) -> File {
    let shares = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let flags = flags | FILE_ATTRIBUTE_NORMAL;
    let its = CreateFileW(name, rights, shares, null(), how, flags, null_mut());
    needs("a handle", its != INVALID_HANDLE_VALUE);
    File(its)
}
unsafe fn opens(rights: u32) -> File {
    opens_as(FILE, rights, OPEN_EXISTING, 0)
}
/// The file has these bytes and no others from now on.
unsafe fn has(what: &[u8]) {
    let its = opens_as(FILE, WRITES, CREATE_ALWAYS, 0);
    fills(&its, what)
}
unsafe fn fills(its: &File, what: &[u8]) {
    let mut count = 0;
    let len = what.len() as u32;
    let said = WriteFile(its.0, what.as_ptr(), len, &mut count, null_mut());
    needs("a whole write", said != 0 && count == len)
}
/// So many of one letter.
unsafe fn has_many(letter: u8, len: usize) {
    has(&[]);
    let its = opens(WRITES);
    let bytes = [letter; 1_000];
    for _ in 0..len / 1_000 {
        fills(&its, &bytes)
    }
}
impl File {
    unsafe fn at(&self) -> i64 {
        let mut now = -99;
        SetFilePointerEx(self.0, 0, &mut now, FILE_CURRENT);
        now
    }
    unsafe fn moves(&self, question: &str, by: i64, from: u32) {
        let mut now = -99;
        let (said, error) = after!(SetFilePointerEx(self.0, by, &mut now, from));
        say!("{question}: {said} error {error}, it's at {now}")
    }
    unsafe fn goes_to(&self, place: i64) {
        needs(
            "a place",
            SetFilePointerEx(self.0, place, null_mut(), FILE_BEGIN) != 0,
        )
    }
    /// Without a place, or with one. Then it says what is in the record, too.
    unsafe fn writes(&self, question: &str, what: &[u8], at: Option<u64>) {
        self.writes_from(question, what.as_ptr(), what.len() as u32, at)
    }
    #[inline(never)]
    unsafe fn writes_from(&self, question: &str, what: *const u8, len: u32, at: Option<u64>) {
        let mut count = 99;
        let mut place = with_place(at.unwrap_or(0));
        let record = if at.is_some() {
            &raw mut place
        } else {
            null_mut()
        };
        let (said, error) = after!(WriteFile(self.0, what, len, &mut count, record));
        let now = self.at();
        if at.is_some() {
            say!(
                "{question}: {said} error {error} count {count}, status {:#x} {}, it's at {now}",
                (&raw const place.Internal).read_volatile(),
                (&raw const place.InternalHigh).read_volatile()
            )
        } else {
            say!("{question}: {said} error {error} count {count}, it's at {now}")
        }
    }
    #[inline(never)]
    unsafe fn reads(&self, question: &str, len: u32, at: Option<u64>) {
        let mut bytes = [b'-'; 16];
        let mut count = 99;
        let mut place = with_place(at.unwrap_or(0));
        let record = if at.is_some() {
            &raw mut place
        } else {
            null_mut()
        };
        let (said, error) = after!(ReadFile(
            self.0,
            bytes.as_mut_ptr(),
            len.min(16),
            &mut count,
            record
        ));
        say!(
            "{question}: {said} error {error} count {count} `{}`, it's at {}",
            shown(&mut bytes),
            self.at()
        )
    }
    unsafe fn size(&self, question: &str) {
        let mut len = -99;
        let (said, error) = after!(GetFileSizeEx(self.0, &mut len));
        say!("{question}: {said} error {error}, {len}")
    }
    /// A new length, as Go says it.
    unsafe fn cuts(&self, question: &str, len: i64) {
        let (said, error) = after!(SetFileInformationByHandle(
            self.0,
            FileEndOfFileInfo,
            (&raw const len).cast(),
            8
        ));
        say!("{question}: {said} error {error}, it's at {}", self.at())
    }
    /// The same as libuv says it.
    unsafe fn cuts_like_libuv(&self, question: &str, len: i64) {
        let mut block: IO_STATUS_BLOCK = zeroed();
        let status = NtSetInformationFile(
            self.0,
            &mut block,
            (&raw const len).cast(),
            8,
            FileEndOfFileInformation,
        );
        say!("{question}: {status:#x}, it's at {}", self.at())
    }
    /// The same as SQLite says it: up to the handle's place.
    unsafe fn ends_here(&self, question: &str) {
        let (said, error) = after!(SetEndOfFile(self.0));
        say!("{question}: {said} error {error}, it's at {}", self.at())
    }
    unsafe fn flushes(&self, question: &str) {
        let (said, error) = after!(FlushFileBuffers(self.0));
        say!("{question}: {said} error {error}")
    }
}
fn with_place(at: u64) -> OVERLAPPED {
    // SAFETY: zeros are a good record.
    let mut its: OVERLAPPED = unsafe { zeroed() };
    its.Anonymous.Anonymous.Offset = at as u32;
    its.Anonymous.Anonymous.OffsetHigh = (at >> 32) as u32;
    its
}
fn shown(bytes: &mut [u8]) -> &str {
    for its in bytes.iter_mut() {
        if *its == 0 {
            *its = b'.'
        }
    }
    core::str::from_utf8(bytes).unwrap_or("?")
}
/// All that is in the file, as somebody else reads it.
#[inline(never)]
unsafe fn shows(question: &str) {
    let its = opens(READS);
    let mut bytes = [0u8; 64];
    let mut count = 0;
    ReadFile(its.0, bytes.as_mut_ptr(), 64, &mut count, null_mut());
    say!(
        "{question}: {count} bytes `{}`",
        shown(&mut bytes[..count as usize])
    )
}
/// The same for a long one: how many of each letter in a row, up to the eighth row.
#[inline(never)]
unsafe fn shows_rows(question: &str) {
    let its = opens(READS);
    let mut rows = [(0u8, 0u32); 8];
    let mut nth = 0;
    let mut bytes = [0u8; 1_000];
    loop {
        let mut count = 0;
        ReadFile(its.0, bytes.as_mut_ptr(), 1_000, &mut count, null_mut());
        if count == 0 {
            break;
        }
        for byte in &bytes[..count as usize] {
            if rows[nth].1 > 0 && rows[nth].0 != *byte {
                nth = (nth + 1).min(7)
            }
            rows[nth].0 = *byte;
            rows[nth].1 += 1
        }
    }
    say!("{question}:");
    for (byte, count) in rows.iter().filter(|its| its.1 > 0) {
        let letter = if *byte == 0 { '.' } else { char::from(*byte) };
        say!("    {count} times `{letter}`")
    }
}

/// The right to append, and nothing more to write with.
unsafe fn appending() {
    has(b"hello");
    let its = opens(APPENDS);
    say!("a handle that may only append: it's at {}", its.at());
    its.writes("  a write", b"abc", None);
    its.moves("  a move to 2", 2, FILE_BEGIN);
    its.writes("  a write then", b"de", None);
    its.writes("  a write with the place 1", b"fg", Some(1));
    its.writes(
        "  a write with the place 40, far behind the end",
        b"hi",
        Some(40),
    );
    shows("    the file");
    let other = opens(WRITES);
    other.goes_to(20);
    other.writes("  somebody else writes at 20", b"XY", None);
    its.writes("  a write", b"jk", None);
    shows("    the file");
    other.cuts("  somebody else cuts it to 3", 3);
    its.writes("  a write", b"lm", None);
    shows("    the file");
    its.moves("  a move to 50", 50, FILE_BEGIN);
    its.writes("  a write of 0 bytes then", b"", None);
    its.reads("  a read", 4, None);
    its.size("  its length");
    drop((its, other));

    has(b"hello");
    let its = opens(READS | APPENDS);
    say!("a handle that may read and append: it's at {}", its.at());
    its.reads("  a read of 2", 2, None);
    its.writes("  a write", b"abc", None);
    its.reads("  a read of 2", 2, None);
    its.moves("  a move to 1", 1, FILE_BEGIN);
    its.reads("  a read of 2 then", 2, None);
    its.writes("  a write with the place 0", b"de", Some(0));
    its.reads("  a read of 2", 2, None);
    shows("    the file");
    drop(its);

    has(b"hello");
    let its = opens(GENERIC_WRITE | APPENDS);
    say!("a handle that may append and write, as Go's with `O_TRUNC`");
    its.writes("  a write", b"ab", None);
    let other = opens(APPENDS);
    other.writes("  somebody else appends", b"cd", None);
    its.writes("  a write", b"ef", None);
    shows("    the file")
}

/// Behind the end, and what is in between.
unsafe fn behind() {
    has(b"hello");
    let its = opens(READS | WRITES);
    its.moves("a move to 10, 5 behind the end", 10, FILE_BEGIN);
    its.size("  its length then");
    its.writes("  a write of 0 bytes", b"", None);
    its.size("  its length then");
    its.writes("  a write of 0 bytes with the place 20", b"", Some(20));
    its.size("  its length then");
    its.writes_from("  a write of 0 bytes from nowhere", null(), 0, None);
    its.writes("  a write of 1", b"x", None);
    shows("    the file");
    its.writes("  a write with the place 20", b"y", Some(20));
    shows("    the file");
    its.moves("  a move by 3 from its end", 3, FILE_END);
    its.moves("  a move by -30 from there", -30, FILE_CURRENT);
    drop(its);

    has(b"aaaaaaaaaaaaaaaaaaaa");
    let its = opens(READS | WRITES);
    its.cuts("20 letters are cut to 5", 5);
    its.cuts("  and are 15 again", 15);
    shows("    the file");
    its.cuts("  it's cut to 3", 3);
    its.writes("  a write with the place 10", b"b", Some(10));
    shows("    the file");
    drop(its);
    has_many(b'a', 20_000);
    shows_rows("20000 letters");
    let its = opens(READS | WRITES);
    its.cuts("  they are cut to 5000", 5_000);
    its.cuts("  and are 15000 again", 15_000);
    shows_rows("    the file");
    its.cuts("  it's cut to 4096", 4_096);
    its.writes("  a write with the place 9000", b"b", Some(9_000));
    shows_rows("    the file")
}

/// Where a handle is after a write, and who else is there.
unsafe fn places() {
    has(b"abcdefghij");
    let its = opens(READS | WRITES);
    its.goes_to(3);
    its.writes("a write at 3", b"AB", None);
    its.reads("  a read of 2 with the place 0", 2, Some(0));
    its.writes("  a write with the place 7", b"CD", Some(7));
    its.writes("  a write without one", b"E", None);
    shows("    the file");
    its.goes_to(3);
    its.writes(
        "  a write with a place of -5 after a move to 3",
        b"F",
        Some(-5i64 as u64),
    );
    shows("    the file");
    drop(its);

    has(b"abcdefghij");
    let one = opens(READS | WRITES);
    let two = opens(READS | WRITES);
    one.writes("two handles of one file, the first writes 4", b"ABCD", None);
    two.writes("  the second writes 2", b"xy", None);
    one.writes("  the first writes 1", b"E", None);
    let mut copied = null_mut();
    let own = GetCurrentProcess();
    let said = DuplicateHandle(own, one.0, own, &mut copied, 0, 0, DUPLICATE_SAME_ACCESS);
    needs("a copy", said != 0);
    let copied = File(copied);
    say!("  a copy of the first is at {}", copied.at());
    copied.writes("  the copy writes 1", b"F", None);
    say!("  the first is at {}, the second at {}", one.at(), two.at());
    one.goes_to(9);
    copied.writes("  the first moves to 9, and the copy writes 2", b"GH", None);
    say!("  the first is at {}, the second at {}", one.at(), two.at());
    shows("    the file");
    drop(one);
    copied.writes("  the first is closed, and the copy writes 1", b"I", None);
    shows("    the file");
    drop((copied, two));

    // It doesn't wait for its end, so it's at once or later.
    has(b"abcdefghij");
    let its = opens_as(FILE, READS | WRITES, OPEN_EXISTING, FILE_FLAG_OVERLAPPED);
    its.writes(
        "a handle that doesn't wait, a write without a place",
        b"X",
        None,
    );
    its.goes_to(3);
    for (question, at) in [
        ("  a write with the place 5", 5),
        ("  a write with the place 14, behind the end", 14),
    ] {
        let mut place = with_place(at);
        place.hEvent = CreateEventW(null(), 1, 0, null());
        needs("an event", !place.hEvent.is_null());
        let (said, error) = after!(WriteFile(its.0, b"YZ".as_ptr(), 2, null_mut(), &mut place));
        let goes_on = said != 0 || error == 997;
        let mut count = 99;
        // It never waits for something that hasn't begun.
        let (said, error) = if goes_on {
            after!(GetOverlappedResult(its.0, &place, &mut count, 1))
        } else {
            (said, error)
        };
        CloseHandle(place.hEvent);
        say!(
            "{question}: at once or later {goes_on}, in the end {said} error {error} count {count}, it's at {}",
            its.at()
        )
    }
    shows("    the file")
}

/// New lengths, and what others see of them.
unsafe fn cutting() {
    has(b"abcdefghij");
    let its = opens(READS | WRITES);
    let other = opens(READS | WRITES);
    other.reads("another handle reads 8", 8, None);
    its.cuts("the file is cut to 4", 4);
    other.size("  its length by the other handle");
    say!("  the other handle is at {}", other.at());
    other.reads("  it reads 2", 2, None);
    other.reads("  it reads 2 with the place 8", 2, Some(8));
    other.reads("  it reads 2 with the place 4", 2, Some(4));
    other.goes_to(8);
    other.writes("  it writes at 8", b"Z", None);
    shows("    the file");
    its.goes_to(6);
    its.cuts("a handle at 6 cuts it to 2", 2);
    its.cuts("  the same length once more", 2);
    its.writes("  and writes", b"Y", None);
    shows("    the file");
    its.cuts("  a length of -1", -1);
    its.cuts_like_libuv("  the same as libuv says it", -1);
    its.cuts_like_libuv("  a length of 3", 3);
    its.cuts_like_libuv("  a length of 6", 6);
    shows("    the file");
    its.cuts("  a length of 0", 0);
    shows("    the file");
    drop((its, other));

    has(b"abcdefghij");
    let its = opens(READS | WRITES);
    its.goes_to(4);
    its.ends_here("`SetEndOfFile` at 4");
    shows("    the file");
    its.goes_to(8);
    its.ends_here("  at 8, behind the end");
    shows("    the file");
    its.ends_here("  once more");
    its.goes_to(0);
    its.ends_here("  at 0");
    shows("    the file")
}

/// Which right is enough for what.
unsafe fn rights() {
    for (question, rights) in [
        ("the right to write", WRITES),
        ("only the right to append", APPENDS),
        ("only the right to read", READS),
        (
            "only the right to write its attributes",
            FILE_WRITE_ATTRIBUTES,
        ),
        (
            "only the right to read its attributes",
            FILE_READ_ATTRIBUTES,
        ),
        ("`GENERIC_WRITE`, as Go says it", GENERIC_WRITE),
        ("`GENERIC_READ`, as Go says it", GENERIC_READ),
    ] {
        has(b"abcdefghij");
        let its = opens(rights);
        say!("{question}");
        its.moves("  a move to 2", 2, FILE_BEGIN);
        its.writes("  a write", b"X", None);
        its.writes("  a write with the place 5", b"Y", Some(5));
        its.writes("  a write of 0 bytes", b"", None);
        its.flushes("  a flush");
        its.size("  its length");
        its.cuts("  a length of 9", 9);
        its.cuts_like_libuv("  a length of 8, as libuv says it", 8);
        its.cuts("  a length of 12", 12);
        its.moves("  a move to 7", 7, FILE_BEGIN);
        its.ends_here("  `SetEndOfFile` then");
        shows("    the file")
    }
}

/// Bytes that aren't there.
unsafe fn buffers() {
    // So many pages can be read, and behind them nobody can.
    const PAGE: usize = 4_096;
    const GOOD: usize = 64 * PAGE;
    let all = VirtualAlloc(null(), GOOD + PAGE, MEM_RESERVE, PAGE_NOACCESS);
    needs("room", !all.is_null());
    let some = VirtualAlloc(all, GOOD, MEM_COMMIT, PAGE_READWRITE);
    needs("pages", some == all);
    let bytes = all.cast::<u8>();
    for at in 0..GOOD {
        bytes.add(at).write_volatile(b'b')
    }
    let end = bytes.add(GOOD);

    has(b"hello");
    let its = opens(READS | WRITES);
    its.goes_to(2);
    its.writes_from("a write of 4 from a page that isn't there", end, 4, None);
    its.writes_from("  with the place 1", end, 4, Some(1));
    its.writes_from("  of 0 bytes", end, 0, None);
    its.writes_from(
        "  of 4 that are there, up to the last one",
        end.sub(4),
        4,
        None,
    );
    shows("    the file");
    drop(its);
    // The first bytes are there, and the last 16 aren't.
    for good in [10, PAGE, 5_000, GOOD] {
        let what = end.sub(good);
        let len = (good + 16) as u32;
        say!("{good} bytes are there, and 16 more aren't");
        has(b"hello");
        let its = opens(READS | WRITES);
        its.goes_to(2);
        its.writes_from("  a write at 2 into a file of 5", what, len, None);
        its.size("    its length");
        shows_rows("    the file");
        drop(its);
        has(b"hello");
        let its = opens(APPENDS);
        its.writes_from(
            "  a write by a handle that may only append",
            what,
            len,
            None,
        );
        its.size("    its length");
        shows_rows("    the file");
        its.writes("    and a good one", b"z", None);
        its.size("    its length")
    }
    // As much is there already.
    has_many(b'a', 10_000);
    let its = opens(READS | WRITES);
    let what = end.sub(5_000);
    its.writes_from("the same into a file of 10000", what, 5_016, None);
    shows_rows("    the file")
}

/// A line has eight bytes: a letter for its thread, five digits and its end.
const LINE: usize = 8;
const EACH: u32 = 2_000;
/// So often the two wait for each other: after so many lines.
const TOGETHER: u32 = 10;
/// One of two that append at once.
struct Appends {
    of: HANDLE,
    letter: u8,
    goes: HANDLE,
    /// How many lines each of them has begun.
    mine: *const AtomicU32,
    others: *const AtomicU32,
    failed: AtomicU32,
}
unsafe extern "system" fn appends(its: *mut c_void) -> u32 {
    let its = &*(its as *const Appends);
    WaitForSingleObject(its.goes, TOO_LONG);
    for nth in 0..EACH {
        (*its.mine).store(nth + 1, SeqCst);
        if nth % TOGETHER == 0 {
            // Both are at the same line then, so they really write beside each other.
            let mut left = 50_000_000u32;
            while (*its.others).load(SeqCst) <= nth && left > 0 {
                SwitchToThread();
                left -= 1
            }
            if left == 0 {
                return 1;
            }
        }
        let line = line(its.letter, nth);
        let mut count = 0;
        let said = WriteFile(its.of, line.as_ptr(), LINE as u32, &mut count, null_mut());
        if said == 0 || count != LINE as u32 {
            its.failed.fetch_add(1, SeqCst);
        }
    }
    0
}
fn line(letter: u8, nth: u32) -> [u8; LINE] {
    let mut its = [letter, 0, 0, 0, 0, 0, b'\r', b'\n'];
    let mut rest = nth;
    for digit in its[1..6].iter_mut().rev() {
        *digit = b'0' + (rest % 10) as u8;
        rest /= 10
    }
    its
}
/// What has become of the lines of both. It never says in which order they came.
unsafe fn counts_lines() {
    let its = opens_as(LINES, READS, OPEN_EXISTING, 0);
    its.size("  the file");
    let mut whole = [0u32; 2];
    let mut in_order = [0u32; 2];
    let mut others = 0;
    let mut turns = 0;
    let mut last = 0;
    loop {
        let mut bytes = [0u8; LINE];
        let mut count = 0;
        ReadFile(
            its.0,
            bytes.as_mut_ptr(),
            LINE as u32,
            &mut count,
            null_mut(),
        );
        if count == 0 {
            break;
        }
        let digits = &bytes[1..6];
        let is_number = digits.iter().all(u8::is_ascii_digit);
        let nth = digits.iter().fold(0, |all, its| {
            all * 10 + u32::from(its.wrapping_sub(b'0') % 10)
        });
        let who = usize::from(bytes[0].wrapping_sub(b'a'));
        let ends = bytes[6] == b'\r' && bytes[7] == b'\n';
        if count as usize != LINE || !is_number || who > 1 || !ends {
            others += 1;
            continue;
        }
        whole[who] += 1;
        in_order[who] += u32::from(in_order[who] == nth);
        turns += u32::from(last != bytes[0]);
        last = bytes[0]
    }
    say!(
        "    whole lines {} and {}, each thread's in their order {} and {}, anything else {others}",
        whole[0],
        whole[1],
        in_order[0],
        in_order[1]
    );
    say!("    they came by turns more than once: {}", turns > 2)
}
unsafe fn both_append(question: &str, first: &File, second: &File) {
    let written = [AtomicU32::new(0), AtomicU32::new(0)];
    let goes = CreateEventW(null(), 1, 0, null());
    needs("an event", !goes.is_null());
    let both = [(first, b'a', 0), (second, b'b', 1)].map(|(of, letter, me)| Appends {
        of: of.0,
        letter,
        goes,
        mine: &written[me],
        others: &written[1 - me],
        failed: AtomicU32::new(0),
    });
    let threads = [&both[0], &both[1]].map(|its| {
        let its = (its as *const Appends).cast();
        CreateThread(null(), 0, Some(appends), its, 0, null_mut())
    });
    needs("two threads", threads.iter().all(|its| !its.is_null()));
    SetEvent(goes);
    for its in threads {
        needs("their end", WaitForSingleObject(its, 4 * TOO_LONG) == 0);
        let mut code = 1;
        GetExitCodeThread(its, &mut code);
        needs("the other thread's turn", code == 0);
        CloseHandle(its);
    }
    CloseHandle(goes);
    let failed = both.each_ref().map(|its| its.failed.load(SeqCst));
    say!(
        "{question}: writes that failed {} and {}",
        failed[0],
        failed[1]
    );
    counts_lines()
}
/// Two threads that append at once, 2,000 lines each.
unsafe fn together() {
    let empty = || drop(opens_as(LINES, WRITES, CREATE_ALWAYS, 0));
    empty();
    let its = opens_as(LINES, APPENDS, OPEN_EXISTING, 0);
    for letter in [b'a', b'b'] {
        for nth in 0..EACH {
            fills(&its, &line(letter, nth))
        }
    }
    say!("one thread writes the lines of both, one after the other");
    counts_lines();
    empty();
    let two = opens_as(LINES, APPENDS, OPEN_EXISTING, 0);
    both_append("two threads append, each with a handle", &its, &two);
    empty();
    both_append("two threads append with one handle", &its, &its);
    drop((its, two));
    empty();
    let its = opens_as(LINES, WRITES, OPEN_EXISTING, 0);
    both_append(
        "two threads write with one handle, at its place",
        &its,
        &its,
    )
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        begins();
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'a', appending as unsafe fn()),
            (b'e', behind),
            (b'p', places),
            (b'c', cutting),
            (b'r', rights),
            (b'b', buffers),
            (b't', together),
        ] {
            if only.is_none_or(|its| its == letter) {
                part()
            }
        }
        say!("the folder goes: {}", cleans());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe {
        cleans();
        ExitProcess(101)
    }
}

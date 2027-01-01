//! Clean-room x86_64 Windows console fixture asking about the three calls around files that no other program here asks about, `ReOpenFile`, `FindFirstFileExW` and `CopyFileW`, and what the
//! programs about opens, names and deletes have left open.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: Node v26.15.1.
//! - `ReOpenFile`: libuv in `fs__fchmod` (`deps/uv/src/win/fs.c`), to get the right to set the marks, with nothing shared and no flags.
//! - `FindFirstFileExW`: `fs.rmSync` and `fs.cpSync` go through folders with it.
//! - `CopyFileW`: `fs.cpSync` copies each file with it.
//! - The other questions belong to calls whose callers are in `open_rules`, `rename_rules` and `delete_rules`.
//!
//! With a letter behind its name (`copy_rules c`) it asks only the questions of one part: `r`, `f`, `c`, `o`, `d` or `m`. The recording is of all of them. With `q` it does nothing and ends with 77: it
//! starts a copy of itself in this way, and only to see whether that starts.
//!
//! Each line of output is `question: answer`. A status is a hexadecimal number, and an error of Windows a decimal one. 0 means that it went well. It says what it saw and never whether that is right.
//! Each part begins with a case whose answer is known.
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if something goes wrong. No line has a path or a
//! time.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Wdk::Storage::FileSystem::NtSetInformationFile;
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, FILETIME, GENERIC_READ, GENERIC_WRITE,
    HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileW, CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FindClose,
    FindFirstFileExW, FindFirstFileW, FindNextFileW, GetFileAttributesW,
    GetFileInformationByHandle, GetTempPathW, MoveFileExW, ReOpenFile, ReadFile, RemoveDirectoryW,
    SetFileAttributesW, SetFileInformationByHandle, SetFileTime, WriteFile,
    BY_HANDLE_FILE_INFORMATION, CREATE_ALWAYS, CREATE_NEW, DELETE, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, INVALID_FILE_ATTRIBUTES,
    MOVEFILE_REPLACE_EXISTING, OPEN_EXISTING, SYNCHRONIZE, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, PAGE_READONLY,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetCurrentProcessId, GetExitCodeProcess,
    TerminateProcess, WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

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

/// The folder below which the program makes its own.
static mut ABOVE: [u16; 512] = [0; 512];
static mut OURS: [u16; 512] = [0; 512];
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
const ONE: *const u16 = w!("one");
const TWO: *const u16 = w!("two");
const THREE: *const u16 = w!("three");
const PLACE: *const u16 = w!("place");
const IN_PLACE: *const u16 = w!("place\\in");
const BELOW_PLACE: *const u16 = w!("place\\sub");
const NO_PLACE: *const u16 = w!("nowhere\\one");
/// A copy of this program.
const COPY: *const u16 = w!("copy.exe");
/// All names that it ever makes in there, and what is inside of a folder comes first.
const NAMES: [*const u16; 7] = [IN_PLACE, BELOW_PLACE, ONE, TWO, THREE, PLACE, COPY];

/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-copy_rules-" {
        ours.add(len).write(u16::from(*its));
        len += 1
    }
    let mut number = GetCurrentProcessId();
    while number > 0 {
        ours.add(len).write(u16::from(b'0') + (number % 10) as u16);
        len += 1;
        number /= 10
    }
    needs("a folder", CreateDirectoryW(ours, null()) != 0);
    IS_THERE.store(1, SeqCst);
    needs("the way into it", SetCurrentDirectoryW(ours) != 0);
}
/// Takes away what a question has left, by its names and nothing else. The marks go first.
unsafe fn clears() {
    for name in NAMES {
        if GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES {
            SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
            DeleteFileW(name);
            RemoveDirectoryW(name);
        }
    }
}
unsafe fn cleans() -> bool {
    if IS_THERE.swap(0, SeqCst) == 0 {
        return true;
    }
    // The names have no path, so they are only deleted inside this folder.
    let ours = (&raw const OURS).cast::<u16>();
    if SetCurrentDirectoryW(ours) != 0 {
        clears()
    }
    SetCurrentDirectoryW((&raw const ABOVE).cast());
    RemoveDirectoryW(ours) != 0
}
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        cleans();
        ExitProcess(9)
    }
}

const ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
const NO_DELETE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
const NO_WRITE: u32 = FILE_SHARE_READ | FILE_SHARE_DELETE;
const BACKUP: u32 = FILE_FLAG_BACKUP_SEMANTICS;

/// A handle, closed when it goes.
struct File(HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
/// What a call has given that says -1 if it can't.
unsafe fn opened(its: HANDLE) -> Result<File, u32> {
    if its == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(File(its))
    }
}
unsafe fn tries(
    name: *const u16,
    rights: u32,
    shares: u32,
    how: u32,
    flags: u32,
) -> Result<File, u32> {
    opened(CreateFileW(
        name,
        rights,
        shares,
        null(),
        how,
        flags,
        null_mut(),
    ))
}
/// The error of an open that isn't used for anything, or 0.
fn error_of(its: Result<File, u32>) -> u32 {
    its.err().unwrap_or(0)
}
unsafe fn sure(its: Result<File, u32>) -> File {
    match its {
        Ok(its) => its,
        Err(error) => {
            SetLastError(error);
            needs("a handle", false);
            ExitProcess(9)
        }
    }
}
/// Somebody has a file or a folder open.
unsafe fn holds(name: *const u16, rights: u32, shares: u32) -> File {
    sure(tries(name, rights, shares, OPEN_EXISTING, BACKUP))
}
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}

/// What is under a name before a question.
#[derive(Clone, Copy)]
enum There {
    Nothing,
    /// A file with 5 bytes and such marks.
    Marked(u32),
    Folder,
}
use There::*;
const PLAIN: There = Marked(FILE_ATTRIBUTE_NORMAL);
const FIXED: There = Marked(FILE_ATTRIBUTE_READONLY);
const HIDDEN: There = Marked(FILE_ATTRIBUTE_HIDDEN);
unsafe fn makes(name: *const u16, what: There) {
    match what {
        Nothing => {}
        Marked(marks) => makes_file(name, marks, b"hello"),
        Folder => needs("a folder in it", CreateDirectoryW(name, null()) != 0),
    }
}
unsafe fn makes_file(name: *const u16, marks: u32, bytes: &[u8]) {
    let its = sure(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, marks));
    let (mut count, len) = (0, bytes.len() as u32);
    WriteFile(its.0, bytes.as_ptr(), len, &mut count, null_mut());
    needs("a file with its bytes", count == len);
    // A time that has gone long ago.
    needs(
        "a file with its time",
        SetFileTime(its.0, null(), null(), &LONG_AGO) != 0,
    )
}
const LONG_AGO: FILETIME = FILETIME {
    dwLowDateTime: 0,
    dwHighDateTime: 0x01c0_0000,
};
/// Nothing of the last question is left, and these are under `one` and `two` now.
unsafe fn begins_with(one: There, two: There) {
    clears();
    let gone = |name| GetFileAttributesW(name) == INVALID_FILE_ATTRIBUTES;
    needs("an empty folder", NAMES.into_iter().all(gone));
    makes(ONE, one);
    makes(TWO, two)
}
unsafe fn has_second_name(name: *const u16, of: *const u16) {
    needs("a second name", CreateHardLinkW(name, of, null()) != 0)
}

/// What is under a name now, without its times.
enum Its {
    Not(u32),
    File {
        marks: u32,
        len: u32,
        names: u32,
        /// Whether its bytes are as old as those that this program makes.
        is_old: bool,
    },
}
impl core::fmt::Display for Its {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Its::Not(error) => write!(f, "nothing ({error})"),
            Its::File {
                marks,
                len,
                names,
                is_old,
            } => {
                let written = if *is_old { "long ago" } else { "now" };
                write!(
                    f,
                    "{len} bytes, marks {marks:#x}, {names} names, written {written}"
                )
            }
        }
    }
}
/// Without any right, so nobody who has it open can be in the way.
unsafe fn its(name: *const u16) -> Its {
    let file = match tries(name, 0, ALL, OPEN_EXISTING, BACKUP) {
        Ok(file) => file,
        Err(error) => return Its::Not(error),
    };
    let mut told: BY_HANDLE_FILE_INFORMATION = zeroed();
    if GetFileInformationByHandle(file.0, &mut told) == 0 {
        return Its::Not(GetLastError());
    }
    let (time, old) = (told.ftLastWriteTime, LONG_AGO);
    Its::File {
        marks: told.dwFileAttributes,
        len: told.nFileSizeLow,
        names: told.nNumberOfLinks,
        is_old: time.dwHighDateTime == old.dwHighDateTime
            && time.dwLowDateTime == old.dwLowDateTime,
    }
}
/// Whether the folder still has a name in its list, or the error.
struct Listed(u32);
impl core::fmt::Display for Listed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            0 => f.write_str("in the list"),
            error => write!(f, "not in the list ({error})"),
        }
    }
}
unsafe fn listed(name: *const u16) -> Listed {
    let mut found: WIN32_FIND_DATAW = zeroed();
    let its = FindFirstFileW(name, &mut found);
    if its == INVALID_HANDLE_VALUE {
        return Listed(GetLastError());
    }
    FindClose(its);
    Listed(0)
}
/// The first byte that a handle reads from where it is, or the error.
struct Reads(Result<Option<u8>, u32>);
impl core::fmt::Display for Reads {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Ok(Some(byte)) => write!(f, "`{}`", char::from(byte)),
            Ok(None) => f.write_str("nothing"),
            Err(error) => write!(f, "error {error}"),
        }
    }
}
unsafe fn reads(its: &File) -> Reads {
    let (mut byte, mut count) = ([0u8; 1], 0);
    if ReadFile(its.0, byte.as_mut_ptr(), 1, &mut count, null_mut()) == 0 {
        return Reads(Err(GetLastError()));
    }
    Reads(Ok((count == 1).then_some(byte[0])))
}
/// The error of a write of one byte, or 0.
unsafe fn writes(its: &File) -> u32 {
    let mut count = 0;
    why(WriteFile(its.0, b"w".as_ptr(), 1, &mut count, null_mut()))
}

/// One more handle for what this one is for.
unsafe fn again(its: &File, rights: u32, shares: u32, flags: u32) -> Result<File, u32> {
    opened(ReOpenFile(its.0, rights, shares, flags))
}
const RIGHTS: [(u32, &str); 7] = [
    (GENERIC_READ, "read"),
    (0, "nothing"),
    (GENERIC_WRITE, "write"),
    (GENERIC_READ | GENERIC_WRITE, "read and write"),
    (FILE_READ_ATTRIBUTES, "read marks"),
    (FILE_WRITE_ATTRIBUTES, "write marks"),
    (DELETE, "delete"),
];
unsafe fn opens_again() {
    begins_with(PLAIN, Nothing);
    let first = holds(ONE, GENERIC_READ, ALL);
    say!("the first one reads {}", reads(&first));
    match again(&first, GENERIC_READ, ALL, 0) {
        Ok(second) => say!(
            "ReOpenFile to read: 0; it reads {}, and the first one then {}",
            reads(&second),
            reads(&first)
        ),
        Err(error) => say!("ReOpenFile to read: {error}"),
    }
    drop(first);
    for (one, what) in [(PLAIN, "a file"), (FIXED, "a read-only file")] {
        for (has, first) in [(GENERIC_READ, "reads"), (0, "may do nothing")] {
            say!("{what}, and the first handle {first} and shares all");
            for (rights, to) in RIGHTS {
                begins_with(one, Nothing);
                let its = holds(ONE, has, ALL);
                let alone = error_of(again(&its, rights, 0, 0));
                match again(&its, rights, ALL, 0) {
                    Ok(second) => say!(
                        "  to {to}: 0; it reads {}, writes {}; and if it shares nothing {alone}",
                        reads(&second),
                        writes(&second)
                    ),
                    Err(error) => say!("  to {to}: {error}; and if it shares nothing {alone}"),
                }
            }
        }
    }
    say!("the first handle reads and shares only reading");
    for (rights, to) in RIGHTS {
        begins_with(PLAIN, Nothing);
        let its = holds(ONE, GENERIC_READ, FILE_SHARE_READ);
        say!("  to {to}: {}", error_of(again(&its, rights, ALL, 0)))
    }
    say!("flags, to read and all is shared");
    for (flags, what) in [
        (0, "none"),
        (BACKUP, "for a backup"),
        (FILE_FLAG_OVERLAPPED, "its calls go on"),
        (FILE_FLAG_DELETE_ON_CLOSE, "it goes with its handle"),
        (FILE_ATTRIBUTE_NORMAL, "the mark for none"),
        (FILE_ATTRIBUTE_READONLY, "a mark"),
        (0x0100_0000, "the names of POSIX"),
        (0x0080_0000, "for a session"),
        (0x0020_0000, "the link itself"),
        (0x0010_0000, "nothing is fetched"),
        (0x0040_0000, "a flag without a name"),
    ] {
        begins_with(PLAIN, Nothing);
        let its = holds(ONE, GENERIC_READ, ALL);
        let error = error_of(again(&its, GENERIC_READ, ALL, flags));
        drop(its);
        say!("  {what}: {error}, and then `one` is {}", listed(ONE))
    }
    begins_with(PLAIN, Nothing);
    let its = holds(ONE, GENERIC_READ, ALL);
    let error = error_of(again(&its, DELETE, ALL, FILE_FLAG_DELETE_ON_CLOSE));
    drop(its);
    say!(
        "  to delete, and it goes with its handle: {error}, and then `one` is {}",
        listed(ONE)
    );
    begins_with(PLAIN, Folder);
    let file = holds(ONE, GENERIC_READ, ALL);
    say!(
        "a share that nobody has: {}, a right that nobody has: {}",
        error_of(again(&file, GENERIC_READ, 8, 0)),
        error_of(again(&file, 0x0800_0000, ALL, 0))
    );
    let folder = holds(TWO, GENERIC_READ, ALL);
    say!(
        "a folder: {}, for a backup {}, to write marks {}, and that for a backup {}",
        error_of(again(&folder, GENERIC_READ, ALL, 0)),
        error_of(again(&folder, GENERIC_READ, ALL, BACKUP)),
        error_of(again(&folder, FILE_WRITE_ATTRIBUTES, ALL, 0)),
        error_of(again(&folder, FILE_WRITE_ATTRIBUTES, ALL, BACKUP))
    );
    drop(folder);
    let nothing = sure(tries(w!("NUL"), GENERIC_READ, ALL, OPEN_EXISTING, 0));
    say!("NUL: {}", error_of(again(&nothing, GENERIC_READ, ALL, 0)));
    let (mut reader, mut writer) = (null_mut(), null_mut());
    needs(
        "a pipe",
        CreatePipe(&mut reader, &mut writer, null(), 0) != 0,
    );
    let (reader, writer) = (File(reader), File(writer));
    say!(
        "a pipe: its reader {}, its writer {}",
        error_of(again(&reader, GENERIC_READ, ALL, 0)),
        error_of(again(&writer, GENERIC_WRITE, ALL, 0))
    );
    let event = CreateEventW(null(), 1, 0, null());
    needs("an event", !event.is_null());
    let event = File(event);
    say!(
        "an event: {}, no handle: {}",
        error_of(again(&event, GENERIC_READ, ALL, 0)),
        error_of(opened(ReOpenFile(null_mut(), GENERIC_READ, ALL, 0)))
    );
    drop(file);
    say!("what has become of the name");
    for (class, flags, what) in [
        (GOES_OLD, 1, "it goes with the last handle"),
        (GOES, 3, "it goes at once"),
    ] {
        begins_with(PLAIN, Nothing);
        let its = holds(ONE, GENERIC_READ, ALL);
        let by = holds(ONE, DELETE, ALL);
        let said = says(&by, class, flags);
        let going = error_of(again(&its, GENERIC_READ, ALL, 0));
        drop(by);
        say!(
            "  {what}: {said:#x}; again {going}, and with that handle closed {}",
            error_of(again(&its, GENERIC_READ, ALL, 0))
        )
    }
    begins_with(PLAIN, Nothing);
    let its = holds(ONE, GENERIC_READ, ALL);
    let moved = why(MoveFileExW(ONE, TWO, 0));
    say!(
        "  it has another one: {moved}; again {}",
        error_of(again(&its, GENERIC_READ, ALL, 0))
    )
}

/// What a search finds: how many files, folders and points, or the error.
struct Finds {
    error: u32,
    files: u32,
    folders: u32,
    points: u32,
    /// Whether a name has a short one beside it.
    has_short: bool,
}
impl core::fmt::Display for Finds {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.error != 0 {
            return write!(f, "error {}", self.error);
        }
        let short = if self.has_short { ", short names" } else { "" };
        write!(
            f,
            "{} files, {} folders, {} points{short}",
            self.files, self.folders, self.points
        )
    }
}
/// Goes through the rest of a search and ends it.
unsafe fn finds(search: HANDLE, mut found: WIN32_FIND_DATAW) -> Finds {
    let mut its = Finds {
        error: 0,
        files: 0,
        folders: 0,
        points: 0,
        has_short: false,
    };
    if search == INVALID_HANDLE_VALUE {
        its.error = GetLastError();
        return its;
    }
    loop {
        let is_point = found.cFileName[0] == u16::from(b'.');
        if is_point {
            its.points += 1
        } else if found.dwFileAttributes & 0x10 != 0 {
            its.folders += 1
        } else {
            its.files += 1
        }
        its.has_short |= found.cAlternateFileName[0] != 0;
        if FindNextFileW(search, &mut found) == 0 {
            break;
        }
    }
    FindClose(search);
    its
}
unsafe fn finds_ex(
    name: *const u16,
    level: i32,
    op: i32,
    filter: *const c_void,
    flags: u32,
) -> Finds {
    let mut found: WIN32_FIND_DATAW = zeroed();
    let to = (&raw mut found).cast();
    let search = FindFirstFileExW(name, level, to, op, filter, flags);
    finds(search, found)
}
unsafe fn searches() {
    begins_with(PLAIN, Nothing);
    makes(PLACE, Folder);
    makes(IN_PLACE, PLAIN);
    makes(BELOW_PLACE, Folder);
    let everything = w!("place\\*");
    let mut found: WIN32_FIND_DATAW = zeroed();
    let search = FindFirstFileW(everything, &mut found);
    say!("FindFirstFileW: {}", finds(search, found));
    say!("FindFirstFileExW with which level, operation and flags");
    for (level, op, flags) in [
        (0, 0, 0),
        (1, 0, 0),
        (2, 0, 0),
        (-1, 0, 0),
        (0, 1, 0),
        (0, 2, 0),
        (0, 3, 0),
        (0, -1, 0),
        (0, 0, 1),
        (0, 0, 2),
        (0, 0, 4),
        (0, 0, 7),
        (0, 0, 8),
        (0, 0, 0x10),
        (1, 1, 2),
    ] {
        say!(
            "  {level}, {op}, {flags:#x}: {}",
            finds_ex(everything, level, op, null(), flags)
        )
    }
    let filter = 0u32;
    say!(
        "with a filter: {}",
        finds_ex(everything, 0, 0, (&raw const filter).cast(), 0)
    );
    say!("names, by FindFirstFileW and by FindFirstFileExW with 1, 0, 0x0");
    for (name, what) in [
        (ONE, "a file"),
        (PLACE, "a folder"),
        (w!("ONE"), "a file in large letters"),
        (w!("place\\"), "a folder and a backslash"),
        (w!("one\\*"), "in a file"),
        (w!("two"), "nothing"),
        (w!("place\\n*"), "nothing that fits"),
        (w!("nowhere\\*"), "in no folder"),
        (w!(""), "no name"),
        (w!("a?b|c"), "a wrong letter"),
        (w!("*\\in"), "a star in the folder"),
    ] {
        let mut found: WIN32_FIND_DATAW = zeroed();
        let search = FindFirstFileW(name, &mut found);
        let old = finds(search, found);
        say!("  {what}: {old}; {}", finds_ex(name, 1, 0, null(), 0))
    }
    say!(
        "in large letters, and they count (0x1): {}",
        finds_ex(w!("ONE"), 1, 0, null(), 1)
    );
    say!("two mistakes at once");
    say!(
        "  a level and no such folder: {}, an operation and no such folder: {}, a flag and no such folder: {}",
        finds_ex(NO_PLACE, 2, 0, null(), 0),
        finds_ex(NO_PLACE, 0, 3, null(), 0),
        finds_ex(NO_PLACE, 0, 0, null(), 8)
    )
}

unsafe fn copies() {
    begins_with(PLAIN, Nothing);
    let error = why(CopyFileW(ONE, TWO, 1));
    say!("CopyFileW onto nothing: {error}; two is {}", its(TWO));
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (HIDDEN, "a hidden file"),
        (Folder, "a folder"),
        (Nothing, "nothing"),
    ] {
        for (two, onto) in [
            (Nothing, "nothing"),
            (PLAIN, "a file"),
            (FIXED, "a read-only file"),
            (HIDDEN, "a hidden file"),
            (Folder, "a folder"),
        ] {
            say!("{what} onto {onto}");
            for (only_new, how) in [(0, "over it"), (1, "only a new one")] {
                begins_with(one, two);
                let error = why(CopyFileW(ONE, TWO, only_new));
                say!("  {how}: {error}; one is {}; two is {}", its(ONE), its(TWO))
            }
        }
        begins_with(one, Nothing);
        say!(
            "{what} into a folder that isn't there: {}, onto itself {}, and only a new one {}",
            why(CopyFileW(ONE, NO_PLACE, 0)),
            why(CopyFileW(ONE, ONE, 0)),
            why(CopyFileW(ONE, ONE, 1))
        )
    }
    begins_with(PLAIN, Nothing);
    say!(
        "from a folder that isn't there: {}, from no name {}, to no name {}, in a file {}, out of a file {}",
        why(CopyFileW(NO_PLACE, TWO, 0)),
        why(CopyFileW(w!(""), TWO, 0)),
        why(CopyFileW(ONE, w!(""), 0)),
        why(CopyFileW(ONE, w!("one\\two"), 0)),
        why(CopyFileW(w!("one\\two"), TWO, 0))
    );
    begins_with(PLAIN, Nothing);
    has_second_name(TWO, ONE);
    let error = why(CopyFileW(ONE, TWO, 0));
    say!("onto its own second name: {error}; one is {}", its(ONE));
    begins_with(PLAIN, Nothing);
    makes_file(THREE, FILE_ATTRIBUTE_NORMAL, b"longer than that");
    let error = why(CopyFileW(ONE, THREE, 0));
    say!("onto a longer one: {error}; three is {}", its(THREE));
    begins_with(Nothing, Nothing);
    makes_file(ONE, FILE_ATTRIBUTE_NORMAL, b"");
    let error = why(CopyFileW(ONE, TWO, 0));
    say!("a file without bytes: {error}; two is {}", its(TWO));
    say!("somebody has the first or the second one open");
    for (rights, does) in [
        (GENERIC_READ, "reads"),
        (GENERIC_WRITE, "writes"),
        (FILE_READ_ATTRIBUTES, "only looks at the marks"),
        (DELETE, "may delete"),
    ] {
        for (shares, what) in [
            (ALL, "all"),
            (NO_DELETE, "no deleting"),
            (NO_WRITE, "no writing"),
            (0, "nothing"),
        ] {
            begins_with(PLAIN, PLAIN);
            let first = holds(ONE, rights, shares);
            let from = why(CopyFileW(ONE, TWO, 0));
            drop(first);
            begins_with(PLAIN, PLAIN);
            let second = holds(TWO, rights, shares);
            let onto = why(CopyFileW(ONE, TWO, 0));
            drop(second);
            say!("  {does} and shares {what}: the first {from}, the second {onto}")
        }
    }
    begins_with(PLAIN, PLAIN);
    let second = holds(TWO, DELETE, ALL);
    let said = says(&second, GOES_OLD, 1);
    say!(
        "onto one that goes with its last handle: {said:#x}, {}",
        why(CopyFileW(ONE, TWO, 0))
    )
}

/// The word with which a copy of this program ends at once.
const ENDS: u8 = b'q';
const ITS_CODE: u32 = 77;
/// Starts the copy: the error, or the code with which it has ended.
struct Starts(Result<u32, u32>);
impl core::fmt::Display for Starts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Ok(code) => write!(f, "it ends with {code}"),
            Err(error) => write!(f, "error {error}"),
        }
    }
}
unsafe fn starts() -> Starts {
    // Windows may write to it.
    let mut command = *b"copy.exe q\0";
    let mut words = [0u16; 11];
    for (to, from) in words.iter_mut().zip(&mut command) {
        *to = u16::from(*from)
    }
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut its: PROCESS_INFORMATION = zeroed();
    let line = words.as_mut_ptr();
    let started = CreateProcessW(
        COPY,
        line,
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
        return Starts(Err(GetLastError()));
    }
    let (process, _thread) = (File(its.hProcess), File(its.hThread));
    let has_ended = WaitForSingleObject(process.0, 60_000) == 0;
    if !has_ended {
        TerminateProcess(process.0, 1);
        WaitForSingleObject(process.0, 60_000);
    }
    let mut code = 0;
    needs("the end of a program", has_ended);
    needs("its code", GetExitCodeProcess(process.0, &mut code) != 0);
    Starts(Ok(code))
}
/// Loads the copy as a library and gives it back.
unsafe fn loads() -> u32 {
    let its = LoadLibraryW(w!(".\\copy.exe"));
    if its.is_null() {
        return GetLastError();
    }
    FreeLibrary(its);
    0
}
unsafe fn copies_itself() {
    static mut PATH: [u16; 1024] = [0; 1024];
    let path = (&raw mut PATH).cast::<u16>();
    let len = GetModuleFileNameW(null_mut(), path, 1024);
    needs("its own name", len > 0 && len < 1024);
    clears();
    needs("a copy of itself", CopyFileW(path, COPY, 1) != 0)
}
/// Which marks and shares count for an open that empties, for a program's file, for a library and for a list.
unsafe fn opens() {
    copies_itself();
    say!(
        "nobody has the program's file open: {}, as a library {}",
        starts(),
        loads()
    );
    say!("somebody has the program's file open");
    for (rights, does) in [
        (GENERIC_READ, "reads"),
        (GENERIC_WRITE, "writes"),
        (FILE_READ_ATTRIBUTES, "only looks at the marks"),
        (DELETE, "may delete"),
    ] {
        for (shares, what) in [
            (ALL, "all"),
            (NO_DELETE, "no deleting"),
            (NO_WRITE, "no writing"),
            (FILE_SHARE_WRITE | FILE_SHARE_DELETE, "no reading"),
            (0, "nothing"),
        ] {
            let file = holds(COPY, rights, shares);
            let (program, library) = (starts(), loads());
            drop(file);
            say!("  {does} and shares {what}: {program}, as a library {library}")
        }
    }
    let library = LoadLibraryW(w!(".\\copy.exe"));
    needs("the library", !library.is_null());
    say!(
        "a library is loaded, and somebody comes to read {}, to write {}, to delete {}, and shares nothing {}",
        error_of(tries(COPY, GENERIC_READ, ALL, OPEN_EXISTING, 0)),
        error_of(tries(COPY, GENERIC_WRITE, ALL, OPEN_EXISTING, 0)),
        error_of(tries(COPY, DELETE, ALL, OPEN_EXISTING, 0)),
        error_of(tries(COPY, GENERIC_READ, 0, OPEN_EXISTING, 0))
    );
    FreeLibrary(library);
    say!("somebody has a folder open, and another one lists it, and one lists its name");
    begins_with(PLAIN, Nothing);
    makes(PLACE, Folder);
    for (rights, does) in [(GENERIC_READ, "reads"), (0, "may do nothing")] {
        for (shares, what) in [(ALL, "all"), (NO_DELETE, "no deleting"), (0, "nothing")] {
            let folder = holds(PLACE, rights, shares);
            let (inside, its) = (listed(w!("place\\*")), listed(PLACE));
            drop(folder);
            say!("  {does} and shares {what}: {inside}, {its}")
        }
    }
    let mut found: WIN32_FIND_DATAW = zeroed();
    let search = FindFirstFileW(w!("place\\*"), &mut found);
    needs("a list", search != INVALID_HANDLE_VALUE);
    let error = error_of(tries(PLACE, GENERIC_READ, 0, OPEN_EXISTING, BACKUP));
    let deletes = error_of(tries(PLACE, DELETE, ALL, OPEN_EXISTING, BACKUP));
    FindClose(search);
    say!("somebody lists a folder, and one comes for it alone {error}, and one to delete it {deletes}");
    say!("CREATE_ALWAYS by a handle that only reads, beside somebody who reads");
    for (shares, what) in [
        (ALL, "all"),
        (NO_DELETE, "no deleting"),
        (NO_WRITE, "no writing"),
    ] {
        begins_with(PLAIN, Nothing);
        let first = holds(ONE, GENERIC_READ, shares);
        let error = error_of(tries(ONE, GENERIC_READ, ALL, CREATE_ALWAYS, 0));
        drop(first);
        say!("  and shares {what}: {error}; one is {}", its(ONE))
    }
    say!("CREATE_ALWAYS with a mark on a file that hasn't it");
    for (marks, what) in [
        (FILE_ATTRIBUTE_HIDDEN, "hidden"),
        (FILE_ATTRIBUTE_READONLY, "read-only"),
    ] {
        begins_with(PLAIN, Nothing);
        let error = error_of(tries(ONE, GENERIC_WRITE, ALL, CREATE_ALWAYS, marks));
        say!("  {what}: {error}; one is {}", its(ONE))
    }
}

/// `FileDispositionInformation`, one byte, and `FileDispositionInformationEx`, flags.
const GOES_OLD: i32 = 13;
const GOES: i32 = 64;
/// `FileRenameInformation` and `FileRenameInformationEx`.
const NAME_OLD: i32 = 10;
const NAME: i32 = 65;
/// Tells a handle something of four bytes, or only the first of them.
unsafe fn says(its: &File, class: i32, flags: u32) -> i32 {
    let len = if class == GOES_OLD { 1 } else { 4 };
    tells(its.0, class, (&raw const flags).cast(), len)
}
unsafe fn tells(its: HANDLE, class: i32, what: *const c_void, len: u32) -> i32 {
    let mut block: IO_STATUS_BLOCK = zeroed();
    NtSetInformationFile(its, &mut block, what, len, class)
}
/// `FILE_RENAME_INFORMATION` with room for a short name.
#[repr(C)]
struct Renames {
    /// Of class 65. Class 10 has a byte here, 1 to replace.
    flags: u32,
    root: HANDLE,
    /// In bytes.
    len: u32,
    name: [u16; 8],
}
/// It becomes `two`, beside where it is.
const TO_TWO: Renames = Renames {
    flags: 0,
    root: null_mut(),
    len: 6,
    name: [b't' as u16, b'w' as u16, b'o' as u16, 0, 0, 0, 0, 0],
};
unsafe fn is_called(its: HANDLE, class: i32, what: &Renames) -> i32 {
    let len = size_of::<Renames>() as u32;
    tells(its, class, (&raw const *what).cast(), len)
}
/// A view of a file, and no handle of it.
struct View(windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS);
impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: nobody else takes it back.
        unsafe {
            UnmapViewOfFile(self.0);
        }
    }
}
unsafe fn maps(name: *const u16) -> View {
    let file = holds(name, GENERIC_READ, ALL);
    let section = CreateFileMappingW(file.0, null(), PAGE_READONLY, 0, 0, null());
    needs("a section", !section.is_null());
    let section = File(section);
    let view = MapViewOfFile(section.0, FILE_MAP_READ, 0, 0, 0);
    needs("a view", !view.Value.is_null());
    View(view)
}
/// How names go, where `delete_rules` and `rename_rules` haven't asked.
unsafe fn goes() {
    begins_with(PLAIN, Nothing);
    let (first, other) = (holds(ONE, DELETE, ALL), holds(ONE, GENERIC_READ, ALL));
    let said = says(&first, GOES, 3);
    drop(first);
    say!("at once, and closed: {said:#x}, {}", listed(ONE));
    drop(other);
    say!("what a handle has said counts, or not, and somebody else has the file open");
    for (before, what) in [
        (&[][..], "nothing before"),
        (
            &[(GOES, 3), (GOES_OLD, 0)],
            "at once, and by class 13 that it stays",
        ),
        (
            &[(GOES, 3), (GOES, 0)],
            "at once, and by class 64 that it stays",
        ),
        (&[(GOES, 3)], "at once"),
        (
            &[(GOES_OLD, 1), (GOES, 0)],
            "that it goes, and by class 64 that it stays",
        ),
    ] {
        for (class, by) in [(GOES_OLD, "13"), (GOES, "64")] {
            begins_with(PLAIN, Nothing);
            let (first, other) = (holds(ONE, DELETE, ALL), holds(ONE, GENERIC_READ, ALL));
            let (mut statuses, mut count) = ([0; 2], 0);
            for (class, flags) in before {
                statuses[count] = says(&first, *class, *flags);
                count += 1
            }
            let said = says(&first, class, 1);
            drop(first);
            let is = listed(ONE);
            drop(other);
            say!(
                "  {what} ({:#x}, {:#x}), then by class {by} that it goes: {said:#x}; its handle is closed and it's {is}, the other one too and it's {}",
                statuses[0],
                statuses[1],
                listed(ONE)
            )
        }
    }
    say!("the name goes, and then something is said by another handle");
    for (class, flags, how) in [(GOES_OLD, 1, "with the last handle"), (GOES, 3, "at once")] {
        for (then, what) in [
            (NAME_OLD, "another name by class 10"),
            (NAME, "another name by class 65"),
            (GOES_OLD, "that it stays, by class 13"),
            (GOES, "that it stays, by class 64"),
        ] {
            begins_with(PLAIN, Nothing);
            let (first, other) = (holds(ONE, DELETE, ALL), holds(ONE, DELETE, ALL));
            let said = says(&first, class, flags);
            let answer = if then == NAME || then == NAME_OLD {
                is_called(other.0, then, &TO_TWO)
            } else {
                says(&other, then, 0)
            };
            drop(first);
            drop(other);
            say!(
                "  {how} ({said:#x}), {what}: {answer:#x}; both are closed and one is {}, two is {}",
                listed(ONE),
                listed(TWO)
            )
        }
    }
    say!("flags of class 64 beside that it goes");
    for flags in [0x1, 0x4, 0x8, 0x10, 0x20, 0x8000_0000] {
        begins_with(PLAIN, Nothing);
        let its = holds(ONE, DELETE, ALL);
        let both = says(&its, GOES, flags | 1);
        let alone = says(&its, GOES, flags & !1);
        drop(its);
        say!(
            "  {flags:#x}: {both:#x}, and without that {alone:#x}; then it's {}",
            listed(ONE)
        )
    }
    say!("a file that goes with its handle by a flag of its open");
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
    ] {
        begins_with(one, Nothing);
        let flags = BACKUP | FILE_FLAG_DELETE_ON_CLOSE;
        let opened = error_of(tries(ONE, DELETE, ALL, OPEN_EXISTING, flags));
        say!("  {what}: {opened}, and it's {}", listed(ONE))
    }
    begins_with(PLAIN, Nothing);
    let first = sure(tries(
        ONE,
        DELETE,
        ALL,
        OPEN_EXISTING,
        FILE_FLAG_DELETE_ON_CLOSE,
    ));
    let marked = why(SetFileAttributesW(ONE, FILE_ATTRIBUTE_READONLY));
    drop(first);
    say!(
        "  it becomes read-only meanwhile: {marked}, and it's {}",
        listed(ONE)
    );
    begins_with(Nothing, Nothing);
    makes(PLACE, Folder);
    let flags = BACKUP | FILE_FLAG_DELETE_ON_CLOSE;
    let first = sure(tries(PLACE, DELETE, ALL, OPEN_EXISTING, flags));
    let made = error_of(tries(IN_PLACE, GENERIC_WRITE, ALL, CREATE_NEW, 0));
    drop(first);
    say!(
        "  a folder gets a file meanwhile: {made}, and it's {}",
        listed(PLACE)
    );
    say!("a file is called `one` and `two`, each is open, and `one` goes");
    for (class, flags) in [(GOES_OLD, 1), (GOES, 1), (GOES, 3)] {
        begins_with(PLAIN, Nothing);
        has_second_name(TWO, ONE);
        let (first, other) = (holds(ONE, DELETE, ALL), holds(TWO, GENERIC_READ, ALL));
        let said = says(&first, class, flags);
        drop(first);
        say!(
            "  class {class} with {flags}: {said:#x}; its handle is closed and one is {}, two is {}; the other one reads {}",
            listed(ONE),
            listed(TWO),
            reads(&other)
        )
    }
}

/// What a call says: an error, or a status.
enum Said {
    Error(u32),
    Status(i32),
}
impl core::fmt::Display for Said {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Said::Error(error) => write!(f, "{error}"),
            Said::Status(status) => write!(f, "{status:#x}"),
        }
    }
}
/// Replaces `two` by `one`, in the three ways that programs have.
unsafe fn replaces(way: u32) -> Said {
    if way == 0 {
        return Said::Error(why(MoveFileExW(ONE, TWO, MOVEFILE_REPLACE_EXISTING)));
    }
    let its = holds(ONE, DELETE | SYNCHRONIZE, ALL);
    let (class, flags) = if way == 1 { (NAME_OLD, 1) } else { (NAME, 3) };
    Said::Status(is_called(its.0, class, &Renames { flags, ..TO_TWO }))
}
const WAYS: [&str; 3] = ["MoveFileExW", "class 10", "class 65 posix"];
/// Names once more, and two mistakes at once.
unsafe fn mistakes() {
    say!("one file replaces another one that is in the memory of this program, and nobody has it open");
    for (way, how) in (0..).zip(WAYS) {
        begins_with(PLAIN, PLAIN);
        let without = replaces(way);
        begins_with(PLAIN, PLAIN);
        let view = maps(TWO);
        let with = replaces(way);
        drop(view);
        say!("  {how}: {with}, and if it isn't {without}")
    }
    say!("a folder replaces an empty folder with the mark for reading only");
    for (way, how) in (0..).zip(WAYS) {
        begins_with(Folder, Folder);
        needs(
            "the mark",
            SetFileAttributesW(TWO, FILE_ATTRIBUTE_READONLY) != 0,
        );
        let with = replaces(way);
        begins_with(Folder, Folder);
        say!("  {how}: {with}, and without the mark {}", replaces(way))
    }
    say!("flags of MoveFileExW, for a file onto nothing, and for nothing");
    for flags in [0, 2, 8, 0x20, 0x40, 0x8000_0000] {
        begins_with(PLAIN, Nothing);
        let error = why(MoveFileExW(ONE, TWO, flags));
        let is = listed(TWO);
        begins_with(Nothing, Nothing);
        say!(
            "  {flags:#x}: {error}, two is {is}; {}",
            why(MoveFileExW(ONE, TWO, flags))
        )
    }
    begins_with(Nothing, PLAIN);
    say!(
        "MoveFileExW of nothing onto a file: {}, into no folder {}, onto a wrong name {}",
        why(MoveFileExW(ONE, TWO, 0)),
        why(MoveFileExW(ONE, NO_PLACE, 0)),
        why(MoveFileExW(ONE, w!("a|b"), 0))
    );
    say!(
        "CreateHardLinkW of nothing onto a file: {}, into no folder {}, onto a wrong name {}",
        why(CreateHardLinkW(TWO, ONE, null())),
        why(CreateHardLinkW(NO_PLACE, ONE, null())),
        why(CreateHardLinkW(w!("a|b"), ONE, null()))
    );
    begins_with(PLAIN, PLAIN);
    let (reader, deleter) = (holds(ONE, GENERIC_READ, ALL), holds(ONE, DELETE, ALL));
    let event = CreateEventW(null(), 1, 0, null());
    needs("an event", !event.is_null());
    let event = File(event);
    say!("NtSetInformationFile, by which handle: no such class, a class that no file has, one byte too few");
    let zeros = [0u64; 8];
    let what = zeros.as_ptr().cast::<c_void>();
    for (its, who) in [
        (reader.0, "it may read"),
        (null_mut(), "no handle"),
        (event.0, "an event"),
    ] {
        say!(
            "  {who}: {:#x}, {:#x}, and with class 4 {:#x}, 10 {:#x}, 13 {:#x}, 20 {:#x}, 64 {:#x}, 65 {:#x}",
            tells(its, 0, what, 64),
            tells(its, 200, what, 64),
            tells(its, 4, what, 39),
            tells(its, NAME_OLD, what, 23),
            tells(its, GOES_OLD, what, 0),
            tells(its, 20, what, 7),
            tells(its, GOES, what, 3),
            tells(its, NAME, what, 23)
        );
        say!(
            "    all the bytes: with class 4 {:#x}, 10 {:#x}, 13 {:#x}, 20 {:#x}, 64 {:#x}, 65 {:#x}",
            tells(its, 4, what, 40),
            is_called(its, NAME_OLD, &TO_TWO),
            tells(its, GOES_OLD, what, 1),
            tells(its, 20, what, 8),
            tells(its, GOES, what, 4),
            is_called(its, NAME, &TO_TWO)
        )
    }
    say!("a wrong record of a name, by a handle that may read, and by one that may delete");
    for (asks, what) in [
        (
            Renames {
                flags: 0x8000_0000,
                ..TO_TWO
            },
            "a flag that nobody has",
        ),
        (Renames { len: 5, ..TO_TWO }, "an odd length"),
        (
            Renames {
                root: null_mut::<c_void>().wrapping_byte_add(0x7ff0),
                ..TO_TWO
            },
            "a root that nobody has",
        ),
        (
            Renames {
                flags: 0x8000_0000,
                len: 5,
                ..TO_TWO
            },
            "that flag and an odd length",
        ),
        (
            Renames {
                root: null_mut::<c_void>().wrapping_byte_add(0x7ff0),
                len: 5,
                ..TO_TWO
            },
            "that root and an odd length",
        ),
    ] {
        say!(
            "  {what}: {:#x}, {:#x}",
            is_called(reader.0, NAME, &asks),
            is_called(deleter.0, NAME, &asks)
        )
    }
    say!(
        "a flag of class 64 that nobody has, by the one that may read: {:#x}",
        says(&reader, GOES, 0x8000_0001)
    );
    // -3 is a time that nobody can set.
    let basics = [0, 0, -3i64, 0, 0];
    let basics = basics.as_ptr().cast::<c_void>();
    let marker = holds(ONE, FILE_WRITE_ATTRIBUTES, ALL);
    say!(
        "a wrong time with class 4: {:#x}, and by a handle that may write marks {:#x}",
        tells(reader.0, 4, basics, 40),
        tells(marker.0, 4, basics, 40)
    );
    let by_kernel32 = |its, class, len| why(SetFileInformationByHandle(its, class, what, len));
    say!("SetFileInformationByHandle, by which handle: no such class, one that only asks, one byte too few, all of them");
    for (its, who) in [
        (reader.0, "it may read"),
        (null_mut(), "no handle"),
        (event.0, "an event"),
    ] {
        say!(
            "  {who}: {}, {}, {}, {}",
            by_kernel32(its, 200, 64),
            by_kernel32(its, 1, 64),
            by_kernel32(its, 0, 39),
            by_kernel32(its, 0, 40)
        )
    }
    say!(
        "SetFileTime without a time, by who may read {}, by who may write marks {}, by no handle {}",
        why(SetFileTime(reader.0, null(), null(), null())),
        why(SetFileTime(marker.0, null(), null(), null())),
        why(SetFileTime(null_mut(), null(), null(), null()))
    )
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        if only == Some(ENDS) {
            ExitProcess(ITS_CODE)
        }
        // A program that can't be started is an answer, and nobody is there to close a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        begins();
        for (letter, part) in [
            (b'r', opens_again as unsafe fn()),
            (b'f', searches),
            (b'c', copies),
            (b'o', opens),
            (b'd', goes),
            (b'm', mistakes),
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

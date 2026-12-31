//! Clean-room x86_64 Windows console fixture asking about removing files and folders: by a handle in two ways, by a name, and with the last handle. When is
//! the name free, what can others do meanwhile, and what forbids it?
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1 (`deps/uv/src/win/fs.c`), Go 1.27.5 (`src/...`), and SQLite, which is a part of Node
//! (`deps/sqlite/sqlite3.c`).
//! - `NtSetInformationFile` with class 64 (`FileDispositionInformationEx`) and the flags delete, POSIX and "ignore the read-only mark", 0x13:
//!   `fs__unlink_rmdir`, line 1195, for `fs.unlink` and `fs.rmdir`. Go's `Deleteat` in `internal/syscall/windows/at_windows.go`, line 369, for `os.RemoveAll`
//!   and `os.Root`.
//! - Class 13 (`FileDispositionInformation`): libuv in the same function, line 1252, if class 64 isn't there. Go only after a link that can't be made.
//! - `SetFileInformationByHandle` with `FileDispositionInfo`: Go's `deleteatFallback`, line 429, if class 64 isn't there.
//! - `DeleteFileW` and then `RemoveDirectoryW`: Go's `os.Remove` in `os/file_windows.go`, lines 234 and 238. If a file has the read-only mark, it takes that
//!   off and tries again. `DeleteFileW`: SQLite in `winDelete`, line 53835.
//! - `FILE_FLAG_DELETE_ON_CLOSE`: libuv for `O_TEMPORARY`, line 546, SQLite for its temporary files, line 53706, and Go if a program says so in the flags of
//!   `os.OpenFile`.
//! - Nobody of them takes a delete back, or says class 64 without the flag for the read-only mark. Both are asked all the same, because they show what
//!   Windows keeps about a file.
//!
//! With a letter behind its name (`delete_rules h`) it asks only the questions of one part. The recording is of all of them. It starts itself, with the word
//! `child`, for another program that has the last handle.
//!
//! Each line of output is `question: answer`. A number alone is an error, and 0 means that it went well. The program says what it saw and never whether that is
//! right. Known already is a file that goes by its name while somebody has it open (`file_rules.json`): each part's other answers stand beside such a case.
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if
//! something goes wrong. No line has a path.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtOpenFile, NtSetInformationFile, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE,
    FILE_OPEN_FOR_BACKUP_INTENT, FILE_OPEN_REPARSE_POINT,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetHandleInformation, SetLastError,
    DUPLICATE_SAME_ACCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE, UNICODE_STRING, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, FileDispositionInfo, FindClose, FindFirstFileW,
    FindNextFileW, GetFileAttributesW, GetFileInformationByHandle, GetFileSizeEx, GetTempPathW,
    ReadFile, RemoveDirectoryW, SetFileAttributesW, SetFileInformationByHandle, SetFilePointerEx,
    WriteFile, BY_HANDLE_FILE_INFORMATION, CREATE_NEW, DELETE, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_TEMPORARY, FILE_BEGIN, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, INVALID_FILE_ATTRIBUTES, OPEN_EXISTING,
    WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
    GetExitCodeProcess, SetEvent, TerminateProcess, WaitForSingleObject, PROCESS_INFORMATION,
    STARTUPINFOW,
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
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 30_000;

/// The folder below which the program makes its own.
static mut ABOVE: [u16; 512] = [0; 512];
static mut OURS: [u16; 512] = [0; 512];
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
/// A program that has been started and hasn't ended yet.
static CHILD: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// All names that it ever makes in there.
const FILE: *const u16 = w!("file.txt");
const FOLDER: *const u16 = w!("folder");
const INSIDE: *const u16 = w!("folder\\file.txt");
/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-delete_rules-" {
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
/// Takes away what a question has left, by its names and nothing else. A mark that says read-only goes first.
unsafe fn clears() {
    for name in [FILE, INSIDE] {
        SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
        DeleteFileW(name);
    }
    SetFileAttributesW(FOLDER, FILE_ATTRIBUTE_NORMAL);
    RemoveDirectoryW(FOLDER);
}
unsafe fn cleans() -> bool {
    let child = CHILD.swap(null_mut(), SeqCst);
    if !child.is_null() {
        TerminateProcess(child, 1);
        WaitForSingleObject(child, TOO_LONG);
    }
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
/// How libuv opens what it removes. Go says the same to `NtOpenFile`.
const REMOVES: u32 = FILE_READ_ATTRIBUTES | DELETE;
const AS_IT_IS: u32 = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS;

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
unsafe fn tries(
    name: *const u16,
    rights: u32,
    shares: u32,
    how: u32,
    flags: u32,
) -> Result<File, u32> {
    let its = CreateFileW(name, rights, shares, null(), how, flags, null_mut());
    if its == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(File(its))
    }
}
/// The error of an open that isn't used for anything, or 0.
unsafe fn error_of(its: Result<File, u32>) -> u32 {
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
/// Somebody who reads and writes, and lets the others do all.
unsafe fn holds(name: *const u16) -> File {
    let rights = GENERIC_READ | GENERIC_WRITE;
    sure(tries(name, rights, ALL, OPEN_EXISTING, 0))
}
unsafe fn holds_folder() -> File {
    sure(tries(FOLDER, GENERIC_READ, ALL, OPEN_EXISTING, AS_IT_IS))
}
unsafe fn remover(name: *const u16) -> File {
    sure(tries(name, REMOVES, ALL, OPEN_EXISTING, AS_IT_IS))
}
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}

/// A new file with five letters and such marks. Nothing of the last question is left.
unsafe fn makes_file(name: *const u16, marks: u32) {
    let its = sure(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, marks));
    let mut count = 0;
    WriteFile(its.0, b"hello".as_ptr(), 5, &mut count, null_mut());
    needs("a file with 5 bytes", count == 5)
}
unsafe fn fresh() {
    clears();
    needs(
        "an empty folder",
        GetFileAttributesW(FILE) == INVALID_FILE_ATTRIBUTES
            && GetFileAttributesW(FOLDER) == INVALID_FILE_ATTRIBUTES,
    )
}
unsafe fn has_file() {
    fresh();
    makes_file(FILE, FILE_ATTRIBUTE_NORMAL)
}
unsafe fn has_folder() {
    fresh();
    needs("a folder in it", CreateDirectoryW(FOLDER, null()) != 0)
}

/// The ways to say by a handle that something goes.
#[derive(Clone, Copy)]
enum Way {
    /// Class 64 with the three flags of libuv and Go.
    Now,
    /// The same without the one that ignores the read-only mark.
    NowUnlessReadOnly,
    /// Class 13.
    Later,
    /// `SetFileInformationByHandle`, which Go says if class 64 isn't there.
    LaterByGo,
}
const WAYS: [(Way, &str); 3] = [
    (Way::Now, "class 64"),
    (Way::Later, "class 13"),
    (Way::LaterByGo, "FileDispositionInfo"),
];
/// What a way says: a status, or an error of Windows.
enum Said {
    Status(i32),
    Error(u32),
}
impl core::fmt::Display for Said {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Status(its) => write!(f, "{its:#x}"),
            Self::Error(its) => write!(f, "error {its}"),
        }
    }
}
impl File {
    unsafe fn goes(&self, way: Way) -> Said {
        match way {
            Way::Now => self.says(64, 0x13u32),
            Way::NowUnlessReadOnly => self.says(64, 0x3u32),
            Way::Later => self.says(13, 1u8),
            Way::LaterByGo => {
                let yes = 1u8;
                let its = (&raw const yes).cast();
                Said::Error(why(SetFileInformationByHandle(
                    self.0,
                    FileDispositionInfo,
                    its,
                    1,
                )))
            }
        }
    }
    unsafe fn stays(&self) -> Said {
        self.says(13, 0u8)
    }
    unsafe fn says<T>(&self, class: i32, what: T) -> Said {
        let mut block: IO_STATUS_BLOCK = zeroed();
        let len = size_of::<T>() as u32;
        let its = (&raw const what).cast();
        Said::Status(NtSetInformationFile(self.0, &mut block, its, len, class))
    }
    unsafe fn copy(&self) -> File {
        let mut its = null_mut();
        let own = GetCurrentProcess();
        let said = DuplicateHandle(own, self.0, own, &mut its, 0, 0, DUPLICATE_SAME_ACCESS);
        needs("a copy", said != 0);
        File(its)
    }
    /// Whether somebody who has it open still can do all with it.
    #[inline(never)]
    unsafe fn goes_on(&self) {
        let mut bytes = [b'-'; 8];
        let mut count = 99;
        SetFilePointerEx(self.0, 0, null_mut(), FILE_BEGIN);
        let read = why(ReadFile(
            self.0,
            bytes.as_mut_ptr(),
            8,
            &mut count,
            null_mut(),
        ));
        let text = core::str::from_utf8(&bytes).unwrap_or("?");
        say!("  it reads: error {read} count {count} `{text}`");
        let mut count = 99;
        let wrote = why(WriteFile(self.0, b"X".as_ptr(), 1, &mut count, null_mut()));
        let mut len = -99;
        let asked = why(GetFileSizeEx(self.0, &mut len));
        say!("  it writes 1: error {wrote} count {count}, its length: error {asked}, {len}");
        let mut all: BY_HANDLE_FILE_INFORMATION = zeroed();
        all.nNumberOfLinks = 99;
        let asked = why(GetFileInformationByHandle(self.0, &mut all));
        say!(
            "  how many names it has: error {asked}, {}",
            all.nNumberOfLinks
        )
    }
}

unsafe fn is_same(one: *const u16, two: *const u16) -> bool {
    for at in 0.. {
        let its = one.add(at).read_volatile();
        if its != two.add(at).read_volatile() {
            return false;
        }
        if its == 0 {
            break;
        }
    }
    true
}
/// Whether a list of the whole folder has the name.
#[inline(never)]
unsafe fn is_listed(name: *const u16) -> bool {
    let mut one: WIN32_FIND_DATAW = zeroed();
    let list = FindFirstFileW(w!("*"), &mut one);
    needs("a list", list != INVALID_HANDLE_VALUE);
    let mut found = false;
    loop {
        found |= is_same((&raw const one.cFileName).cast(), name);
        if FindNextFileW(list, &mut one) == 0 {
            break;
        }
    }
    FindClose(list);
    found
}
/// All that others can do with the name now. If a new one can be made, it goes again at once.
#[inline(never)]
unsafe fn looks(when: &str, name: *const u16) {
    let listed = is_listed(name);
    SetLastError(0);
    let marks = GetFileAttributesW(name);
    let asked = if marks == INVALID_FILE_ATTRIBUTES {
        GetLastError()
    } else {
        0
    };
    let read = error_of(tries(name, GENERIC_READ, ALL, OPEN_EXISTING, AS_IT_IS));
    let remove = error_of(tries(name, REMOVES, ALL, OPEN_EXISTING, AS_IT_IS));
    say!(
        "  {when}: in the list {listed}, asked for its marks {asked}, opened to read {read}, to remove {remove}"
    );
    let is_file = is_same(name, FILE);
    let new = if is_file {
        error_of(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, 0))
    } else {
        why(CreateDirectoryW(name, null()))
    };
    if new != 0 {
        say!("    a new one: {new}")
    } else {
        let gone = if is_file {
            DeleteFileW(name)
        } else {
            RemoveDirectoryW(name)
        };
        say!("    a new one: 0, and it goes by its name: {}", why(gone))
    }
}
unsafe fn is_there(name: *const u16) -> bool {
    GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES
}

/// A file goes by a handle, and somebody else has it open.
unsafe fn by_handle() {
    has_file();
    looks("a file that nobody removes", FILE);
    let held = holds(FILE);
    say!(
        "somebody has it open, and `DeleteFileW`: {}",
        why(DeleteFileW(FILE))
    );
    looks("then", FILE);
    held.goes_on();
    drop(held);
    looks("closed", FILE);
    for (way, called) in WAYS {
        has_file();
        let its = remover(FILE);
        say!("{called}, and nobody else has it open: {}", its.goes(way));
        looks("before the close", FILE);
        drop(its);
        looks("closed", FILE);

        has_file();
        let held = holds(FILE);
        let its = remover(FILE);
        say!("{called}, and somebody has it open: {}", its.goes(way));
        looks("before the close", FILE);
        held.goes_on();
        drop(its);
        looks("the one that removes is closed", FILE);
        held.goes_on();
        say!("  `DeleteFileW` then: {}", why(DeleteFileW(FILE)));
        drop(held);
        looks("both are closed", FILE)
    }
}

/// Said twice, and taken back.
unsafe fn taken_back() {
    for (way, called) in WAYS {
        has_file();
        let its = remover(FILE);
        let other = remover(FILE);
        say!("{called}: {}", its.goes(way));
        say!("  once more: {}", its.goes(way));
        say!("  by another handle: {}", other.goes(way));
        drop(other);
        say!("  that one is closed, and it's taken back: {}", its.stays());
        looks("then", FILE);
        drop(its);
        looks("closed", FILE);

        has_file();
        let its = remover(FILE);
        let other = remover(FILE);
        say!("{called}: {}", its.goes(way));
        drop(its);
        say!(
            "  closed, and another handle takes it back: {}",
            other.stays()
        );
        drop(other);
        say!("  closed too, it's there: {}", is_there(FILE))
    }
    has_file();
    let its = remover(FILE);
    say!("taken back, and nobody has said it: {}", its.stays());
    drop(its);
    say!("  closed, it's there: {}", is_there(FILE))
}

/// What has the mark that says read-only.
unsafe fn read_only() {
    let mark = FILE_ATTRIBUTE_READONLY;
    let all = [
        WAYS[0],
        (Way::NowUnlessReadOnly, "class 64 that heeds the mark"),
        WAYS[1],
        WAYS[2],
    ];
    for (way, called) in all {
        fresh();
        makes_file(FILE, mark);
        let its = remover(FILE);
        say!("a read-only file, {called}: {}", its.goes(way));
        drop(its);
        say!("  closed, it's there: {}", is_there(FILE));
        has_folder();
        needs("the mark", SetFileAttributesW(FOLDER, mark) != 0);
        let its = remover(FOLDER);
        say!("  a read-only folder: {}", its.goes(way));
        drop(its);
        say!("  closed, it's there: {}", is_there(FOLDER))
    }
    fresh();
    makes_file(FILE, mark);
    say!(
        "a read-only file, `DeleteFileW`: {}",
        why(DeleteFileW(FILE))
    );
    SetFileAttributesW(FILE, FILE_ATTRIBUTE_NORMAL);
    say!("  without the mark: {}", why(DeleteFileW(FILE)));
    has_folder();
    needs("the mark", SetFileAttributesW(FOLDER, mark) != 0);
    say!(
        "a read-only folder, `RemoveDirectoryW`: {}",
        why(RemoveDirectoryW(FOLDER))
    );
    say!("  it's there: {}", is_there(FOLDER));
    fresh();
    let flags = mark | FILE_FLAG_DELETE_ON_CLOSE;
    let its = tries(FILE, GENERIC_WRITE | DELETE, ALL, CREATE_NEW, flags);
    say!(
        "a new read-only file that goes with its handle: {}",
        error_of(its)
    );
    say!("  closed, it's there: {}", is_there(FILE))
}

/// Folders with something in them, and one that somebody has open.
unsafe fn folders() {
    for (way, called) in WAYS {
        has_folder();
        makes_file(INSIDE, FILE_ATTRIBUTE_NORMAL);
        let its = remover(FOLDER);
        say!("a folder with a file, {called}: {}", its.goes(way));
        drop(its);
        say!("  closed, it's there: {}", is_there(FOLDER));

        let held = holds(INSIDE);
        let its = remover(INSIDE);
        say!(
            "  its file goes, but somebody has it open: {}",
            its.goes(way)
        );
        drop(its);
        say!("  `RemoveDirectoryW`: {}", why(RemoveDirectoryW(FOLDER)));
        if is_there(FOLDER) {
            let its = remover(FOLDER);
            say!("  the folder in the same way: {}", its.goes(way));
            drop(its)
        }
        say!("  it's there: {}", is_there(FOLDER));
        drop(held);
        say!(
            "  the file is closed, `RemoveDirectoryW`: {}",
            why(RemoveDirectoryW(FOLDER))
        );

        has_folder();
        let held = holds_folder();
        let its = remover(FOLDER);
        say!(
            "an empty folder that somebody has open, {called}: {}",
            its.goes(way)
        );
        looks("before the close", FOLDER);
        let inside = tries(INSIDE, GENERIC_WRITE, ALL, CREATE_NEW, 0);
        say!("  a new file in it: {}", error_of(inside));
        drop(its);
        looks("the one that removes is closed", FOLDER);
        let inside = tries(INSIDE, GENERIC_WRITE, ALL, CREATE_NEW, 0);
        say!("  a new file in it: {}", error_of(inside));
        drop(held);
        looks("both are closed", FOLDER)
    }
    has_folder();
    makes_file(INSIDE, FILE_ATTRIBUTE_NORMAL);
    let held = holds(INSIDE);
    say!(
        "a folder with an open file, `DeleteFileW` for the file: {}",
        why(DeleteFileW(INSIDE))
    );
    say!("  `RemoveDirectoryW`: {}", why(RemoveDirectoryW(FOLDER)));
    drop(held)
}

/// Without the right, and beside somebody who doesn't share.
unsafe fn rights() {
    for (way, called) in WAYS {
        has_file();
        let its = holds(FILE);
        say!(
            "a handle that may read and write, {called}: {}",
            its.goes(way)
        );
        drop(its);
        say!("  closed, it's there: {}", is_there(FILE));
        let its = sure(tries(FILE, DELETE, 0, OPEN_EXISTING, AS_IT_IS));
        say!(
            "  one with only the right to delete, that shares nothing: {}",
            its.goes(way)
        );
        looks("before the close", FILE);
        drop(its);
        looks("closed", FILE)
    }
    // As Go's `os.Open` and SQLite share.
    let some = FILE_SHARE_READ | FILE_SHARE_WRITE;
    has_file();
    let held = sure(tries(FILE, GENERIC_READ, some, OPEN_EXISTING, 0));
    let its = tries(FILE, REMOVES, ALL, OPEN_EXISTING, AS_IT_IS);
    say!(
        "somebody doesn't share it for that, opened to remove: {}",
        error_of(its)
    );
    say!("  `DeleteFileW`: {}", why(DeleteFileW(FILE)));
    drop(held);
    let its = remover(FILE);
    let held = tries(FILE, GENERIC_READ, some, OPEN_EXISTING, 0);
    say!(
        "  somebody comes who doesn't share it, beside one that may remove: {}",
        error_of(held)
    );
    drop(its);
    has_folder();
    let held = sure(tries(FOLDER, GENERIC_READ, some, OPEN_EXISTING, AS_IT_IS));
    let its = tries(FOLDER, REMOVES, ALL, OPEN_EXISTING, AS_IT_IS);
    say!(
        "a folder that isn't shared for that, opened to remove: {}",
        error_of(its)
    );
    say!("  `RemoveDirectoryW`: {}", why(RemoveDirectoryW(FOLDER)));
    drop(held)
}

/// A copy of the handle, and another program that has one.
unsafe fn copies() {
    for (way, called) in WAYS {
        has_file();
        let its = remover(FILE);
        let copied = its.copy();
        say!("a handle with a copy, {called}: {}", its.goes(way));
        drop(its);
        looks("the first is closed", FILE);
        drop(copied);
        looks("the copy too", FILE)
    }
    for (way, called) in WAYS {
        for is_killed in [false, true] {
            has_file();
            let its = remover(FILE);
            let child = Child::starts(&its);
            say!(
                "another program has the handle too, {called}: {}",
                its.goes(way)
            );
            drop(its);
            looks("ours is closed", FILE);
            child.ends(is_killed);
            looks(ended(is_killed), FILE)
        }
    }
    for is_killed in [false, true] {
        fresh();
        let its = with_its_handle(ALL);
        let child = Child::starts(&its);
        say!("another program has the handle with which a file goes");
        drop(its);
        looks("ours is closed", FILE);
        child.ends(is_killed);
        looks(ended(is_killed), FILE)
    }
}
fn ended(is_killed: bool) -> &'static str {
    if is_killed {
        "the other program is killed"
    } else {
        "the other program ends"
    }
}
/// This program once more. It does nothing but wait until it's told to end, and closes nothing itself.
struct Child {
    process: HANDLE,
    ends: File,
}
/// With this it says that it has ended by itself.
const ENDED: u32 = 5;
impl Child {
    unsafe fn starts(with: &File) -> Self {
        let event = CreateEventW(null(), 1, 0, null());
        needs("an event", !event.is_null());
        for its in [event, with.0] {
            let said = SetHandleInformation(its, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
            needs("a handle for another program", said != 0)
        }
        // `delete_rules child`, a blank and the event's number.
        let mut line = [0u16; 48];
        let mut len = 0;
        for its in b"delete_rules child " {
            line[len] = u16::from(*its);
            len += 1
        }
        let mut number = event as usize;
        while number > 0 {
            line[len] = u16::from(b'a') + (number % 16) as u16;
            len += 1;
            number /= 16
        }
        let path = (&raw mut PATH).cast::<u16>();
        let long = GetModuleFileNameW(null_mut(), path, 1_024);
        needs("our own name", long > 0 && long < 1_024);
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        let mut its: PROCESS_INFORMATION = zeroed();
        // It isn't in our folder, so that it doesn't hold that one.
        let said = CreateProcessW(
            path,
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            0,
            null(),
            (&raw const ABOVE).cast(),
            &how,
            &mut its,
        );
        needs("another program", said != 0);
        CHILD.store(its.hProcess, SeqCst);
        CloseHandle(its.hThread);
        SetHandleInformation(with.0, HANDLE_FLAG_INHERIT, 0);
        Self {
            process: its.hProcess,
            ends: File(event),
        }
    }
    unsafe fn ends(self, is_killed: bool) {
        // It has to be there still, or what was asked before means nothing.
        needs(
            "the other program",
            WaitForSingleObject(self.process, 0) == WAIT_TIMEOUT,
        );
        if is_killed {
            needs("its end", TerminateProcess(self.process, 6) != 0)
        } else {
            SetEvent(self.ends.0);
        }
        let ended = WaitForSingleObject(self.process, TOO_LONG);
        let mut code = 0;
        GetExitCodeProcess(self.process, &mut code);
        needs(
            "its end",
            ended == WAIT_OBJECT_0 && code == if is_killed { 6 } else { ENDED },
        );
        CHILD.store(null_mut(), SeqCst);
        CloseHandle(self.process);
    }
}
static mut PATH: [u16; 1_024] = [0; 1_024];
/// The other program's part, if this is one.
unsafe fn is_child(line: *const u16, len: usize) {
    let word = b" child ";
    let Some(at) = (0..len.saturating_sub(word.len())).find(|from| {
        word.iter()
            .enumerate()
            .all(|(nth, its)| *line.add(from + nth) == u16::from(*its))
    }) else {
        return;
    };
    let mut number = 0usize;
    for nth in (at + word.len()..len).rev() {
        number = number * 16 + usize::from((*line.add(nth)).wrapping_sub(u16::from(b'a')))
    }
    let told = WaitForSingleObject(number as HANDLE, TOO_LONG);
    ExitProcess(if told == WAIT_OBJECT_0 { ENDED } else { 7 })
}

/// A new file that goes with its handle, as libuv's `O_TEMPORARY`.
unsafe fn with_its_handle(shares: u32) -> File {
    let rights = GENERIC_READ | GENERIC_WRITE | DELETE;
    let flags = FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE;
    let its = sure(tries(FILE, rights, shares, CREATE_NEW, flags));
    let mut count = 0;
    WriteFile(its.0, b"hello".as_ptr(), 5, &mut count, null_mut());
    needs("a file with 5 bytes", count == 5);
    its
}
unsafe fn with_the_handle() {
    fresh();
    let its = with_its_handle(ALL);
    say!("a file that goes with its handle");
    looks("open", FILE);
    let held = holds(FILE);
    drop(its);
    looks("closed, but somebody else has it open", FILE);
    held.goes_on();
    say!("  `DeleteFileW` then: {}", why(DeleteFileW(FILE)));
    drop(held);
    looks("both are closed", FILE);

    fresh();
    let its = with_its_handle(ALL);
    say!("the same, taken back by class 13: {}", its.stays());
    drop(its);
    say!("  closed, it's there: {}", is_there(FILE));

    fresh();
    let its = with_its_handle(ALL);
    say!(
        "the same, and `DeleteFileW` while it's open: {}",
        why(DeleteFileW(FILE))
    );
    looks("then", FILE);
    drop(its);
    looks("closed", FILE);

    // SQLite doesn't share for deleting.
    fresh();
    let some = FILE_SHARE_READ | FILE_SHARE_WRITE;
    let its = with_its_handle(some);
    say!("the same as SQLite shares it");
    looks("open", FILE);
    let other = tries(FILE, GENERIC_READ, some, OPEN_EXISTING, 0);
    say!(
        "  somebody who shares it in the same way: {}",
        error_of(other)
    );
    say!("  `DeleteFileW`: {}", why(DeleteFileW(FILE)));
    drop(its);
    looks("closed", FILE);

    has_file();
    let flags = FILE_FLAG_DELETE_ON_CLOSE;
    let its = tries(FILE, GENERIC_READ, ALL, OPEN_EXISTING, flags);
    say!(
        "a file that was there, opened in this way without the right to delete: {}",
        error_of(its)
    );
    say!("  closed, it's there: {}", is_there(FILE))
}

/// The wrong kind, and names that aren't there.
unsafe fn names() {
    has_folder();
    makes_file(FILE, FILE_ATTRIBUTE_NORMAL);
    let root = sure(tries(w!("."), GENERIC_READ, ALL, OPEN_EXISTING, AS_IT_IS));
    for (called, name) in [
        ("a file", FILE),
        ("a folder", FOLDER),
        ("no such name", w!("nothing")),
        ("no such folder before it", w!("nothing\\file.txt")),
        ("a file before it", w!("file.txt\\file.txt")),
        ("no such name in a folder", INSIDE),
        ("a file with a `\\` at its end", w!("file.txt\\")),
        ("no such name with a `\\` at its end", w!("nothing\\")),
    ] {
        say!("{called}");
        if !is_same(name, FILE) {
            say!("  `DeleteFileW`: {}", why(DeleteFileW(name)))
        }
        if !is_same(name, FOLDER) {
            say!("  `RemoveDirectoryW`: {}", why(RemoveDirectoryW(name)))
        }
        let its = tries(name, REMOVES, ALL, OPEN_EXISTING, AS_IT_IS);
        say!("  opened to remove, as libuv does it: {}", error_of(its));
        say!(
            "  by the folder's handle, as Go does it: {:#x}, as a file {:#x}, as a folder {:#x}",
            opened_by(&root, name, 0),
            opened_by(&root, name, FILE_NON_DIRECTORY_FILE),
            opened_by(&root, name, FILE_DIRECTORY_FILE)
        );
        say!("  both are there: {} {}", is_there(FILE), is_there(FOLDER))
    }
    drop(root);
    say!("`DeleteFileW` for the file: {}", why(DeleteFileW(FILE)));
    say!(
        "`RemoveDirectoryW` for the folder with a `\\` at its end: {}",
        why(RemoveDirectoryW(w!("folder\\")))
    );
    say!("  both are there: {} {}", is_there(FILE), is_there(FOLDER))
}
/// The status of an open as Go's `Deleteat` does it. Nothing is removed.
unsafe fn opened_by(root: &File, name: *const u16, option: u32) -> i32 {
    let len = (0..).take_while(|at| *name.add(*at) != 0).count() as u16 * 2;
    let text = UNICODE_STRING {
        Length: len,
        MaximumLength: len,
        Buffer: name.cast_mut(),
    };
    let what = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: root.0,
        ObjectName: &text,
        Attributes: 0,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut its = null_mut();
    let mut block: IO_STATUS_BLOCK = zeroed();
    let options = FILE_OPEN_REPARSE_POINT | FILE_OPEN_FOR_BACKUP_INTENT | option;
    let status = NtOpenFile(&mut its, REMOVES, &what, &mut block, ALL, options);
    if status >= 0 {
        CloseHandle(its);
    }
    status
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        is_child(line, len);
        begins();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'h', by_handle as unsafe fn()),
            (b'b', taken_back),
            (b'm', read_only),
            (b'f', folders),
            (b'r', rights),
            (b'c', copies),
            (b'w', with_the_handle),
            (b'n', names),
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

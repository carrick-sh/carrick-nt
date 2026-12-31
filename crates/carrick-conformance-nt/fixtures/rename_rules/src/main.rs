//! Clean-room x86_64 Windows console fixture asking how files and folders get another name: what may be replaced, what an open file or folder stops, a name below a
//! folder's handle, the same name in other letters, which name a handle has afterwards, and which of two names goes with a file.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls:
//! - `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`: libuv in Node v26.15.1 in `fs__rename` (`deps/uv/src/win/fs.c`), and Go 1.27.5 for `os.Rename`
//!   (`internal/syscall/windows/syscall_windows.go`).
//! - `NtSetInformationFile` with class 65, both flags and a folder's handle, and with class 10 if that fails: Go's `Renameat` in
//!   `internal/syscall/windows/at_windows.go`, for `os.Root`.
//! - `CreateHardLinkW`: libuv in `fs__link`, and Go's `os.Link`. Which name goes with a handle counts for each delete by a handle: libuv's `fs__unlink_rmdir` and Go's `Deleteat`.
//! - None of them renames without the flag to replace. That is asked because the kernel has it, and the rest is easier to understand with it.
//!
//! With a letter behind its name (`rename_rules o`) it asks only the questions of one part: `n`, `o`, `f`, `s`, `r`, `h` or `l`. The recording is of all of them. It starts no
//! other program.
//!
//! Each line of output is `question: answer`. A status is a hexadecimal number, and an error of Windows a decimal one. 0 means that it went well. Files are known again by their
//! number, which is never printed: `the first` is what was called `one` before the question, `the second` what was `two`, and `the third` what was `three`. The program says what
//! it saw and never whether that is right. Known already is that `MoveFileExW` doesn't replace an open file, and doesn't rename a folder with an open file in it (both 5,
//! `file_rules.json`).
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if
//! something goes wrong. No line has a path. A name that lies outside of the folder is only said to be somewhere else.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtOpenFile, NtSetInformationFile, FILE_SYNCHRONOUS_IO_NONALERT,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileStandardInfo,
    GetFileAttributesW, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetFinalPathNameByHandleW, GetTempPathW, MoveFileExW, ReadFile, RemoveDirectoryW,
    SetFileAttributesW, WriteFile, BY_HANDLE_FILE_INFORMATION, CREATE_NEW, DELETE,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_DELETE_ON_CLOSE, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, INVALID_FILE_ATTRIBUTES,
    MOVEFILE_REPLACE_EXISTING, OPEN_EXISTING, SYNCHRONIZE,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcessId};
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
/// Our folder as Windows says it, which may be with other letters. Everything in it begins like that.
static mut HOME: [u16; 512] = [0; 512];
static HOME_LEN: AtomicU32 = AtomicU32::new(0);
const ONE: *const u16 = w!("one");
const TWO: *const u16 = w!("two");
const THREE: *const u16 = w!("three");
const PLACE: *const u16 = w!("place");
const IN_ONE: *const u16 = w!("one\\in");
const DEEP: *const u16 = w!("one\\in\\deep");
const IN_TWO: *const u16 = w!("two\\in");
const TWO_IN_PLACE: *const u16 = w!("place\\two");
/// All names that it ever makes in there, and what is inside of a folder comes first. Each may become a file or a folder.
const NAMES: [*const u16; 14] = [
    DEEP,
    w!("two\\in\\deep"),
    w!("three\\in\\deep"),
    IN_ONE,
    IN_TWO,
    w!("three\\in"),
    w!("one\\two"),
    w!("place\\one"),
    TWO_IN_PLACE,
    ONE,
    TWO,
    THREE,
    PLACE,
    // What is left of `two` if its last letter doesn't count.
    w!("tw"),
];
/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-rename_rules-" {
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
    let home = (&raw mut HOME).cast::<u16>();
    let len = GetFinalPathNameByHandleW(root().0, home, 500, 0) as usize;
    needs("its own name", len > 0 && len < 500);
    HOME_LEN.store(len as u32, SeqCst);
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
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}

/// Our own folder.
unsafe fn root() -> File {
    sure(tries(w!("."), GENERIC_READ, ALL, OPEN_EXISTING, BACKUP))
}
/// Somebody has a file or a folder open.
unsafe fn holds(name: *const u16, rights: u32, shares: u32) -> File {
    sure(tries(name, rights, shares, OPEN_EXISTING, BACKUP))
}

/// What is under a name before a question.
#[derive(Clone, Copy)]
enum There {
    Nothing,
    /// With such marks.
    Marked(u32),
    Folder,
    /// A folder with a file `in`.
    Full,
    /// A folder with a folder `in`, and that has a file `deep`.
    Deep,
}
use There::*;
const PLAIN: There = Marked(FILE_ATTRIBUTE_NORMAL);
const FIXED: There = Marked(FILE_ATTRIBUTE_READONLY);
unsafe fn makes(name: *const u16, inside: *const u16, what: There) {
    let folder = |name| needs("a folder in it", CreateDirectoryW(name, null()) != 0);
    match what {
        Nothing => {}
        Marked(marks) => makes_file(name, marks),
        Folder => folder(name),
        Full => {
            folder(name);
            makes_file(inside, FILE_ATTRIBUTE_NORMAL)
        }
        Deep => {
            folder(name);
            folder(inside);
            makes_file(DEEP, FILE_ATTRIBUTE_NORMAL)
        }
    }
}
unsafe fn makes_file(name: *const u16, marks: u32) {
    let its = sure(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, marks));
    let mut count = 0;
    WriteFile(its.0, b"hello".as_ptr(), 5, &mut count, null_mut());
    needs("a file with 5 bytes", count == 5)
}
/// Makes a file in the middle of a question, where something may still have that name. Gives back the error, or 0.
unsafe fn makes_one_more(name: *const u16) -> u32 {
    error_of(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, 0))
}
/// The same for a folder.
unsafe fn makes_folder_more(name: *const u16) -> u32 {
    why(CreateDirectoryW(name, null()))
}
/// Nothing of the last question is left, and these are under `one` and `two` now.
unsafe fn begins_with(one: There, two: There) {
    clears();
    let gone = |name| GetFileAttributesW(name) == INVALID_FILE_ATTRIBUTES;
    needs("an empty folder", NAMES.into_iter().all(gone));
    makes(ONE, IN_ONE, one);
    makes(TWO, IN_TWO, two);
    knows()
}
/// The numbers of what is called `one`, `two` and `three` now, or 0.
static KNOWN: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
unsafe fn knows() {
    for (its, name) in KNOWN.iter().zip([ONE, TWO, THREE]) {
        its.store(number_of(name).unwrap_or(0), SeqCst)
    }
}
unsafe fn told(its: &File) -> BY_HANDLE_FILE_INFORMATION {
    let mut told: BY_HANDLE_FILE_INFORMATION = zeroed();
    GetFileInformationByHandle(its.0, &mut told);
    told
}
/// Without any right, so nobody who has it open can be in the way.
unsafe fn number_of(name: *const u16) -> Result<u64, u32> {
    let its = tries(name, 0, ALL, OPEN_EXISTING, BACKUP)?;
    let told = told(&its);
    Ok(u64::from(told.nFileIndexHigh) << 32 | u64::from(told.nFileIndexLow))
}
/// What is under a name now.
struct Who(Result<u64, u32>);
impl core::fmt::Display for Who {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let number = match self.0 {
            Ok(number) => number,
            Err(error) => return write!(f, "nothing ({error})"),
        };
        let at = KNOWN.iter().position(|its| its.load(SeqCst) == number);
        f.write_str(match at {
            Some(0) => "the first",
            Some(1) => "the second",
            Some(_) => "the third",
            None => "somebody else",
        })
    }
}
unsafe fn who(name: *const u16) -> Who {
    Who(number_of(name))
}

/// The name that Windows says for a handle, without the way to our folder.
struct Called {
    letters: [u8; 32],
    len: usize,
    error: u32,
}
impl core::fmt::Display for Called {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.error != 0 {
            return write!(f, "error {}", self.error);
        }
        f.write_str(core::str::from_utf8(&self.letters[..self.len]).unwrap_or("?"))
    }
}
unsafe fn called(its: &File) -> Called {
    static mut PATH: [u16; 600] = [0; 600];
    let path = (&raw mut PATH).cast::<u16>();
    let home = (&raw const HOME).cast::<u16>();
    let from = HOME_LEN.load(SeqCst) as usize;
    let len = GetFinalPathNameByHandleW(its.0, path, 600, 0) as usize;
    let mut said = Called {
        letters: [0; 32],
        len: 0,
        error: 0,
    };
    if len == 0 {
        said.error = GetLastError();
        return said;
    }
    let is_ours = len > from
        && len - from <= 32
        && (0..from).all(|at| *path.add(at) == *home.add(at))
        && *path.add(from) == u16::from(b'\\');
    let elsewhere = b"somewhere else";
    if !is_ours {
        said.letters[..elsewhere.len()].copy_from_slice(elsewhere);
        said.len = elsewhere.len();
        return said;
    }
    for at in from + 1..len {
        said.letters[said.len] = u8::try_from(*path.add(at)).unwrap_or(b'?');
        said.len += 1
    }
    said
}
/// How the folder writes the name of what is found under this one.
unsafe fn written(name: *const u16) -> Called {
    match tries(name, 0, ALL, OPEN_EXISTING, BACKUP) {
        Ok(its) => called(&its),
        Err(error) => Called {
            letters: [0; 32],
            len: 0,
            error,
        },
    }
}
/// How many names a file has, and whether it goes with its last handle.
struct Counts(FILE_STANDARD_INFO);
impl core::fmt::Display for Counts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Windows writes 0 or 1 there.
        let goes = self.0.DeletePending;
        write!(f, "{} names, goes {}", self.0.NumberOfLinks, goes)
    }
}
unsafe fn counts(its: &File) -> Counts {
    let mut told: FILE_STANDARD_INFO = zeroed();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    GetFileInformationByHandleEx(its.0, FileStandardInfo, (&raw mut told).cast(), len);
    Counts(told)
}
/// The error of a read of one byte, or 0.
unsafe fn reads(its: &File) -> u32 {
    let (mut byte, mut count) = ([0u8; 1], 0);
    why(ReadFile(
        its.0,
        byte.as_mut_ptr(),
        1,
        &mut count,
        null_mut(),
    ))
}

/// `FILE_RENAME_INFORMATION` with room for a name, as Go has it.
#[repr(C)]
struct Renames {
    /// Of class 65. Class 10 has a byte here, 1 to replace.
    flags: u32,
    root: HANDLE,
    /// In bytes.
    len: u32,
    name: [u16; 64],
}
/// `FileRenameInformation` and `FileRenameInformationEx`.
const OLD: i32 = 10;
const NEW: i32 = 65;
const REPLACES: u32 = 1;
const POSIX: u32 = 2;
const EVEN_FIXED: u32 = 0x40;
/// What a handle is told, and each question changes some of it.
#[derive(Clone, Copy)]
struct Asks {
    root: HANDLE,
    name: *const u16,
    class: i32,
    flags: u32,
    /// In bytes, or as long as it is.
    len: Option<u32>,
    /// How many bytes the call is told to look at, or all.
    room: Option<u32>,
}
impl Asks {
    unsafe fn of(&self, its: &File) -> i32 {
        let mut told = Renames {
            flags: self.flags,
            root: self.root,
            len: 0,
            name: [0; 64],
        };
        let mut len = 0;
        while *self.name.add(len) != 0 {
            told.name[len] = *self.name.add(len);
            len += 1
        }
        told.len = self.len.unwrap_or(len as u32 * 2);
        let room = self.room.unwrap_or(size_of::<Renames>() as u32);
        let mut block: IO_STATUS_BLOCK = zeroed();
        NtSetInformationFile(
            its.0,
            &mut block,
            (&raw const told).cast(),
            room,
            self.class,
        )
    }
}

/// In which way something gets another name.
#[derive(Clone, Copy)]
enum Way {
    /// `MoveFileExW` with these flags.
    Moves(u32),
    /// `NtSetInformationFile` with this class and these flags, and the handle of our folder.
    Says(i32, u32),
}
use Way::*;
const WAYS: [(Way, &str); 9] = [
    (Moves(0), "MoveFileExW"),
    (Moves(MOVEFILE_REPLACE_EXISTING), "MoveFileExW replaces"),
    (Says(OLD, 0), "class 10"),
    (Says(OLD, REPLACES), "class 10 replaces"),
    (Says(NEW, 0), "class 65"),
    (Says(NEW, REPLACES), "class 65 replaces"),
    (Says(NEW, POSIX), "class 65 posix"),
    (Says(NEW, REPLACES | POSIX), "class 65 posix replaces"),
    (
        Says(NEW, REPLACES | POSIX | EVEN_FIXED),
        "class 65 posix replaces even read-only",
    ),
];
/// Those that replace, but for the last one.
const REPLACING: [(Way, &str); 4] = [WAYS[1], WAYS[3], WAYS[5], WAYS[7]];
/// What came of it.
enum Said {
    Error(u32),
    Status(i32),
    /// It couldn't even be opened for that.
    Closed(u32),
}
impl core::fmt::Display for Said {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Said::Error(error) => write!(f, "{error}"),
            Said::Status(status) => write!(f, "{status:#x}"),
            Said::Closed(error) => write!(f, "not opened, {error}"),
        }
    }
}
impl Way {
    /// `to` is a name without a folder, or the way of `MoveFileExW`.
    unsafe fn goes(self, from: *const u16, to: *const u16) -> Said {
        let (class, flags) = match self {
            Moves(flags) => return Said::Error(why(MoveFileExW(from, to, flags))),
            Says(class, flags) => (class, flags),
        };
        let its = match tries(from, DELETE | SYNCHRONIZE, ALL, OPEN_EXISTING, BACKUP) {
            Ok(its) => its,
            Err(error) => return Said::Closed(error),
        };
        let root = root();
        let asks = Asks {
            root: root.0,
            name: to,
            class,
            flags,
            len: None,
            room: None,
        };
        Said::Status(asks.of(&its))
    }
}

/// What may take which name, if nobody has either of them open.
unsafe fn names() {
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
        (Full, "a folder with a file"),
    ] {
        for (two, onto) in [
            (Nothing, "nothing"),
            (PLAIN, "a file"),
            (FIXED, "a read-only file"),
            (Marked(FILE_ATTRIBUTE_HIDDEN), "a hidden file"),
            (Folder, "a folder"),
            (Full, "a folder with a file"),
        ] {
            say!("{what} onto {onto}");
            for (way, how) in WAYS {
                begins_with(one, two);
                let said = way.goes(ONE, TWO);
                say!("  {how}: {said}; one is {}, two is {}", who(ONE), who(TWO))
            }
        }
    }
    say!("no such name, or no such folder");
    for (way, how) in WAYS {
        begins_with(Nothing, PLAIN);
        let nobody = way.goes(ONE, TWO);
        begins_with(PLAIN, Nothing);
        say!(
            "  {how}: {nobody}, and into a folder that isn't there {}",
            way.goes(ONE, w!("three\\two"))
        )
    }
}

/// Somebody has the file open that goes, or the one that is replaced.
unsafe fn open_files() {
    let holders = [
        (GENERIC_READ, ALL, "reads and shares all"),
        (GENERIC_READ, NO_DELETE, "reads and doesn't share deleting"),
        (
            GENERIC_READ,
            FILE_SHARE_DELETE,
            "reads and shares only deleting",
        ),
        (
            FILE_READ_ATTRIBUTES,
            0,
            "only asks for marks and shares nothing",
        ),
        (GENERIC_READ | DELETE, ALL, "may delete and shares all"),
    ];
    for (rights, shares, holder) in holders {
        say!("somebody {holder}, and has the file open that is replaced");
        for (way, how) in REPLACING {
            begins_with(PLAIN, PLAIN);
            let its = holds(TWO, rights, shares);
            let said = way.goes(ONE, TWO);
            let (one, two) = (who(ONE), who(TWO));
            say!("  {how}: {said}; one is {one}, two is {two}");
            say!(
                "    it reads {}, is called {}, has {}",
                reads(&its),
                called(&its),
                counts(&its)
            );
            drop(its);
            say!(
                "    it has closed: one is {}, two is {}",
                who(ONE),
                who(TWO)
            )
        }
    }
    for (rights, shares, holder) in holders {
        say!("somebody {holder}, and has the file open that gets another name");
        for (way, how) in [WAYS[0], WAYS[2], WAYS[4], WAYS[6]] {
            begins_with(PLAIN, Nothing);
            let its = holds(ONE, rights, shares);
            let said = way.goes(ONE, TWO);
            say!(
                "  {how}: {said}; one is {}, two is {}; it reads {}, is called {}",
                who(ONE),
                who(TWO),
                reads(&its),
                called(&its)
            )
        }
    }
    say!("the file that is replaced is read-only, and somebody reads it and shares all");
    for (way, how) in [WAYS[5], WAYS[7], WAYS[8]] {
        begins_with(PLAIN, FIXED);
        let its = holds(TWO, GENERIC_READ, ALL);
        let said = way.goes(ONE, TWO);
        say!(
            "  {how}: {said}; two is {}, it has {}",
            who(TWO),
            counts(&its)
        )
    }
    say!("a file has been replaced, and what may still be done with its handle");
    let root = root();
    for back in [false, true] {
        begins_with(PLAIN, PLAIN);
        let its = holds(TWO, GENERIC_READ | GENERIC_WRITE | DELETE, ALL);
        let said = WAYS[7].0.goes(ONE, TWO);
        let mut count = 0;
        let wrote = why(WriteFile(its.0, b"x".as_ptr(), 1, &mut count, null_mut()));
        let after = if back {
            let asks = Asks {
                root: root.0,
                name: THREE,
                class: NEW,
                flags: POSIX,
                len: None,
                room: None,
            };
            asks.of(&its)
        } else {
            goes_away(&its, 64, GOES | GOES_AT_ONCE)
        };
        let what = if back { "another name" } else { "a delete" };
        say!(
            "  replaced {said}, a write {wrote}, {what} {after:#x}; it has {}, is called {}; two is {}, three is {}",
            counts(&its),
            called(&its),
            who(TWO),
            who(THREE)
        );
        drop(its);
        say!(
            "    it has closed: two is {}, three is {}",
            who(TWO),
            who(THREE)
        )
    }
}

/// Folders, and somebody who has something open in them.
unsafe fn folders() {
    let ways = [WAYS[0], WAYS[1], WAYS[2], WAYS[4], WAYS[6], WAYS[7]];
    for (one, name, rights, shares, holder) in [
        (
            Full,
            IN_ONE,
            GENERIC_READ,
            ALL,
            "a file in it, and shares all",
        ),
        (
            Full,
            IN_ONE,
            GENERIC_READ,
            NO_DELETE,
            "a file in it, and doesn't share deleting",
        ),
        (
            Full,
            IN_ONE,
            FILE_READ_ATTRIBUTES,
            ALL,
            "a file in it, only for its marks",
        ),
        (
            Deep,
            DEEP,
            GENERIC_READ,
            ALL,
            "a file two folders deep, and shares all",
        ),
        (
            Deep,
            IN_ONE,
            GENERIC_READ,
            ALL,
            "a folder in it, and shares all",
        ),
        (Deep, IN_ONE, 0, ALL, "a folder in it, without any right"),
        (Full, ONE, GENERIC_READ, ALL, "the folder, and shares all"),
        (
            Full,
            ONE,
            GENERIC_READ,
            NO_DELETE,
            "the folder, and doesn't share deleting",
        ),
        (
            Full,
            ONE,
            0,
            0,
            "the folder, without any right, and shares nothing",
        ),
    ] {
        say!("somebody has open {holder}");
        for (way, how) in ways {
            begins_with(one, Nothing);
            let its = holds(name, rights, shares);
            let said = way.goes(ONE, TWO);
            let (first, second, name) = (who(ONE), who(TWO), called(&its));
            drop(its);
            say!("  {how}: {said}; one is {first}, two is {second}, and it's called {name}")
        }
    }
    say!("it was open and has been closed");
    begins_with(Deep, Nothing);
    drop(holds(DEEP, GENERIC_READ, ALL));
    let said = WAYS[0].0.goes(ONE, TWO);
    say!(
        "  {said}; the old way in {}, the old folder {}, the new way in is there {}",
        error_of(tries(DEEP, 0, ALL, OPEN_EXISTING, 0)),
        who(ONE),
        number_of(IN_TWO).is_ok()
    );
    say!("an empty folder is replaced, and somebody has it open");
    for (one, what) in [(PLAIN, "a file"), (Folder, "a folder")] {
        for (way, how) in REPLACING {
            for (shares, shared) in [(ALL, "all"), (NO_DELETE, "all but deleting")] {
                begins_with(one, Folder);
                let its = holds(TWO, GENERIC_READ, shares);
                let said = way.goes(ONE, TWO);
                let (first, second) = (who(ONE), who(TWO));
                drop(its);
                say!("  by {what}, {how}, it shares {shared}: {said}; one is {first}, two is {second}")
            }
        }
    }
    say!("a folder into itself, and a name in a file");
    for (way, how) in [WAYS[0], WAYS[1]] {
        begins_with(Folder, PLAIN);
        let itself = way.goes(ONE, w!("one\\two"));
        let first = who(ONE);
        begins_with(Folder, PLAIN);
        say!(
            "  {how}: {itself}, one is {first}; {}",
            way.goes(ONE, IN_TWO)
        )
    }
    for (class, flags, how) in [
        (OLD, REPLACES, "class 10 replaces"),
        (NEW, REPLACES | POSIX, "class 65 posix replaces"),
    ] {
        begins_with(Folder, Nothing);
        let its = holds(ONE, DELETE | SYNCHRONIZE, ALL);
        let asks = Asks {
            root: its.0,
            name: TWO,
            class,
            flags,
            len: None,
            room: None,
        };
        let itself = asks.of(&its);
        say!(
            "  {how}, the root is its own handle: {itself:#x}, one is {}",
            who(ONE)
        )
    }
}

/// The name that it has already.
unsafe fn itself() {
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
        (Full, "a folder with a file"),
    ] {
        for (to, letters) in [(ONE, "the same"), (w!("ONE"), "large")] {
            say!("{what}, its own name in {letters} letters");
            for (way, how) in WAYS {
                begins_with(one, Nothing);
                let said = way.goes(ONE, to);
                say!(
                    "  {how}: {said}; it's the first {}, called {}",
                    is_first(),
                    written(ONE)
                )
            }
        }
    }
    for (one, name, shares, holder) in [
        (PLAIN, ONE, ALL, "the file, and shares all"),
        (
            PLAIN,
            ONE,
            NO_DELETE,
            "the file, and doesn't share deleting",
        ),
        (Full, ONE, ALL, "the folder, and shares all"),
        (Full, IN_ONE, ALL, "a file in the folder, and shares all"),
    ] {
        say!("large letters, and somebody has open {holder}");
        for (way, how) in REPLACING {
            begins_with(one, Nothing);
            let its = holds(name, GENERIC_READ, shares);
            let said = way.goes(ONE, w!("ONE"));
            say!(
                "  {how}: {said}; it's the first {}, called {}, and that handle {}",
                is_first(),
                written(ONE),
                called(&its)
            )
        }
    }
    say!("another file's name in large letters: how is it written then?");
    for (way, how) in REPLACING {
        begins_with(PLAIN, PLAIN);
        let said = way.goes(ONE, w!("TWO"));
        say!(
            "  {how}: {said}; two is {}, called {}",
            who(TWO),
            written(TWO)
        )
    }
}
unsafe fn is_first() -> bool {
    number_of(ONE) == Ok(KNOWN[0].load(SeqCst))
}

/// A name below the handle of a folder, and what else a handle is told.
unsafe fn roots() {
    let ours = root();
    let good = Asks {
        root: ours.0,
        name: TWO,
        class: NEW,
        flags: REPLACES | POSIX,
        len: None,
        room: None,
    };
    let classes = [
        (OLD, REPLACES, "class 10"),
        (NEW, REPLACES | POSIX, "class 65"),
    ];
    say!("into another folder, by its handle");
    for (rights, opened) in [
        (GENERIC_READ, "read"),
        (GENERIC_WRITE, "write"),
        (0, "nothing"),
        (SYNCHRONIZE, "wait"),
    ] {
        for (class, flags, how) in classes {
            begins_with(PLAIN, Nothing);
            makes(PLACE, null(), Folder);
            let place = holds(PLACE, rights, ALL);
            let its = holds(ONE, DELETE | SYNCHRONIZE, ALL);
            let asks = Asks {
                root: place.0,
                class,
                flags,
                ..good
            };
            say!(
                "  opened to {opened}, {how}: {:#x}; one is {}, in there is {}, the handle is called {}",
                asks.of(&its),
                who(ONE),
                who(TWO_IN_PLACE),
                called(&its)
            )
        }
    }
    let closed = 0x7ff0 as HANDLE;
    say!("what a handle is told, if one thing is odd");
    for (what, asks) in [
        ("nothing", good),
        (
            "no root",
            Asks {
                root: null_mut(),
                ..good
            },
        ),
        (
            "no root, and a folder in the name",
            Asks {
                root: null_mut(),
                name: TWO_IN_PLACE,
                ..good
            },
        ),
        (
            "a root, and a folder in the name",
            Asks {
                name: TWO_IN_PLACE,
                ..good
            },
        ),
        (
            "a root, and a folder that isn't there",
            Asks {
                name: w!("three\\two"),
                ..good
            },
        ),
        (
            "a root, and a `\\` first",
            Asks {
                name: w!("\\two"),
                ..good
            },
        ),
        (
            "a `/` in the name",
            Asks {
                name: w!("place/two"),
                ..good
            },
        ),
        (
            "a star in the name",
            Asks {
                name: w!("tw*"),
                ..good
            },
        ),
        (
            "a handle that nobody has",
            Asks {
                root: closed,
                ..good
            },
        ),
        (
            "no letters",
            Asks {
                len: Some(0),
                ..good
            },
        ),
        (
            "a length of 5 bytes",
            Asks {
                len: Some(5),
                ..good
            },
        ),
        (
            "a name longer than the call",
            Asks {
                len: Some(200),
                ..good
            },
        ),
        (
            "a call that ends in the name",
            Asks {
                room: Some(22),
                ..good
            },
        ),
        (
            "a call that ends behind the name",
            Asks {
                room: Some(26),
                ..good
            },
        ),
        (
            "a call without a name",
            Asks {
                room: Some(16),
                ..good
            },
        ),
        (
            "a flag that nobody has",
            Asks {
                flags: 0x8000_0000,
                ..good
            },
        ),
    ] {
        for class in [OLD, NEW] {
            begins_with(PLAIN, Nothing);
            makes(PLACE, null(), Folder);
            let its = holds(ONE, DELETE | SYNCHRONIZE, ALL);
            // The older class has only one byte there.
            let flags = if class == OLD {
                asks.flags & 1
            } else {
                asks.flags
            };
            let status = Asks {
                class,
                flags,
                ..asks
            }
            .of(&its);
            say!(
                "  {what}, class {class}: {status:#x}; one is {}, two is {}, in the folder is {}, called {}",
                who(ONE),
                who(TWO),
                who(TWO_IN_PLACE),
                called(&its)
            )
        }
    }
    begins_with(PLAIN, PLAIN);
    let file = holds(TWO, GENERIC_READ, ALL);
    let its = holds(ONE, DELETE | SYNCHRONIZE, ALL);
    let below = Asks {
        root: file.0,
        name: THREE,
        ..good
    };
    say!("the root is a file's handle: {:#x}", below.of(&its));
    drop(its);
    drop(file);
    for (rights, may) in [
        (GENERIC_READ, "read"),
        (GENERIC_READ | GENERIC_WRITE, "read and write"),
        (DELETE, "delete, and not wait"),
    ] {
        begins_with(PLAIN, Nothing);
        let its = holds(ONE, rights, ALL);
        say!("the handle may {may}: {:#x}", good.of(&its))
    }
}

/// `NtOpenFile` for a name below a handle.
unsafe fn below(root: &File, name: *const u16) -> i32 {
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
        // `OBJ_CASE_INSENSITIVE`.
        Attributes: 0x40,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let (mut its, mut block): (HANDLE, IO_STATUS_BLOCK) = (null_mut(), zeroed());
    let rights = GENERIC_READ | SYNCHRONIZE;
    let waits = FILE_SYNCHRONOUS_IO_NONALERT;
    let status = NtOpenFile(&mut its, rights, &what, &mut block, ALL, waits);
    if status >= 0 {
        CloseHandle(its);
    }
    status
}
/// What a handle has of it that its file or its folder is called something else now.
unsafe fn handles() {
    let ours = root();
    let to = |name, flags| Asks {
        root: ours.0,
        name,
        class: NEW,
        flags,
        len: None,
        room: None,
    };
    begins_with(PLAIN, Nothing);
    let first = holds(ONE, GENERIC_READ | DELETE, ALL);
    let other = holds(ONE, GENERIC_READ, ALL);
    say!(
        "a file has two handles, called {} and {}",
        called(&first),
        called(&other)
    );
    say!(
        "  the first one gives it a name: {:#x}",
        to(TWO, 0).of(&first)
    );
    say!(
        "  called {} and {}, the other one reads {}",
        called(&first),
        called(&other),
        reads(&other)
    );
    let made = makes_one_more(ONE);
    say!(
        "  a new file with the old name {made}: one is {}, two is {}",
        who(ONE),
        who(TWO)
    );
    say!(
        "  back again: {:#x}, and called {}",
        to(ONE, 0).of(&first),
        called(&first)
    );
    say!(
        "  in place of the new one: {:#x}; one is {}, two is {}, called {} and {}",
        to(ONE, REPLACES | POSIX).of(&first),
        who(ONE),
        who(TWO),
        called(&first),
        called(&other)
    );
    let gone = goes_away(&first, 64, GOES | GOES_AT_ONCE);
    say!(
        "  and a delete: {gone:#x}; one is {}, two is {}",
        who(ONE),
        who(TWO)
    );
    drop(first);
    drop(other);

    begins_with(Full, Nothing);
    let folder = holds(ONE, GENERIC_READ, ALL);
    say!("a folder has a handle, called {}", called(&folder));
    say!("  somebody gives it a name: {}", WAYS[6].0.goes(ONE, TWO));
    let made = makes_folder_more(ONE);
    say!(
        "  a new folder with the old name {made}; the handle is called {}, a file below it {:#x}",
        called(&folder),
        below(&folder, w!("in"))
    );
    drop(folder);

    begins_with(Full, Nothing);
    makes(PLACE, null(), Folder);
    let place = holds(PLACE, GENERIC_READ, ALL);
    let file = holds(IN_ONE, GENERIC_READ | DELETE, ALL);
    say!("a file goes into another folder, and that gets a name");
    let there = Asks {
        root: place.0,
        ..to(TWO, 0)
    };
    say!("  {:#x}, called {}", there.of(&file), called(&file));
    say!(
        "  the old folder, which has nothing now: {}",
        WAYS[0].0.goes(ONE, THREE)
    );
    let said = WAYS[0].0.goes(PLACE, ONE);
    say!("  the new one: {said}, called {}", called(&file))
}

/// `FileDispositionInformation` takes one byte, and `FileDispositionInformationEx` these flags.
const GOES: u32 = 1;
const GOES_AT_ONCE: u32 = 2;
unsafe fn goes_away(its: &File, class: i32, flags: u32) -> i32 {
    let len = if class == 13 { 1 } else { 4 };
    let mut block: IO_STATUS_BLOCK = zeroed();
    NtSetInformationFile(its.0, &mut block, (&raw const flags).cast(), len, class)
}
/// What happens to a file with two names between the open and the delete.
#[derive(Clone, Copy)]
enum Between {
    Quiet,
    /// The first or the second name becomes `three`, by somebody else.
    OneGoes,
    TwoGoes,
    /// The name that it was opened by becomes `three`, by the handle itself.
    Itself,
    /// Somebody else has deleted that name at once.
    Deleted,
}
unsafe fn two_names() {
    let ours = root();
    let away = Asks {
        root: ours.0,
        name: THREE,
        class: NEW,
        flags: 0,
        len: None,
        room: None,
    };
    for (between, happens) in [
        (Between::Quiet, "nothing"),
        (Between::OneGoes, "somebody makes `three` of `one`"),
        (Between::TwoGoes, "somebody makes `three` of `two`"),
        (Between::Itself, "the handle gives itself the name `three`"),
        (
            Between::Deleted,
            "somebody deletes the name that it was opened by",
        ),
    ] {
        say!("a file is called `one` and `two`, is opened by one of them, and then happens: {happens}");
        for (name, opened) in [(ONE, "one"), (TWO, "two")] {
            for (class, flags, how) in [
                (13, GOES, "class 13"),
                (64, GOES, "class 64"),
                (64, GOES | GOES_AT_ONCE, "class 64 posix"),
                (0, FILE_FLAG_DELETE_ON_CLOSE, "delete on close"),
            ] {
                begins_with(PLAIN, Nothing);
                needs("a second name", CreateHardLinkW(TWO, ONE, null()) != 0);
                let on_close = if class == 0 { flags } else { 0 };
                let rights = GENERIC_READ | DELETE;
                let its = sure(tries(name, rights, ALL, OPEN_EXISTING, on_close));
                let before = match between {
                    Between::Quiet => Said::Status(0),
                    Between::OneGoes => WAYS[4].0.goes(ONE, THREE),
                    Between::TwoGoes => WAYS[4].0.goes(TWO, THREE),
                    Between::Itself => Said::Status(away.of(&its)),
                    Between::Deleted => match tries(name, DELETE, ALL, OPEN_EXISTING, BACKUP) {
                        Ok(other) => Said::Status(goes_away(&other, 64, GOES | GOES_AT_ONCE)),
                        Err(error) => Said::Closed(error),
                    },
                };
                say!(
                    "  by {opened}, {how}: that was {before}, it's called {}, {}",
                    called(&its),
                    counts(&its)
                );
                let status = if class == 0 {
                    0
                } else {
                    goes_away(&its, class, flags)
                };
                say!(
                    "    deleted {status:#x}: one is {}, two is {}, three is {}, {}",
                    who(ONE),
                    who(TWO),
                    who(THREE),
                    counts(&its)
                );
                drop(its);
                say!(
                    "    closed: one is {}, two is {}, three is {}",
                    who(ONE),
                    who(TWO),
                    who(THREE)
                )
            }
        }
    }
    say!("a file is called `one` and `two`, and `one` becomes `two`");
    for (way, how) in WAYS {
        begins_with(PLAIN, Nothing);
        needs("a second name", CreateHardLinkW(TWO, ONE, null()) != 0);
        let said = way.goes(ONE, TWO);
        say!("  {how}: {said}; one is {}, two is {}", who(ONE), who(TWO))
    }
    say!("a file is called `one` and `three`, somebody has it open by one of them, and `two` replaces `one`");
    for (name, opened) in [(ONE, "one"), (THREE, "three")] {
        for (way, how) in REPLACING {
            begins_with(PLAIN, PLAIN);
            needs("a second name", CreateHardLinkW(THREE, ONE, null()) != 0);
            let its = holds(name, GENERIC_READ, ALL);
            let said = way.goes(TWO, ONE);
            say!(
                "  by {opened}, {how}: {said}; one is {}, two is {}, three is {}; it's called {}, {}",
                who(ONE),
                who(TWO),
                who(THREE),
                called(&its),
                counts(&its)
            )
        }
    }
    begins_with(PLAIN, Nothing);
    needs("a second name", CreateHardLinkW(TWO, ONE, null()) != 0);
    let (by_one, by_two) = (holds(ONE, GENERIC_READ, ALL), holds(TWO, GENERIC_READ, ALL));
    say!(
        "both names are open: called {} and {}",
        called(&by_one),
        called(&by_two)
    );
    let said = WAYS[4].0.goes(TWO, THREE);
    say!(
        "  `two` becomes `three`: {said}, called {} and {}",
        called(&by_one),
        called(&by_two)
    );
    let made = makes_one_more(TWO);
    let over = why(CreateHardLinkW(TWO, ONE, null()));
    say!("more names: a new file under `two` {made}, a name in its place {over}");
    let made = makes_folder_more(PLACE);
    let of_folder = why(CreateHardLinkW(TWO_IN_PLACE, PLACE, null()));
    let of_nobody = why(CreateHardLinkW(TWO_IN_PLACE, w!("nobody"), null()));
    say!("  a new folder {made}, a second name for it {of_folder}, and for nobody {of_nobody}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        begins();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'n', names as unsafe fn()),
            (b'o', open_files),
            (b'f', folders),
            (b's', itself),
            (b'r', roots),
            (b'h', handles),
            (b'l', two_names),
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

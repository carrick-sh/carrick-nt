//! Clean-room x86_64 Windows console fixture asking what Windows does when a program starts another file: who may have that file open, what may be done with it while it runs, when the call comes back,
//! where libraries and programs are looked for, and which files start at all.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: `CreateProcessW` for a file that isn't the caller's own, as `go run`, `go build` and Node's tests want it that start a copy of `node.exe`.
//!
//! **It starts only a copy of itself and small files that it writes itself, byte by byte** (`files.rs`). Each of those ends at once with a number that says which one it was or what it saw.
//!
//! The parts, each with a letter: `s` who has the file open, `r` the file of a program that runs or of a library that is loaded, `b` what the call gives and when libraries are looked for, `f` in which
//! folders, `n` a line without a name, `h` what the heads say, and `p` a part that all processes share. With a letter behind its name (`other_files r`) it asks only that part. The recording is of all
//! of them.
//!
//! **No question is asked in this program itself.** Each part runs in a copy, and whatever could end that one is asked in one more. All of them are in one job and have an end, so nothing stays. If a part
//! doesn't come to its end, or something can't be asked, it says what, and ends with 9. Then it's no recording.
//!
//! Each line of output is `question: answer`. A number in decimal is an error of Windows, and one in hexadecimal is what a program has ended with. 0 means that it went well. 777 was there before the call.
//! It says what it saw and never whether that is right. Each part begins with a case whose answer is known. No line has a path, a time or a number of a process, and none depends on where
//! Windows happens to put something.
//!
//! **It asks again when the answer is an error.** A scanner or an indexer may open a file that has just been written, and then it's that one who says no and not what the question is about. So an answer without an
//! error counts at once, and an error only if it's still there after a while: 2 seconds where nobody is to have the file, and 300 ms where somebody of ours has it. Each file is also left alone until
//! nobody has it any more, before anything is asked about it. If a try that fails has changed something, nobody asks that again, or the whole question begins anew with new files.
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if something goes wrong.

#![no_std]
#![no_main]

mod files;
use core::ffi::c_void;
use core::fmt::{Display, Formatter, Write};
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use files::{
    make, make_narrow, Does, Made, Room, AT_ITS_PLACE, CONSOLE, LONG, MOVED, PLACE, X86_64,
};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetHandleInformation, SetLastError, GENERIC_READ,
    GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileDispositionInfoEx,
    GetFileAttributesExW, GetFileAttributesW, GetFileExInfoStandard, GetTempPathW, MoveFileExW,
    ReadFile, RemoveDirectoryW, SetEndOfFile, SetFileInformationByHandle, WriteFile, CREATE_ALWAYS,
    CREATE_NEW, DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_EXECUTE,
    FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_WRITE_ATTRIBUTES, INVALID_FILE_ATTRIBUTES, MOVEFILE_REPLACE_EXISTING, OPEN_EXISTING,
    WIN32_FILE_ATTRIBUTE_DATA,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::{
    GetCommandLineW, SetCurrentDirectoryW, SetEnvironmentVariableW,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_WRITE, PAGE_READWRITE,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetCurrentProcessId, GetExitCodeProcess,
    ResumeThread, SetEvent, Sleep, TerminateProcess, WaitForMultipleObjects, WaitForSingleObject,
    CREATE_SUSPENDED, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};

// The compiler may call these, and there is no library that has them.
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

#[no_mangle]
unsafe extern "C" fn memcmp(one: *const u8, other: *const u8, len: usize) -> i32 {
    for at in 0..len {
        let far = i32::from(one.add(at).read()) - i32::from(other.add(at).read());
        if far != 0 {
            return far;
        }
    }
    0
}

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

/// Text as Windows wants it: UTF-16 with a 0 at its end.
struct Wide {
    units: [u16; 600],
    len: usize,
}
impl Wide {
    const EMPTY: Wide = Wide {
        units: [0; 600],
        len: 0,
    };
    fn of(text: &str) -> Wide {
        let mut its = Wide::EMPTY;
        let _ = its.write_str(text);
        its
    }
    fn adds(&mut self, units: &[u16]) {
        for &unit in units {
            // The last one stays 0.
            if self.len + 1 < self.units.len() {
                self.units[self.len] = unit;
                self.len += 1;
            }
        }
    }
    fn said(&self) -> &[u16] {
        &self.units[..self.len]
    }
    fn at(&self) -> *const u16 {
        self.units.as_ptr()
    }
}
impl Write for Wide {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for unit in text.encode_utf16() {
            self.adds(&[unit])
        }
        Ok(())
    }
}

/// A file in the folder in which the questions are asked.
const ONE: &str = "one.exe";
const TWO: &str = "two.exe";
/// The copy of this program, which asks.
const ME: &str = "caller\\me.exe";
const FOUND: &str = "found.dll";
/// All folders that it makes, and all names that it ever makes in each of them and in the one above.
const FOLDERS: [&str; 5] = ["caller", "child", "current", "given", "path"];
const NAMES: [&str; 13] = [
    ONE,
    TWO,
    FOUND,
    "two.dll",
    "one",
    "one.com",
    "one.b",
    "one.b.exe",
    "a",
    "a.exe",
    "a b.exe",
    "found.exe",
    "me.exe",
];

/// So long any single program may take. Each of them ends much sooner.
const TOO_LONG: u32 = 30_000;
/// So long all parts together may take.
const ALL_TOGETHER: u64 = 300_000;
/// What it ends with if something can't be asked.
const NO_RECORDING: u32 = 9;

/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        cleans();
        ExitProcess(NO_RECORDING)
    }
}

/// The folder below which the program makes its own, and its own. Only the program itself knows them, and a copy never does.
static mut ABOVE: Wide = Wide::EMPTY;
static mut OURS: Wide = Wide::EMPTY;
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
/// Takes all away. No path is used for that but the folder's own, so nothing else can go.
unsafe fn cleans() -> bool {
    if IS_THERE.swap(0, SeqCst) == 0 {
        return true;
    }
    let ours = &*(&raw const OURS);
    let is_empty = SetCurrentDirectoryW(ours.at()) != 0
        && soon(|| {
            let mut is_clean = clears(true);
            for folder in FOLDERS {
                let folder = Wide::of(folder);
                if GetFileAttributesW(folder.at()) != INVALID_FILE_ATTRIBUTES {
                    is_clean &= RemoveDirectoryW(folder.at()) != 0
                }
            }
            is_clean
        });
    SetCurrentDirectoryW((*(&raw const ABOVE)).at());
    soon(|| RemoveDirectoryW(ours.at()) != 0) && is_empty
}
/// Takes away every file that is ours, by its name, from the folder in which we are and those below. What is in use stays, and then it says no.
unsafe fn clears(all: bool) -> bool {
    let mut is_clean = true;
    let mut goes = |path: &Wide| {
        if GetFileAttributesW(path.at()) != INVALID_FILE_ATTRIBUTES
            && DeleteFileW(path.at()) == 0
            && RemoveDirectoryW(path.at()) == 0
        {
            is_clean = false
        }
    };
    for name in NAMES {
        goes(&Wide::of(name));
        for folder in FOLDERS {
            let mut path = Wide::of(folder);
            let _ = write!(path, "\\{name}");
            if all || name != "me.exe" {
                goes(&path)
            }
        }
    }
    is_clean
}
/// So long it asks again where nobody is to have the file, in milliseconds.
const NOBODY_HAS_IT: u64 = 2_000;
/// And so long where somebody of ours has it, or where an error may well be the answer. There are many of those, and each takes all of this time.
const SOMEBODY_HAS_IT: u64 = 300;
/// Asks until it's true, for so many milliseconds. The last try is never before that.
unsafe fn within(time: u64, mut is_so: impl FnMut() -> bool) -> bool {
    let end = GetTickCount64() + time;
    loop {
        // Before the question, or one that takes long would be the last one too early.
        let is_over = GetTickCount64() >= end;
        if is_so() {
            return true;
        }
        if is_over {
            return false;
        }
        Sleep(10)
    }
}
/// A program that has just ended may have its file for a moment longer, and so may a stranger.
unsafe fn soon(is_so: impl FnMut() -> bool) -> bool {
    within(NOBODY_HAS_IT, is_so)
}
/// An answer, and whether it can be a stranger's.
trait Answer: Copy {
    /// No error is in it. A stranger only ever says no, so this one counts at once.
    fn is_good(self) -> bool;
}
/// An error of Windows, or 0.
impl Answer for u32 {
    fn is_good(self) -> bool {
        self == 0
    }
}
/// The one rule for every question to which a stranger could say no. Only for questions that change nothing if they fail, or that begin anew each time.
unsafe fn asks_again<T: Answer>(time: u64, mut asks: impl FnMut() -> T) -> T {
    let mut its = asks();
    if !its.is_good() {
        within(time, || {
            its = asks();
            its.is_good()
        });
    }
    its
}
/// Something without which nothing can be asked, and a stranger may be in its way for a moment.
unsafe fn gets<T>(what: &str, mut asks: impl FnMut() -> Result<T, u32>) -> T {
    let mut its = asks();
    if its.is_err() {
        soon(|| {
            its = asks();
            its.is_ok()
        });
    }
    match its {
        Ok(its) => its,
        Err(error) => {
            SetLastError(error);
            needs(what, false);
            ExitProcess(NO_RECORDING)
        }
    }
}
/// Nothing of the last question is left.
unsafe fn begins_new() {
    needs("an empty folder", soon(|| clears(false)))
}

const ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
const NO_DELETE: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE;
const NO_WRITE: u32 = FILE_SHARE_READ | FILE_SHARE_DELETE;
const NO_READ: u32 = FILE_SHARE_WRITE | FILE_SHARE_DELETE;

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
unsafe fn opens(name: &str, rights: u32, shares: u32, how: u32, flags: u32) -> Result<File, u32> {
    let name = Wide::of(name);
    let its = CreateFileW(name.at(), rights, shares, null(), how, flags, null_mut());
    if its == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(File(its))
    }
}
/// Somebody has it open.
unsafe fn holds(name: &str, rights: u32, shares: u32) -> File {
    gets("a handle", || opens(name, rights, shares, OPEN_EXISTING, 0))
}
/// Waits until nobody at all has this file open. It shares nothing, so it can't open it before. And it doesn't write, which could call a scanner once more.
unsafe fn is_left_alone(name: &str) {
    gets("a file that nobody else has", || {
        opens(name, GENERIC_READ | DELETE, 0, OPEN_EXISTING, 0)
    });
}
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}

/// This program's own file.
static mut MINE: [u8; 131_072] = [0; 131_072];
static mut MINE_LEN: u32 = 0;
unsafe fn mine() -> &'static [u8] {
    let room = (&raw mut MINE).cast::<u8>();
    let len = &raw mut MINE_LEN;
    if *len == 0 {
        let mut path = Wide::EMPTY;
        GetModuleFileNameW(null_mut(), path.units.as_mut_ptr(), 599);
        let file = gets("this program's own file", || {
            let (rights, how) = (GENERIC_READ, OPEN_EXISTING);
            let its = CreateFileW(path.at(), rights, ALL, null(), how, 0, null_mut());
            if its == INVALID_HANDLE_VALUE {
                Err(GetLastError())
            } else {
                Ok(File(its))
            }
        });
        ReadFile(file.0, room, 131_072, len, null_mut());
        needs("all of it", *len != 0 && *len < 131_072);
    }
    core::slice::from_raw_parts(room, *len as usize)
}
/// A new file with these bytes. Whoever looks at it just because it's new has let go of it when this is back.
unsafe fn writes(name: &str, bytes: &[u8]) {
    let its = gets("a new file", || {
        opens(name, GENERIC_WRITE, ALL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL)
    });
    let (mut count, len) = (0, bytes.len() as u32);
    WriteFile(its.0, bytes.as_ptr(), len, &mut count, null_mut());
    needs("a file with its bytes", count == len);
    drop(its);
    is_left_alone(name)
}
/// The file in work. It's too long for a frame.
static mut ROOM: Room = [0; LONG];
unsafe fn made(name: &str, its: Made) {
    let room = &mut *(&raw mut ROOM);
    make(&its, room);
    writes(name, room)
}
unsafe fn makes(name: &str, does: Does) {
    made(name, Made::new(does))
}
unsafe fn copies(name: &str) {
    writes(name, mine())
}
const A_TEXT: &[u8] = b"this is no program, but it is long enough for its first heads.....";

/// How a program is started.
struct Asks<'a> {
    name: Option<&'a str>,
    line: Option<&'a str>,
    folder: Option<&'a str>,
    flags: u32,
    /// What the new one gets as its input and its error output: it waits for the one, and says with the other that it's there.
    two: Option<(HANDLE, HANDLE)>,
}
const PLAINLY: Asks<'static> = Asks {
    name: None,
    line: None,
    folder: None,
    flags: 0,
    two: None,
};
/// A program that has been started. It's over when this goes, whatever happens.
struct Child {
    process: File,
    thread: File,
    /// Its line is as it was before the call.
    same_line: bool,
}
impl Drop for Child {
    fn drop(&mut self) {
        // SAFETY: both are open for as long as this is there.
        unsafe {
            TerminateProcess(self.process.0, 1);
            WaitForSingleObject(self.process.0, TOO_LONG);
        }
    }
}
/// The words before the call, which no failure changes.
const BEFORE: u32 = 777;
#[inline(never)]
unsafe fn starts(asks: &Asks<'_>) -> Result<Child, u32> {
    let name = asks.name.map(Wide::of);
    let mut line = asks.line.map(Wide::of);
    let folder = asks.folder.map(Wide::of);
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    if let Some((waits_for, says)) = asks.two {
        how.dwFlags = STARTF_USESTDHANDLES;
        how.hStdInput = waits_for;
        how.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
        how.hStdError = says;
    }
    let mut its: PROCESS_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let started = CreateProcessW(
        name.as_ref().map_or(null(), Wide::at),
        line.as_mut()
            .map_or(null_mut(), |line| line.units.as_mut_ptr()),
        null(),
        null(),
        i32::from(asks.two.is_some()),
        asks.flags,
        null(),
        folder.as_ref().map_or(null(), Wide::at),
        &how,
        &mut its,
    );
    if started == 0 {
        return Err(GetLastError());
    }
    let same_line = match (&line, asks.line) {
        (Some(line), Some(was)) => is_as(line, was),
        _ => true,
    };
    Ok(Child {
        process: File(its.hProcess),
        thread: File(its.hThread),
        same_line,
    })
}
/// Whether all of it, with the 0 at its end, still says this.
fn is_as(line: &Wide, text: &str) -> bool {
    let mut units = text.encode_utf16();
    let same = line.said().iter().all(|&unit| units.next() == Some(unit));
    same && line.units[line.len] == 0
}
const STILL_THERE: u32 = 259;
impl Child {
    unsafe fn code(&self) -> u32 {
        let mut code = 0;
        needs(
            "a program's code",
            GetExitCodeProcess(self.process.0, &mut code) != 0,
        );
        code
    }
    unsafe fn goes_on(&self) {
        needs(
            "a step of a program that waits",
            ResumeThread(self.thread.0) == 1,
        )
    }
    /// What it ends with by itself.
    unsafe fn ends(&self) -> End {
        match WaitForSingleObject(self.process.0, TOO_LONG) {
            0 => End::With(self.code()),
            _ => End::Never,
        }
    }
}
/// What has become of a start.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    No(u32),
    With(u32),
    Never,
}
impl Display for End {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self {
            End::No(error) => write!(f, "error {error}"),
            End::With(code) => write!(f, "it ends with {code:#x}"),
            End::Never => f.write_str("it doesn't end"),
        }
    }
}
/// A program that Windows ends because something in it went wrong, such as a library that can't be opened, ends with a number this high.
const WENT_WRONG: u32 = 0xc000_0000;
impl Answer for End {
    fn is_good(self) -> bool {
        match self {
            End::No(_) => false,
            End::With(code) if code & 0xffff_0000 == LOADED => code == LOADED,
            End::With(code) => code < WENT_WRONG,
            // It has had half a minute.
            End::Never => true,
        }
    }
}
/// For two questions in one: both have to be good.
impl Answer for (End, End) {
    fn is_good(self) -> bool {
        self.0.is_good() && self.1.is_good()
    }
}
/// What has become of it, and something that is only said.
impl Answer for (End, bool) {
    fn is_good(self) -> bool {
        self.0.is_good()
    }
}
impl Answer for (End, [bool; 2]) {
    fn is_good(self) -> bool {
        self.0.is_good()
    }
}
/// The error of a start that has to fail, and the four fields.
impl Answer for (u32, [usize; 4]) {
    fn is_good(self) -> bool {
        self.0.is_good()
    }
}
/// One try.
unsafe fn end_once(asks: &Asks<'_>) -> End {
    match starts(asks) {
        Ok(child) => child.ends(),
        Err(error) => End::No(error),
    }
}
unsafe fn end_of(asks: &Asks<'_>) -> End {
    asks_again(SOMEBODY_HAS_IT, || end_once(asks))
}
const fn by_name(name: &str) -> Asks<'_> {
    Asks {
        name: Some(name),
        ..PLAINLY
    }
}
/// Starts a file by its name, and nothing else is said.
unsafe fn end(name: &str) -> End {
    end_of(&by_name(name))
}
/// The same for a file that nobody is to have.
unsafe fn end_of_free(name: &str) -> End {
    asks_again(NOBODY_HAS_IT, || end_once(&by_name(name)))
}

/// A library is loaded by one more copy, because nobody knows what Windows does as it reads such a file. That one ends with this and the error.
const LOADED: u32 = 0x2e00_0000;
/// The first of two libraries wasn't loaded, so nobody can say anything about the second one.
const ONLY_LUCK: u32 = 0x2d00_0000;
/// What a library says when it's loaded, or why it isn't.
struct Load(End);
impl Display for Load {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            End::With(code) if code & 0xffff_0000 == LOADED => write!(f, "{}", code & 0xffff),
            its => write!(f, "{its}"),
        }
    }
}
/// `one.exe` and maybe `two.dll` behind it, as libraries: 0, or the error of the last one. One try.
unsafe fn load_once(two: bool) -> End {
    end_once(&Asks {
        name: Some(ME),
        line: Some(if two { "me.exe B" } else { "me.exe L" }),
        ..PLAINLY
    })
}
/// `one.exe` as a library.
unsafe fn load() -> Load {
    Load(asks_again(SOMEBODY_HAS_IT, || load_once(false)))
}
/// What that copy does.
unsafe fn loads(two: bool) -> ! {
    let mut error = 0;
    for (nth, name) in [w!(".\\one.exe"), w!(".\\two.dll")]
        .into_iter()
        .take(if two { 2 } else { 1 })
        .enumerate()
    {
        if nth == 1 && error != 0 {
            ExitProcess(ONLY_LUCK)
        }
        error = if LoadLibraryW(name).is_null() {
            GetLastError()
        } else {
            0
        };
    }
    ExitProcess(LOADED | error & 0xffff)
}

/// Two events that a child may have: it waits for the first, and sets the second as soon as it's there.
struct Two {
    go: File,
    there: File,
}
unsafe fn event() -> File {
    let goes_along = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let its = CreateEventW(&goes_along, 1, 0, null());
    needs("an event", !its.is_null());
    File(its)
}
/// A copy that is there and waits until it's told to go on, or ended.
struct Waits {
    child: Child,
    two: Two,
}
impl Waits {
    unsafe fn starts(name: &str, line: &str) -> Waits {
        gets("a program that waits and says that it's there", || {
            Waits::starts_once(name, line)
        })
    }
    unsafe fn starts_once(name: &str, line: &str) -> Result<Waits, u32> {
        let two = Two {
            go: event(),
            there: event(),
        };
        let child = starts(&Asks {
            name: Some(name),
            line: Some(line),
            two: Some((two.go.0, two.there.0)),
            ..PLAINLY
        })?;
        // Whichever comes first: it says that it's there, or it has ended.
        let either = [two.there.0, child.process.0];
        match WaitForMultipleObjects(2, either.as_ptr(), 0, TOO_LONG) {
            0 => Ok(Waits { child, two }),
            1 => Err(child.code()),
            _ => Err(STILL_THERE),
        }
    }
}
/// What such a copy has while it waits.
enum Keeps {
    Nothing,
    Library(*const u16),
    /// It has loaded it, and freed it again.
    NoLonger(*const u16),
}
unsafe fn waits(keeps: Keeps) -> ! {
    if let Keeps::Library(name) | Keeps::NoLonger(name) = keeps {
        let its = LoadLibraryW(name);
        if its.is_null() {
            ExitProcess(LOADED | GetLastError() & 0xffff)
        }
        if let Keeps::NoLonger(_) = keeps {
            FreeLibrary(its);
        }
    }
    SetEvent(GetStdHandle(STD_ERROR_HANDLE));
    WaitForSingleObject(GetStdHandle(STD_INPUT_HANDLE), TOO_LONG);
    ExitProcess(WENT_ON)
}
const WENT_ON: u32 = 0x77;

// ---- s: who has the file open ----

unsafe fn sharing() {
    let fresh = || {
        begins_new();
        makes(ONE, Does::Ends(0x11))
    };
    fresh();
    say!(
        "nobody has the file open: {}, as a library {}",
        end_of_free(ONE),
        Load(asks_again(NOBODY_HAS_IT, || load_once(false)))
    );
    for (rights, shares, what) in [
        (GENERIC_WRITE, ALL, "writes and shares all"),
        (GENERIC_READ, NO_READ, "reads and shares no reading"),
        (
            GENERIC_READ | GENERIC_WRITE,
            ALL,
            "reads and writes and shares all",
        ),
        (FILE_APPEND_DATA, ALL, "may only append and shares all"),
        (FILE_EXECUTE, ALL, "may only run it and shares all"),
        (FILE_EXECUTE, 0, "may only run it and shares nothing"),
        (
            FILE_WRITE_ATTRIBUTES,
            0,
            "may only change its marks and shares nothing",
        ),
    ] {
        fresh();
        let its = holds(ONE, rights, shares);
        say!("somebody {what}: {}, as a library {}", end(ONE), load());
        drop(its);
        say!("  and when that one has gone: {}", end_of_free(ONE))
    }
    fresh();
    let view = {
        let its = holds(ONE, GENERIC_READ | GENERIC_WRITE, ALL);
        let map = CreateFileMappingW(its.0, null(), PAGE_READWRITE, 0, 0, null());
        needs("the file in memory", !map.is_null());
        let map = File(map);
        let view = MapViewOfFile(map.0, FILE_MAP_WRITE, 0, 0, 0);
        needs("a view of it", !view.Value.is_null());
        view
    };
    say!(
        "somebody has it in memory to write, and no handle any more: {}, as a library {}",
        end(ONE),
        load()
    );
    UnmapViewOfFile(view);
    say!("two mistakes, and somebody writes to the file");
    begins_new();
    writes(ONE, A_TEXT);
    let its = holds(ONE, GENERIC_WRITE, ALL);
    say!("  it's a text: {}, as a library {}", end(ONE), load());
    drop(its);
    fresh();
    let its = holds(ONE, GENERIC_WRITE, ALL);
    say!(
        "  the line names it, and it has no name: {}",
        end_of(&Asks {
            line: Some("one.exe"),
            ..PLAINLY
        })
    );
    for (folder, what) in [
        ("nowhere", "the folder to begin in isn't there"),
        ("two.exe", "the folder to begin in is a file"),
    ] {
        if folder == TWO {
            makes(TWO, Does::Ends(0x12))
        }
        let its = end_of(&Asks {
            name: Some(ONE),
            folder: Some(folder),
            ..PLAINLY
        });
        say!("  {what}: {its}")
    }
    drop(its);
    say!("two mistakes, and nobody has the file open");
    for (name, folder, what) in [
        (
            "nobody.exe",
            "nowhere",
            "neither the file nor the folder is there",
        ),
        (
            "nowhere\\nobody.exe",
            "nowhere",
            "the file's own folder isn't there either",
        ),
    ] {
        let its = end_of(&Asks {
            name: Some(name),
            folder: Some(folder),
            ..PLAINLY
        });
        say!("  {what}: {its}")
    }
    begins_new();
    writes(ONE, A_TEXT);
    let its = end_of(&Asks {
        name: Some(ONE),
        folder: Some("nowhere"),
        ..PLAINLY
    });
    say!("  it's a text, and the folder isn't there: {its}")
}

// ---- r: the file of a program that runs, or of a library that is loaded ----

/// What is going on with the file while somebody asks for it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Nobody,
    Runs,
    /// Its first thread hasn't taken a step.
    NotBegun,
    /// It has ended, and somebody still has its handle.
    Over,
    Loaded,
    /// Loaded and freed, and its program goes on.
    Freed,
}
const STATES: [State; 6] = [
    State::Nobody,
    State::Runs,
    State::NotBegun,
    State::Over,
    State::Loaded,
    State::Freed,
];
/// Whoever has it stays for as long as this is there.
enum Has {
    Nobody,
    Waits { _its: Waits },
    Not { _begun: Child },
}
/// The question is about `one.exe`.
unsafe fn is_in(state: State) -> Has {
    begins_new();
    match state {
        State::Loaded | State::Freed => makes(ONE, Does::Says(1)),
        State::Nobody | State::Runs | State::NotBegun | State::Over => copies(ONE),
    }
    match state {
        State::Nobody => Has::Nobody,
        State::Runs => Has::Waits {
            _its: Waits::starts(ONE, "one.exe w"),
        },
        State::Loaded => Has::Waits {
            _its: Waits::starts(ME, "me.exe W"),
        },
        State::Freed => Has::Waits {
            _its: Waits::starts(ME, "me.exe F"),
        },
        State::NotBegun => {
            let its = gets("a program that hasn't begun", || {
                starts(&Asks {
                    flags: CREATE_SUSPENDED,
                    ..by_name(ONE)
                })
            });
            Has::Not { _begun: its }
        }
        State::Over => {
            let its = Waits::starts(ONE, "one.exe w");
            SetEvent(its.two.go.0);
            needs("its end", its.child.ends() == End::With(WENT_ON));
            Has::Waits { _its: its }
        }
    }
}
/// How long each of the two files is, if it's there.
unsafe fn lengths() -> [Option<u64>; 2] {
    let length = |name| {
        let mut its: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
        let name = Wide::of(name);
        let is_there = GetFileAttributesExW(
            name.at(),
            GetFileExInfoStandard,
            (&raw mut its).cast::<c_void>(),
        );
        (is_there != 0).then(|| u64::from(its.nFileSizeHigh) << 32 | u64::from(its.nFileSizeLow))
    };
    [length(ONE), length(TWO)]
}
/// The errors, one for each state.
unsafe fn asks_all(what: &str, asks: unsafe fn() -> u32) {
    asks_all_after(what, || 0, asks)
}
/// Something comes before the question: 1000 more says that this already failed. Once it's done, nobody does it again.
///
/// An error is asked again only as long as both files are as they were. So a try that did half of it is the last one.
unsafe fn asks_all_after(what: &str, before: unsafe fn() -> u32, asks: unsafe fn() -> u32) {
    let mut said = [0; STATES.len()];
    for (said, state) in said.iter_mut().zip(STATES) {
        let has = is_in(state);
        let time = match state {
            // Nobody has said that the file is free at the same moment as its program ends or frees it.
            State::Nobody | State::Over | State::Freed => NOBODY_HAS_IT,
            State::Runs | State::NotBegun | State::Loaded => SOMEBODY_HAS_IT,
        };
        let once = |asks: unsafe fn() -> u32| {
            let were = lengths();
            let mut error = asks();
            if error != 0 {
                within(time, || {
                    if lengths() != were {
                        return true;
                    }
                    error = asks();
                    error == 0
                });
            }
            error
        };
        *said = match once(before) {
            0 => once(asks),
            error => 1000 + error,
        };
        drop(has)
    }
    let [nobody, runs, not_begun, over, loaded, freed] = said;
    say!("  {what}: {nobody}, {runs}, {not_begun}, {over}, {loaded}, {freed}")
}
unsafe fn tries(rights: u32, shares: u32) -> u32 {
    opens(ONE, rights, shares, OPEN_EXISTING, 0)
        .err()
        .unwrap_or(0)
}
unsafe fn renames(from: &str, to: &str) -> u32 {
    let (from, to) = (Wide::of(from), Wide::of(to));
    why(MoveFileExW(from.at(), to.at(), MOVEFILE_REPLACE_EXISTING))
}
unsafe fn deletes(name: &str) -> u32 {
    why(DeleteFileW(Wide::of(name).at()))
}
/// Whether nothing has this name any more.
unsafe fn goes(name: &str) -> bool {
    deletes(name) == 0 || GetFileAttributesW(Wide::of(name).at()) == INVALID_FILE_ATTRIBUTES
}
/// By a handle, with the flags of `FILE_DISPOSITION_INFO_EX`.
unsafe fn deletes_with(flags: u32) -> u32 {
    match opens(ONE, DELETE, ALL, OPEN_EXISTING, 0) {
        Ok(its) => why(SetFileInformationByHandle(
            its.0,
            FileDispositionInfoEx,
            (&raw const flags).cast::<c_void>(),
            4,
        )),
        Err(error) => error,
    }
}
unsafe fn second_name() -> u32 {
    let (from, to) = (Wide::of(ONE), Wide::of(TWO));
    why(CreateHardLinkW(to.at(), from.at(), null()))
}
unsafe fn running() {
    say!("each time the error if: nobody has started it, it runs, it hasn't begun, it has ended and somebody has its handle, it's loaded as a library, it was loaded and freed");
    asks_all("open it to read and share all", || tries(GENERIC_READ, ALL));
    asks_all("to read and share nothing", || tries(GENERIC_READ, 0));
    asks_all("to read and share no deleting", || {
        tries(GENERIC_READ, NO_DELETE)
    });
    asks_all("to read and share no writing", || {
        tries(GENERIC_READ, NO_WRITE)
    });
    asks_all("to run it and share nothing", || tries(FILE_EXECUTE, 0));
    asks_all("to write", || tries(GENERIC_WRITE, ALL));
    asks_all("to append", || tries(FILE_APPEND_DATA, ALL));
    asks_all("to change its marks", || tries(FILE_WRITE_ATTRIBUTES, ALL));
    asks_all("to delete it", || tries(DELETE, ALL));
    asks_all("so that it goes with the handle", || {
        let its = opens(ONE, DELETE, ALL, OPEN_EXISTING, FILE_FLAG_DELETE_ON_CLOSE);
        its.err().unwrap_or(0)
    });
    asks_all("make it new", || {
        opens(ONE, GENERIC_WRITE, ALL, CREATE_ALWAYS, 0)
            .err()
            .unwrap_or(0)
    });
    asks_all("cut it to nothing", || {
        match opens(ONE, GENERIC_WRITE, ALL, OPEN_EXISTING, 0) {
            Ok(its) => why(SetEndOfFile(its.0)),
            Err(error) => error,
        }
    });
    asks_all("DeleteFileW", || deletes(ONE));
    asks_all("delete it by a handle", || deletes_with(1));
    asks_all("and as POSIX does", || deletes_with(3));
    asks_all("give it another name", || renames(ONE, TWO));
    let another = || {
        makes(TWO, Does::Ends(0x12));
        0
    };
    asks_all_after("put another file in its place", another, || {
        renames(TWO, ONE)
    });
    asks_all("give it a second name", || second_name());
    asks_all_after(
        "and then delete the second one",
        || second_name(),
        || deletes(TWO),
    );
    asks_all_after("or the first one", || second_name(), || deletes(ONE));
    asks_all("start it once more", || {
        // As a library it is no program.
        starts(&Asks {
            name: Some(ONE),
            line: Some("one.exe q"),
            ..PLAINLY
        })
        .err()
        .unwrap_or(0)
    });
    begins_new();
    copies(ONE);
    let first = Waits::starts(ONE, "one.exe w");
    say!(
        "it runs and gets another name: {}",
        asks_again(SOMEBODY_HAS_IT, || renames(ONE, TWO))
    );
    makes(ONE, Does::Ends(0x12));
    say!("  a new file has its old name: {}", end(ONE));
    say!(
        "  the same by its new name: {}",
        end_of(&Asks {
            name: Some(TWO),
            line: Some("two.exe q"),
            ..PLAINLY
        })
    );
    SetEvent(first.two.go.0);
    say!("  the first one goes on: {}", first.child.ends())
}

// ---- b: what the call gives, and when libraries are looked for ----

/// Makes the files, starts `one.exe`, which hasn't begun when the call is back, changes something, and lets it go on. If that goes wrong, all of it begins anew for a while.
unsafe fn between(what: &str, puts: unsafe fn(), changes: unsafe fn()) {
    let (its, [handles, is_there]) = asks_again(SOMEBODY_HAS_IT, || {
        puts();
        match starts(&Asks {
            flags: CREATE_SUSPENDED,
            ..by_name(ONE)
        }) {
            Ok(child) => {
                let handles = !child.process.0.is_null() && !child.thread.0.is_null();
                let is_there = child.code() == STILL_THERE;
                changes();
                child.goes_on();
                (child.ends(), [handles, is_there])
            }
            Err(error) => (End::No(error), [false; 2]),
        }
    });
    match its {
        End::No(_) => say!("{what}: {its}"),
        _ => say!("{what}: both handles {handles}, it is there {is_there}; then {its}"),
    }
}
unsafe fn with_library(does: Option<Does>) {
    begins_new();
    makes(ONE, Does::Asks);
    if let Some(does) = does {
        makes(FOUND, does)
    }
}
unsafe fn no_library_any_more() {
    needs("no library", soon(|| goes(FOUND)))
}
unsafe fn when_back() {
    between(
        "a program without a library, not begun when the call is back",
        || {
            begins_new();
            makes(ONE, Does::Ends(0x11))
        },
        || {},
    );
    let with_one = || with_library(Some(Does::Says(0x21)));
    between("one with a library", with_one, || {});
    between("its library isn't there", || with_library(None), || {});
    between(
        "its library comes after the call",
        || with_library(None),
        || makes(FOUND, Does::Says(0x21)),
    );
    between("its library goes after the call", with_one, || {
        no_library_any_more()
    });
    between(
        "another library is in its place after the call",
        with_one,
        || {
            no_library_any_more();
            makes(FOUND, Does::Says(0x22))
        },
    );
    between(
        "its library hasn't got the function",
        || {
            begins_new();
            makes(ONE, Does::AsksForNothing);
            makes(FOUND, Does::Says(0x21))
        },
        || {},
    );
    between(
        "its library is a text",
        || {
            with_library(None);
            writes(FOUND, A_TEXT)
        },
        || {},
    );
    between(
        "its library is empty",
        || {
            with_library(None);
            writes(FOUND, b"")
        },
        || {},
    );
    between(
        "its library is for another CPU",
        || {
            with_library(None);
            made(
                FOUND,
                Made {
                    cpu: 0xaa64,
                    ..Made::new(Does::Says(0x21))
                },
            )
        },
        || {},
    );
    say!("what is in the four fields after a start that fails, if they were 5 before");
    for (bytes, what) in [(None, "no file"), (Some(A_TEXT), "a text")] {
        begins_new();
        if let Some(bytes) = bytes {
            writes(ONE, bytes)
        }
        let name = Wide::of(ONE);
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        let (error, [process, thread, its_id, threads_id]) = asks_again(SOMEBODY_HAS_IT, || {
            let five = null_mut::<c_void>().wrapping_byte_add(5);
            let mut its = PROCESS_INFORMATION {
                hProcess: five,
                hThread: five,
                dwProcessId: 5,
                dwThreadId: 5,
            };
            SetLastError(BEFORE);
            let (none, no_line) = (null(), null_mut());
            let started = CreateProcessW(
                name.at(),
                no_line,
                null(),
                null(),
                0,
                0,
                null(),
                none,
                &how,
                &mut its,
            );
            let error = GetLastError();
            needs("a start that fails", started == 0);
            let ids = [its.dwProcessId as usize, its.dwThreadId as usize];
            (
                error,
                [its.hProcess as usize, its.hThread as usize, ids[0], ids[1]],
            )
        });
        say!("  {what}: error {error}, {process} {thread} {its_id} {threads_id}")
    }
}

// ---- f and n: where something is looked for ----

/// The places, as they are seen from the folder in which the one that asks is then.
const PLACES: [(&str, &str); 5] = [
    ("the new program's own folder", "..\\child\\"),
    ("the folder of the one that starts it", "..\\caller\\"),
    ("the folder in which that one is", ""),
    ("the folder that it gives to the new program", "..\\given\\"),
    ("the PATH", "..\\path\\"),
];
/// Each place has a file with a number of its own.
fn number(place: usize) -> u32 {
    0x20 + place as u32
}
/// Who of them was found.
struct Found(End);
impl Display for Found {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        if let End::With(code) = self.0 {
            for (place, (name, _)) in PLACES.iter().enumerate() {
                if code == number(place) {
                    return write!(f, "the one in {name}");
                }
            }
        }
        write!(f, "{}", self.0)
    }
}
/// The one that asks goes into a folder below, where the questions are asked from, and comes back.
unsafe fn from_below(asks: unsafe fn()) {
    needs("the folder below", SetCurrentDirectoryW(w!("current")) != 0);
    asks();
    needs("the way back", SetCurrentDirectoryW(w!("..")) != 0)
}
/// Puts one into each of these places and asks, and takes the one away that was found, until nobody is found any more.
unsafe fn one_after_the_other(
    mut there: [bool; 5],
    name: &str,
    puts: unsafe fn(&str, u32),
    asks: unsafe fn() -> End,
) {
    let path = |place: usize| {
        let mut path = Line {
            bytes: [0; 320],
            len: 0,
        };
        let _ = write!(path, "{}{name}", PLACES[place].1);
        path
    };
    let text = |line: &Line| {
        core::str::from_utf8_unchecked(core::slice::from_raw_parts(line.bytes.as_ptr(), line.len))
    };
    for place in 0..PLACES.len() {
        if there[place] {
            puts(text(&path(place)), number(place))
        }
    }
    for _ in 0..=PLACES.len() {
        // If a stranger had one of them, the next one could be found instead, and that looks like a good answer.
        for place in 0..PLACES.len() {
            if there[place] {
                is_left_alone(text(&path(place)))
            }
        }
        let its = asks();
        say!("    {}", Found(its));
        let End::With(code) = its else { break };
        let place = (0..PLACES.len()).find(|place| there[*place] && code == number(*place));
        let Some(place) = place else { break };
        there[place] = false;
        needs("a place without it", soon(|| goes(text(&path(place)))))
    }
    for place in 0..PLACES.len() {
        if there[place] {
            needs("a place without it", soon(|| goes(text(&path(place)))))
        }
    }
}
unsafe fn each_place(name: &str, puts: unsafe fn(&str, u32), asks: unsafe fn() -> End) {
    for (place, (its, _)) in PLACES.iter().enumerate() {
        say!("  only in {its}");
        let mut there = [false; 5];
        there[place] = true;
        one_after_the_other(there, name, puts, asks)
    }
    say!("  in all five, and then without the one that was found");
    one_after_the_other([true; 5], name, puts, asks)
}
unsafe fn puts_library(path: &str, number: u32) {
    makes(path, Does::Says(number))
}
unsafe fn puts_program(path: &str, number: u32) {
    makes(path, Does::Ends(number))
}
unsafe fn folders() {
    begins_new();
    makes("child\\one.exe", Does::Asks);
    from_below(|| {
        say!("a program's library, and a folder to begin in is given");
        each_place(FOUND, puts_library, || {
            end_of(&Asks {
                name: Some("..\\child\\one.exe"),
                folder: Some("..\\given"),
                ..PLAINLY
            })
        });
        say!("and none is given");
        each_place(FOUND, puts_library, || end("..\\child\\one.exe"))
    });
}
unsafe fn names() {
    /// What is in the folder, and with which number it ends.
    type Files<'a> = &'a [(&'a str, u32)];
    const PLAIN: Files = &[("one.exe", 0x11)];
    const SPACED: Files = &[("a b.exe", 0x12)];
    const BOTH: Files = &[("a.exe", 0x13), ("a b.exe", 0x12)];
    const BARE: Files = &[("one", 0x14)];
    const BOTH_BARE: Files = &[("one", 0x14), ("one.exe", 0x11)];
    const POINT: Files = &[("one.b", 0x15)];
    const POINT_EXE: Files = &[("one.b.exe", 0x16)];
    const COM: Files = &[("one.com", 0x17)];
    say!("only a line, and no name");
    let mut before: Files = &[];
    for (files, line) in [
        (PLAIN, "one.exe"),
        (PLAIN, "one.exe x"),
        (PLAIN, "one.exe\tx"),
        (PLAIN, "\"one.exe\" x"),
        (PLAIN, "\"one.exe\"x"),
        (PLAIN, "\"one.exe"),
        (PLAIN, " one.exe"),
        (PLAIN, "one"),
        (PLAIN, "one x"),
        (PLAIN, "\"one\" x"),
        (PLAIN, "ONE"),
        (PLAIN, "one."),
        (PLAIN, "one. x"),
        (PLAIN, ".\\one"),
        (PLAIN, ".\\one.exe"),
        (PLAIN, "./one.exe x"),
        (PLAIN, ""),
        (PLAIN, " "),
        (PLAIN, "\""),
        (PLAIN, "\"\""),
        (PLAIN, "\"\" one.exe"),
        (PLAIN, "nobody.exe"),
        (PLAIN, "nowhere\\one.exe"),
        (PLAIN, "child"),
        (PLAIN, ".\\child"),
        (SPACED, "a b.exe"),
        (SPACED, "a b.exe x"),
        (SPACED, "a b"),
        (SPACED, "a b x"),
        (SPACED, ".\\a b.exe x"),
        (SPACED, "\"a b.exe\" x"),
        (SPACED, "\"a b\" x"),
        (SPACED, "a"),
        (BOTH, "a b.exe"),
        (BOTH, "a b.exe x"),
        (BOTH, "\"a b.exe\" x"),
        (BOTH, "\"a b.exe x\""),
        (BARE, "one"),
        (BARE, ".\\one"),
        (BARE, "one."),
        (BARE, ".\\one."),
        (BOTH_BARE, "one"),
        (BOTH_BARE, ".\\one"),
        (BOTH_BARE, "one."),
        (BOTH_BARE, ".\\one."),
        (POINT, "one.b"),
        (POINT_EXE, "one.b"),
        (POINT_EXE, ".\\one.b"),
        (COM, "one.com"),
        (COM, "one"),
    ] {
        if before.as_ptr() != files.as_ptr() || before.len() != files.len() {
            begins_new();
            for (name, number) in files {
                makes(name, Does::Ends(*number))
            }
            match files {
                [(one, a)] => say!("  there is `{one}`, which ends with {a:#x}"),
                [(one, a), (two, b), ..] => {
                    say!("  there are `{one}`, which ends with {a:#x}, and `{two}` with {b:#x}")
                }
                [] => {}
            }
            before = files
        }
        let (its, same_line) = asks_again(SOMEBODY_HAS_IT, || {
            // Or the other one could be taken for it.
            for (name, _) in files {
                is_left_alone(name)
            }
            match starts(&Asks {
                line: Some(line),
                ..PLAINLY
            }) {
                Ok(child) => (child.ends(), child.same_line),
                Err(error) => (End::No(error), true),
            }
        });
        match its {
            End::No(_) => say!("    [{line}]: {its}"),
            _ => say!("    [{line}]: {its}, the line is as it was {same_line}"),
        }
    }
    begins_new();
    makes(ONE, Does::Ends(0x11));
    say!(
        "a name and another line: {}",
        end_of(&Asks {
            name: Some(ONE),
            line: Some("nobody.exe x"),
            ..PLAINLY
        })
    );
    say!(
        "no name and no line, asked by a copy that ends with the error: {}",
        end_of(&Asks {
            name: Some(ME),
            line: Some("me.exe N"),
            ..PLAINLY
        })
    );
    begins_new();
    from_below(|| {
        say!("a line that says `found.exe`, and a folder to begin in is given");
        each_place("found.exe", puts_program, || {
            end_of(&Asks {
                line: Some("found.exe x"),
                folder: Some("..\\given"),
                ..PLAINLY
            })
        });
        say!("a line that says `found`");
        each_place("found.exe", puts_program, || {
            end_of(&Asks {
                line: Some("found x"),
                ..PLAINLY
            })
        });
        say!("a line that says `.\\found.exe`");
        each_place("found.exe", puts_program, || {
            end_of(&Asks {
                line: Some(".\\found.exe x"),
                folder: Some("..\\given"),
                ..PLAINLY
            })
        });
        say!("a name `found.exe`, and no line");
        each_place("found.exe", puts_program, || {
            end_of(&Asks {
                name: Some("found.exe"),
                folder: Some("..\\given"),
                ..PLAINLY
            })
        });
        let ask = || {
            end_of(&Asks {
                line: Some("found.exe x"),
                ..PLAINLY
            })
        };
        say!("`found.exe` is there in the PATH, and in the folder in which the one that starts it is there is");
        makes("..\\path\\found.exe", Does::Ends(0x11));
        say!("  nothing: {}", ask());
        needs(
            "a folder",
            soon(|| CreateDirectoryW(w!("found.exe"), null()) != 0),
        );
        say!("  a folder of that name: {}", ask());
        needs("no folder", soon(|| RemoveDirectoryW(w!("found.exe")) != 0));
        writes("found.exe", A_TEXT);
        say!("  a text of that name: {}", ask())
    });
}
/// Without a name and without a line. Nobody knows whether Windows looks at them first.
unsafe fn without_both() -> ! {
    ExitProcess(match starts(&PLAINLY) {
        Ok(_) => 0xffff,
        Err(error) => error,
    })
}

// ---- h: what the heads say ----

/// Windows chooses many places at random. Once in a while that is the very place that a file wants, or something else lies there. So no answer here may be that of one start. It starts a program or loads a
/// library until this is the answer, and if it never is in so many times, that isn't luck any more.
///
/// **Each time the files are new ones.** Whoever starts the same file again shares its memory with the last one, so Windows may still know the place that it has chosen for it. Then all of them would be one choice.
const SO_OFTEN: u32 = 20;
///
/// An error is the answer only if there was never anything else, and then the last one is asked again for a while, as everywhere.
unsafe fn until(wants: u32, puts: impl Fn(), asks: impl Fn() -> End) -> End {
    let mut saw = None;
    for _ in 1..SO_OFTEN {
        puts();
        let its = asks();
        if its == End::With(wants) {
            return its;
        }
        if its.is_good() {
            saw = Some(its)
        }
    }
    puts();
    let last = asks_again(SOMEBODY_HAS_IT, asks);
    if last.is_good() {
        return last;
    }
    saw.unwrap_or(last)
}
/// What has become of a program that looks where it is, and with what the one question was answered that somebody had.
struct Lies(End, &'static str);
impl Display for Lies {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            End::With(AT_ITS_PLACE | MOVED) => f.write_str(self.1),
            its => write!(f, "{its}"),
        }
    }
}
unsafe fn until_new(wants: u32, its: Made) -> End {
    let puts = || {
        begins_new();
        made(ONE, its)
    };
    until(wants, puts, || end_once(&by_name(ONE)))
}
/// It may be moved. So the question is whether it ever is.
unsafe fn is_moved(its: Made) -> Lies {
    match until_new(MOVED, its) {
        its @ End::With(MOVED) => Lies(its, "it is moved"),
        its => Lies(its, "it never is"),
    }
}
/// It can't or may not be moved. So the question is whether it ever lies where it wants to.
unsafe fn is_there(its: Made) -> Lies {
    match until_new(AT_ITS_PLACE, its) {
        its @ End::With(AT_ITS_PLACE) => Lies(its, "it lies where it wants to"),
        its => Lies(its, "it never lies where it wants to"),
    }
}

unsafe fn heads() {
    const LOOKS: Made = Made::new(Does::Looks);
    const FIXED: Made = Made {
        can_move: false,
        may_be_moved: false,
        ..LOOKS
    };
    say!("where a program lies. If it may be moved, a new file is started until one is, and else until one lies where it wants to: {SO_OFTEN} times at most");
    say!("  one that may be moved: {}", is_moved(LOOKS));
    say!(
        "  one that can be moved, and nobody says that it may: {}",
        is_there(Made {
            may_be_moved: false,
            ..LOOKS
        })
    );
    say!("  one that can't be moved: {}", is_there(FIXED));
    say!(
        "  one that can't be moved, and it says that it may: {}",
        is_there(Made {
            may_be_moved: true,
            ..FIXED
        })
    );
    for (place, its) in [
        (0x7ffe_0000, "where the page with the clock is"),
        (0x40_0000, "at 0x400000"),
        (0x1_0000, "at 0x10000"),
        (0, "at 0"),
        (PLACE + 0x1000, "at a place that is no multiple of 64 KiB"),
        (0x7fff_ffff_0000, "at the end of a program's half"),
        (0x8000_0000_0000, "behind a program's half"),
        (0xffff_8000_0000_0000, "in the kernel's half"),
    ] {
        say!("  it wants to lie {its}");
        say!(
            "    it can't be moved: {}",
            is_there(Made { place, ..FIXED })
        );
        say!("    it may be: {}", is_moved(Made { place, ..LOOKS }))
    }
    say!("a library by its place, as an error, asked in the same way");
    const SAYS: Made = Made::new(Does::Says(1));
    const SAYS_FIXED: Made = Made {
        can_move: false,
        may_be_moved: false,
        ..SAYS
    };
    say!(
        "  it can't be moved, and the place is free: {}",
        Load(until(
            LOADED,
            || {
                begins_new();
                made(ONE, SAYS_FIXED)
            },
            || load_once(false)
        ))
    );
    say!(
        "  two of them want the same place: {}",
        second_of_two(SAYS_FIXED, SAYS_FIXED)
    );
    say!(
        "  the second of two can be moved: {}",
        second_of_two(SAYS_FIXED, SAYS)
    );
    const ENDS: Made = Made::new(Does::Ends(0x11));
    let asks = |what: &str, its: Made| {
        begins_new();
        made(ONE, its);
        say!("  {what}: {}", end(ONE))
    };
    say!("a program for which subsystem");
    for (subsystem, its) in [
        (CONSOLE, "3, a console"),
        (2, "2, windows"),
        (1, "1, none is needed"),
        (0, "0, nobody knows which"),
        (5, "5, OS/2"),
        (7, "7, POSIX"),
        (9, "9, Windows CE"),
        (10, "10, EFI"),
        (14, "14, Xbox"),
        (16, "16, to start the machine"),
        (99, "99, which nobody has"),
    ] {
        asks(its, Made { subsystem, ..ENDS })
    }
    say!("and which version of it");
    for (version, its) in [
        ((6, 0), "6.0"),
        ((0, 0), "0.0"),
        ((3, 10), "3.10"),
        ((4, 0), "4.0"),
        ((5, 2), "5.2"),
        ((10, 0), "10.0"),
        ((10, 1), "10.1"),
        ((99, 0), "99.0"),
    ] {
        asks(its, Made { version, ..ENDS })
    }
    say!("a file for which CPU, as a program and as a library");
    for (cpu, its) in [
        (X86_64, "x86-64"),
        (0x14c, "x86"),
        (0xaa64, "arm64"),
        (0x1c4, "arm"),
        (0xa641, "arm64 beside x86-64"),
        (0, "0, any"),
    ] {
        begins_new();
        made(ONE, Made { cpu, ..ENDS });
        let program = end(ONE);
        begins_new();
        made(ONE, Made { cpu, ..SAYS });
        say!("  {its}: {program}, as a library {}", load())
    }
    begins_new();
    let room = &mut *(&raw mut ROOM);
    make_narrow(room);
    writes(ONE, room);
    say!(
        "  a whole file of 32 bits for x86: {}, as a library {}",
        end(ONE),
        load()
    )
}

/// What the second library says if the first one is there. The first one is there but for luck.
unsafe fn second_of_two(first: Made, second: Made) -> Load {
    let asks = || {
        begins_new();
        made(ONE, first);
        made("two.dll", second);
        Load(asks_again(SOMEBODY_HAS_IT, || load_once(true)))
    };
    let mut its = asks();
    for _ in 1..SO_OFTEN {
        if its.0 != End::With(ONLY_LUCK) {
            break;
        }
        its = asks()
    }
    its
}

// ---- p: a part that all processes share ----

/// Both are there before the first one takes a step. Each counts once and ends with how many were before it, and the first one has ended before the second one begins.
///
/// If one of them fails, both begin anew with new files, because the other one may have counted.
unsafe fn pair(what: &str, names: [&str; 2], puts: impl Fn() -> Option<Waits>) {
    let (one, two) = asks_again(SOMEBODY_HAS_IT, || {
        let _has_it = puts();
        let begins = |name| {
            starts(&Asks {
                flags: CREATE_SUSPENDED,
                ..by_name(name)
            })
        };
        let (first, second) = (begins(names[0]), begins(names[1]));
        let goes_on = |its: &Result<Child, u32>| match its {
            Ok(child) => {
                child.goes_on();
                child.ends()
            }
            Err(error) => End::No(*error),
        };
        (goes_on(&first), goes_on(&second))
    });
    say!("  {what}: {one}, {two}")
}
unsafe fn shared() {
    say!("two that run at the same time and count in their file's memory. 0x50 says that nobody has counted before, and 0x51 that one has");
    const OWN: Made = Made::new(Does::Counts);
    const SHARED: Made = Made {
        is_shared: true,
        ..OWN
    };
    let only = |its| {
        begins_new();
        made(ONE, its);
        None
    };
    pair("each has its own part", [ONE, ONE], || only(OWN));
    pair("the part is shared", [ONE, ONE], || only(SHARED));
    pair("it's shared, and they are two files", [ONE, TWO], || {
        only(SHARED);
        made(TWO, SHARED);
        None
    });
    pair(
        "it's shared, and they are two names of one file",
        [ONE, TWO],
        || {
            only(SHARED);
            needs("a second name", soon(|| second_name() == 0));
            None
        },
    );
    for (is_shared, what) in [
        (false, "a library's own part"),
        (true, "a library's shared part"),
    ] {
        pair(what, [ONE, ONE], || {
            begins_new();
            makes(ONE, Does::Asks);
            made(
                FOUND,
                Made {
                    is_shared,
                    ..Made::new(Does::SaysCount)
                },
            );
            // A library comes only once its program takes a step, so somebody else has it meanwhile.
            Some(Waits::starts(ME, "me.exe D"))
        })
    }
}

const PARTS: [(u8, unsafe fn()); 7] = [
    (b's', sharing),
    (b'r', running),
    (b'b', when_back),
    (b'f', folders),
    (b'n', names),
    (b'h', heads),
    (b'p', shared),
];

/// Starts a copy for each part, with the folder around it, and takes all away at the end. This one asks nothing itself.
unsafe fn asks_for_all(only: Option<u8>) -> ! {
    let until = GetTickCount64() + ALL_TOGETHER;
    let above = &mut *(&raw mut ABOVE);
    above.len = GetTempPathW(400, above.units.as_mut_ptr()) as usize;
    needs(
        "the folder for temporary files",
        above.len > 0 && above.len < 400,
    );
    let ours = &mut *(&raw mut OURS);
    ours.adds(above.said());
    let _ = write!(ours, "carrick-other_files-{}", GetCurrentProcessId());
    // If there is one, it's somebody else's and stays as it is.
    needs("a folder", CreateDirectoryW(ours.at(), null()) != 0);
    IS_THERE.store(1, SeqCst);
    needs("the way into it", SetCurrentDirectoryW(ours.at()) != 0);
    let is_good = asks_in(ours, only, until);
    let goes = cleans();
    say!("the folder goes: {goes}");
    ExitProcess(if is_good && goes { 0 } else { NO_RECORDING })
}
/// Whether each part has come to its end. Whoever is still there then is ended with the job.
unsafe fn asks_in(ours: &Wide, only: Option<u8>, until: u64) -> bool {
    for folder in FOLDERS {
        if CreateDirectoryW(Wide::of(folder).at(), null()) == 0 {
            say!("a folder in it is missing: error {}", GetLastError());
            return false;
        }
    }
    let mut path = Wide::EMPTY;
    path.adds(ours.said());
    let _ = path.write_str("\\path");
    SetEnvironmentVariableW(w!("PATH"), path.at());
    copies(ME);
    let job = CreateJobObjectW(null(), null());
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let limited = SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        (&raw const limits).cast(),
        size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    );
    if job.is_null() || limited == 0 {
        say!("a job is missing: error {}", GetLastError());
        return false;
    }
    let job = File(job);
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    if SetHandleInformation(out, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
        say!("an output for others is missing: error {}", GetLastError());
        return false;
    }
    let mut is_good = true;
    for (letter, _) in PARTS {
        if only.is_some_and(|its| its != letter) {
            continue;
        }
        let mut line = *b"me.exe ?";
        line[7] = letter;
        let line = core::str::from_utf8(&line).unwrap_or("");
        let its = starts(&Asks {
            name: Some(ME),
            line: Some(line),
            flags: CREATE_SUSPENDED,
            two: Some((
                GetStdHandle(STD_INPUT_HANDLE),
                GetStdHandle(STD_ERROR_HANDLE),
            )),
            ..PLAINLY
        });
        let end = match its {
            Ok(its) if AssignProcessToJobObject(job.0, its.process.0) != 0 => {
                ResumeThread(its.thread.0);
                let left = until.saturating_sub(GetTickCount64());
                match WaitForSingleObject(its.process.0, left as u32) {
                    0 => End::With(its.code()),
                    _ => End::Never,
                }
            }
            Ok(_) => End::No(GetLastError()),
            Err(error) => End::No(error),
        };
        if end != End::With(0) {
            say!("the part `{}` can't be asked: {end}", char::from(letter));
            is_good = false
        }
    }
    TerminateJobObject(job.0, 1);
    is_good
}

/// The letter behind the program's name, if there is only one.
unsafe fn told() -> Option<u8> {
    let line = GetCommandLineW();
    let len = (0..).take_while(|at| *line.add(*at) != 0).count();
    (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8)
}
/// Whether this is the copy, by its own file's name.
unsafe fn is_a_copy() -> bool {
    let mut path = Wide::EMPTY;
    path.len = GetModuleFileNameW(null_mut(), path.units.as_mut_ptr(), 599) as usize;
    let said = path.said();
    ["\\caller\\me.exe", "\\one.exe", "\\two.exe"]
        .into_iter()
        .any(|name| {
            let behind = said.len().saturating_sub(name.len());
            name.encode_utf16().eq(said[behind..].iter().copied())
        })
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // A program that can't be started is an answer, and nobody is there to close a window. Those that it starts have this too.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let letter = told();
        if !is_a_copy() {
            asks_for_all(letter)
        }
        match letter {
            Some(b'L') => loads(false),
            Some(b'B') => loads(true),
            Some(b'w') => waits(Keeps::Nothing),
            Some(b'W') => waits(Keeps::Library(w!(".\\one.exe"))),
            Some(b'D') => waits(Keeps::Library(w!(".\\found.dll"))),
            Some(b'F') => waits(Keeps::NoLonger(w!(".\\one.exe"))),
            Some(b'N') => without_both(),
            _ => {}
        }
        for (its, part) in PARTS {
            if letter == Some(its) {
                part();
                begins_new()
            }
        }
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

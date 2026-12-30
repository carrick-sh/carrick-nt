//! Clean-room x86_64 Windows console fixture asking about small functions that Node's own tests need: which of two texts comes first, how long the machine
//! has run, what time it is, and in which folder a new program begins.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs them: `node.exe` v26.15.1, for libuv, SQLite, OpenSSL and the writer of its reports, and the test programs of Go's own packages, which open
//! files beside the folder in which they were started.
//!
//! No line has a clock's number, a name of the machine or a path of it. Of a time it says only whether it fits another clock, and no answer needs a quiet
//! machine. For the last question it makes a folder below the one for temporary files, starts itself in it, and takes the folder away again.
//! `start_rules` has asked about most names of a folder already.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::cmp::Ordering;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, SetLastError, FILETIME, GENERIC_READ,
    GENERIC_WRITE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SYSTEMTIME,
};
use windows_sys::Win32::Globalization::CompareStringOrdinal;
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, RemoveDirectoryW, WriteFile,
    CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    GetCommandLineW, GetCurrentDirectoryW, SetCurrentDirectoryW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTime, GetSystemTimeAsFileTime, GetTickCount64,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetExitCodeProcess, Sleep, WaitForSingleObject,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, GetTimeZoneInformation, TIME_ZONE_INFORMATION,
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
impl Line {
    const NONE: Line = Line {
        bytes: [0; 256],
        len: 0,
    };
    unsafe fn goes(&mut self) {
        let _ = self.write_str("\r\n");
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
        let mut line = Line::NONE;
        let _ = write!(line, $($text)*);
        line.goes();
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// What a call gives back, and the last error behind it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}

/// Its answers are 1, 2 and 3 for less, equal and greater, and 0 if it says no.
#[inline(never)]
unsafe fn asks(question: &str, one: (*const u16, i32), other: (*const u16, i32)) {
    let (as_it_is, error) = after!(CompareStringOrdinal(one.0, one.1, other.0, other.1, 0));
    let (any_size, second) = after!(CompareStringOrdinal(one.0, one.1, other.0, other.1, 1));
    say!(
        "{}: {} error {}, whatever the size of its letters: {} error {}",
        question,
        as_it_is,
        error,
        any_size,
        second
    );
}
#[inline(never)]
unsafe fn texts() {
    let whole = |its| (its, -1);
    for (question, one, other) in [
        ("abc and abc", w!("abc"), w!("abc")),
        ("abc and abd", w!("abc"), w!("abd")),
        ("abd and abc", w!("abd"), w!("abc")),
        ("abc and ABC", w!("abc"), w!("ABC")),
        ("ABC and abc", w!("ABC"), w!("abc")),
        ("ab and abc", w!("ab"), w!("abc")),
        ("abc and ab", w!("abc"), w!("ab")),
        ("nothing and nothing", w!(""), w!("")),
        ("nothing and a", w!(""), w!("a")),
        ("a and nothing", w!("a"), w!("")),
        ("a and B", w!("a"), w!("B")),
        // It stands between the large letters and the small ones, so this says which of them count.
        ("_ and a", w!("_"), w!("a")),
        ("_ and A", w!("_"), w!("A")),
        ("a-b and ab", w!("a-b"), w!("ab")),
        ("a10 and a2", w!("a10"), w!("a2")),
    ] {
        asks(question, whole(one), whole(other))
    }
    // Both have a zero in the middle and one at the end.
    let (one, other) = (w!("ab\0c"), w!("ab\0D"));
    for (question, len, second) in [
        ("two letters of each", 2, 2),
        ("all of each, with a zero inside", 4, 4),
        ("up to the zero", -1, -1),
        ("three with the zero, and up to the zero", 3, -1),
        ("up to the zero, and three with the zero", -1, 3),
        ("two, and up to the zero", 2, -1),
        ("none of each", 0, 0),
        ("none, and two", 0, 2),
        ("two, and none", 2, 0),
        ("none, and up to the zero", 0, -1),
        ("-2 and two", -2, 2),
        ("two and -2", 2, -2),
        ("-2 and -2", -2, -2),
        ("the lowest number and two", i32::MIN, 2),
        ("two and the lowest number", 2, i32::MIN),
    ] {
        asks(question, (one, len), (other, second))
    }
    for yes in [2, -1, i32::MIN] {
        let (its, error) = after!(CompareStringOrdinal(w!("a"), -1, w!("A"), -1, yes));
        say!("a and A, and the word is {}: {} error {}", yes, its, error);
    }
}
/// Which letters are one, if their size doesn't count.
#[inline(never)]
unsafe fn letters() {
    for (one, other) in [
        (0xe4, 0xc4),
        (0x3c3, 0x3a3),
        (0x3c2, 0x3a3),
        (0x3c3, 0x3c2),
        (0x131, 0x49),
        (0x131, 0x69),
        (0x130, 0x69),
        (0x17f, 0x53),
        (0x17f, 0x73),
        (0xdf, 0x1e9e),
        (0x212a, 0x4b),
        (0x212a, 0x6b),
        (0x212b, 0xe5),
        (0x2126, 0x3c9),
        (0xb5, 0x39c),
        (0xb5, 0x3bc),
        (0xff, 0x178),
        (0x1c4, 0x1c5),
        (0x1c5, 0x1c6),
        (0x1c4, 0x1c6),
        (0x1fb3, 0x1fbc),
        (0x2170, 0x2160),
        (0x24d0, 0x24b6),
        (0xff41, 0xff21),
        (0x10d0, 0x1c90),
        (0xab70, 0x13a0),
    ] {
        let its = |unit: &u16| (unit as *const u16, 1);
        let mut question = Line::NONE;
        let _ = write!(question, "{one:04x} and {other:04x}");
        let question = core::str::from_utf8(&question.bytes[..question.len]).unwrap_or("");
        asks(question, its(&one), its(&other))
    }
    let two = |its: &[u16; 2]| (its.as_ptr(), 2);
    let (small, large) = ([0xd801, 0xdc28], [0xd801, 0xdc00]);
    asks(
        "a small letter of two units and its large one",
        two(&small),
        two(&large),
    );
    // By their numbers the first letter is the lower one, and by their units the second.
    asks("ff21 and a letter of two units", (&0xff21, 1), two(&large));
    asks("half a letter and all of it", (&0xd801, 1), two(&large));
    asks("00df and ss", (&0xdf, 1), (w!("ss"), 2));
    asks(
        "00e9 and e with an accent behind it",
        (&0xe9, 1),
        two(&[0x65, 0x301]),
    );
}

/// The large form of a letter, if that is one unit too and leads back to this letter. Everything else is only itself. So our own library has it for names of
/// files, with Rust's table of letters. It stands here so that the next question needs few lines.
fn large(unit: u16) -> u16 {
    let only = |mut all: core::char::ToUppercase| all.next().filter(|_| all.next().is_none());
    let letter = char::from_u32(unit.into());
    let large = letter.and_then(|its| only(its.to_uppercase()));
    let leads_back = |its: &char| {
        let mut all = its.to_lowercase();
        all.next().filter(|_| all.next().is_none()) == letter
    };
    let large = large.filter(leads_back);
    large
        .and_then(|its| u16::try_from(u32::from(its)).ok())
        .unwrap_or(unit)
}
unsafe fn units(one: u16, other: u16) -> i32 {
    CompareStringOrdinal(&one, 1, &other, 1, 1)
}
static mut LOOKED_AT: [bool; 0x1_0000] = [false; 0x1_0000];
/// All units of UTF-16, one by one. A letter that is as the rule says is equal to its large form, and stands to its neighbour as the two large forms do. If
/// one doesn't, it's looked for among all others, and the line says which are the same for Windows.
#[inline(never)]
unsafe fn all_letters() {
    let looked_at = (&raw mut LOOKED_AT).cast::<bool>();
    let mark = |unit: u16| *looked_at.add(unit.into()) = true;
    for unit in 0..=u16::MAX {
        if units(unit, large(unit)) != 2 {
            mark(unit);
            mark(large(unit));
        }
        let Some(next) = unit.checked_add(1) else {
            break;
        };
        let rule = match large(unit).cmp(&large(next)) {
            Ordering::Less => 1,
            Ordering::Equal => 2,
            Ordering::Greater => 3,
        };
        if units(unit, next) != rule {
            mark(unit);
            mark(next);
        }
    }
    say!("letters that aren't as our rule says, and their neighbours");
    // Those that are the same as no other come in a row.
    let mut alone: Option<(u16, u16)> = None;
    let row = |its: Option<(u16, u16)>| match its {
        Some((from, to)) => say!("  {:04x} to {:04x}: each is only itself", from, to),
        None => {}
    };
    for unit in 0..=u16::MAX {
        if !*looked_at.add(unit.into()) {
            continue;
        }
        let mut line = Line::NONE;
        let _ = write!(line, "  {unit:04x}: the same as");
        let bare = line.len;
        for other in 0..=u16::MAX {
            if other != unit && units(unit, other) == 2 {
                let _ = write!(line, " {other:04x}");
            }
        }
        if line.len == bare {
            alone = match alone {
                Some((from, to)) if to.checked_add(1) == Some(unit) => Some((from, unit)),
                before => {
                    row(before);
                    Some((unit, unit))
                }
            };
            continue;
        }
        row(alone.take());
        line.goes();
    }
    row(alone);
    say!("  that's all of them");
}

unsafe fn counter() -> i64 {
    let mut its = 0;
    QueryPerformanceCounter(&mut its);
    its
}
/// How long the machine has run. Each bound is so wide that a thread or a clock may stand still for half a second.
#[inline(never)]
unsafe fn ticks() {
    let mut frequency = 0;
    QueryPerformanceFrequency(&mut frequency);
    let milliseconds = |its: i64| its * 1000 / frequency;
    let mut last = GetTickCount64();
    let mut goes_back = false;
    for _ in 0..100_000 {
        let now = GetTickCount64();
        goes_back |= now < last;
        last = now;
    }
    say!("the count of milliseconds ever goes back: {}", goes_back);
    let outer = counter();
    let (from, error) = after!(GetTickCount64());
    let inner = counter();
    Sleep(1000);
    let inner = milliseconds(counter() - inner);
    let to = GetTickCount64();
    let outer = milliseconds(counter() - outer);
    let went = (to - from) as i64;
    say!("  its error: {}", error);
    say!("  the wait took at least 900: {}", inner >= 900);
    say!(
        "  it went on by as much, or nearly: {}",
        went >= inner - 500
    );
    say!("  and by no more: {}", went <= outer + 500);
    say!(
        "  ten thousand times as much would be no more: {}",
        10_000 * went <= outer + 500
    );
}

/// In milliseconds since the first day of 1601. This is our own arithmetic, so it can be wrong too: the first lines say whether it is.
fn count_of(its: &SYSTEMTIME) -> i64 {
    let (year, month) = (i64::from(its.wYear), i64::from(its.wMonth));
    // A year that begins in March has its odd day at the end.
    let (year, month) = if month < 3 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let days = year * 365 + year / 4 - year / 100 + year / 400;
    let days = days + (month * 153 + 2) / 5 + i64::from(its.wDay) - 1;
    // From the 1st of March in the year 0 to the 1st of January 1601.
    let hours = (days - 584_694) * 24 + i64::from(its.wHour);
    let seconds = (hours * 60 + i64::from(its.wMinute)) * 60 + i64::from(its.wSecond);
    seconds * 1000 + i64::from(its.wMilliseconds)
}
unsafe fn now() -> i64 {
    let mut its: FILETIME = zeroed();
    GetSystemTimeAsFileTime(&mut its);
    (i64::from(its.dwHighDateTime) << 32 | i64::from(its.dwLowDateTime)) / 10_000
}
/// How Windows writes such a count.
unsafe fn written(count: i64) -> SYSTEMTIME {
    let its = count * 10_000;
    let from = FILETIME {
        dwLowDateTime: its as u32,
        dwHighDateTime: (its >> 32) as u32,
    };
    let mut to: SYSTEMTIME = zeroed();
    FileTimeToSystemTime(&from, &mut to);
    to
}
/// `late` is how many milliseconds this clock is behind the one that is said to be between the two others.
#[inline(never)]
unsafe fn fits(question: &str, its: &SYSTEMTIME, late: i64, (from, to): (i64, i64)) {
    const HOUR: i64 = 3_600_000;
    let count = count_of(its) + late;
    let lies = |count| from <= count && count <= to;
    say!("{}: it lies between the others: {}", question, lies(count));
    say!(
        "  an hour less does: {}, an hour more does: {}",
        lies(count - HOUR),
        lies(count + HOUR)
    );
    let same = written(count_of(its));
    say!(
        "  as Windows writes that moment: year {} month {} day {} day of the week {}",
        same.wYear == its.wYear,
        same.wMonth == its.wMonth,
        same.wDay == its.wDay,
        same.wDayOfWeek == its.wDayOfWeek
    );
    say!(
        "  hour {} minute {} second {} millisecond {}",
        same.wHour == its.wHour,
        same.wMinute == its.wMinute,
        same.wSecond == its.wSecond,
        same.wMilliseconds == its.wMilliseconds
    );
}
#[inline(never)]
unsafe fn times() {
    // The first day of 1601, one of 1970, a 29th of February and the last moment of a long year.
    for count in [
        0,
        11_644_473_600_000,
        12_596_301_296_789,
        12_622_780_799_999,
    ] {
        let its = written(count);
        say!(
            "{:04}-{:02}-{:02}, day {} of the week: my own count is the same {}",
            its.wYear,
            its.wMonth,
            its.wDay,
            its.wDayOfWeek,
            count_of(&its) == count
        );
    }
    // So that a field that nobody writes is seen.
    let nothing = SYSTEMTIME {
        wYear: 7777,
        wMonth: 7777,
        wDayOfWeek: 7777,
        wDay: 7777,
        wHour: 7777,
        wMinute: 7777,
        wSecond: 7777,
        wMilliseconds: 7777,
    };
    let mut its = nothing;
    let from = now();
    let ((), error) = after!(GetSystemTime(&mut its));
    let to = now();
    fits("the system's time", &its, 0, (from, to));
    say!("  its error: {}", error);
    let mut zone: TIME_ZONE_INFORMATION = zeroed();
    let which = GetTimeZoneInformation(&mut zone);
    // "UTC = local time + bias", and a zone has another bias in summer.
    let more = if which == 2 {
        zone.DaylightBias
    } else {
        zone.StandardBias
    };
    let late = i64::from(zone.Bias + more) * 60_000;
    let mut its = nothing;
    let from = now();
    let ((), error) = after!(GetLocalTime(&mut its));
    let to = now();
    fits("the local time, by its zone", &its, late, (from, to));
    say!("  its error: {}", error);
}

const FOLDER: &[u8] = b"carrick_node_small";
/// A path of at most so many units, and a 0.
struct Path([u16; 400], usize);
impl Path {
    const NONE: Path = Path([0; 400], 0);
    fn add(mut self, more: &[u8]) -> Path {
        for byte in more {
            self.0[self.1] = u16::from(*byte);
            self.1 += 1;
        }
        self
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
    unsafe fn folder() -> Path {
        let mut its = Path::NONE;
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its.add(FOLDER)
    }
}
/// Only what comes behind the folder, or the drive's own folder. Any other path is the machine's, and stays unsaid.
struct Behind<'a>(&'a [u16]);
impl core::fmt::Display for Behind<'_> {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let is =
            |its: &[u16], text: &[u8]| its.iter().copied().eq(text.iter().map(|b| u16::from(*b)));
        let mut places = self.0.windows(FOLDER.len());
        let rest = match places.position(|its| is(its, FOLDER)) {
            Some(at) => &self.0[at + FOLDER.len()..],
            None if is(self.0, b"C:\\") => self.0,
            None => return to.write_str("another folder"),
        };
        to.write_char('[')?;
        for unit in rest {
            to.write_char(match unit {
                0x20..=0x7e => *unit as u8 as char,
                _ => '.',
            })?
        }
        to.write_char(']')
    }
}
/// It says where it is, and which file it finds by a name alone.
unsafe fn here(who: &str) {
    let mut its = Path::NONE;
    its.1 = GetCurrentDirectoryW(400, its.0.as_mut_ptr()) as usize;
    let needs = GetCurrentDirectoryW(0, null_mut()) as usize;
    let file = CreateFileW(
        w!("here.txt"),
        GENERIC_READ,
        FILE_SHARE_READ,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    let found = file != INVALID_HANDLE_VALUE;
    if found {
        CloseHandle(file);
    }
    say!(
        "  {} in {}, it needs a unit more {}, here.txt is there {}",
        who,
        Behind(&its.0[..its.1]),
        needs == its.1 + 1,
        found
    );
}
/// Starts this program once more. The last letter of its line says what it does.
#[inline(never)]
unsafe fn starts(question: &str, does: u8, folder: *const u16) {
    say!("{}", question);
    let mut mine = Path::NONE;
    GetModuleFileNameW(null_mut(), mine.0.as_mut_ptr(), 400);
    let mut line = Path::NONE.add(b"node_small ").add(&[does]);
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
    let mut child: PROCESS_INFORMATION = zeroed();
    let (started, error) = after!(CreateProcessW(
        mine.at(),
        line.0.as_mut_ptr(),
        null(),
        null(),
        1,
        0,
        null(),
        folder,
        &how,
        &mut child,
    ));
    if started == 0 {
        return say!("  it doesn't start, error {}", error);
    }
    let mut code = BEFORE;
    // Only if something is wrong. Each wait here ends much sooner.
    WaitForSingleObject(child.hProcess, 20_000);
    GetExitCodeProcess(child.hProcess, &mut code);
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    say!("  it ends with {}", code);
}
const SAYS: u8 = b's';
const MOVES: u8 = b'm';
const STARTS: u8 = b'n';
#[inline(never)]
unsafe fn folders() {
    let folder = Path::folder();
    // On Windows it makes all of this. Somewhere else it can be there already.
    CreateDirectoryW(folder.at(), null());
    if SetCurrentDirectoryW(folder.at()) == 0 {
        ExitProcess(2)
    }
    CreateDirectoryW(w!("folder"), null());
    CreateDirectoryW(w!("folder\\inner"), null());
    for name in [w!("here.txt"), w!("folder\\inner\\here.txt")] {
        let file = CreateFileW(name, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
        if file != INVALID_HANDLE_VALUE {
            CloseHandle(file);
        }
    }
    here("I am");
    let whole = Path::folder().add(b"\\folder\\inner");
    starts("a whole path", SAYS, whole.at());
    for (question, name) in [
        ("a name alone", w!("folder")),
        ("two names", w!("folder\\inner")),
        (
            "two names, and a backslash at the end",
            w!("folder\\inner\\"),
        ),
        ("two backslashes at the end", w!("folder\\inner\\\\")),
        ("a point", w!(".")),
        ("a point and a name", w!(".\\folder")),
        ("there and back", w!("folder\\..")),
        ("a point behind the name", w!("folder.")),
        ("a space behind the name", w!("folder ")),
        ("the drive's own folder", w!("C:\\")),
        ("without the drive", w!("\\")),
        ("the drive alone", w!("C:")),
        ("the drive and a name", w!("C:folder")),
        ("a name that isn't there, and a backslash", w!("nowhere\\")),
        ("in a folder that isn't there", w!("nowhere\\inner")),
        ("a file, and a backslash", w!("here.txt\\")),
        ("behind a file", w!("here.txt\\inner")),
        ("a name that can't be", w!("a?b")),
        ("a space alone", w!(" ")),
        ("the device that has nothing", w!("NUL")),
    ] {
        starts(question, SAYS, name)
    }
    here("after all that I am");
    starts("it goes elsewhere", MOVES, w!("folder"));
    here("after that I am");
    starts(
        "it starts another one, and names no folder",
        STARTS,
        w!("folder\\inner"),
    );
    for name in [w!("here.txt"), w!("folder\\inner\\here.txt")] {
        DeleteFileW(name);
    }
    RemoveDirectoryW(w!("folder\\inner"));
    RemoveDirectoryW(w!("folder"));
    SetCurrentDirectoryW(w!("C:\\"));
    RemoveDirectoryW(folder.at());
}
/// What this program does if it has started itself.
unsafe fn does(word: u8) -> ! {
    here("it begins");
    match word {
        MOVES => {
            SetCurrentDirectoryW(w!("inner"));
            here("it goes on")
        }
        STARTS => starts("  the next one", SAYS, null()),
        _ => {}
    }
    ExitProcess(5)
}
/// A page might say 87 for these, and nobody knows. If Windows reads there instead, the program ends here, and all other answers are there already.
#[inline(never)]
unsafe fn nulls() {
    let a = w!("a");
    for (question, one, other) in [
        ("null up to its zero, and a", (null(), -1), (a, -1)),
        ("a, and null up to its zero", (a, -1), (null(), -1)),
        ("null twice, up to its zero", (null(), -1), (null(), -1)),
        ("none of null, and a", (null(), 0), (a, -1)),
        ("a, and none of null", (a, -1), (null(), 0)),
        ("none of null, twice", (null(), 0), (null(), 0)),
        ("one of null, and a", (null(), 1), (a, 1)),
        ("a, and one of null", (a, 1), (null(), 1)),
    ] {
        asks(question, one, other)
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        if len > 2 && *line.add(len - 2) == u16::from(b' ') {
            does(*line.add(len - 1) as u8)
        }
        // Whoever is started writes there too.
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        SetHandleInformation(output, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        texts();
        letters();
        all_letters();
        ticks();
        times();
        folders();
        nulls();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

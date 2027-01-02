//! Clean-room x86_64 Windows console fixture asking about two small functions: what time it is somewhere else (`SystemTimeToTzSpecificLocalTime`), and the
//! name that Windows has for a group of users (`AllocateAndInitializeSid`).
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs them: `node.exe` v26.15.1, for the times that SQLite shows and for a pipe that all users may open.
//!
//! The machine's own zone counts for the questions without one, so the first line says which it is. All other zones are the program's own: one without a summer,
//! one north and one south of the equator, one whose summer begins on a date and not on a weekday, and some that can't be. Each is asked right before and
//! at each edge, where an hour is missing or comes twice.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::slice::from_raw_parts;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, SYSTEMTIME};
use windows_sys::Win32::Security::{
    AllocateAndInitializeSid, FreeSid, PSID, SID_IDENTIFIER_AUTHORITY,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;
use windows_sys::Win32::System::Time::{
    GetTimeZoneInformation, SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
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

/// A day, and hour, minute, second and millisecond.
type When = ([u16; 3], [u16; 4]);
/// The day of the week is a wrong one on purpose: does anybody look?
fn time((day, clock): When) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: day[0],
        wMonth: day[1],
        wDayOfWeek: 9,
        wDay: day[2],
        wHour: clock[0],
        wMinute: clock[1],
        wSecond: clock[2],
        wMilliseconds: clock[3],
    }
}
struct Shown(SYSTEMTIME);
impl core::fmt::Display for Shown {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let its = &self.0;
        write!(f, "{}-{}-{}", its.wYear, its.wMonth, its.wDay)?;
        write!(f, " {}:{}:{}", its.wHour, its.wMinute, its.wSecond)?;
        write!(f, ".{} weekday {}", its.wMilliseconds, its.wDayOfWeek)
    }
}
/// What is there before the call, so that it shows if nothing is written.
const NEVER: When = ([7777, 77, 77], [77, 77, 77, 777]);

#[inline(never)]
unsafe fn there(zone: *const TIME_ZONE_INFORMATION, when: When) {
    let (utc, mut local) = (time(when), time(NEVER));
    let (said, error) = after!(SystemTimeToTzSpecificLocalTime(zone, &utc, &mut local));
    say!(
        "  {}: {} error {}: {}",
        Shown(utc),
        said,
        error,
        Shown(local)
    );
}
/// When summer begins or ends each year: a month, a day of the week, which of them in the month (5 is the last one), and an hour. Or a date, with a year.
#[derive(Clone, Copy)]
struct Edge {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    clock: [u16; 4],
}
impl Edge {
    const NONE: Edge = edge(0, 0, 0, 0);
    fn is(self) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: self.year,
            wDayOfWeek: self.weekday,
            ..time(([0, self.month, self.day], self.clock))
        }
    }
}
const fn edge(month: u16, weekday: u16, day: u16, hour: u16) -> Edge {
    Edge {
        year: 0,
        month,
        weekday,
        day,
        clock: [hour, 0, 0, 0],
    }
}
/// Minutes to add for UTC: always, out of summer, and in it. Then when summer begins, and when it ends.
unsafe fn zone(bias: [i32; 3], begins: Edge, ends: Edge) -> TIME_ZONE_INFORMATION {
    let mut its: TIME_ZONE_INFORMATION = zeroed();
    [its.Bias, its.StandardBias, its.DaylightBias] = bias;
    (its.DaylightDate, its.StandardDate) = (begins.is(), ends.is());
    its
}
const LAST: u16 = 59;
const LAST_OF_ALL: u16 = 999;
/// Right before an hour, and as it begins.
unsafe fn around(zone: &TIME_ZONE_INFORMATION, day: [u16; 3], hour: u16) {
    there(zone, (day, [hour - 1, LAST, LAST, LAST_OF_ALL]));
    there(zone, (day, [hour, 0, 0, 0]));
}
#[inline(never)]
unsafe fn zones() {
    let mut own: TIME_ZONE_INFORMATION = zeroed();
    let kind = GetTimeZoneInformation(&mut own);
    say!(
        "the machine's zone: {} {} {} {}, summer begins in month {}",
        kind,
        own.Bias,
        own.StandardBias,
        own.DaylightBias,
        own.DaylightDate.wMonth
    );
    const WINTER: When = ([2026, 1, 15], [12, 34, 56, 789]);
    const SUMMER: When = ([2026, 7, 15], [12, 34, 56, 789]);
    say!("no zone is named:");
    there(null(), WINTER);
    there(null(), SUMMER);
    there(null(), ([2024, 2, 29], [0, 0, 0, 0]));

    say!("five and a half hours ahead, no summer:");
    let east = zone([-330, 0, 0], Edge::NONE, Edge::NONE);
    there(&east, WINTER);
    there(&east, ([2026, 12, 31], [18, 29, 59, 999]));
    there(&east, ([2026, 12, 31], [18, 30, 0, 0]));
    there(&east, ([2024, 2, 28], [18, 30, 0, 0]));
    there(&east, ([2100, 2, 28], [18, 30, 0, 0]));
    say!("no summer, and the other two numbers say 10 and 20:");
    let odd = zone([60, 10, 20], Edge::NONE, Edge::NONE);
    there(&odd, WINTER);
    there(&odd, SUMMER);

    say!(
        "an hour ahead, summer from the last Sunday in March at 2 to the last one in October at 3:"
    );
    let north = zone([-60, 0, -60], edge(3, 0, 5, 2), edge(10, 0, 5, 3));
    there(&north, WINTER);
    there(&north, SUMMER);
    around(&north, [2026, 3, 29], 1);
    around(&north, [2026, 10, 25], 1);
    around(&north, [2026, 10, 25], 2);
    // Its last Sunday is the last day of the month.
    around(&north, [2024, 3, 31], 1);
    there(&north, ([2026, 12, 31], [23, 30, 0, 0]));

    say!("five hours behind, summer from the second Sunday in March at 2 to the first one in November at 2:");
    let west = zone([300, 0, -60], edge(3, 0, 2, 2), edge(11, 0, 1, 2));
    there(&west, WINTER);
    there(&west, SUMMER);
    around(&west, [2026, 3, 8], 7);
    around(&west, [2026, 11, 1], 6);
    around(&west, [2026, 11, 1], 7);
    there(&west, ([2026, 1, 1], [4, 59, 59, 999]));

    say!("ten hours ahead, summer from the first Sunday in October at 2 to the first one in April at 3:");
    let south = zone([-600, 0, -60], edge(10, 0, 1, 2), edge(4, 0, 1, 3));
    there(&south, WINTER);
    there(&south, SUMMER);
    around(&south, [2026, 10, 3], 16);
    around(&south, [2026, 4, 4], 15);
    around(&south, [2026, 4, 4], 16);
    // In UTC it's still last year, and the year has begun there.
    there(&south, ([2026, 12, 31], [23, 30, 0, 0]));

    say!("summer from the last Friday in March at 23:59:59.999, to the third Thursday in October at 0:");
    let mut late = edge(3, 5, 5, 23);
    late.clock = [23, 59, 59, 999];
    let days = zone([0, 0, -60], late, edge(10, 4, 3, 0));
    there(&days, ([2026, 3, 27], [23, 59, 59, 998]));
    there(&days, ([2026, 3, 27], [23, 59, 59, 999]));
    around(&days, [2026, 10, 14], 23);
    there(&days, ([2026, 10, 15], [0, 0, 0, 0]));

    say!("summer on two dates of 2026:");
    let on = |month, day| Edge {
        year: 2026,
        ..edge(month, 0, day, 2)
    };
    let dates = zone([0, 0, -60], on(3, 10), on(10, 10));
    for year in [2025, 2026, 2027] {
        there(&dates, ([year, 7, 1], [12, 0, 0, 0]));
    }
    around(&dates, [2026, 3, 10], 2);
    around(&dates, [2026, 10, 10], 1);

    say!("summer begins, and never ends:");
    let half = zone([0, 0, -60], edge(3, 0, 5, 2), Edge::NONE);
    there(&half, WINTER);
    there(&half, SUMMER);
    say!("summer ends, and never begins:");
    let half = zone([0, 0, -60], Edge::NONE, edge(10, 0, 5, 3));
    there(&half, WINTER);
    there(&half, SUMMER);
    for (what, begins) in [
        ("month 13", edge(13, 0, 1, 2)),
        ("the sixth Sunday", edge(3, 0, 6, 2)),
        ("no Sunday", edge(3, 0, 0, 2)),
        ("weekday 7", edge(3, 7, 1, 2)),
        ("hour 24", edge(3, 0, 1, 24)),
    ] {
        say!("summer begins at {}:", what);
        let wrong = zone([0, 0, -60], begins, edge(10, 0, 5, 3));
        there(&wrong, WINTER);
        there(&wrong, SUMMER);
    }
    for bias in [1440, -1440, 1441, 100_000, i32::MIN] {
        say!("{} minutes to add:", bias);
        there(&zone([bias, 0, 0], Edge::NONE, Edge::NONE), WINTER);
    }

    say!("times that can't be, without a zone and then five and a half hours ahead:");
    for when in [
        ([2026, 2, 29], [0, 0, 0, 0]),
        ([2026, 0, 1], [0, 0, 0, 0]),
        ([2026, 13, 1], [0, 0, 0, 0]),
        ([2026, 1, 0], [0, 0, 0, 0]),
        ([2026, 1, 1], [24, 0, 0, 0]),
        ([2026, 1, 1], [0, 60, 0, 0]),
        ([2026, 1, 1], [0, 0, 60, 0]),
        ([2026, 1, 1], [0, 0, 0, 1000]),
        ([1600, 12, 31], [12, 0, 0, 0]),
        ([1601, 1, 1], [0, 0, 0, 0]),
        ([30827, 12, 31], [23, 59, 59, 999]),
        ([30828, 1, 1], [0, 0, 0, 0]),
    ] {
        there(null(), when);
        there(&east, when);
    }
    say!("before the first day there is:");
    there(&west, ([1601, 1, 1], [0, 0, 0, 0]));

    say!("one record for both:");
    let mut both = time(WINTER);
    let at: *mut SYSTEMTIME = &mut both;
    let (said, error) = after!(SystemTimeToTzSpecificLocalTime(&east, at, at));
    say!("  {} error {}: {}", said, error, Shown(both));
}

struct Bytes<'a>(&'a [u8]);
impl core::fmt::Display for Bytes<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?
        }
        Ok(())
    }
}
/// All numbers are given each time, also those that don't count.
#[inline(never)]
unsafe fn named(authority: [u8; 6], count: u8, its: [u32; 8]) {
    let authority = SID_IDENTIFIER_AUTHORITY { Value: authority };
    let before = 0x777usize as PSID;
    let mut sid = before;
    let [a, b, c, d, e, f, g, h] = its;
    let (said, error) = after!(AllocateAndInitializeSid(
        &authority, count, a, b, c, d, e, f, g, h, &mut sid
    ));
    if said == 0 || sid.is_null() || sid == before {
        say!(
            "{} numbers: {} error {}, and it's what it was: {}",
            count,
            said,
            error,
            sid == before
        );
        return;
    }
    // Its head has 8 bytes: a version, how many numbers there are, and who gave it. Each number has 4.
    let first = from_raw_parts(sid.cast::<u8>(), 8);
    let len = 8 + 4 * usize::from(first[1]);
    say!(
        "{} numbers: {} error {}: {}",
        count,
        said,
        error,
        Bytes(from_raw_parts(sid.cast(), len))
    );
    let (gone, error) = after!(FreeSid(sid));
    say!("  given back: null {} error {}", gone.is_null(), error);
}
#[inline(never)]
unsafe fn sids() {
    const NUMBERS: [u32; 8] = [1, 2, 0x0102_0304, 4, 5, 6, 7, u32::MAX];
    for count in [0, 1, 2, 3, 7, 8, 9, 255] {
        named([1, 2, 3, 4, 5, 6], count, NUMBERS)
    }
    say!("everybody, as Node asks for it:");
    named([0, 0, 0, 0, 0, 1], 1, [0; 8]);
    say!("the administrators:");
    named([0, 0, 0, 0, 0, 5], 2, [32, 544, 0, 0, 0, 0, 0, 0]);
    let authority = SID_IDENTIFIER_AUTHORITY {
        Value: [0, 0, 0, 0, 0, 1],
    };
    let mut two: [PSID; 2] = [null_mut(); 2];
    for its in &mut two {
        AllocateAndInitializeSid(&authority, 1, 0, 0, 0, 0, 0, 0, 0, 0, its);
    }
    say!("the same twice is one: {}", two[0] == two[1]);
    for its in two {
        FreeSid(its);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        zones();
        sids();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

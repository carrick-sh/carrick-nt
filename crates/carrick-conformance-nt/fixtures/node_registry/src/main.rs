//! Clean-room x86_64 Windows console fixture asking small things that Node's own tests need: a key of the registry that isn't there (`RegOpenKeyExA`),
//! a date as a count of time (`SystemTimeToFileTime`), how long a thread has had a CPU (`GetThreadTimes`, `QueryThreadCycleTime`), and how urgent a
//! program is (`GetPriorityClass`, `SetPriorityClass`).
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1:
//! - `RegOpenKeyExA`: c-ares, to learn how names of machines are completed (`deps/cares/src/lib/ares_sysconfig_win.c`).
//! - `SystemTimeToFileTime`: OpenSSL's `deps/openssl/openssl/crypto/time.c`, and V8's `deps/v8/src/base/platform/platform-win32.cc`.
//! - `GetThreadTimes`: libuv's `uv_getrusage_thread` (`deps/uv/src/win/util.c`), and V8 as above.
//! - `QueryThreadCycleTime`: V8's `deps/v8/src/base/platform/time.cc`.
//! - `GetPriorityClass` and `SetPriorityClass`: libuv's `uv_os_getpriority` and `uv_os_setpriority` (`deps/uv/src/win/util.c`).
//!
//! **It opens keys only to read, reads no value and changes none.** Only one key that it asks for is there on every Windows: `SOFTWARE`. All others have
//! names that nobody gives a key, or no name at all. It never prints a name or a value of the machine's, and doesn't say whether a key is there that c-ares wants.
//! It changes only how urgent it is itself. For a class above that of others it does nothing but ask what it is now, and goes back at once.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w, PCSTR, PCWSTR};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, FILETIME, HANDLE, SYSTEMTIME,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExA, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_CONFIG,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_QUERY_VALUE, KEY_READ,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, GetCurrentProcessId, GetCurrentThread,
    GetPriorityClass, GetThreadTimes, OpenProcess, SetPriorityClass, Sleep, WaitForSingleObject,
    ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, INFINITE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, REALTIME_PRIORITY_CLASS,
};
use windows_sys::Win32::System::Time::SystemTimeToFileTime;
use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;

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
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Nobody has given this program a handle with this number.
const NOBODYS: usize = 0x7ff4;

/// What a place has before a call writes there. No key has this number.
const AS_BEFORE: usize = 5;
/// What became of a question for a key. One that is there is closed again, and nothing in it was read.
unsafe fn key(question: &str, letters: &str, under: HKEY, its: HKEY, (answer, error): (u32, u32)) {
    say!(
        "{question}{letters}: {answer} error {error}, the place is as before {}, null {}, its parent {}",
        its as usize == AS_BEFORE,
        its.is_null(),
        its == under
    );
    if answer == 0 && its != under {
        let (answer, error) = after!(RegCloseKey(its));
        say!("  closed: {answer} error {error}")
    }
}
unsafe fn short(question: &str, under: HKEY, name: PCSTR, options: u32, rights: u32) {
    let mut its = AS_BEFORE as HKEY;
    let answers = after!(RegOpenKeyExA(under, name, options, rights, &mut its));
    key(question, ", A", under, its, answers)
}
unsafe fn wide(question: &str, under: HKEY, name: PCWSTR, options: u32, rights: u32) {
    let mut its = AS_BEFORE as HKEY;
    let answers = after!(RegOpenKeyExW(under, name, options, rights, &mut its));
    key(question, ", W", under, its, answers)
}
/// The same question to both functions.
unsafe fn both(question: &str, under: HKEY, (one, other): (PCSTR, PCWSTR)) {
    short(question, under, one, 0, KEY_READ);
    wide(question, under, other, 0, KEY_READ);
}
macro_rules! name {
    ($text:literal) => {
        (s!($text), w!($text))
    };
}

/// Names of only one letter each, with a zero behind them.
struct Long {
    short: [u8; 302],
    wide: [u16; 302],
}
impl Long {
    #[inline(never)]
    fn of(units: usize) -> Long {
        let mut its = Long {
            short: [0; 302],
            wide: [0; 302],
        };
        for nth in 0..units.min(301) {
            its.short[nth] = b'n';
            its.wide[nth] = u16::from(b'n')
        }
        its
    }
    fn name(&self) -> (PCSTR, PCWSTR) {
        (self.short.as_ptr(), self.wide.as_ptr())
    }
}
#[inline(never)]
unsafe fn long_names() {
    for (question, units) in [
        ("a name with 255 letters", 255),
        ("a name with 256 letters", 256),
        ("a name with 300 letters", 300),
    ] {
        both(question, HKEY_LOCAL_MACHINE, Long::of(units).name())
    }
}
#[inline(never)]
unsafe fn keys() {
    let software = name!("SOFTWARE");
    let nobodys = name!("SOFTWARE\\Nobody\\Has\\This");
    both(
        "the key that every Windows has",
        HKEY_LOCAL_MACHINE,
        software,
    );
    both("  in small letters", HKEY_LOCAL_MACHINE, name!("software"));
    for (question, under) in [
        ("a key that nobody has, of the machine", HKEY_LOCAL_MACHINE),
        ("a key that nobody has, of the user", HKEY_CURRENT_USER),
        ("a key that nobody has, of the classes", HKEY_CLASSES_ROOT),
        ("a key that nobody has, of all users", HKEY_USERS),
        (
            "a key that nobody has, of the hardware now",
            HKEY_CURRENT_CONFIG,
        ),
    ] {
        both(question, under, nobodys)
    }
    let machine = HKEY_LOCAL_MACHINE;
    both(
        "one right below the machine",
        machine,
        name!("Nobody Has This"),
    );
    both("a backslash before it", machine, name!("\\Nobody Has This"));
    both("a backslash behind it", machine, name!("Nobody Has This\\"));
    both(
        "two backslashes in it",
        machine,
        name!("SOFTWARE\\\\Nobody Has This"),
    );
    for (question, rights) in [
        ("  only to look at values", KEY_QUERY_VALUE),
        ("  with no right at all", 0),
    ] {
        short(question, machine, nobodys.0, 0, rights);
        wide(question, machine, nobodys.1, 0, rights)
    }
    short(
        "  with an option of 0x10000",
        machine,
        nobodys.0,
        0x1_0000,
        KEY_READ,
    );
    wide(
        "  with an option of 0x10000",
        machine,
        nobodys.1,
        0x1_0000,
        KEY_READ,
    );
    long_names();

    // `Nöbody`: in one byte as Windows' own letters have it in many countries, in two as UTF-8 has it, and in UTF-16.
    let one_byte = b"SOFTWARE\\N\xf6body\0";
    let utf_8 = b"SOFTWARE\\N\xc3\xb6body\0";
    let beyond = |its: &[u8]| its.as_ptr();
    short(
        "a letter beyond ASCII in one byte",
        machine,
        beyond(one_byte),
        0,
        KEY_READ,
    );
    short(
        "a letter beyond ASCII in UTF-8",
        machine,
        beyond(utf_8),
        0,
        KEY_READ,
    );
    wide(
        "a letter beyond ASCII",
        machine,
        w!("SOFTWARE\\N\u{f6}body"),
        0,
        KEY_READ,
    );
    let half = [u16::from(b'N'), 0xd801, 0];
    wide("half a letter", machine, half.as_ptr(), 0, KEY_READ);

    for (question, under) in [
        ("null as the parent", 0),
        ("a parent that nobody has", NOBODYS),
        ("the parent -1", usize::MAX),
        ("a parent far behind the machine's", 0x8000_0010),
        (
            "a parent far behind the machine's, with a sign",
            0xffff_ffff_8000_0010,
        ),
    ] {
        both(question, under as HKEY, nobodys);
        both("  and no key's name", under as HKEY, name!(""));
    }
    // winreg.h makes these numbers with a sign.
    both(
        "the machine without a sign",
        0x8000_0002usize as HKEY,
        nobodys,
    );
    both(
        "the machine with a sign",
        0xffff_ffff_8000_0002usize as HKEY,
        nobodys,
    );
    both("an empty name", machine, name!(""));
    both("null as the name", machine, (null(), null()));
}

fn count(its: FILETIME) -> u64 {
    u64::from(its.dwHighDateTime) << 32 | u64::from(its.dwLowDateTime)
}
fn time(its: u64) -> FILETIME {
    FILETIME {
        dwLowDateTime: its as u32,
        dwHighDateTime: (its >> 32) as u32,
    }
}
/// Year, month, day of the week, day, hour, minute, second, millisecond.
#[inline(never)]
unsafe fn date(question: &str, its: [u16; 8]) {
    let [year, month, week, day, hour, minute, second, milli] = its;
    let its = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDayOfWeek: week,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        wSecond: second,
        wMilliseconds: milli,
    };
    let mut to = time(AS_BEFORE as u64);
    let (answer, error) = after!(SystemTimeToFileTime(&its, &mut to));
    say!("{question}: {answer} error {error}, {}", count(to));
}
#[inline(never)]
unsafe fn dates() {
    for (question, its) in [
        ("1601-01-01", [1601, 1, 1, 1, 0, 0, 0, 0]),
        ("  a millisecond later", [1601, 1, 1, 1, 0, 0, 0, 1]),
        ("1970-01-01", [1970, 1, 4, 1, 0, 0, 0, 0]),
        ("2000-02-29", [2000, 2, 2, 29, 12, 34, 56, 789]),
        (
            "  with another day of the week",
            [2000, 2, 5, 29, 12, 34, 56, 789],
        ),
        (
            "  with day 7 of the week",
            [2000, 2, 7, 29, 12, 34, 56, 789],
        ),
        (
            "  with the highest day of the week",
            [2000, 2, u16::MAX, 29, 12, 34, 56, 789],
        ),
        (
            "2026-12-31, its last millisecond",
            [2026, 12, 4, 31, 23, 59, 59, 999],
        ),
        ("1900-02-28", [1900, 2, 3, 28, 0, 0, 0, 0]),
        ("1900-02-29", [1900, 2, 4, 29, 0, 0, 0, 0]),
        ("2001-02-29", [2001, 2, 4, 29, 0, 0, 0, 0]),
        ("2000-02-30", [2000, 2, 3, 30, 0, 0, 0, 0]),
        ("2000-04-31", [2000, 4, 1, 31, 0, 0, 0, 0]),
        ("the month 0", [2000, 0, 1, 1, 0, 0, 0, 0]),
        ("the month 13", [2000, 13, 1, 1, 0, 0, 0, 0]),
        ("the day 0", [2000, 1, 1, 0, 0, 0, 0, 0]),
        ("the day 32", [2000, 1, 1, 32, 0, 0, 0, 0]),
        ("the hour 24", [2000, 1, 6, 1, 24, 0, 0, 0]),
        ("the minute 60", [2000, 1, 6, 1, 0, 60, 0, 0]),
        ("the second 60", [2000, 1, 6, 1, 0, 0, 60, 0]),
        ("the millisecond 1000", [2000, 1, 6, 1, 0, 0, 0, 1000]),
        ("the year 0", [0, 1, 1, 1, 0, 0, 0, 0]),
        ("the last day of 1600", [1600, 12, 0, 31, 23, 59, 59, 999]),
        ("the last day of 30827", [30827, 12, 5, 31, 23, 59, 59, 999]),
        (
            "the year 30828, its first day",
            [30828, 1, 6, 1, 0, 0, 0, 0],
        ),
        (
            "the year 30828, one more month",
            [30828, 9, 4, 14, 2, 48, 5, 477],
        ),
        ("  a millisecond later", [30828, 9, 4, 14, 2, 48, 5, 478]),
        ("the highest year", [u16::MAX, 1, 0, 1, 0, 0, 0, 0]),
    ] {
        date(question, its)
    }
}

#[derive(Clone, Copy)]
struct Times {
    begun: u64,
    ended: u64,
    kernel: u64,
    user: u64,
}
impl Times {
    /// Answer, last error, and what the places have.
    unsafe fn of(thread: HANDLE) -> (i32, u32, Times) {
        let none = time(AS_BEFORE as u64);
        let mut its = [none; 4];
        let [begun, ended, kernel, user] = &mut its;
        let (answer, error) = after!(GetThreadTimes(thread, begun, ended, kernel, user));
        let [begun, ended, kernel, user] = its.map(count);
        let its = Times {
            begun,
            ended,
            kernel,
            user,
        };
        (answer, error, its)
    }
    fn on_a_cpu(self) -> u64 {
        self.kernel + self.user
    }
}
unsafe fn cycles(thread: HANDLE) -> (i32, u32, u64) {
    let mut its = AS_BEFORE as u64;
    let (answer, error) = after!(QueryThreadCycleTime(thread, &mut its));
    (answer, error, its)
}
unsafe fn now() -> u64 {
    let mut its = time(0);
    GetSystemTimeAsFileTime(&mut its);
    count(its)
}
const SECOND: u64 = 10_000_000;
/// Whether a moment that has been isn't later than now. The clock that a program reads may be a tick behind the one that a thread's times come from, so a tenth of
/// a second more is as good.
unsafe fn has_been(moment: u64) -> bool {
    moment <= now() + SECOND / 10
}
const HOUR: u64 = 3600 * SECOND;
unsafe extern "system" fn ends_at_once(_: *mut c_void) -> u32 {
    7
}
#[inline(never)]
unsafe fn threads() {
    let own = GetCurrentThread();
    let (answer, error, first) = Times::of(own);
    let here = now();
    say!("the own thread's times: {answer} error {error}");
    say!(
        "  it has begun, give or take a tenth of a second: {}, an hour later would do: {}, and an hour ago: {}",
        has_been(first.begun),
        has_been(first.begun + HOUR),
        first.begun + HOUR <= here
    );
    say!(
        "  the place for its end is as before {}, zero {}",
        first.ended == AS_BEFORE as u64,
        first.ended == 0
    );
    let (answer, error, cycles_first) = cycles(own);
    say!(
        "the own thread's cycles: {answer} error {error}, some {}",
        cycles_first > 0
    );

    // It works until both have grown. If one never does, ten seconds by the clock are enough.
    let (mut its, mut its_cycles, mut goes_back) = (first, cycles_first, false);
    let both_grow = loop {
        let (_, _, next) = Times::of(own);
        let (_, _, next_cycles) = cycles(own);
        goes_back |= next.on_a_cpu() < its.on_a_cpu() || next_cycles < its_cycles;
        (its, its_cycles) = (next, next_cycles);
        let (more, more_cycles) = (its.on_a_cpu() > first.on_a_cpu(), its_cycles > cycles_first);
        if more && more_cycles {
            break true;
        }
        if now().saturating_sub(here) > 10 * SECOND {
            say!("  it has worked for ten seconds: times {more}, cycles {more_cycles}");
            break false;
        }
    };
    let worked = now().saturating_sub(here);
    say!("after work: both have grown {both_grow}, one ever goes back {goes_back}");
    say!("  it began when it did: {}", its.begun == first.begun);
    // A tick of Windows' clock may count for whoever has the CPU just then.
    say!(
        "  no more than the clock, and a tenth of a second: {}",
        its.on_a_cpu() - first.on_a_cpu() <= worked + SECOND / 10
    );
    Sleep(500);
    let (_, _, slept) = Times::of(own);
    say!(
        "after half a second of sleep: less than a quarter more {}",
        slept.on_a_cpu() - its.on_a_cpu() < SECOND / 4
    );

    let ended = CreateThread(null(), 0, Some(ends_at_once), null(), 0, null_mut());
    WaitForSingleObject(ended, INFINITE);
    let (answer, error, its) = Times::of(ended);
    say!("a thread that has ended: {answer} error {error}");
    say!(
        "  it began after this one: {}, and ended after that: {}",
        its.begun >= first.begun,
        its.ended >= its.begun
    );
    say!(
        "  its end has been, give or take a tenth of a second: {}, an hour later would do: {}",
        has_been(its.ended),
        has_been(its.ended + HOUR)
    );
    let (answer, error, first) = cycles(ended);
    let (_, _, again) = cycles(ended);
    say!(
        "  its cycles: {answer} error {error}, some {}, the same again {}",
        first > 0,
        first == again
    );
    CloseHandle(ended);

    for (question, thread) in [
        ("null as the thread", null_mut()),
        ("a thread that nobody has", NOBODYS as HANDLE),
        ("this process as the thread", GetCurrentProcess()),
    ] {
        let (answer, error, its) = Times::of(thread);
        let all = [its.begun, its.ended, its.kernel, its.user];
        let as_before = all.iter().all(|its| *its == AS_BEFORE as u64);
        say!("{question}: {answer} error {error}, the places are as before {as_before}");
        let (answer, error, its) = cycles(thread);
        let as_before = its == AS_BEFORE as u64;
        say!("  its cycles: {answer} error {error}, the place is as before {as_before}");
    }
}

/// `NORMAL_PRIORITY_CLASS` and `BELOW_NORMAL_PRIORITY_CLASS`.
const NORMAL: u32 = 0x20;
const BELOW: u32 = 0x4000;
unsafe fn is(question: &str, of: HANDLE) -> u32 {
    let (answer, error) = after!(GetPriorityClass(of));
    say!("{question}: {answer:#x} error {error}");
    answer
}
unsafe fn becomes(question: &str, of: HANDLE, class: u32) {
    let (answer, error) = after!(SetPriorityClass(of, class));
    say!("{question}: {answer} error {error}");
}
/// It has this class only for as long as it takes to ask for it: nothing is written, and nothing else is done, before it's as others again.
unsafe fn for_a_moment(question: &str, own: HANDLE, class: u32) {
    let (answer, error) = after!(SetPriorityClass(own, class));
    let (its, its_error) = after!(GetPriorityClass(own));
    let (back, back_error) = after!(SetPriorityClass(own, NORMAL));
    let then = GetPriorityClass(own);
    say!("{question}, {class:#x}: {answer} error {error}");
    say!("  then it is: {its:#x} error {its_error}");
    say!("  as others again: {back} error {back_error}, and it is {then:#x}");
}
#[inline(never)]
unsafe fn urgent() {
    let own = GetCurrentProcess();
    let began = is("how urgent it is", own);
    becomes("less than others", own, BELOW);
    is("  then it is", own);
    becomes("  the same again", own, BELOW);
    for (question, class) in [
        ("no class", 0),
        ("the class 1", 1),
        ("the class 0x10", 0x10),
        ("two classes at once", NORMAL | BELOW),
        ("a class and another bit", NORMAL | 1),
        ("the class 0x80000000", 0x8000_0000),
    ] {
        becomes(question, own, class);
        is("  then it is", own);
    }
    becomes("as others", own, NORMAL);
    is("  then it is", own);

    // All six that libuv knows. A program without the right gets another one than real time.
    for (question, class) in [
        ("only when nobody else wants to", IDLE_PRIORITY_CLASS),
        ("less than others", BELOW),
        ("as others", NORMAL),
        ("more than others", ABOVE_NORMAL_PRIORITY_CLASS),
        ("much more than others", HIGH_PRIORITY_CLASS),
        ("before everybody", REALTIME_PRIORITY_CLASS),
    ] {
        for_a_moment(question, own, class)
    }

    // libuv opens the program for each, with only the right that it needs.
    let number = GetCurrentProcessId();
    let looks = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, number);
    let sets = OpenProcess(PROCESS_SET_INFORMATION, 0, number);
    say!(
        "handles of its own: {} {}",
        !looks.is_null(),
        !sets.is_null()
    );
    is("with the right to look", looks);
    becomes("  and to set", looks, BELOW);
    is("with the right to set", sets);
    becomes("  and to set", sets, BELOW);
    is("  then it is", own);
    becomes("  a wrong class without the right", looks, 1);
    CloseHandle(looks);
    CloseHandle(sets);
    for (question, handle) in [
        ("null as the program", null_mut()),
        ("a program that nobody has", NOBODYS as HANDLE),
        ("this thread as the program", GetCurrentThread()),
    ] {
        is(question, handle);
        becomes("  to be less than others", handle, BELOW);
        becomes("  to be of no class", handle, 0);
    }
    // As whoever started it wanted it.
    becomes("as it began", own, began);
    say!("  it is again: {}", GetPriorityClass(own) == began);
}

/// If Windows writes there without a look, the program ends here, and all other answers are there already.
#[inline(never)]
unsafe fn no_place() {
    let nobodys = name!("SOFTWARE\\Nobody\\Has\\This");
    let machine = HKEY_LOCAL_MACHINE;
    let (answer, error) = after!(RegOpenKeyExA(machine, nobodys.0, 0, KEY_READ, null_mut()));
    say!("no place for the key, A: {answer} error {error}");
    let (answer, error) = after!(RegOpenKeyExW(machine, nobodys.1, 0, KEY_READ, null_mut()));
    say!("no place for the key, W: {answer} error {error}");
    let nobody = NOBODYS as HKEY;
    let (answer, error) = after!(RegOpenKeyExA(nobody, nobodys.0, 0, KEY_READ, null_mut()));
    say!("  and a wrong parent, A: {answer} error {error}");
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        keys();
        dates();
        threads();
        urgent();
        no_place();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

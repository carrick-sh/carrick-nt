//! Clean-room x86_64 Windows console fixture asking when timers and sleeps end.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! `timer_rules.exe early` counts what ends before its time. That changes from run to run, so it's no
//! recording: somebody runs it once and reads it.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, FILETIME, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{
    CancelWaitableTimer, CreateEventW, CreateWaitableTimerExW, ExitProcess, SetEvent,
    SetWaitableTimer, Sleep, WaitForMultipleObjects, WaitForSingleObject, INFINITE,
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
/// An error that no call here has. A call that leaves the last error alone leaves this one.
const OLD_ERROR: u32 = 0xd4;
/// What a call said, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(OLD_ERROR);
        let said = $call;
        (said, GetLastError())
    }};
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

/// `CREATE_WAITABLE_TIMER_MANUAL_RESET`, `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`, `TIMER_ALL_ACCESS`.
const MANUAL: u32 = 1;
const EXACT: u32 = 2;
const ALL_ACCESS: u32 = 0x1f_0003;
/// Of the 100 ns that a due time counts in.
const MILLISECOND: i64 = 10_000;
/// Later than this program lives.
const LATE: i64 = -1_000_000 * MILLISECOND;

unsafe fn timer(flags: u32) -> HANDLE {
    CreateWaitableTimerExW(null(), null(), flags, ALL_ACCESS)
}
unsafe fn set(timer: HANDLE, due: i64, period: i32) -> i32 {
    SetWaitableTimer(timer, &due, period, None, null(), 0)
}
unsafe fn look(timer: HANDLE) -> u32 {
    WaitForSingleObject(timer, 0)
}
unsafe fn now() -> i64 {
    let mut now = 0;
    QueryPerformanceCounter(&mut now);
    now
}
unsafe fn frequency() -> i64 {
    let mut its = 0;
    QueryPerformanceFrequency(&mut its);
    its
}
unsafe fn date() -> i64 {
    let mut its = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    GetSystemTimeAsFileTime(&mut its);
    i64::from(its.dwHighDateTime) << 32 | i64::from(its.dwLowDateTime)
}

unsafe fn each_kind() {
    for (name, flags) in [
        ("one that a wait takes", 0),
        ("one that stays", MANUAL),
        ("an exact one", EXACT),
    ] {
        let (its, error) = after!(timer(flags));
        say!("{}: is null: {}, error {:#x}", name, its.is_null(), error);
        say!("  before it's set: {:#x}", look(its));
        let (yes, error) = after!(set(its, -20 * MILLISECOND, 0));
        say!("  setting it: {} error {:#x}", yes, error);
        say!(
            "  waiting: {:#x}, then {:#x}",
            WaitForSingleObject(its, INFINITE),
            look(its)
        );
        set(its, 0, 0);
        say!("  due 0: {:#x}", WaitForSingleObject(its, 1000));
        set(its, date() - 1000 * MILLISECOND, 0);
        say!(
            "  due at a time that has gone: {:#x}",
            WaitForSingleObject(its, 1000)
        );
        set(its, date() + 50 * MILLISECOND, 0);
        say!(
            "  due at a time that comes: {:#x}",
            WaitForSingleObject(its, INFINITE)
        );
        // It's due and nobody has waited. Then it's set again.
        set(its, 0, 0);
        Sleep(50);
        set(its, LATE, 0);
        say!("  due, and set again for later: {:#x}", look(its));
        set(its, 0, 0);
        Sleep(50);
        let (yes, error) = after!(CancelWaitableTimer(its));
        say!(
            "  due, and then cancelled: {} error {:#x}, a look {:#x}",
            yes,
            error,
            look(its)
        );
        set(its, -500 * MILLISECOND, 0);
        CancelWaitableTimer(its);
        say!(
            "  cancelled before it's due: {:#x}",
            WaitForSingleObject(its, 700)
        );
        CloseHandle(its);
    }
}
unsafe fn periods() {
    let its = timer(0);
    set(its, -10 * MILLISECOND, 10);
    let mut came = 0;
    for _ in 0..5 {
        came += u32::from(WaitForSingleObject(its, 1000) == 0);
    }
    say!("every 10 ms: it came {} times of 5", came);
    Sleep(100);
    CancelWaitableTimer(its);
    say!(
        "  after ten periods without a wait: {:#x}, then {:#x}",
        look(its),
        look(its)
    );
    let (yes, error) = after!(set(its, LATE, -1));
    say!("a period of -1: {} error {}", yes, error);
    CloseHandle(its);
    let its = timer(MANUAL);
    set(its, -10 * MILLISECOND, 10);
    Sleep(50);
    say!(
        "one that stays, every 10 ms: {:#x} {:#x}",
        look(its),
        look(its)
    );
    CloseHandle(its);
}
unsafe fn with_others() {
    let its = timer(0);
    let event = CreateEventW(null(), 0, 0, null());
    set(its, -20 * MILLISECOND, 0);
    let both = [event, its];
    say!(
        "any of an event and a timer: {:#x}",
        WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE)
    );
    set(its, LATE, 0);
    SetEvent(event);
    say!(
        "  the event comes first: {:#x}",
        WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE)
    );
    let (yes, error) = after!(set(event, 0, 0));
    say!("setting an event as a timer: {} error {}", yes, error);
    let (yes, error) = after!(SetEvent(its));
    say!("setting a timer as an event: {} error {}", yes, error);
    let (yes, error) = after!(set(null_mut(), 0, 0));
    say!("setting null: {} error {}", yes, error);
    CloseHandle(event);
    CloseHandle(its);
    let (its, error) = after!(timer(0x10));
    say!(
        "a flag that isn't one: is null: {}, error {}",
        its.is_null(),
        error
    );
}
/// Does anything end before its time? Each is asked 200 times.
unsafe fn too_early() {
    let frequency = frequency();
    let its = [("a timer", timer(0)), ("an exact timer", timer(EXACT))];
    for (name, timer) in its {
        let mut early = 0;
        for _ in 0..200 {
            let before = now();
            set(timer, -5 * MILLISECOND, 0);
            WaitForSingleObject(timer, INFINITE);
            early += u32::from((now() - before) * 200 < frequency);
        }
        say!("{} of 5 ms ended too early: {} of 200", name, early);
        CloseHandle(timer);
    }
    let (mut sleeps, mut waits) = (0, 0);
    let event = CreateEventW(null(), 0, 0, null());
    for _ in 0..200 {
        let before = now();
        Sleep(5);
        sleeps += u32::from((now() - before) * 200 < frequency);
        let before = now();
        WaitForSingleObject(event, 5);
        waits += u32::from((now() - before) * 200 < frequency);
    }
    say!("Sleep(5) ended too early: {} of 200", sleeps);
    say!("a wait of 5 ms ended too early: {} of 200", waits);
    CloseHandle(event);
}

/// The first letter of the first word behind the program's name, or 0. No name here has a space in it.
unsafe fn word() -> u16 {
    let mut at = GetCommandLineW();
    let mut quoted = false;
    while *at != 0 && (quoted || *at != u16::from(b' ')) {
        quoted ^= *at == u16::from(b'"');
        at = at.add(1);
    }
    while *at == u16::from(b' ') {
        at = at.add(1);
    }
    *at
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if word() == u16::from(b'e') {
            too_early();
            ExitProcess(0);
        }
        say!("the counter counts {} times in a second", frequency());
        each_kind();
        periods();
        with_others();
        ExitProcess(0);
    }
}

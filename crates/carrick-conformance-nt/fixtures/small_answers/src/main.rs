//! Clean-room x86_64 Windows console fixture asking small things that a Go program
//! asks before its first line.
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
//! Its output has to be a pipe or a file, and not a console, as in every recording here.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileType, WriteFile};
use windows_sys::Win32::System::Console::{
    GetConsoleMode, GetStdHandle, SetConsoleCtrlHandler, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SetErrorMode};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::{
    CreateEventA, ExitProcess, GetCurrentProcess, GetCurrentProcessId, GetCurrentThread,
    GetProcessAffinityMask, SetProcessPriorityBoost, WaitForSingleObject,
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

unsafe extern "system" fn hears(_: u32) -> i32 {
    0
}
/// It returns something else than [`hears`]. The compiler makes one function of two that do the same, and then this one would be there.
unsafe extern "system" fn never_added(_: u32) -> i32 {
    1
}
unsafe fn modes() {
    // Whoever started this program may have left it any mode, so the first one isn't said.
    SetErrorMode(0);
    say!("error mode 0: {:#x}", GetErrorMode());
    let (before, error) = after!(SetErrorMode(0x8003));
    say!(
        "setting 0x8003: before {:#x}, error {:#x}, now {:#x}",
        before,
        error,
        GetErrorMode()
    );
    say!(
        "setting 0x4: before {:#x}, now {:#x}",
        SetErrorMode(0x4),
        GetErrorMode()
    );
    say!(
        "setting 0: before {:#x}, now {:#x}",
        SetErrorMode(0),
        GetErrorMode()
    );
    say!(
        "setting 0x10: before {:#x}, now {:#x}",
        SetErrorMode(0x10),
        GetErrorMode()
    );
}
unsafe fn output() {
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    let event = CreateEventA(null(), 1, 0, null());
    let (kind, error) = after!(GetFileType(out));
    say!(
        "the output is a file or a pipe: {}, error {:#x}",
        kind == 1 || kind == 3,
        error
    );
    for (name, handle) in [("null", null_mut()), ("an event", event)] {
        let (kind, error) = after!(GetFileType(handle));
        say!("the kind of {}: {} error {}", name, kind, error);
    }
    for (name, handle) in [
        ("the output", out),
        ("null", null_mut()),
        ("an event", event),
    ] {
        let mut mode = 0xa1;
        let (yes, error) = after!(GetConsoleMode(handle, &mut mode));
        say!(
            "the console mode of {}: {} error {} mode {:#x}",
            name,
            yes,
            error,
            mode
        );
    }
    CloseHandle(event);
}
unsafe fn control() {
    let (yes, error) = after!(SetConsoleCtrlHandler(Some(hears), 1));
    say!("adding a control handler: {} error {:#x}", yes, error);
    let (yes, error) = after!(SetConsoleCtrlHandler(Some(never_added), 0));
    say!("taking out one that isn't there: {} error {}", yes, error);
    let (yes, error) = after!(SetConsoleCtrlHandler(Some(hears), 0));
    say!("taking it out: {} error {:#x}", yes, error);
    let (yes, error) = after!(SetConsoleCtrlHandler(Some(hears), 0));
    say!("  and again: {} error {}", yes, error);
}
unsafe fn process() {
    let me = GetCurrentProcess();
    let (mut mine, mut all) = (0, 0);
    let (yes, error) = after!(GetProcessAffinityMask(me, &mut mine, &mut all));
    say!(
        "my CPUs: {} error {:#x}, there are some: {}, each is one of the system's: {}",
        yes,
        error,
        mine != 0,
        mine & !all == 0
    );
    let (yes, error) = after!(SetProcessPriorityBoost(me, 1));
    say!("no boost: {} error {:#x}", yes, error);
    let id = GetCurrentProcessId();
    say!(
        "my number is 0: {}, a multiple of 4: {}",
        id == 0,
        id % 4 == 0
    );
    let mut info: SYSTEM_INFO = core::mem::zeroed();
    GetSystemInfo(&mut info);
    say!(
        "pages of {:#x}, places at {:#x}, from {:#x} to {:#x}",
        info.dwPageSize,
        info.dwAllocationGranularity,
        info.lpMinimumApplicationAddress.addr(),
        info.lpMaximumApplicationAddress.addr()
    );
    say!(
        "as many CPUs as in the mask: {}",
        info.dwNumberOfProcessors == mine.count_ones()
    );
}
/// `DuplicateHandle` with `DUPLICATE_SAME_ACCESS`.
unsafe fn copies() {
    let me = GetCurrentProcess();
    let mut copy: HANDLE = null_mut();
    let (yes, error) = after!(DuplicateHandle(
        me,
        GetCurrentThread(),
        me,
        &mut copy,
        0,
        0,
        2
    ));
    say!(
        "a real handle of this thread: {} error {:#x}, is the constant: {}",
        yes,
        error,
        copy == GetCurrentThread()
    );
    say!("  a wait for it: {:#x}", WaitForSingleObject(copy, 0));
    say!("  closing it: {}", CloseHandle(copy));
    copy = core::ptr::without_provenance_mut(0xa1);
    let (yes, error) = after!(DuplicateHandle(me, null_mut(), me, &mut copy, 0, 0, 2));
    say!(
        "a copy of null: {} error {}, handle {:#x}",
        yes,
        error,
        copy.addr()
    );
}
/// A handle is a multiple of 4. What do its two lowest bits do?
unsafe fn low_bits() {
    let event = CreateEventA(null(), 1, 1, null());
    say!("a handle is a multiple of 4: {}", event.addr() % 4 == 0);
    let with = |bits: usize| event.map_addr(|its| its + bits);
    for bits in 1..4 {
        let (came, error) = after!(WaitForSingleObject(with(bits), 0));
        say!("  a wait for it with {}: {:#x} error {}", bits, came, error);
    }
    let (yes, error) = after!(CloseHandle(with(3)));
    say!("  closing it with 3: {} error {}", yes, error);
    let (came, error) = after!(WaitForSingleObject(event, 0));
    say!("  then a wait for itself: {:#x} error {}", came, error);
    if came == 0 {
        CloseHandle(event);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        modes();
        output();
        control();
        process();
        copies();
        low_bits();
        ExitProcess(0);
    }
}

//! Clean-room x86_64 Windows console fixture asking what the machine says of itself and of the program: its time zone, how it gives its
//! names, and the lists of processes and of a program's libraries.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! The machine's names stay where they are: it says only how long they are said to be, compared with how long they are.
//! Run it on a machine whose clock is on UTC.

#![no_std]
#![no_main]

use core::fmt::{Display, Formatter, Write};
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetComputerNameExW;
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcessId};
use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};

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
/// Units up to the first zero. What isn't a plain letter is its number.
struct Units<'a>(&'a [u16]);
impl Display for Units<'_> {
    fn fmt(&self, to: &mut Formatter<'_>) -> core::fmt::Result {
        for &unit in self.0.iter().take_while(|unit| **unit != 0) {
            match u8::try_from(unit) {
                Ok(byte @ 0x20..=0x7e) => to.write_char(byte.into())?,
                _ => write!(to, "<{unit:x}>")?,
            }
        }
        Ok(())
    }
}

unsafe fn day(question: &str, its: &SYSTEMTIME) {
    say!(
        "{}: {} {} {} {} {} {} {} {}",
        question,
        its.wYear,
        its.wMonth,
        its.wDayOfWeek,
        its.wDay,
        its.wHour,
        its.wMinute,
        its.wSecond,
        its.wMilliseconds
    );
}
unsafe fn zone() {
    // So that it shows what is written and what isn't.
    let mut its: TIME_ZONE_INFORMATION = zeroed();
    its.StandardName = [0x2d; 32];
    its.DaylightName = [0x2d; 32];
    its.Bias = 7777;
    its.StandardBias = 7777;
    its.DaylightBias = 7777;
    its.StandardDate.wMonth = 77;
    its.DaylightDate.wMonth = 77;
    SetLastError(BEFORE);
    let got = GetTimeZoneInformation(&mut its);
    say!("the time zone: {} error {}", got, GetLastError());
    say!(
        "  minutes: {} {} {}",
        its.Bias,
        its.StandardBias,
        its.DaylightBias
    );
    say!("  its name: {}", Units(&its.StandardName));
    say!("  its name in summer: {}", Units(&its.DaylightName));
    let zeros = |name: &[u16; 32]| name.iter().rev().take_while(|unit| **unit == 0).count();
    let (one, two) = (zeros(&its.StandardName), zeros(&its.DaylightName));
    say!("  zeros at their ends: {} {}", one, two);
    day("  summer ends", &its.StandardDate);
    day("  summer begins", &its.DaylightDate);
}

unsafe fn names() {
    for kind in 0..9 {
        let mut to = [0x2du16; 300];
        let mut room = 0;
        SetLastError(BEFORE);
        let got = GetComputerNameExW(kind, null_mut(), &mut room);
        say!("name {}, no room: {} error {}", kind, got, GetLastError());
        let needs = room;
        room = 300;
        SetLastError(BEFORE);
        let got = GetComputerNameExW(kind, to.as_mut_ptr(), &mut room);
        let error = GetLastError();
        let len = to.iter().take_while(|unit| **unit != 0).count() as u32;
        say!("  much room: {} error {}", got, error);
        if got == 0 {
            continue;
        }
        say!(
            "  is there one: {}, and it's as long as it says: {}",
            len != 0,
            room == len
        );
        say!("  it needed as much and a zero: {}", needs == len + 1);
        if len == 0 {
            continue;
        }
        to = [0x2d; 300];
        room = len;
        SetLastError(BEFORE);
        let got = GetComputerNameExW(kind, to.as_mut_ptr(), &mut room);
        let error = GetLastError();
        say!("  no room for the zero: {} error {}", got, error);
        say!(
            "    it says how much it needs: {}, and wrote: {}",
            room == len + 1,
            to[0] != 0x2d
        );
        room = len + 1;
        SetLastError(BEFORE);
        let got = GetComputerNameExW(kind, to.as_mut_ptr(), &mut room);
        say!("  just enough: {} error {}", got, GetLastError());
    }
}

unsafe fn takes(question: &str, what: u32, of: u32) -> HANDLE {
    SetLastError(BEFORE);
    let its = CreateToolhelp32Snapshot(what, of);
    let there = its != INVALID_HANDLE_VALUE;
    say!("{}: there {} error {}", question, there, GetLastError());
    its
}
unsafe fn processes() {
    let own = GetCurrentProcessId();
    let all = takes("all processes", TH32CS_SNAPPROCESS, 0);
    let mut its: PROCESSENTRY32W = zeroed();
    SetLastError(BEFORE);
    let got = Process32FirstW(all, &mut its);
    say!("  its size isn't set: {} error {}", got, GetLastError());
    its.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut more = Process32FirstW(all, &mut its);
    say!(
        "  the first: {}, number {}, name {}",
        more,
        its.th32ProcessID,
        Units(&its.szExeFile)
    );
    let mut found = 0;
    let mut parent = 0;
    while more != 0 {
        if its.th32ProcessID == own {
            found += 1;
            parent = its.th32ParentProcessID;
            say!(
                "  the program: at least one thread: {}, priority {}, flags {}, name {}",
                // Windows may have helpers of its own in it, now one more and now one less.
                its.cntThreads >= 1,
                its.pcPriClassBase,
                its.dwFlags,
                Units(&its.szExeFile)
            );
            say!(
                "    use {}, heap {}, module {}, size {}",
                its.cntUsage,
                its.th32DefaultHeapID,
                its.th32ModuleID,
                its.dwSize
            );
        }
        SetLastError(BEFORE);
        more = Process32NextW(all, &mut its);
    }
    say!("  after the last one: error {}", GetLastError());
    say!(
        "  the program is there {} times, and has a parent: {}",
        found,
        parent != 0
    );
    CloseHandle(all);
}
unsafe fn libraries(question: &str, of: u32) {
    let all = takes(question, TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, of);
    let mut its: MODULEENTRY32W = zeroed();
    its.dwSize = size_of::<MODULEENTRY32W>() as u32;
    let mut more = Module32FirstW(all, &mut its);
    let mut nth = 0;
    while more != 0 {
        nth += 1;
        // Which more there are is Windows' own affair.
        if nth <= 4 {
            let own = if nth == 1 {
                null()
            } else {
                its.szModule.as_ptr()
            };
            say!(
                "  {}: {}, of the program: {}, where its handle says: {}",
                nth,
                Units(&its.szModule),
                its.th32ProcessID == GetCurrentProcessId(),
                its.hModule == GetModuleHandleW(own) && its.modBaseAddr.cast() == its.hModule
            );
            say!(
                "    its size is whole pages: {}, use {} {}, its path ends with its name: {}",
                its.modBaseSize != 0 && its.modBaseSize % 4096 == 0,
                its.GlblcntUsage,
                its.ProccntUsage,
                ends_with(&its.szExePath, &its.szModule)
            );
        }
        SetLastError(BEFORE);
        more = Module32NextW(all, &mut its);
    }
    say!("  after the last one: error {}", GetLastError());
    CloseHandle(all);
}
fn ends_with(path: &[u16], name: &[u16]) -> bool {
    let len = |text: &[u16]| text.iter().take_while(|unit| **unit != 0).count();
    let (path, name) = (&path[..len(path)], &name[..len(name)]);
    let both = path.iter().rev().zip(name.iter().rev());
    name.len() < path.len() && both.fold(true, |same, (one, two)| same & (one == two))
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        zone();
        names();
        processes();
        libraries("the program's libraries", 0);
        libraries("  by its number", GetCurrentProcessId());
        // Never a process's number: those are multiples of 4.
        takes("libraries of nobody", TH32CS_SNAPMODULE, 3);
        takes("nothing asked for", 0, 0);
        let its = GetModuleHandleW(w!("KERNEL32"));
        say!("a library's name without its end: {}", !its.is_null());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

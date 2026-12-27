//! Clean-room x86_64 Windows console fixture: a closer look at program files whose
//! last list has no end before the image's end. Windows' loader reads behind the image,
//! and doesn't always end the program in the same way.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! **This is no recording,** because it tells of times and of a race. A person runs it
//! once and reads it.
//!
//! - Without a word it looks at the import directory that fills the image's last page.
//!   In a recording that file ended alike in 20 of 20 runs. This starts it far more often.
//! - With the word `names` it looks at a list of names that does. Of 20 programs, 16
//!   ended with a bad address, and 4 were still there after ten seconds.
//!
//! `image_rules.exe` has the files.

#![no_std]
#![no_main]

#[path = "../../image_rules/src/images.rs"]
#[expect(dead_code, reason = "this takes two of its files")]
mod images;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use images::{Image, Kind, Question};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, FILETIME, GENERIC_WRITE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DeleteFileW, GetTempPathW, WriteFile, CREATE_ALWAYS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    ContinueDebugEvent, SetErrorMode, WaitForDebugEvent, CREATE_PROCESS_DEBUG_EVENT,
    CREATE_THREAD_DEBUG_EVENT, DEBUG_EVENT, EXCEPTION_DEBUG_EVENT, EXIT_PROCESS_DEBUG_EVENT,
    EXIT_THREAD_DEBUG_EVENT, LOAD_DLL_DEBUG_EVENT, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetExitCodeProcess, GetProcessTimes, TerminateProcess,
    WaitForSingleObject, DEBUG_ONLY_THIS_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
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

// The compiler may call these two, and there is no library that has them.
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

/// The file in work.
static mut IMAGE: Image = Image::EMPTY;
unsafe fn make(question: Question, kind: Kind) -> &'static Image {
    let image = &mut *addr_of_mut!(IMAGE);
    image.make(question, kind);
    image
}

/// A path as Windows wants it: UTF-16 with a 0 at its end.
struct Path {
    units: [u16; 320],
    len: usize,
}
impl Path {
    const EMPTY: Path = Path {
        units: [0; 320],
        len: 0,
    };
    /// The directory for temporary files.
    unsafe fn temporary() -> Path {
        let mut path = Path::EMPTY;
        path.len = GetTempPathW(261, path.units.as_mut_ptr()) as usize;
        path
    }
}
impl Write for Path {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for unit in text.encode_utf16() {
            // The last one stays 0.
            if self.len + 1 < self.units.len() {
                self.units[self.len] = unit;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Whether the file is there now.
unsafe fn write_file(path: &Path, bytes: &[u8]) -> bool {
    let to = path.units.as_ptr();
    let file = CreateFileW(to, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
    if file == INVALID_HANDLE_VALUE {
        say!("  no file: error {}", GetLastError());
        return false;
    }
    let mut written = 0u32;
    let len = bytes.len() as u32;
    let done = WriteFile(file, bytes.as_ptr(), len, &mut written, null_mut()) != 0;
    CloseHandle(file);
    done && written == len
}

const ROUNDS: u32 = 20;
/// So often without a debugger, if nobody knows yet that it happens.
const MANY_ROUNDS: u32 = 300;
/// The recording had this limit.
const FIRST_LOOK: u32 = 10_000;
/// Whoever isn't gone after that long as well stays for good.
const SECOND_LOOK: u32 = 60_000;
/// A program that was told to end does so at once.
const SOON: u32 = 10_000;
/// `STATUS_ACCESS_VIOLATION`.
const BAD_ADDRESS: u32 = 0xc000_0005;
/// What a debugger hears first: "the process is ready".
const BREAKPOINT: u32 = 0x8000_0003;
/// No file here is that long in memory.
const NEAR: u64 = 0x10_0000;

unsafe fn watch(question: Question, rounds: u32) {
    let image = make(question, Kind::Program);
    let mut path = Path::temporary();
    let _ = write!(path, "image_ends.exe.tmp");
    if !write_file(&path, image.file()) {
        return;
    }
    say!("without a debugger, {} rounds", rounds);
    let mut stayed = 0;
    for round in 1..=rounds {
        let Some(its) = start(&path, 0) else { continue };
        stayed += u32::from(watch_one(round, &its));
        close(&its);
        // Each of these takes more than a minute, and so many say enough.
        if stayed == 10 {
            say!("  that was round {}, and no more follow", round);
            break;
        }
    }
    say!("  still there for good: {}", stayed);
    say!("with a debugger");
    for round in 1..=ROUNDS {
        say!("  round {}", round);
        let Some(its) = start(&path, DEBUG_ONLY_THIS_PROCESS) else {
            continue;
        };
        debug_one(&its);
        close(&its);
    }
    DeleteFileW(path.units.as_ptr());
}

unsafe fn start(path: &Path, how: u32) -> Option<PROCESS_INFORMATION> {
    let mut starts: STARTUPINFOW = zeroed();
    starts.cb = size_of::<STARTUPINFOW>() as u32;
    let mut its: PROCESS_INFORMATION = zeroed();
    let name = path.units.as_ptr();
    let started = CreateProcessW(
        name,
        null_mut(),
        null(),
        null(),
        0,
        how,
        null(),
        null(),
        &starts,
        &mut its,
    );
    if started == 0 {
        say!("  it doesn't start: error {}", GetLastError());
        return None;
    }
    Some(its)
}
unsafe fn close(its: &PROCESS_INFORMATION) {
    CloseHandle(its.hThread);
    CloseHandle(its.hProcess);
}

/// Times come in steps of 100 ns.
fn steps(time: &FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}
/// How long it was there, and how long it has computed, in microseconds.
unsafe fn times(its: &PROCESS_INFORMATION) -> (u64, u64) {
    let [mut begin, mut end, mut kernel, mut user]: [FILETIME; 4] = zeroed();
    GetProcessTimes(its.hProcess, &mut begin, &mut end, &mut kernel, &mut user);
    let there = steps(&end).saturating_sub(steps(&begin));
    (there / 10, (steps(&kernel) + steps(&user)) / 10)
}
/// Whether it was still there after both looks. An end as expected isn't worth a line.
unsafe fn watch_one(round: u32, its: &PROCESS_INFORMATION) -> bool {
    let mut late = false;
    if WaitForSingleObject(its.hProcess, FIRST_LOOK) != 0 {
        late = true;
        let (_, computed) = times(its);
        say!(
            "  round {}: still there after {} ms, and has computed {} us",
            round,
            FIRST_LOOK,
            computed
        );
        if WaitForSingleObject(its.hProcess, SECOND_LOOK) != 0 {
            let (_, computed) = times(its);
            say!(
                "  round {}: still there after {} ms more, and has computed {} us",
                round,
                SECOND_LOOK,
                computed
            );
            TerminateProcess(its.hProcess, 0);
            if WaitForSingleObject(its.hProcess, SOON) != 0 {
                say!("  round {}: it doesn't even end when it's told to", round);
            }
            return true;
        }
    }
    let mut code = 0u32;
    GetExitCodeProcess(its.hProcess, &mut code);
    if !late && code == BAD_ADDRESS {
        return false;
    }
    let (there, computed) = times(its);
    say!(
        "  round {}: {} with {:#010x} after {} us, and has computed {} us",
        round,
        if late { "it ends late" } else { "it ends" },
        code,
        there,
        computed
    );
    false
}

/// Says what a debugger hears, up to the end.
unsafe fn debug_one(its: &PROCESS_INFORMATION) {
    let mut base = 0u64;
    let mut stopped = false;
    let mut limit = FIRST_LOOK;
    loop {
        let mut event: DEBUG_EVENT = zeroed();
        if WaitForDebugEvent(&mut event, limit) == 0 {
            if stopped {
                say!("    it doesn't even end when it's told to");
                return;
            }
            let (_, computed) = times(its);
            say!(
                "    nothing for {} ms, and has computed {} us",
                limit,
                computed
            );
            // The debugger still has to hear of the end.
            stopped = true;
            limit = SOON;
            TerminateProcess(its.hProcess, 0);
            continue;
        }
        if event.dwProcessId != its.dwProcessId {
            // One of an earlier round, which was told to end and hadn't yet.
            ContinueDebugEvent(event.dwProcessId, event.dwThreadId, DBG_CONTINUE);
            continue;
        }
        let who = if event.dwThreadId == its.dwThreadId {
            "the first thread"
        } else {
            "another thread"
        };
        let mut answer = DBG_CONTINUE;
        match event.dwDebugEventCode {
            CREATE_PROCESS_DEBUG_EVENT => {
                let process = event.u.CreateProcessInfo;
                base = process.lpBaseOfImage as u64;
                CloseHandle(process.hFile);
            }
            LOAD_DLL_DEBUG_EVENT => {
                CloseHandle(event.u.LoadDll.hFile);
            }
            CREATE_THREAD_DEBUG_EVENT => say!("    another thread begins"),
            EXIT_THREAD_DEBUG_EVENT => {
                say!(
                    "    {} ends with {:#010x}",
                    who,
                    event.u.ExitThread.dwExitCode
                )
            }
            EXCEPTION_DEBUG_EVENT => {
                let first = event.u.Exception.dwFirstChance != 0;
                let record = event.u.Exception.ExceptionRecord;
                let code = record.ExceptionCode as u32;
                if code != BREAKPOINT {
                    answer = DBG_EXCEPTION_NOT_HANDLED;
                }
                let touched = record.ExceptionInformation[1] as u64;
                let mut line = Line {
                    bytes: [0; 256],
                    len: 0,
                };
                let _ = write!(line, "{who} has {code:#010x}");
                if record.NumberParameters >= 2 {
                    let _ = match touched.checked_sub(base) {
                        Some(far) if far < NEAR => write!(line, ", {far:#x} into the image"),
                        _ => write!(line, ", nowhere near the image"),
                    };
                }
                let _ = line.write_str(if first { "" } else { ", and nobody took it" });
                let text = core::str::from_utf8(&line.bytes[..line.len]).unwrap_or("?");
                say!("    {}", text);
            }
            EXIT_PROCESS_DEBUG_EVENT => {
                say!("    it ends with {:#010x}", event.u.ExitProcess.dwExitCode);
                ContinueDebugEvent(event.dwProcessId, event.dwThreadId, answer);
                return;
            }
            _ => {}
        }
        ContinueDebugEvent(event.dwProcessId, event.dwThreadId, answer);
    }
}

/// Whether the program was started with the word `names`.
unsafe fn is_about_names() -> bool {
    let mut at = GetCommandLineW();
    let mut len = 0;
    while *at.add(len) != 0 {
        len += 1;
    }
    let word = " names";
    if len < word.len() {
        return false;
    }
    at = at.add(len - word.len());
    word.encode_utf16()
        .enumerate()
        .all(|(index, unit)| *at.add(index) == unit)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can click on a window here. The programs that it starts inherit this.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        if is_about_names() {
            watch(Question::NamesEndTheImage, ROUNDS);
        } else {
            watch(Question::LibrariesEndTheImage, MANY_ROUNDS);
        }
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

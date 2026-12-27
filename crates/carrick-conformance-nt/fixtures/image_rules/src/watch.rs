//! `image_rules.exe watch`: a closer look at one file that Windows doesn't always end
//! in the same way. This is no recording, because it tells of times.
//!
//! The list of names fills the last page of the image, so whoever reads on finds
//! nothing there. Of 20 programs, 16 ended with a bad address, and 4 were still there
//! after ten seconds.

use super::{make, write_file, Kind, Line, Path};
use crate::images::Question;
use core::fmt::Write;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, DBG_CONTINUE, DBG_EXCEPTION_NOT_HANDLED, FILETIME,
};
use windows_sys::Win32::Storage::FileSystem::{DeleteFileW, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    ContinueDebugEvent, WaitForDebugEvent, CREATE_PROCESS_DEBUG_EVENT, CREATE_THREAD_DEBUG_EVENT,
    DEBUG_EVENT, EXCEPTION_DEBUG_EVENT, EXIT_PROCESS_DEBUG_EVENT, EXIT_THREAD_DEBUG_EVENT,
    LOAD_DLL_DEBUG_EVENT,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, GetProcessTimes, TerminateProcess, WaitForSingleObject,
    DEBUG_ONLY_THIS_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
};

const ROUNDS: u32 = 20;
/// The recording had this limit.
const FIRST_LOOK: u32 = 10_000;
/// Whoever isn't gone after that long as well stays for good.
const SECOND_LOOK: u32 = 60_000;
/// A program that was told to end does so at once.
const SOON: u32 = 10_000;
/// What a debugger hears first: "the process is ready".
const BREAKPOINT: u32 = 0x8000_0003;
/// No file here is that long in memory.
const NEAR: u64 = 0x10_0000;

pub unsafe fn watch() {
    let image = make(Question::NamesEndTheImage, Kind::Program);
    let mut path = Path::temporary();
    let _ = write!(path, "image_rules_watch.exe");
    if !write_file(&path, image.file()) {
        return;
    }
    say!("without a debugger");
    for round in 1..=ROUNDS {
        let Some(its) = start(&path, 0) else { continue };
        watch_one(round, &its);
        close(&its);
    }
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
unsafe fn watch_one(round: u32, its: &PROCESS_INFORMATION) {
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
            WaitForSingleObject(its.hProcess, SOON);
            return;
        }
    }
    let mut code = 0u32;
    GetExitCodeProcess(its.hProcess, &mut code);
    let (there, computed) = times(its);
    say!(
        "  round {}: {} with {:#010x} after {} us, and has computed {} us",
        round,
        if late { "it ends late" } else { "it ends" },
        code,
        there,
        computed
    );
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

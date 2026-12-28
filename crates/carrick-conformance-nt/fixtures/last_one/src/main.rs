//! Clean-room x86_64 Windows console fixture asking with which code a program ends if its threads return, one after the other.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `last_thread.exe` asked for that without looking who else was there, and Windows said 0 in 39 of 40 runs, after more than two minutes, and 5 in
//! one, at once. Microsoft's page says that the code is the one of the last thread. So maybe Windows had a thread of its own in the program, which
//! ended later than ours, with 0. This program first waits until it has only one thread, so it's always the same question.
//!
//! The exit code is the answer. Without a word the only thread returns 5. With `another`, a second one returns 6, a second after the first has
//! returned 5. With `before`, the second one returns 6 first. 98 means that others were there for five minutes, and 99 that nobody can tell.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcessId, Sleep, WaitForSingleObject, INFINITE,
};

unsafe fn say(line: &[u8]) {
    let mut written = 0u32;
    WriteFile(
        GetStdHandle(STD_OUTPUT_HANDLE),
        line.as_ptr(),
        line.len() as u32,
        &mut written,
        null_mut(),
    );
}
/// How many threads this program has, its own and those of Windows.
unsafe fn threads() -> u32 {
    let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if all == INVALID_HANDLE_VALUE {
        say(b"there is no list of threads\r\n");
        ExitProcess(99)
    }
    let me = GetCurrentProcessId();
    let mut one: THREADENTRY32 = zeroed();
    one.dwSize = size_of::<THREADENTRY32>() as u32;
    let mut count = 0;
    let mut there = Thread32First(all, &mut one);
    while there != 0 {
        count += u32::from(one.th32OwnerProcessID == me);
        there = Thread32Next(all, &mut one)
    }
    CloseHandle(all);
    if count == 0 {
        say(b"the list doesn't have this thread\r\n");
        ExitProcess(99)
    }
    count
}
unsafe fn waits_until_it_is_alone() {
    let mut left = 300;
    while threads() != 1 {
        if left == 0 {
            say(b"others are still there\r\n");
            ExitProcess(98)
        }
        left -= 1;
        Sleep(1000)
    }
    say(b"it has only one thread\r\n")
}
unsafe extern "system" fn returns_6(sleeps: *mut c_void) -> u32 {
    Sleep(sleeps as usize as u32);
    6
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
        at = at.add(1)
    }
    *at
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> u32 {
    unsafe {
        waits_until_it_is_alone();
        let second = |sleeps: usize| {
            CreateThread(
                null(),
                0,
                Some(returns_6),
                sleeps as *const c_void,
                0,
                null_mut(),
            )
        };
        match word() {
            0 => say(b"this one returns 5\r\n"),
            its if its == u16::from(b'a') => {
                CloseHandle(second(1000));
                say(b"this one returns 5, and another one returns 6 after it\r\n")
            }
            its if its == u16::from(b'b') => {
                let its = second(0);
                WaitForSingleObject(its, INFINITE);
                CloseHandle(its);
                say(b"another one has returned 6, and now this one returns 5\r\n")
            }
            _ => ExitProcess(97),
        }
    }
    5
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

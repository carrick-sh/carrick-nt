//! Clean-room x86_64 Windows console fixture asking with which code a program ends whose last thread returns 5 from the entry point.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `returns.exe` and `thread_rules.exe` ended with 0, and `tls_rules.exe returns` ended with 5. Those differ in three things, and each word here has
//! one of them: without a word there is none, with `thread` another thread has come and gone before, and with `sleeps` the program is three minutes
//! old. The third thing, data for each thread, made no difference. The exit code is the answer. Windows said 0 in 19 of 20 runs without a word, and
//! 5 in one.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, Sleep, WaitForSingleObject, INFINITE,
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
unsafe extern "system" fn comes_and_goes(_: *mut c_void) -> u32 {
    0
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
        let word = word();
        if word == u16::from(b't') {
            let thread = CreateThread(null(), 0, Some(comes_and_goes), null(), 0, null_mut());
            WaitForSingleObject(thread, INFINITE);
            CloseHandle(thread);
            say(b"another thread has come and gone\r\n")
        }
        if word == u16::from(b's') {
            Sleep(180_000);
            say(b"the program is three minutes old\r\n")
        }
        say(b"the entry point returns 5, and there is no other thread\r\n");
    }
    5
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

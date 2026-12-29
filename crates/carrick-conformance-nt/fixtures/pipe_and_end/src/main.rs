//! Clean-room x86_64 Windows console fixture asking what becomes of a write that waits at a pipe when its program ends. Do its bytes go, as with a
//! thread that is ended (`pipe_edges.exe terminated`)?
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! It starts itself again, with a pipe as output and another one as input. The second program writes on a thread of its own, and ends as soon as one
//! byte has come. The first one sends that byte only when the write lies in the pipe, so nothing here depends on who is faster. Then it reads all that
//! is left.
//!
//! The words `writes-100` and `writes-10000` are for the second program alone. Each line of output is `question: answer`. The program says what it saw
//! and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, SetLastError, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, CreateThread, ExitProcess, GetExitCodeProcess, Sleep, TerminateProcess,
    WaitForSingleObject, INFINITE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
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
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// The room of the pipe.
const ROOM: u32 = 100;
const LONG: usize = 10_000;
static mut BYTES: [u8; LONG] = [b'a'; LONG];
unsafe fn bytes() -> *mut u8 {
    (&raw mut BYTES).cast()
}

struct Pipe {
    reads: HANDLE,
    writes: HANDLE,
}
/// A child inherits one end. The other one is `ours`, or the pipe would never be over.
unsafe fn pipe(size: u32, ours: fn(&Pipe) -> HANDLE) -> Pipe {
    let asks = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    let (mut reads, mut writes) = (null_mut(), null_mut());
    if CreatePipe(&mut reads, &mut writes, &asks, size) == 0 {
        say!("no pipe: error {}", GetLastError());
        ExitProcess(1)
    }
    let its = Pipe { reads, writes };
    SetHandleInformation(ours(&its), HANDLE_FLAG_INHERIT, 0);
    its
}
/// How the second program ends.
#[derive(Clone, Copy)]
enum Ends {
    ByItself,
    /// The first one calls `TerminateProcess`.
    IsEnded,
}
unsafe fn asks(question: &str, word: &str, len: u32, read: u32, ends: Ends) {
    let output = pipe(ROOM, |its| its.reads);
    let input = pipe(0, |its| its.writes);
    let mut path = [0u16; 512];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), path.len() as u32);
    let mut line = [0u16; 32];
    for (to, byte) in line.iter_mut().zip("c ".bytes().chain(word.bytes())) {
        *to = byte.into()
    }
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdInput = input.reads;
    how.hStdOutput = output.writes;
    how.hStdError = output.writes;
    let mut child: PROCESS_INFORMATION = zeroed();
    let started = CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        0,
        null(),
        null(),
        &how,
        &mut child,
    );
    if started == 0 {
        say!("it can't start another one: error {}", GetLastError());
        ExitProcess(1)
    }
    CloseHandle(output.writes);
    CloseHandle(input.reads);
    say!("{} bytes, with room for {}: {}", len, ROOM, question);
    // Until its write lies in the pipe. All of it counts at once (`pipe_edges.json`).
    let mut there = 0;
    while there != len {
        if PeekNamedPipe(
            output.reads,
            null_mut(),
            0,
            null_mut(),
            &mut there,
            null_mut(),
        ) == 0
        {
            say!("nobody can look into it: error {}", GetLastError());
            ExitProcess(2)
        }
        Sleep(1);
    }
    let mut count = 0;
    if read > 0 {
        ReadFile(output.reads, bytes(), read, &mut count, null_mut());
        say!("  {} are read before", count)
    }
    match ends {
        Ends::ByItself => {
            WriteFile(input.writes, bytes(), 1, &mut count, null_mut());
        }
        Ends::IsEnded => {
            TerminateProcess(child.hProcess, 6);
        }
    }
    // Does it wait for a reader? Nothing is read before this says so.
    let waits = WaitForSingleObject(child.hProcess, 5000) != 0;
    say!("  it still waits for its end: {}", waits);
    let (mut come, mut code) = (0, BEFORE);
    loop {
        count = 0;
        SetLastError(BEFORE);
        if ReadFile(output.reads, bytes(), LONG as u32, &mut count, null_mut()) == 0 {
            say!("  {} more come, and then error {}", come, GetLastError());
            break;
        }
        come += count
    }
    WaitForSingleObject(child.hProcess, INFINITE);
    GetExitCodeProcess(child.hProcess, &mut code);
    say!("  it ended with {}", code);
    for its in [child.hThread, child.hProcess, output.reads, input.writes] {
        CloseHandle(its);
    }
}

unsafe extern "system" fn writes(len: *mut c_void) -> u32 {
    let mut count = 0;
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    WriteFile(out, bytes(), len as usize as u32, &mut count, null_mut()) as u32
}
/// The second program.
unsafe fn writes_and_ends(len: usize) -> ! {
    CreateThread(null(), 0, Some(writes), len as *const c_void, 0, null_mut());
    let (mut byte, mut count) = (0u8, 0);
    ReadFile(
        GetStdHandle(STD_INPUT_HANDLE),
        &mut byte,
        1,
        &mut count,
        null_mut(),
    );
    ExitProcess(5)
}
unsafe fn line_ends_with(text: &str) -> bool {
    let line = GetCommandLineW();
    let len = (0..).take_while(|at| *line.add(*at) != 0).count();
    let from = len.checked_sub(text.len());
    from.is_some_and(|from| {
        text.bytes()
            .enumerate()
            .all(|(nth, byte)| *line.add(from + nth) == byte.into())
    })
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if line_ends_with("writes-100") {
            writes_and_ends(100)
        }
        if line_ends_with("writes-10000") {
            writes_and_ends(LONG)
        }
        // The first two are done as the program ends, and nobody waits any more.
        let (itself, ended) = (Ends::ByItself, Ends::IsEnded);
        asks("it ends by itself", "writes-100", 100, 0, itself);
        asks("it's ended", "writes-100", 100, 0, ended);
        for read in [0, 5000, 9950] {
            asks("it ends by itself", "writes-10000", 10_000, read, itself);
            asks("it's ended", "writes-10000", 10_000, read, ended);
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

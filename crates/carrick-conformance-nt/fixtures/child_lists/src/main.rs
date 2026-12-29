//! Clean-room x86_64 Windows console fixture asking about two things that a program says when it starts another one: a list of handles that is odd, and the
//! three standard handles if nobody names them, or names nothing.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Go's `os/exec`. It puts the handles of its three standard files and those of `SysProcAttr.AdditionalInheritedHandles` into one list
//! (`syscall/exec_windows.go`, Go 1.27.5, BSD licence), and leaves out what is 0 before, because of what Windows says then.
//!
//! It starts itself. The new program writes nothing: its exit code has what it found, a digit for each standard handle. Whoever has started it waits until it
//! has ended, so the lines have one order.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, size_of_val, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, SetLastError, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileType, WriteFile};
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 512],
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
        let mut line = Line { bytes: [0; 512], len: 0 };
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
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;
const THREE: [u32; 3] = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
unsafe fn standard() -> [HANDLE; 3] {
    THREE.map(|which| GetStdHandle(which))
}
unsafe fn marked(its: HANDLE) -> HANDLE {
    SetHandleInformation(its, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    its
}
unsafe fn event() -> HANDLE {
    marked(CreateEventW(null(), 1, 0, null()))
}

/// What the new program finds for one of the three: 1 if it's the number that it was told, 2 if it's 0, 4 if it's -1, and 8 if there is something.
unsafe fn found(its: HANDLE, told: u64) -> u32 {
    let is = |yes: bool, bit: u32| if yes { bit } else { 0 };
    is(its as u64 == told, 1)
        | is(its.is_null(), 2)
        | is(its == INVALID_HANDLE_VALUE, 4)
        | is(GetFileType(its) != 0, 8)
}
/// The new program. Behind its name there are three numbers.
unsafe fn looks(numbers: [u64; 3]) -> ! {
    let its = standard();
    let code = (0..3).fold(0, |code, nth| code << 4 | found(its[nth], numbers[nth]));
    ExitProcess(code)
}
/// `None` if there are no three numbers.
unsafe fn numbers() -> Option<[u64; 3]> {
    let mut at = GetCommandLineW();
    while *at != 0 && *at != b' ' as u16 {
        at = at.add(1)
    }
    let mut all = [0; 3];
    for its in &mut all {
        if *at != b' ' as u16 {
            return None;
        }
        at = at.add(1);
        while let Some(digit) = (*at).checked_sub(b'0' as u16).filter(|its| *its < 10) {
            *its = *its * 10 + u64::from(digit);
            at = at.add(1)
        }
    }
    Some(all)
}

/// What it says about the standard handles of a new program: `None` if it says nothing.
type Named = Option<[HANDLE; 3]>;
#[inline(never)]
unsafe fn starts(named: Named, inherits: bool, list: Option<&[HANDLE]>) -> Result<u32, u32> {
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 300);
    let told = named.unwrap_or(standard()).map(|its| its as u64);
    let mut text = Line {
        bytes: [0; 512],
        len: 0,
    };
    let _ = write!(text, "x {} {} {}", told[0], told[1], told[2]);
    let mut line = [0u16; 128];
    for (to, from) in line.iter_mut().zip(&text.bytes[..text.len]) {
        *to = u16::from(*from)
    }
    let mut how: STARTUPINFOEXW = zeroed();
    how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    if let Some([input, output, error]) = named {
        how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        how.StartupInfo.hStdInput = input;
        how.StartupInfo.hStdOutput = output;
        how.StartupInfo.hStdError = error
    }
    let mut room = [0u64; 32];
    if let Some(list) = list {
        let mut len = size_of_val(&room);
        let all = room.as_mut_ptr().cast();
        SetLastError(BEFORE);
        if InitializeProcThreadAttributeList(all, 1, 0, &mut len) == 0 {
            say!("  no list of attributes, error {}", GetLastError())
        }
        let kind = PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize;
        let done = UpdateProcThreadAttribute(
            all,
            0,
            kind,
            list.as_ptr().cast(),
            size_of_val(list),
            null_mut(),
            null_mut(),
        );
        if done == 0 {
            say!("  the list isn't taken, error {}", GetLastError())
        }
        how.lpAttributeList = all
    }
    let mut child: PROCESS_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let started = CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        inherits.into(),
        CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
        null(),
        null(),
        (&raw const how).cast(),
        &mut child,
    );
    if started == 0 {
        return Err(GetLastError());
    }
    let mut code = BEFORE;
    WaitForSingleObject(child.hProcess, TOO_LONG);
    GetExitCodeProcess(child.hProcess, &mut code);
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    Ok(code)
}
#[inline(never)]
unsafe fn runs(question: &str, named: Named, inherits: bool, list: Option<&[HANDLE]>) {
    match starts(named, inherits, list) {
        Ok(code) => say!("{}: it ends with {:#05x}", question, code),
        Err(error) => say!("{}: it doesn't start, error {}", question, error),
    }
}

#[inline(never)]
unsafe fn lists() {
    let (a, b, closed) = (event(), event(), event());
    CloseHandle(closed);
    let (process, thread) = (-1isize as HANDLE, -2isize as HANDLE);
    let named = Some([null_mut(); 3]);
    for (question, list) in [
        ("a list with one", &[a][..]),
        ("with two", &[a, b]),
        ("with one twice", &[a, a]),
        ("with one twice and another between", &[a, b, a]),
        ("with null alone", &[null_mut()]),
        ("with null and one", &[null_mut(), a]),
        ("with one and null", &[a, null_mut()]),
        ("with a closed one", &[a, closed]),
        ("with the program itself, -1", &[a, process]),
        ("with the thread itself, -2", &[a, thread]),
        ("with nothing in it", &[]),
    ] {
        runs(question, named, true, Some(list))
    }
    CloseHandle(a);
    CloseHandle(b);
}
#[inline(never)]
unsafe fn standards() {
    let (nothing, wrong) = (null_mut(), INVALID_HANDLE_VALUE);
    let (mut reads, mut writes) = (null_mut(), null_mut());
    CreatePipe(&mut reads, &mut writes, null(), 0);
    marked(writes);
    let other = event();
    let mine = standard();
    say!(
        "my own three: null {} {} {}, there {} {} {}",
        mine[0].is_null(),
        mine[1].is_null(),
        mine[2].is_null(),
        GetFileType(mine[0]) != 0,
        GetFileType(mine[1]) != 0,
        GetFileType(mine[2]) != 0
    );
    let list = [other];
    for (question, named, inherits, list) in [
        ("nobody names them, and handles go along", None, true, None),
        (
            "nobody names them, and nothing goes along",
            None,
            false,
            None,
        ),
        (
            "nobody names them, and there is a list",
            None,
            true,
            Some(&list[..]),
        ),
        ("three times null", Some([nothing; 3]), true, None),
        ("three times -1", Some([wrong; 3]), true, None),
        (
            "a pipe for the output",
            Some([nothing, writes, nothing]),
            true,
            None,
        ),
        ("a pipe for all three", Some([writes; 3]), true, None),
        (
            "a pipe that isn't in the list",
            Some([writes; 3]),
            true,
            Some(&list[..]),
        ),
        (
            "a pipe, and nothing goes along",
            Some([writes; 3]),
            false,
            None,
        ),
    ] {
        runs(question, named, inherits, list)
    }
    CloseHandle(other);
    CloseHandle(reads);
    CloseHandle(writes);
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if let Some(all) = numbers() {
            looks(all)
        }
        // Whoever has started this program knows whether they are marked. From here on they aren't.
        for its in standard() {
            SetHandleInformation(its, HANDLE_FLAG_INHERIT, 0);
        }
        lists();
        standards();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

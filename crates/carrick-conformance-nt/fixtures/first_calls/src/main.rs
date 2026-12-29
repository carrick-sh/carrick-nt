//! Clean-room x86_64 Windows console fixture asking about calls that libuv makes as it starts: how the program was started, a critical section, a semaphore, a library by its
//! name in small letters, how Windows was started, and a socket of a kind that nobody has.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It never has a socket: it only asks for one of an address family that doesn't exist. So nothing leaves the machine, and nothing can come to it.
//!
//! Who needs it: Node's program prints its version only after libuv has started (`deps/uv/src/win` in Node v26.15.1, MIT licence). libuv finds six functions of `ntdll.dll` by
//! their names, and ends the program if one isn't there. It calls none of them as it starts. So they are asked here with a handle that is null, or a number that means nothing.
//!
//! Two threads meet only where one waits for the end of the other.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use windows_sys::core::{s, w, PCSTR};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Networking::WinSock::{
    socket, WSAGetLastError, WSAStartup, INVALID_SOCKET, WSADATA,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryExA, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::{
    CreateSemaphoreA, CreateThread, DeleteCriticalSection, EnterCriticalSection, ExitProcess,
    GetCurrentThreadId, GetExitCodeThread, GetStartupInfoW, InitializeCriticalSection,
    LeaveCriticalSection, ReleaseSemaphore, TryEnterCriticalSection, WaitForSingleObject,
    CRITICAL_SECTION, STARTUPINFOW,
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
/// Longer than anything here takes, in milliseconds.
const TOO_LONG: u32 = 10_000;
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}

unsafe fn how_it_was_started() {
    let mut its: STARTUPINFOW = zeroed();
    // Whatever was there before is gone.
    its.dwX = 7;
    its.wShowWindow = 7;
    its.cbReserved2 = 7;
    let (_, error) = after!(GetStartupInfoW(&mut its));
    say!(
        "startup: error {error}, {} of {} bytes",
        its.cb,
        size_of::<STARTUPINFOW>()
    );
    say!(
        "  flags {:#x} show {} reserved bytes {}, place {} {} {} {}",
        its.dwFlags,
        its.wShowWindow,
        its.cbReserved2,
        its.dwX,
        its.dwY,
        its.dwXSize,
        its.dwYSize
    );
    say!(
        "  null: reserved {} desktop {} title {} reserved2 {}",
        its.lpReserved.is_null(),
        its.lpDesktop.is_null(),
        its.lpTitle.is_null(),
        its.lpReserved2.is_null()
    );
    let has = [its.hStdInput, its.hStdOutput, its.hStdError];
    let ours =
        [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| GetStdHandle(which));
    say!(
        "  its handles are the standard ones: {} {} {}",
        has[0] == ours[0],
        has[1] == ours[1],
        has[2] == ours[2]
    );
    say!(
        "  its handles are null: {} {} {}",
        has[0].is_null(),
        has[1].is_null(),
        has[2].is_null()
    )
}

static mut SECTION: CRITICAL_SECTION = unsafe { zeroed() };
unsafe fn section_is(text: &str) {
    let its = &*addr_of_mut!(SECTION);
    let owner = its.OwningThread as usize;
    let owner = if owner == 0 {
        "nobody"
    } else if owner == GetCurrentThreadId() as usize {
        "this thread"
    } else {
        "somebody else"
    };
    say!(
        "  {text}: count {} times {} owner {owner} semaphore {} spins {:#x}",
        its.LockCount,
        its.RecursionCount,
        its.LockSemaphore.is_null(),
        its.SpinCount
    )
}
/// Another thread tries, and says whether it could.
unsafe extern "system" fn tries(_: *mut c_void) -> u32 {
    let its = TryEnterCriticalSection(addr_of_mut!(SECTION));
    if its != 0 {
        LeaveCriticalSection(addr_of_mut!(SECTION))
    }
    its as u32
}
unsafe fn somebody_else_tries() {
    let thread = CreateThread(null(), 0, Some(tries), null(), 0, null_mut());
    let mut said = BEFORE;
    let ended = WaitForSingleObject(thread, TOO_LONG);
    GetExitCodeThread(thread, &mut said);
    CloseHandle(thread);
    say!("  another thread tries: {said}, wait {ended:#x}")
}
unsafe fn a_section() {
    let its = addr_of_mut!(SECTION);
    let (_, error) = after!(InitializeCriticalSection(its));
    say!(
        "section: error {error}, null: no debug information {}",
        (*its).DebugInfo.is_null()
    );
    section_is("made");
    let (_, error) = after!(EnterCriticalSection(its));
    section_is("entered");
    say!("  error {error}");
    somebody_else_tries();
    EnterCriticalSection(its);
    section_is("entered twice");
    LeaveCriticalSection(its);
    section_is("left once");
    somebody_else_tries();
    let (_, error) = after!(LeaveCriticalSection(its));
    section_is("left twice");
    say!("  error {error}");
    somebody_else_tries();
    let (done, error) = after!(TryEnterCriticalSection(its));
    say!("  it tries itself: {done} error {error}");
    LeaveCriticalSection(its);
    let (_, error) = after!(DeleteCriticalSection(its));
    section_is("deleted");
    say!("  error {error}")
}

unsafe fn semaphores() {
    let take = |its| WaitForSingleObject(its, 0);
    for (first, most) in [
        (1, 1),
        (0, 1),
        (2, 1),
        (-1, 1),
        (0, 0),
        (0, i32::MAX),
        (0, -1),
    ] {
        let (its, error) = after!(CreateSemaphoreA(null(), first, most, null()));
        say!(
            "semaphore with {first} of {most}: null {} error {error}",
            its.is_null()
        );
        if !its.is_null() {
            CloseHandle(its);
        }
    }
    let its = CreateSemaphoreA(null(), 1, 1, null());
    say!("  taken: {:#x} {:#x}", take(its), take(its));
    for count in [0, -1, 2, 1, 1] {
        let mut before = BEFORE as i32;
        let (done, error) = after!(ReleaseSemaphore(its, count, &mut before));
        say!("  given {count}: {done} error {error} before {before}")
    }
    let (done, error) = after!(ReleaseSemaphore(its, 1, null_mut()));
    say!("  given 1, and nobody wants the count: {done} error {error}");
    CloseHandle(its);
    let (done, error) = after!(ReleaseSemaphore(null_mut(), 1, null_mut()));
    say!("  no semaphore: {done} error {error}")
}

/// "LOAD_LIBRARY_SEARCH_SYSTEM32".
const SYSTEM32: u32 = 0x800;
unsafe fn libraries() {
    let known = GetModuleHandleW(w!("kernel32.dll"));
    for (text, name) in [
        ("kernel32.dll", s!("kernel32.dll")),
        ("KERNEL32", s!("KERNEL32")),
        ("ntdll.dll", s!("ntdll.dll")),
        ("nobody.dll", s!("nobody.dll")),
        ("an empty name", s!("")),
        ("no name", null()),
    ] {
        for flags in [0, SYSTEM32] {
            let (its, error) = after!(LoadLibraryExA(name, null_mut(), flags));
            say!(
                "library {text}, flags {flags:#x}: null {} error {error}, kernel32's {}",
                its.is_null(),
                its == known
            )
        }
    }
    let (its, error) = after!(LoadLibraryExA(s!("kernel32.dll"), 8 as HANDLE, SYSTEM32));
    say!("library with a file: null {} error {error}", its.is_null());
}

/// All of them have at most eleven arguments, and take any of these for one that means nothing.
type Eleven = unsafe extern "system" fn(
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
) -> i32;
unsafe fn by_their_names() {
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let all: [(&str, PCSTR); 6] = [
        ("NtDeviceIoControlFile", s!("NtDeviceIoControlFile")),
        ("NtSetInformationFile", s!("NtSetInformationFile")),
        (
            "NtQueryVolumeInformationFile",
            s!("NtQueryVolumeInformationFile"),
        ),
        ("NtQueryDirectoryFile", s!("NtQueryDirectoryFile")),
        ("NtQuerySystemInformation", s!("NtQuerySystemInformation")),
        ("NtQueryInformationProcess", s!("NtQueryInformationProcess")),
    ];
    for (nth, (text, name)) in all.into_iter().enumerate() {
        let Some(its) = GetProcAddress(ntdll, name) else {
            say!("{text}: it isn't there, error {}", GetLastError());
            continue;
        };
        let its: Eleven = transmute(its);
        // A result goes here, for those that want a place for it. No class has this number.
        let mut to = [0usize; 8];
        let to = to.as_mut_ptr() as usize;
        const NO_CLASS: usize = 0x7fff_0000;
        let ((said, error), what) = match nth {
            1 | 2 => (
                after!(its(0, to, to, 64, NO_CLASS, 0, 0, 0, 0, 0, 0)),
                "no file, no class",
            ),
            0 => (after!(its(0, 0, 0, 0, to, 0, 0, 0, 0, 0, 0)), "no file"),
            3 => (after!(its(0, 0, 0, 0, to, to, 64, 1, 0, 0, 0)), "no file"),
            4 => (
                after!(its(NO_CLASS, to, 64, 0, 0, 0, 0, 0, 0, 0, 0)),
                "no class",
            ),
            _ => (
                after!(its(0, NO_CLASS, to, 64, 0, 0, 0, 0, 0, 0, 0)),
                "no process, no class",
            ),
        };
        say!("{text}, {what}: {said:#x} error {error}")
    }
    // The same function under the same name in both.
    let kernel32 = GetModuleHandleW(w!("kernel32.dll"));
    for (text, name) in [
        ("VerSetConditionMask", s!("VerSetConditionMask")),
        ("RtlUnwindEx", s!("RtlUnwindEx")),
    ] {
        let [here, there] = [ntdll, kernel32].map(|its| GetProcAddress(its, name));
        let same = here.map(|its| its as usize) == there.map(|its| its as usize);
        say!(
            "{text}: ntdll {} kernel32 {} the same place {same}",
            here.is_some(),
            there.is_some()
        )
    }
}

unsafe fn how_windows_was_started() {
    // Not every image has this library.
    let (user32, error) = after!(LoadLibraryExW(w!("user32.dll"), null_mut(), SYSTEM32));
    if user32.is_null() {
        return say!("user32.dll: it isn't there, error {error}");
    }
    let Some(its) = GetProcAddress(user32, s!("GetSystemMetrics")) else {
        return say!("GetSystemMetrics: it isn't there, error {}", GetLastError());
    };
    let its: unsafe extern "system" fn(i32) -> i32 = transmute(its);
    // `SM_CLEANBOOT`, and one that means nothing.
    for (text, which) in [("a clean start", 67), ("no number", 9999), ("below 0", -1)] {
        let (said, error) = after!(its(which));
        say!("metrics, {text}: {said} error {error}")
    }
}

unsafe fn no_socket() {
    let (its, error) = after!(socket(99, 1, 0));
    say!(
        "a socket before anybody has begun: none {} error {error}",
        its == INVALID_SOCKET
    );
    let mut to: WSADATA = zeroed();
    say!("WSAStartup: {}", WSAStartup(0x0202, &mut to));
    for (text, family, kind) in [("no family", 99, 1), ("no kind", 2, 99)] {
        let (its, error) = after!(socket(family, kind, 0));
        say!(
            "a socket of {text}: none {} error {error}, {}",
            its == INVALID_SOCKET,
            WSAGetLastError()
        )
    }
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        how_it_was_started();
        a_section();
        semaphores();
        libraries();
        by_their_names();
        how_windows_was_started();
        no_socket();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

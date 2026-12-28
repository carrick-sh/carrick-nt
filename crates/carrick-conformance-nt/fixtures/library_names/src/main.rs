//! Clean-room x86_64 Windows console fixture asking how libraries and functions are
//! found by name.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w, PCSTR, PCWSTR};
use windows_sys::Win32::Foundation::{FreeLibrary, GetLastError, SetLastError, HMODULE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, GetProcAddress, LoadLibraryExW, LoadLibraryW,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryA, GetSystemDirectoryW};
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcessId};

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

/// `LOAD_LIBRARY_SEARCH_SYSTEM32`.
const SYSTEM32: u32 = 0x800;

unsafe fn address(library: HMODULE, name: PCSTR) -> usize {
    GetProcAddress(library, name).map_or(0, |its| its as usize)
}
unsafe fn libraries() {
    let known = GetModuleHandleW(w!("kernel32.dll"));
    say!("kernel32.dll is there: {}", !known.is_null());
    for (name, wide) in [
        ("kernel32.dll", w!("kernel32.dll")),
        ("KERNEL32.DLL", w!("KERNEL32.DLL")),
        ("kernel32", w!("kernel32")),
        ("kernel32.", w!("kernel32.")),
    ] {
        let (handle, error) = after!(GetModuleHandleW(wide));
        say!(
            "GetModuleHandleW({}): the same: {}, error {:#x}",
            name,
            handle == known,
            error
        );
        let (loaded, error) = after!(LoadLibraryW(wide));
        say!(
            "  LoadLibraryW: the same: {}, error {:#x}",
            loaded == known,
            error
        );
        let (loaded, error) = after!(LoadLibraryExW(wide, null_mut(), SYSTEM32));
        say!(
            "  only in the system's folder: the same: {}, error {:#x}",
            loaded == known,
            error
        );
    }
    let mut path = [0u16; 300];
    let folder = GetSystemDirectoryW(path.as_mut_ptr(), 260) as usize;
    let name = "\\kernel32.dll\0";
    for (to, from) in path[folder..].iter_mut().zip(name.bytes()) {
        *to = from.into();
    }
    say!(
        "by its whole path: the same: {}",
        LoadLibraryExW(path.as_ptr(), null_mut(), 0) == known
    );
    let missing: [(&str, PCWSTR); 3] = [
        ("one that nobody has", w!("carrick-has-no-such-library.dll")),
        ("an empty name", w!("")),
        (
            "one in a folder that isn't there",
            w!("C:\\carrick-no-such-folder\\a.dll"),
        ),
    ];
    for (name, wide) in missing {
        let (handle, error) = after!(GetModuleHandleW(wide));
        say!("{}: is null: {}, error {}", name, handle.is_null(), error);
        let (loaded, error) = after!(LoadLibraryExW(wide, null_mut(), 0));
        say!(
            "  loading it: is null: {}, error {}",
            loaded.is_null(),
            error
        );
        let (loaded, error) = after!(LoadLibraryExW(wide, null_mut(), SYSTEM32));
        say!(
            "  only in the system's folder: is null: {}, error {}",
            loaded.is_null(),
            error
        );
    }
    let (loaded, error) = after!(LoadLibraryExW(null(), null_mut(), 0));
    say!("no name: is null: {}, error {}", loaded.is_null(), error);
    let (loaded, error) = after!(LoadLibraryExW(w!("kernel32.dll"), null_mut(), 0x8000_0000));
    say!(
        "a flag that isn't one: is null: {}, error {}",
        loaded.is_null(),
        error
    );
    let me = GetModuleHandleW(null());
    say!(
        "my own file is there: {}",
        !me.is_null() && (me as *const u16).read() == 0x5a4d
    );
    let (yes, error) = after!(FreeLibrary(known));
    say!("giving one back: {} error {:#x}", yes, error);
    let (yes, error) = after!(FreeLibrary(null_mut()));
    say!("giving null back: {} error {}", yes, error);
}
unsafe fn functions() {
    let kernel32 = GetModuleHandleW(w!("kernel32.dll"));
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let (found, error) = after!(address(kernel32, s!("GetCurrentProcessId")));
    say!("a function: found: {}, error {:#x}", found != 0, error);
    let its: Option<unsafe extern "system" fn() -> u32> = core::mem::transmute(found);
    let same = its.map(|its| its() == GetCurrentProcessId());
    say!("  it does the same: {}", same == Some(true));
    say!(
        "  twice at one address: {}",
        found == address(kernel32, s!("GetCurrentProcessId"))
    );
    for (name, wanted) in [
        ("in small letters", s!("getcurrentprocessid")),
        ("one that nobody has", s!("CarrickHasNoSuchFunction")),
        ("an empty name", s!("")),
    ] {
        let (found, error) = after!(address(kernel32, wanted));
        say!("{}: {} error {}", name, found, error);
    }
    let (found, error) = after!(address(kernel32, core::ptr::without_provenance(0xfff0)));
    say!("the number 0xfff0: {} error {}", found, error);
    let (found, error) = after!(address(null_mut(), s!("CarrickHasNoSuchFunction")));
    say!("no library: {} error {}", found, error);
    say!("a function that lives in ntdll: {}", {
        let (here, there) = (s!("RtlUnwindEx"), s!("RtlUnwindEx"));
        let (here, there) = (address(kernel32, here), address(ntdll, there));
        if here == there {
            "the same address"
        } else {
            "two addresses"
        }
    });
}
/// What a Go program asks for by name. Without some of these it goes another way.
unsafe fn what_go_wants() {
    for (library, wide) in [
        ("bcryptprimitives.dll", w!("bcryptprimitives.dll")),
        ("winmm.dll", w!("winmm.dll")),
        ("powrprof.dll", w!("powrprof.dll")),
        ("ws2_32.dll", w!("ws2_32.dll")),
        ("advapi32.dll", w!("advapi32.dll")),
    ] {
        let (its, error) = after!(LoadLibraryExW(wide, null_mut(), SYSTEM32));
        say!(
            "{}: is there: {}, error {:#x}",
            library,
            !its.is_null(),
            error
        );
    }
    let random = LoadLibraryExW(w!("bcryptprimitives.dll"), null_mut(), SYSTEM32);
    let fills = address(random, s!("ProcessPrng"));
    say!("ProcessPrng: found: {}", fills != 0);
    let fills: Option<unsafe extern "system" fn(*mut u8, usize) -> i32> =
        core::mem::transmute(fills);
    if let Some(fills) = fills {
        let mut bytes = [0u8; 64];
        let (yes, error) = after!(fills(bytes.as_mut_ptr(), 48));
        say!("  48 bytes: {} error {:#x}", yes, error);
        // 32 of them can't all be 0, unless nobody has written them.
        say!(
            "  it wrote the first 32: {}",
            bytes[..32].iter().any(|byte| *byte != 0)
        );
        say!(
            "  and nothing behind the last: {}",
            bytes[48..].iter().all(|byte| *byte == 0)
        );
        say!("  no bytes: {}", fills(null_mut(), 0));
    }
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    for (name, wanted) in [
        (
            "NtCreateWaitCompletionPacket",
            s!("NtCreateWaitCompletionPacket"),
        ),
        (
            "NtAssociateWaitCompletionPacket",
            s!("NtAssociateWaitCompletionPacket"),
        ),
        (
            "NtCancelWaitCompletionPacket",
            s!("NtCancelWaitCompletionPacket"),
        ),
        ("RtlGetCurrentPeb", s!("RtlGetCurrentPeb")),
        ("RtlGetVersion", s!("RtlGetVersion")),
    ] {
        say!("{}: found: {}", name, address(ntdll, wanted) != 0);
    }
}
unsafe fn paths() {
    let mut small = [0xffu8; 300];
    let (needs, error) = after!(GetSystemDirectoryA(small.as_mut_ptr(), 0));
    say!(
        "the system's folder needs {} bytes, error {:#x}",
        needs,
        error
    );
    let (len, error) = after!(GetSystemDirectoryA(small.as_mut_ptr(), 260));
    let name = core::str::from_utf8(&small[..(len as usize).min(300)]);
    say!(
        "  it's {} of {} bytes, error {:#x}",
        name.unwrap_or("no text"),
        len,
        error
    );
    let mut path = [0xffffu16; 600];
    let (len, error) = after!(GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 600));
    let len = len as usize;
    let ends_so = "\\library_names.exe"
        .encode_utf16()
        .eq(path[len.saturating_sub(18)..len].iter().copied());
    say!(
        "my own file: ends with my name: {}, error {:#x}",
        ends_so,
        error
    );
    say!("  a zero is behind it: {}", path[len] == 0);
    path[5] = 0xffff;
    let (said, error) = after!(GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 5));
    say!(
        "  room for 5: {} error {}, ends with a zero: {}, and nothing behind it: {}",
        said,
        error,
        path[4] == 0,
        path[5] == 0xffff
    );
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        libraries();
        functions();
        what_go_wants();
        paths();
        ExitProcess(0);
    }
}

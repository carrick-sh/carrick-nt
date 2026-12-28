//! Clean-room x86_64 Windows console fixture asking the small things that a program with Rust's
//! standard library asks: text in UTF-8, errors for a status, and libraries with the names of API sets.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature. `RtlNtStatusToDosError` is on Microsoft Learn among the
//!   functions of `winternl.h`.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w};
use windows_sys::Win32::Foundation::{GetLastError, RtlNtStatusToDosError, SetLastError, HMODULE};
use windows_sys::Win32::Globalization::{
    lstrlenW, GetACP, MultiByteToWideChar, WideCharToMultiByte, CP_ACP, CP_UTF8,
    MB_ERR_INVALID_CHARS, WC_ERR_INVALID_CHARS,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetConsoleOutputCP, GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::IsDebuggerPresent;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleA, GetModuleHandleW, GetProcAddress, LoadLibraryA, LoadLibraryExW, LoadLibraryW,
    LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, ExitProcess, SetThreadStackGuarantee, WaitForSingleObjectEx,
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

unsafe fn wide(question: &str, how: u32, page: u32, from: &[u8], len: i32, room: i32) {
    let mut to = [0x2du16; 16];
    let place = if room == 0 {
        null_mut()
    } else {
        to.as_mut_ptr()
    };
    SetLastError(BEFORE);
    let got = MultiByteToWideChar(page, how, from.as_ptr(), len, place, room);
    let error = GetLastError();
    say!("{}: {} error {} {:x?}", question, got, error, &to[..8]);
}
unsafe fn narrow(question: &str, how: u32, page: u32, from: &[u16], len: i32, room: i32) {
    let mut to = [0x2du8; 16];
    let place = if room == 0 {
        null_mut()
    } else {
        to.as_mut_ptr()
    };
    SetLastError(BEFORE);
    let from = from.as_ptr();
    let got = WideCharToMultiByte(page, how, from, len, place, room, null(), null_mut());
    let error = GetLastError();
    say!("{}: {} error {} {:x?}", question, got, error, &to[..12]);
}
unsafe fn texts() {
    const STRICT: u32 = MB_ERR_INVALID_CHARS;
    // One, two, three and four bytes.
    let good = b"a\xc3\xa9\xe2\x82\xac\xf0\x9f\xa6\x80\0";
    wide("UTF-8 becomes UTF-16", STRICT, CP_UTF8, good, 10, 16);
    wide("  up to its zero", STRICT, CP_UTF8, good, -1, 16);
    wide("  how much room does it need", STRICT, CP_UTF8, good, 10, 0);
    wide("  with too little room", STRICT, CP_UTF8, good, 10, 3);
    wide(
        "  with room for half of a pair",
        STRICT,
        CP_UTF8,
        good,
        10,
        4,
    );
    wide("  no bytes", STRICT, CP_UTF8, good, 0, 16);
    wide("  a length of -2", STRICT, CP_UTF8, good, -2, 16);
    wide("  a flag that nobody has", 0x4000, CP_UTF8, good, 10, 16);
    wide("  a code page that nobody has", 0, 9_999, good, 10, 16);
    for (question, bad) in [
        ("a byte that begins nothing", &b"a\xffb"[..]),
        ("one that goes on with nothing", b"a\x80b"),
        ("the end is missing", b"a\xe2\x82"),
        ("the end is missing, and then a letter", b"a\xe2\x82b"),
        ("half of a pair", b"a\xed\xa0\x80b"),
        ("a zero in two bytes", b"a\xc0\x80b"),
        ("behind the last letter", b"a\xf4\x90\x80\x80b"),
    ] {
        wide(question, STRICT, CP_UTF8, bad, bad.len() as i32, 16);
        wide("  if that's allowed", 0, CP_UTF8, bad, bad.len() as i32, 16);
    }
    const EXACT: u32 = WC_ERR_INVALID_CHARS;
    let good = [0x61, 0xe9, 0x20ac, 0xd83e, 0xdd80, 0];
    narrow("UTF-16 becomes UTF-8", EXACT, CP_UTF8, &good, 5, 16);
    narrow("  up to its zero", EXACT, CP_UTF8, &good, -1, 16);
    narrow("  how much room does it need", EXACT, CP_UTF8, &good, 5, 0);
    narrow("  with too little room", EXACT, CP_UTF8, &good, 5, 7);
    narrow("  no letters", EXACT, CP_UTF8, &good, 0, 16);
    for (question, bad) in [
        ("the first half of a pair", [0x61, 0xd83e, 0x62]),
        ("the second half", [0x61, 0xdd80, 0x62]),
    ] {
        narrow(question, EXACT, CP_UTF8, &bad, 3, 16);
        narrow("  if that's allowed", 0, CP_UTF8, &bad, 3, 16);
    }
    narrow(
        "a letter for the machine's own code page",
        0,
        CP_ACP,
        &good,
        2,
        16,
    );
    say!("the machine's own code page: {}", GetACP());
    SetLastError(BEFORE);
    say!(
        "the console's: {} error {}",
        GetConsoleOutputCP(),
        GetLastError()
    );
    say!(
        "how long is a text: {}, and null: {}",
        lstrlenW(w!("four")),
        lstrlenW(null())
    );
}
/// The status that `ntdll` gives, and what Win32 makes of it.
unsafe fn errors() {
    for status in [
        0u32,
        0x80,
        0x102,
        0x103,
        0x4000_0000,
        0x8000_0001,
        0x8000_0002,
        0x8000_0005,
        0x8000_0006,
        0x8000_001a,
        0xc000_0001,
        0xc000_0002,
        0xc000_0003,
        0xc000_0004,
        0xc000_0005,
        0xc000_0006,
        0xc000_0008,
        0xc000_000d,
        0xc000_000e,
        0xc000_000f,
        0xc000_0011,
        0xc000_0017,
        0xc000_0018,
        0xc000_001a,
        0xc000_001d,
        0xc000_0022,
        0xc000_0023,
        0xc000_0024,
        0xc000_002d,
        0xc000_0033,
        0xc000_0034,
        0xc000_0035,
        0xc000_003a,
        0xc000_0043,
        0xc000_0045,
        0xc000_004a,
        0xc000_004b,
        0xc000_0056,
        0xc000_007f,
        0xc000_009a,
        0xc000_009f,
        0xc000_00a0,
        0xc000_00a2,
        0xc000_00b0,
        0xc000_00b1,
        0xc000_00ba,
        0xc000_00bb,
        0xc000_0101,
        0xc000_0103,
        0xc000_0120,
        0xc000_0121,
        0xc000_0135,
        0xc000_0139,
        0xc000_014b,
        0xc000_0194,
        0xc000_0225,
        0xc000_0602,
        0xc0ff_ffff,
        0x8007_0002,
        0x1234,
    ] {
        SetLastError(BEFORE);
        let error = RtlNtStatusToDosError(status as i32);
        say!(
            "the error for {:#x}: {}, and the last one is {}",
            status,
            error,
            GetLastError()
        );
    }
}
unsafe fn same(what: &str, its: HMODULE, as_what: &str, other: HMODULE) {
    say!(
        "  {} is {}: {}",
        what,
        as_what,
        !its.is_null() && its == other
    );
}
unsafe fn libraries() {
    let kernel32 = GetModuleHandleW(w!("kernel32.dll"));
    let base = GetModuleHandleW(w!("kernelbase.dll"));
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    say!("kernelbase.dll: is there: {}", !base.is_null());
    say!(
        "by a short name: is there: {}",
        GetModuleHandleA(s!("kernel32")) == kernel32
    );
    say!(
        "loaded by a short name: {}",
        LoadLibraryA(s!("kernel32.dll")) == kernel32
    );
    for (question, name) in [
        (
            "api-ms-win-core-synch-l1-2-0.dll",
            w!("api-ms-win-core-synch-l1-2-0.dll"),
        ),
        ("  without .dll", w!("api-ms-win-core-synch-l1-2-0")),
        ("  in large letters", w!("API-MS-WIN-CORE-SYNCH-L1-2-0.DLL")),
        (
            "  with a last number that is too high",
            w!("api-ms-win-core-synch-l1-2-99.dll"),
        ),
        (
            "  with the middle one too high",
            w!("api-ms-win-core-synch-l1-99-0.dll"),
        ),
        (
            "  with the first one too high",
            w!("api-ms-win-core-synch-l99-1-0.dll"),
        ),
        (
            "  without a last number",
            w!("api-ms-win-core-synch-l1-2.dll"),
        ),
        (
            "api-ms-win-core-nobody-l1-1-0.dll",
            w!("api-ms-win-core-nobody-l1-1-0.dll"),
        ),
        (
            "ext-ms-win-nobody-l1-1-0.dll",
            w!("ext-ms-win-nobody-l1-1-0.dll"),
        ),
        (
            "api-ms-win-core-file-l1-1-0.dll",
            w!("api-ms-win-core-file-l1-1-0.dll"),
        ),
        (
            "api-ms-win-core-heap-l1-1-0.dll",
            w!("api-ms-win-core-heap-l1-1-0.dll"),
        ),
        (
            "api-ms-win-crt-runtime-l1-1-0.dll",
            w!("api-ms-win-crt-runtime-l1-1-0.dll"),
        ),
        ("vcruntime140.dll", w!("vcruntime140.dll")),
        ("ucrtbase.dll", w!("ucrtbase.dll")),
    ] {
        SetLastError(BEFORE);
        let there = GetModuleHandleW(name);
        say!(
            "{}: is there: {} error {}",
            question,
            !there.is_null(),
            GetLastError()
        );
        for (how, load) in [
            (
                "  loaded",
                LoadLibraryW as unsafe extern "system" fn(_) -> _,
            ),
            ("  loaded from the system's folder", from_the_system),
        ] {
            SetLastError(BEFORE);
            let its: HMODULE = load(name);
            say!("{}: {} error {}", how, !its.is_null(), GetLastError());
            same("it", its, "kernelbase.dll", base);
            same("it", its, "kernel32.dll", kernel32);
        }
    }
    for (question, name) in [
        ("WaitOnAddress", s!("WaitOnAddress")),
        ("HeapAlloc", s!("HeapAlloc")),
        ("Sleep", s!("Sleep")),
    ] {
        let find = |its: HMODULE| GetProcAddress(its, name).map_or(0, |at| at as usize);
        let set = LoadLibraryW(w!("api-ms-win-core-synch-l1-2-0.dll"));
        say!(
            "{}: in kernel32 {}, in kernelbase {}, in ntdll {}, in the set {}, the same in both {}",
            question,
            find(kernel32) != 0,
            find(base) != 0,
            find(ntdll) != 0,
            find(set) != 0,
            find(kernel32) == find(base)
        );
    }
}
unsafe extern "system" fn from_the_system(name: *const u16) -> HMODULE {
    LoadLibraryExW(name, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
}
unsafe fn small_ones() {
    SetLastError(BEFORE);
    say!(
        "a debugger is there: {} error {}",
        IsDebuggerPresent(),
        GetLastError()
    );
    for wants in [0u32, 0x5000, 1, 0x4000_0000, 0] {
        let mut bytes = wants;
        SetLastError(BEFORE);
        let done = SetThreadStackGuarantee(&mut bytes);
        say!(
            "{:#x} bytes of the stack for the worst case: {} error {}, before it was {:#x}",
            wants,
            done,
            GetLastError(),
            bytes
        );
    }
    let event = CreateEventW(null(), 0, 0, null());
    for alertable in [0, 1] {
        SetLastError(BEFORE);
        let end = WaitForSingleObjectEx(event, 20, alertable);
        say!(
            "a wait of 20 ms, alertable {}: {:#x} error {}",
            alertable,
            end,
            GetLastError()
        );
    }
    SetLastError(BEFORE);
    let end = WaitForSingleObjectEx(null_mut::<c_void>(), 20, 0);
    say!("a wait for null: {:#x} error {}", end, GetLastError());
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        texts();
        errors();
        libraries();
        small_ones();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

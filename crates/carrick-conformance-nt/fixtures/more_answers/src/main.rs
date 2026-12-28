//! Clean-room x86_64 Windows console fixture asking what else a Go program asks before and
//! after its first line: all of its environment at once, a line for a console, whether errors are
//! reported to a person, what the CPU can do, a thread's priority, a timer with a short name, which
//! Windows it is, a library that nobody has loaded yet, and an end that nobody can stop.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function but one is a documented one, called through its public signature.
//! - The one is `RtlGetCurrentPeb`. No page of Microsoft's for programs describes it. We know it, and the bit that this program
//!   sets in the process's block, from Go's own source (BSD licence): `src/runtime/os_windows.go`, in
//!   `loadOptionalSyscalls` and `initLongPathSupport`.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right. The variables of the environment aren't the same on two machines, so it only says how they lie.
//!
//! With the word `fail-fast` or `fail-fast-record` it ends with `RaiseFailFastException`, and its exit
//! code is the answer. Whoever is asked before that says so.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w};
use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, WriteConsoleW, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RaiseFailFastException, SetUnhandledExceptionFilter,
    EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::{
    FreeEnvironmentStringsW, GetCommandLineW, GetEnvironmentStringsW, GetEnvironmentVariableW,
};
use windows_sys::Win32::System::ErrorReporting::{WerGetFlags, WerSetFlags};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW};
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryW, OSVERSIONINFOW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerW, ExitProcess, GetCurrentProcess, GetCurrentThread,
    IsProcessorFeaturePresent, SetThreadPriority, SetWaitableTimer, WaitForSingleObject,
};

// `CreateWaitableTimerA`: windows-sys has only the other one.
#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn CreateWaitableTimerA(security: *const u8, stays: i32, name: *const u8) -> HANDLE;
}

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

/// How long a text is, without its zero.
unsafe fn len(text: *const u16) -> usize {
    let mut len = 0;
    while *text.add(len) != 0 {
        len += 1;
    }
    len
}
const EQUALS: u16 = b'=' as u16;
const ROOM: usize = 2048;
/// Too long for the stack. Only the first thread uses them.
static mut NAME: [u16; ROOM] = [0; ROOM];
static mut VALUE: [u16; ROOM] = [0; ROOM];

unsafe fn environment() {
    SetLastError(BEFORE);
    let first = GetEnvironmentStringsW();
    say!(
        "the environment is there: {} error {}",
        !first.is_null(),
        GetLastError()
    );
    let (mut count, mut hidden, mut with_equals, mut found, mut same) = (0, 0, 0, 0, 0);
    let mut one = first;
    while *one != 0 {
        let whole = len(one);
        // A name may begin with `=`: these are for the command line's current folders.
        let equals = (1..whole).find(|at| *one.add(*at) == EQUALS);
        count += 1;
        hidden += (*one == EQUALS) as u32;
        with_equals += equals.is_some() as u32;
        if let Some(at) = equals {
            let (name, value) = (&mut *(&raw mut NAME), &mut *(&raw mut VALUE));
            for (to, from) in name.iter_mut().zip(0..at) {
                *to = *one.add(from);
            }
            name[at] = 0;
            let got = GetEnvironmentVariableW(name.as_ptr(), value.as_mut_ptr(), ROOM as u32);
            let its = one.add(at + 1);
            if got as usize == len(its) {
                found += 1;
                same += (0..got as usize).all(|nth| value[nth] == *its.add(nth)) as u32;
            }
        }
        one = one.add(whole + 1);
    }
    say!("  there is one at least: {}", count > 0);
    say!("  each has a name and a value: {}", with_equals == count);
    say!(
        "  each is found by its name: {}",
        found == count && same == count
    );
    say!("  one begins with an equals sign: {}", hidden > 0);

    // Whether it's a copy.
    let letter = *first;
    *first = b'~' as u16;
    let second = GetEnvironmentStringsW();
    say!("again: at the same place: {}", first == second);
    say!(
        "  what the program has changed in the first is in the second: {}",
        *second != letter
    );
    SetLastError(BEFORE);
    let gone = FreeEnvironmentStringsW(first);
    say!("give the first one back: {} error {}", gone, GetLastError());
    say!("  the second is still there: {}", *second == letter);
    say!(
        "give the second one back: {}",
        FreeEnvironmentStringsW(second)
    );
    SetLastError(BEFORE);
    let gone = FreeEnvironmentStringsW(null());
    say!("give null back: {} error {}", gone, GetLastError());
}

unsafe fn console() {
    let text = [b'c' as u16, b'o' as u16, b'n' as u16];
    let event = CreateEventW(null(), 1, 0, null());
    let closed = CreateEventW(null(), 1, 0, null());
    CloseHandle(closed);
    for (question, to, count) in [
        (
            "a line for a console, to my output",
            GetStdHandle(STD_OUTPUT_HANDLE),
            3,
        ),
        ("  of no letters", GetStdHandle(STD_OUTPUT_HANDLE), 0),
        ("  to null", null_mut(), 3),
        ("  to -1", INVALID_HANDLE_VALUE, 3),
        ("  to an event", event, 3),
        ("  to a handle that is closed", closed, 3),
    ] {
        let mut written = BEFORE;
        SetLastError(BEFORE);
        let done = WriteConsoleW(to, text.as_ptr().cast(), count, &mut written, null());
        say!(
            "{}: {} error {} written {}",
            question,
            done,
            GetLastError(),
            written
        );
    }
}

unsafe fn reports() {
    let ours = GetCurrentProcess();
    let flags = |question: &str| {
        let mut flags = BEFORE;
        let done = WerGetFlags(ours, &mut flags);
        say!("{}: {:#x} flags {:#x}", question, done, flags);
    };
    flags("how errors are reported");
    // Each flag of Microsoft's page, then what Go sets, then one that isn't there.
    for its in [
        1u32,
        2,
        4,
        8,
        0x10,
        0x20,
        0x40,
        0x80,
        0x100,
        0x20,
        0x8000_0000,
        0,
    ] {
        say!("  set {:#x}: {:#x}", its, WerSetFlags(its));
        flags("    now");
    }
    let mut its = BEFORE;
    let done = WerGetFlags(null_mut(), &mut its);
    say!("  of null: {:#x} flags {:#x}", done, its);
}

unsafe fn cpu() {
    // Those that every CPU of 64 bits has, and numbers that nobody uses. What else there is depends on the machine.
    for (question, feature) in [
        ("cmpxchg8b", 2),
        ("MMX", 3),
        ("SSE", 6),
        ("rdtsc", 8),
        ("SSE2", 10),
        ("the number 200", 200),
        ("the highest number", u32::MAX),
    ] {
        SetLastError(BEFORE);
        let there = IsProcessorFeaturePresent(feature);
        say!(
            "the CPU has {}: {} error {}",
            question,
            there,
            GetLastError()
        );
    }
}

unsafe fn priority() {
    let event = CreateEventW(null(), 1, 0, null());
    let me = GetCurrentThread();
    for (question, thread, to) in [
        ("my priority is the highest", me, 2),
        ("  the lowest", me, -2),
        ("  idle", me, -15),
        ("  time critical", me, 15),
        ("  3", me, 3),
        ("  normal", me, 0),
        ("  of null", null_mut(), 0),
        ("  of an event", event, 0),
    ] {
        SetLastError(BEFORE);
        let done = SetThreadPriority(thread, to);
        say!("{}: {} error {}", question, done, GetLastError());
    }
}

unsafe fn timers() {
    for (question, stays) in [("a timer that resets itself", 0), ("one that stays", 1)] {
        SetLastError(BEFORE);
        let timer = CreateWaitableTimerA(null(), stays, null());
        say!(
            "{}: {} error {}",
            question,
            !timer.is_null(),
            GetLastError()
        );
        say!("  it isn't set: {:#x}", WaitForSingleObject(timer, 0));
        // It's due at once.
        let due = -1i64;
        SetWaitableTimer(timer, &due, 0, None, null(), 0);
        let first = WaitForSingleObject(timer, u32::MAX);
        let second = WaitForSingleObject(timer, 0);
        say!("  it comes: {:#x}, and then: {:#x}", first, second);
        CloseHandle(timer);
    }
    // The same kind of thing as the one with a name of wide letters.
    let other = CreateWaitableTimerW(null(), 1, null());
    say!("the other function: {}", !other.is_null());
}

type TellsVersion = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
type TellsPeb = unsafe extern "system" fn() -> *mut u8;
unsafe fn windows() {
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let tells: Option<TellsVersion> =
        core::mem::transmute(GetProcAddress(ntdll, s!("RtlGetVersion")));
    if let Some(tells) = tells {
        // Its true length, then one that is too short, and none.
        for says in [size_of::<OSVERSIONINFOW>() as u32, 20, 0] {
            let mut its: OSVERSIONINFOW = zeroed();
            its.dwOSVersionInfoSize = says;
            its.szCSDVersion = [0xffff; 128];
            let status = tells(&mut its);
            say!(
                "which Windows, for {} bytes: {:#x}, {}.{}.{} platform {}",
                says,
                status,
                its.dwMajorVersion,
                its.dwMinorVersion,
                its.dwBuildNumber,
                its.dwPlatformId
            );
            say!(
                "  the length is {} now, and the text begins with {:#x} and ends with {:#x}",
                its.dwOSVersionInfoSize,
                its.szCSDVersion[0],
                its.szCSDVersion[127]
            );
        }
    }
    // Known from the same file of Go's: it calls this without an argument and gets the block's address.
    let tells: Option<TellsPeb> =
        core::mem::transmute(GetProcAddress(ntdll, s!("RtlGetCurrentPeb")));
    if let Some(tells) = tells {
        let its = tells();
        say!("the process's block: twice the same: {}", its == tells());
        // `BeingDebugged` in the documentation's `PEB`.
        say!("  a debugger is there: {}", *its.add(2));
        // Go sets this bit, so that long paths work (`IsLongPathAwareProcess` and `PebBitFieldOffset` in its
        // `src/runtime/os_windows.go`). Its comment there says that the bit isn't documented.
        let bits = its.add(3);
        let before = *bits;
        *bits = before | 0x80;
        say!(
            "  a bit in it can be set: {}",
            *tells().add(3) == before | 0x80
        );
    }
}

/// `LOAD_LIBRARY_SEARCH_SYSTEM32`.
const SYSTEM32: u32 = 0x800;
unsafe fn by_a_path() {
    // `library_names.exe` has heard that this isn't the library that is there. So what is it?
    for (name, file) in [
        ("kernel32.dll", "\\kernel32.dll\0"),
        ("ntdll.dll", "\\ntdll.dll\0"),
        ("bcryptprimitives.dll", "\\bcryptprimitives.dll\0"),
    ] {
        let mut path = [0u16; 300];
        let folder = GetSystemDirectoryW(path.as_mut_ptr(), 260) as usize;
        for (to, from) in path[folder..].iter_mut().zip(file.bytes()) {
            *to = from.into();
        }
        SetLastError(BEFORE);
        let there = GetModuleHandleW(path.as_ptr());
        let error = GetLastError();
        say!(
            "{} by its whole path: is there: {} error {}",
            name,
            !there.is_null(),
            error
        );
        SetLastError(BEFORE);
        let its = LoadLibraryExW(path.as_ptr(), null_mut(), 0);
        let error = GetLastError();
        say!("  loading it: {} error {}", !its.is_null(), error);
        // The folder counts, and not only the last name.
        let same = its == GetModuleHandleW(path[folder + 1..].as_ptr());
        say!("  the same as by its name: {}", same);
        if !its.is_null() {
            FreeLibrary(its);
        }
    }
}
unsafe fn a_new_library() {
    let name = w!("bcryptprimitives.dll");
    let there = || !GetModuleHandleW(name).is_null();
    say!("a library that nobody has loaded: is there: {}", there());
    let first = LoadLibraryExW(name, null_mut(), SYSTEM32);
    let second = LoadLibraryExW(name, null_mut(), SYSTEM32);
    say!("  it's loaded twice: the same: {}", first == second);
    say!("  it's there now: {}", there());
    SetLastError(BEFORE);
    say!(
        "  one is given back: {} error {}",
        FreeLibrary(first),
        GetLastError()
    );
    say!("    it's still there: {}", there());
    SetLastError(BEFORE);
    say!(
        "  the other one: {} error {}",
        FreeLibrary(first),
        GetLastError()
    );
    say!("    it's still there: {}", there());
    SetLastError(BEFORE);
    say!(
        "  once more: {} error {}",
        FreeLibrary(first),
        GetLastError()
    );
    SetLastError(BEFORE);
    let found = GetProcAddress(first, s!("ProcessPrng")).is_some();
    say!(
        "  a function of it: found: {} error {}",
        found,
        GetLastError()
    );
}

unsafe extern "system" fn first(what: *mut EXCEPTION_POINTERS) -> i32 {
    say!(
        "a handler is asked: {:#x}",
        (*(*what).ExceptionRecord).ExceptionCode
    );
    0 // EXCEPTION_CONTINUE_SEARCH
}
unsafe extern "system" fn last(what: *const EXCEPTION_POINTERS) -> i32 {
    say!(
        "the filter is asked: {:#x}",
        (*(*what).ExceptionRecord).ExceptionCode
    );
    1 // EXCEPTION_EXECUTE_HANDLER
}
unsafe fn fail_fast(has_record: bool) {
    AddVectoredExceptionHandler(1, Some(first));
    SetUnhandledExceptionFilter(Some(last));
    say!("nobody can stop this");
    let mut record: EXCEPTION_RECORD = zeroed();
    record.ExceptionCode = 0xe000_0042u32 as i32;
    let its = if has_record {
        &raw const record
    } else {
        null()
    };
    // FAIL_FAST_GENERATE_EXCEPTION_ADDRESS
    RaiseFailFastException(its, null(), 1);
    say!("it comes back");
}

/// The program's one word, if it has any.
unsafe fn has_word(word: &str) -> bool {
    let line = GetCommandLineW();
    let all = len(line);
    let word = word.as_bytes();
    all > word.len()
        && *line.add(all - word.len() - 1) == b' ' as u16
        && (0..word.len()).all(|nth| *line.add(all - word.len() + nth) == word[nth] as u16)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if has_word("fail-fast") {
            fail_fast(false)
        } else if has_word("fail-fast-record") {
            fail_fast(true)
        } else {
            environment();
            console();
            reports();
            cpu();
            priority();
            timers();
            windows();
            by_a_path();
            a_new_library();
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

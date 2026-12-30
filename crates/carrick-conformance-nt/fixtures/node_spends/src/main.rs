//! Clean-room x86_64 Windows console fixture asking what Node's program calls for a date, for the time and memory that it has used, and for its names: a list that threads share, a day out of a count of
//! time, the time of the process, the processor, a title, the machine's name and the whole path of a file.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right. What is another one on each machine, or in each run, it only compares.
//!
//! With no word it asks about lists, days, times and the processor. With a word it's another question: `title` the title of a console that isn't there, `host` the machine's name, `path` the whole
//! path of an open file. Two belong to exceptions and threads: `depth` how much of the stack an exception takes, and `elsewhere` what a thread has in its registers that was put elsewhere while it
//! waited.
//!
//! With `path` it makes its files without a word: a machine without files that can be written finds them there.

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::{s, w};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE,
    SYSTEMTIME,
};
use windows_sys::Win32::Networking::WinSock::{WSAGetLastError, WSAStartup, WSADATA};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetFinalPathNameByHandleW, GetTempPathW,
    RemoveDirectoryW, WriteFile, CREATE_ALWAYS, FILE_FLAG_BACKUP_SEMANTICS, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    FreeConsole, GetConsoleTitleW, GetStdHandle, SetConsoleTitleW, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, GetThreadContext, SetThreadContext, CONTEXT, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Kernel::{SLIST_ENTRY, SLIST_HEADER};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemInformation::{
    GetNativeSystemInfo, GetSystemInfo, GetSystemTimeAsFileTime, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, GetProcessTimes,
    InitializeSListHead, InterlockedFlushSList, InterlockedPushEntrySList, ResumeThread, SetEvent,
    SuspendThread, WaitForSingleObject, INFINITE,
};
use windows_sys::Win32::System::Time::FileTimeToSystemTime;

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(core::fmt::Error)? = byte;
            self.len += 1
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
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}

#[repr(C, align(16))]
struct Entry(SLIST_ENTRY, usize);
unsafe fn lists() {
    let mut head: SLIST_HEADER = zeroed();
    InitializeSListHead(&mut head);
    let mut all: [Entry; 3] = zeroed();
    let first = all.as_ptr() as usize;
    // Which entry it is, from 1 on, or 0.
    let nth = |its: *const SLIST_ENTRY| {
        if its.is_null() {
            0
        } else {
            (its as usize - first) / size_of::<Entry>() + 1
        }
    };
    let (its, error) = after!(InterlockedFlushSList(&mut head));
    say!("an empty list has the entry {} error {error}", nth(its));
    for one in 1..=3 {
        let entry = &raw mut all[one - 1].0;
        let (its, error) = after!(InterlockedPushEntrySList(&mut head, entry));
        say!(
            "  entry {one} comes before {}, and leads to {} error {error}",
            nth(its),
            nth((*entry).Next)
        );
    }
    let its = InterlockedFlushSList(&mut head);
    say!("  all of them, from {}", nth(its));
    let mut at = its.cast_const();
    while !at.is_null() {
        let next = (*at).Next;
        say!("    {} leads to {}", nth(at), nth(next));
        at = next
    }
    say!("  and then {}", nth(InterlockedFlushSList(&mut head)));
    let its = InterlockedPushEntrySList(&mut head, &mut all[1].0);
    say!("  one more comes before {}", nth(its));
    // A program may have a list that nobody has made: all zeros.
    let mut never_made: SLIST_HEADER = zeroed();
    let its = InterlockedPushEntrySList(&mut never_made, &mut all[2].0);
    let then = InterlockedFlushSList(&mut never_made);
    say!("a list of zeros: before {}, from {}", nth(its), nth(then));
}
unsafe fn days() {
    const DAY: u64 = 864_000_000_000;
    // From the first day of 1601 on.
    let years = |count: u64| count * 365 + count / 4 - count / 100 + count / 400;
    let since_1601 = |year: u64, day: u64| (years(year - 1601) + day) * DAY;
    for (what, time) in [
        ("the first moment", 0),
        ("one unit of time", 1),
        ("one unit before a millisecond", 9_999),
        ("one millisecond", 10_000),
        ("the last moment of a day", DAY - 1),
        ("the second day", DAY),
        ("1970", since_1601(1970, 0)),
        ("the 60th day of 2000", since_1601(2000, 59)),
        ("the 61st day of 2000", since_1601(2000, 60)),
        ("the last day of 2000", since_1601(2000, 365)),
        ("the 60th day of 1900", since_1601(1900, 59)),
        ("the 60th day of 2024", since_1601(2024, 59)),
        ("the last day of 2024", since_1601(2024, 365)),
        ("the 60th day of 2100", since_1601(2100, 59)),
        (
            "in 2026",
            since_1601(2026, 363) + 5 * DAY / 24 + 123 * 10_000 + 4_567,
        ),
        ("the last one", i64::MAX as u64),
        ("one more", 1 << 63),
        ("all bits", u64::MAX),
    ] {
        let from = FILETIME {
            dwLowDateTime: time as u32,
            dwHighDateTime: (time >> 32) as u32,
        };
        let mut to: SYSTEMTIME = zeroed();
        to.wYear = 7;
        let (done, error) = after!(FileTimeToSystemTime(&from, &mut to));
        say!(
            "{what}: {done} error {error}, {}-{}-{} which is {} of a week, {}:{}:{}.{}",
            to.wYear,
            to.wMonth,
            to.wDay,
            to.wDayOfWeek,
            to.wHour,
            to.wMinute,
            to.wSecond,
            to.wMilliseconds
        )
    }
}
unsafe fn times() {
    let one = |its: &FILETIME| u64::from(its.dwHighDateTime) << 32 | u64::from(its.dwLowDateTime);
    let asks = |process| {
        const UNTOUCHED: FILETIME = FILETIME {
            dwLowDateTime: 7,
            dwHighDateTime: 0,
        };
        let [mut began, mut ended, mut kernel, mut user] = [UNTOUCHED; 4];
        let (done, error) = after!(GetProcessTimes(
            process,
            &mut began,
            &mut ended,
            &mut kernel,
            &mut user
        ));
        (
            done,
            error,
            [began, ended, kernel, user].map(|its| one(&its)),
        )
    };
    let (done, error, [began, ended, kernel, user]) = asks(GetCurrentProcess());
    say!(
        "the times of this process: {done} error {error}, it has begun {}, its end {ended}",
        began > 7
    );
    let now = || {
        let mut its: FILETIME = zeroed();
        GetSystemTimeAsFileTime(&mut its);
        one(&its)
    };
    // 20 seconds.
    let until = now() + 200_000_000;
    let more = loop {
        let (_, _, [_, _, kernel_now, user_now]) = asks(GetCurrentProcess());
        if user_now > user && kernel_now >= kernel {
            break true;
        }
        if now() > until {
            break false;
        }
        for _ in 0..1_000_000 {
            asm!("nop")
        }
    };
    say!("  it works, and its own time grows {more}");
    let (done, error, [began, ..]) = asks(null_mut());
    say!("  of nobody: {done} error {error}, {began}");
}
unsafe fn processor() {
    let mut its: SYSTEM_INFO = zeroed();
    let mut native: SYSTEM_INFO = zeroed();
    GetSystemInfo(&mut its);
    SetLastError(BEFORE);
    GetNativeSystemInfo(&mut native);
    let error = GetLastError();
    let kind = native.Anonymous.Anonymous;
    say!(
        "the machine's own processor: architecture {} kind {} error {error}",
        kind.wProcessorArchitecture,
        native.dwProcessorType
    );
    let same = its.dwPageSize == native.dwPageSize
        && its.lpMinimumApplicationAddress == native.lpMinimumApplicationAddress
        && its.lpMaximumApplicationAddress == native.lpMaximumApplicationAddress
        && its.dwActiveProcessorMask == native.dwActiveProcessorMask
        && its.dwNumberOfProcessors == native.dwNumberOfProcessors
        && its.dwAllocationGranularity == native.dwAllocationGranularity
        && its.wProcessorLevel == native.wProcessorLevel
        && its.wProcessorRevision == native.wProcessorRevision;
    say!("  all else as for this program: {same}");
}

/// `==` for two slices wants `memcmp`, and nobody has that here.
fn same(one: &[u16], other: &[u16]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one == other)
}
/// A name in UTF-16 with its zero, shown in ASCII.
fn shown<'a>(from: &[u16], to: &'a mut [u8; 128]) -> &'a str {
    let mut len = 0;
    for (to, from) in to.iter_mut().zip(from.iter().take_while(|its| **its != 0)) {
        *to = if (0x20..0x7f).contains(from) {
            *from as u8
        } else {
            b'?'
        };
        len += 1
    }
    core::str::from_utf8(&to[..len]).unwrap_or("?")
}
unsafe fn title(question: &str) {
    say!("{question}");
    let (done, error) = after!(SetConsoleTitleW(w!("a title")));
    say!("  one is set: {done} error {error}");
    let mut text = [0x2du16; 64];
    let (count, error) = after!(GetConsoleTitleW(text.as_mut_ptr(), 64));
    text[63] = 0;
    let len = text.iter().position(|unit| *unit == 0).unwrap_or(0);
    // If there is none, nobody has written into the place.
    let text = if count == 0 { &[][..] } else { &text[..len] };
    say!(
        "  it is: {count} error {error} `{}`",
        shown(text, &mut [0; 128])
    );
}
unsafe fn titles() {
    // The answers go to a file or a pipe, so nobody needs the console. The program may have come with one or without.
    FreeConsole();
    title("a program without a console");
}

unsafe fn host() {
    let library = LoadLibraryW(w!("ws2_32.dll"));
    let Some(its) = GetProcAddress(library, s!("GetHostNameW")) else {
        return say!("the function isn't there");
    };
    type Asks = unsafe extern "system" fn(*mut u16, i32) -> i32;
    let its = transmute::<unsafe extern "system" fn() -> isize, Asks>(its);
    let mut name = [0x2du16; 300];
    let done = its(name.as_mut_ptr(), 256);
    say!(
        "the machine's name, before anybody begins with sockets: {done} error {}",
        if done == 0 { 0 } else { WSAGetLastError() }
    );
    let mut data: WSADATA = zeroed();
    let begun = WSAStartup(0x202, &mut data);
    let done = its(name.as_mut_ptr(), 256);
    let len = name.iter().position(|unit| *unit == 0).unwrap_or(0);
    let error = if done == 0 { 0 } else { WSAGetLastError() };
    say!(
        "afterwards ({begun}): {done} error {error}, it has letters {}",
        len > 0
    );
    say!(
        "  nobody has touched the rest: {}",
        name[len + 1..].iter().all(|unit| *unit == 0x2d)
    );
    for (question, room) in [
        ("  room for all but the zero", len as i32),
        ("  room for it", len as i32 + 1),
        ("  room for one letter", 1),
        ("  no room", 0),
        ("  less than that", -1),
    ] {
        let mut to = [0x2du16; 300];
        let done = its(to.as_mut_ptr(), room);
        let error = if done == 0 { 0 } else { WSAGetLastError() };
        say!(
            "{question}: {done} error {error}, something is written {}, the same name {}",
            to[0] != 0x2d,
            same(&to[..=len], &name[..=len])
        );
    }
    let done = its(null_mut(), 256);
    let error = if done == 0 { 0 } else { WSAGetLastError() };
    say!("  no place: {done} error {error}");
}

const FOLDER: *const u16 = w!("Some Folder");
const FILE: *const u16 = w!("Some Folder\\A File.txt");
unsafe fn path(question: &str, name: *const u16, tail: &[u8]) {
    const SHARES_ALL: u32 = 7;
    let and_folders = FILE_FLAG_BACKUP_SEMANTICS;
    let its = CreateFileW(
        name,
        0,
        SHARES_ALL,
        null(),
        OPEN_EXISTING,
        and_folders,
        null_mut(),
    );
    let mut text = [0u16; 600];
    let (needs, error) = after!(GetFinalPathNameByHandleW(its, null_mut(), 0, 0));
    let (len, second) = after!(GetFinalPathNameByHandleW(its, text.as_mut_ptr(), 600, 0));
    let text = &text[..len as usize];
    let begins = text.len() > 7
        && same(&text[..4], &[92, 92, 63, 92])
        && text[5] == u16::from(b':')
        && text[6] == 92;
    let ends = text.len() >= tail.len()
        && text[text.len() - tail.len()..]
            .iter()
            .zip(tail)
            .all(|(unit, byte)| *unit == u16::from(*byte));
    say!(
        "{question}: needs {} more than it is, error {error} and {second}, it begins with \\\\?\\, a drive and \\ {begins}, and ends as its names are {ends}",
        needs.wrapping_sub(len) as i32
    );
    for (question, room) in [
        ("  room for all but the zero", len),
        ("  room for it", len + 1),
        ("  one letter less", len - 1),
        ("  room for one letter", 1),
    ] {
        let mut to = [0x2du16; 600];
        let (count, error) = after!(GetFinalPathNameByHandleW(its, to.as_mut_ptr(), room, 0));
        say!(
            "{question}: {} more than it is, error {error}, something is written {}, the same path {}",
            count.wrapping_sub(len) as i32,
            to[0] != 0x2d,
            same(&to[..text.len()], text)
        );
    }
    let mut to = [0x2du16; 600];
    let (count, error) = after!(GetFinalPathNameByHandleW(its, to.as_mut_ptr(), 600, 4));
    // `VOLUME_NAME_NONE`.
    say!(
        "  without the drive: {} letters less, error {error}, it begins with \\ {}",
        len.wrapping_sub(count) as i32,
        to[0] == 92
    );
    CloseHandle(its);
}
unsafe fn paths() {
    let mut here = [0u16; 512];
    let len = GetTempPathW(400, here.as_mut_ptr()) as usize;
    for (to, from) in here[len..].iter_mut().zip(b"carrick_node_spends") {
        *to = u16::from(*from)
    }
    CreateDirectoryW(here.as_ptr(), null());
    if SetCurrentDirectoryW(here.as_ptr()) == 0 {
        ExitProcess(2)
    }
    CreateDirectoryW(FOLDER, null());
    CloseHandle(CreateFileW(
        FILE,
        GENERIC_WRITE,
        0,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    ));
    path(
        "a file",
        FILE,
        b"carrick_node_spends\\Some Folder\\A File.txt",
    );
    path(
        "the same with other letters",
        w!("sOME fOLDER\\a fILE.TXT"),
        b"carrick_node_spends\\Some Folder\\A File.txt",
    );
    path("a folder", FOLDER, b"carrick_node_spends\\Some Folder");
    let nul = CreateFileW(
        w!("nul"),
        GENERIC_READ,
        0,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    let mut to = [0u16; 64];
    let (count, error) = after!(GetFinalPathNameByHandleW(nul, to.as_mut_ptr(), 64, 0));
    say!("nul: {count} error {error}");
    let (count, error) = after!(GetFinalPathNameByHandleW(
        null_mut(),
        to.as_mut_ptr(),
        64,
        0
    ));
    say!("no handle: {count} error {error}");
    DeleteFileW(FILE);
    RemoveDirectoryW(FOLDER);
    SetCurrentDirectoryW(w!("C:\\"));
    RemoveDirectoryW(here.as_ptr());
}

/// Where the stack was as an instruction failed, and in the program's first handler.
static DEEP: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn looks(its: *mut EXCEPTION_POINTERS) -> i32 {
    let here: usize;
    asm!("mov {}, rsp", out(reg) here, options(nomem, nostack));
    let context = &mut *(*its).ContextRecord;
    DEEP.store(context.Rsp as usize - here, SeqCst);
    // Behind `ud2`, and on.
    context.Rip += 2;
    -1
}
/// The distance is a little different in each run, so it only says between which limits it is.
unsafe fn depth() {
    AddVectoredExceptionHandler(1, Some(looks));
    asm!("ud2");
    let deep = DEEP.load(SeqCst);
    for most in [0x800, 0x1000, 0x1400, 0x2000] {
        say!(
            "the first handler begins less than {most:#x} bytes below the failed instruction: {}",
            deep < most
        )
    }
}

/// `CONTEXT` has to lie at a multiple of 16.
#[repr(C, align(16))]
struct Registers(CONTEXT);
/// What the thread had in `rax`, `rbx` and `rcx` elsewhere.
#[no_mangle]
static CAME: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static EVENTS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
unsafe fn event(nth: usize) -> HANDLE {
    EVENTS[nth].load(SeqCst) as HANDLE
}
unsafe extern "system" fn waits(_: *mut c_void) -> u32 {
    let came = WaitForSingleObject(event(0), INFINITE);
    say!("  it comes back from its wait with {came:#x}");
    0
}
// Where the thread is put. Its stack is as it was in the wait, so it's made even first.
global_asm!(
    ".globl elsewhere",
    "elsewhere:",
    "mov qword ptr [rip + CAME], rax",
    "mov qword ptr [rip + CAME + 8], rbx",
    "mov qword ptr [rip + CAME + 16], rcx",
    "and rsp, -16",
    "sub rsp, 0x20",
    "call is_elsewhere",
    "ud2",
);
extern "system" {
    fn elsewhere();
}
#[no_mangle]
unsafe extern "system" fn is_elsewhere() -> ! {
    SetEvent(event(1));
    ExitThread(5)
}
/// The thread sleeps in its wait once this many milliseconds have gone. There is nothing that tells.
const A_WHILE: u32 = 1_000;
unsafe fn moved() {
    for one in &EVENTS {
        one.store(CreateEventW(null(), 1, 0, null()) as usize, SeqCst)
    }
    let its = CreateThread(null(), 0, Some(waits), null(), 0, null_mut());
    WaitForSingleObject(its, A_WHILE);
    say!("a thread waits, is suspended, and put elsewhere");
    SuspendThread(its);
    let mut context: Registers = zeroed();
    // `CONTEXT_CONTROL` and `CONTEXT_INTEGER` of x86-64.
    context.0.ContextFlags = 0x10_0003;
    let done = GetThreadContext(its, &mut context.0);
    context.0.Rip = elsewhere as *const () as usize as u64;
    context.0.Rax = 0xc1;
    context.0.Rbx = 0xc2;
    context.0.Rcx = 0xc3;
    let set = SetThreadContext(its, &context.0);
    say!("  its registers: {done}, and set {set}");
    ResumeThread(its);
    let came = WaitForSingleObject(event(1), 10 * A_WHILE);
    say!("  it's there before its wait is over: {}", came == 0);
    SetEvent(event(0));
    let came = WaitForSingleObject(its, 10 * A_WHILE);
    let [rax, rbx, rcx] = CAME.each_ref().map(|its| its.load(SeqCst));
    say!("  it ends {}, and had rax {rax:#x} rbx {rbx:#x}", came == 0);
    // A call may lose `rcx`, and `syscall` puts an address there.
    say!(
        "  in rcx it has what was set {}, or where it is now {}",
        rcx == 0xc3,
        rcx == elsewhere as *const () as usize as u64
    )
}

/// The first letter of the program's word, or 0.
unsafe fn word() -> u8 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' '.into() && *line.add(at + 1) > b' '.into() {
            return *line.add(at + 1) as u8;
        }
        at += 1
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match word() {
            b't' => titles(),
            b'h' => host(),
            b'p' => paths(),
            b'd' => depth(),
            b'e' => moved(),
            _ => {
                lists();
                days();
                times();
                processor()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

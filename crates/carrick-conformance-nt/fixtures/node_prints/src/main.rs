//! Clean-room x86_64 Windows console fixture asking about calls that Node's program makes until it has printed what `node -p` was asked: random bytes the old way, a provider of
//! events, its own stack, a clock, how much memory there is, the language, a table for code that it has written itself, memory that doesn't matter any more, a key that isn't there,
//! and what a pipe's end may do.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! What differs from machine to machine, such as how much memory there is, is only compared here. Two threads meet only where one waits for the end of the other.
//!
//! Three words ask for what may end the program, or needs calls that nobody on our way makes: `gone` uses what has been given back already, `pipes` makes two ends of its own, and
//! `names` asks for the memory that has a name.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w, GUID};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Globalization::GetLocaleInfoEx;
use windows_sys::Win32::Media::timeGetTime;
use windows_sys::Win32::Security::Cryptography::{
    CryptAcquireContextW, CryptGenRandom, CryptReleaseContext,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, GetFileType, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RtlLookupFunctionEntry, IMAGE_RUNTIME_FUNCTION_ENTRY,
};
use windows_sys::Win32::System::Diagnostics::Etw::{
    EventRegister, EventSetInformation, EventUnregister, EventWriteTransfer, EVENT_DESCRIPTOR,
    EVENT_FILTER_DESCRIPTOR,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    FreeLibraryAndExitThread, GetModuleHandleW, GetProcAddress,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, VirtualAlloc, VirtualFree, VirtualProtect,
    VirtualQuery, MEMORY_BASIC_INFORMATION,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Pipes::{
    CreatePipe, GetNamedPipeHandleStateW, SetNamedPipeHandleState,
};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, GetExitCodeThread, GetProcessAffinityMask, Sleep,
    WaitForSingleObject,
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

/// `PROV_RSA_FULL`, and `PROV_INTEL_SEC` for the second try of a program that knows an old chip.
const RSA_FULL: u32 = 1;
const INTEL: u32 = 22;
/// `CRYPT_VERIFYCONTEXT` and `CRYPT_SILENT`.
const NO_KEYS: u32 = 0xf000_0000;
const SILENT: u32 = 0x40;
unsafe fn random_bytes() {
    let acquires = |provider, kind| {
        let mut its = 0usize;
        let (done, error) = after!(CryptAcquireContextW(
            &mut its,
            null(),
            provider,
            kind,
            NO_KEYS | SILENT
        ));
        (its, done, error)
    };
    let (its, done, error) = acquires(null(), RSA_FULL);
    say!("random bytes: {done} error {error}, a handle {}", its != 0);
    let (second, done, error) = acquires(null(), RSA_FULL);
    say!(
        "  once more: {done} error {error}, the same handle {}",
        second == its
    );
    let (none, done, error) = acquires(null(), 99);
    say!(
        "  of a kind that nobody has: {done} error {error:#x}, a handle {}",
        none != 0
    );
    let (none, done, error) = acquires(w!("Intel Hardware Cryptographic Service Provider"), INTEL);
    say!(
        "  of an old chip: {done} error {error:#x}, a handle {}",
        none != 0
    );
    let mut bytes = [0u8; 64];
    let (done, error) = after!(CryptGenRandom(its, 32, bytes.as_mut_ptr()));
    let (first, rest) = bytes.split_at(32);
    say!(
        "  32 bytes: {done} error {error}, all zero {}, those behind them {}",
        first.iter().all(|its| *its == 0),
        rest.iter().all(|its| *its == 0)
    );
    let mut others = [0u8; 32];
    let (done, error) = after!(CryptGenRandom(its, 32, others.as_mut_ptr()));
    say!(
        "  32 more: {done} error {error}, the same {}",
        first.iter().zip(&others).all(|(one, other)| one == other)
    );
    let (done, error) = after!(CryptGenRandom(its, 0, others.as_mut_ptr()));
    say!("  none: {done} error {error}");
    let (done, error) = after!(CryptGenRandom(0, 32, others.as_mut_ptr()));
    say!("  without a handle: {done} error {error:#x}");
    let (done, error) = after!(CryptReleaseContext(its, 0));
    say!("  given back: {done} error {error}");
    let (done, error) = after!(CryptReleaseContext(second, 1));
    say!("  with a flag: {done} error {error:#x}");
    let (done, error) = after!(CryptReleaseContext(0, 0));
    say!("  no handle: {done} error {error:#x}");
}

/// Nobody else has it.
const OURS: GUID = GUID::from_u128(0x6b2d1c9e_4f37_4a58_9e21_7d0c5a1b8e44);
static mut CALLED: u32 = 0;
unsafe extern "system" fn called(
    _: *const GUID,
    _: u32,
    _: u8,
    _: u64,
    _: u64,
    _: *const EVENT_FILTER_DESCRIPTOR,
    _: *mut c_void,
) {
    CALLED += 1
}
/// Both numbers of an event that no manifest has.
const EVENT: EVENT_DESCRIPTOR = EVENT_DESCRIPTOR {
    Id: 0,
    Version: 0,
    Channel: 11,
    Level: 4,
    Opcode: 0,
    Task: 0,
    Keyword: 0,
};
/// How long it is and its name: "EventProviderSetTraits" wants no more.
const TRAITS: [u8; 5] = [5, 0, b'n', b'p', 0];
unsafe fn events() {
    let mut its = 0;
    let done = EventRegister(&OURS, Some(called), null(), &mut its);
    say!("a provider of events: {done}, a handle {}", its != 0);
    say!(
        "  its function was called: {}",
        (&raw const CALLED).read_volatile()
    );
    let mut second = 0;
    let done = EventRegister(&OURS, None, null(), &mut second);
    say!(
        "  once more, without a function: {done}, the same handle {}",
        second == its
    );
    for (what, class, len) in [("its name", 2, 5), ("a class that nobody has", 99, 5)] {
        let done = EventSetInformation(its as _, class, TRAITS.as_ptr().cast(), len);
        say!("  {what}: {done}")
    }
    let done = EventWriteTransfer(its as _, &EVENT, null(), null(), 0, null());
    say!("  an event, and nobody listens: {done}");
    let done = EventWriteTransfer(0, &EVENT, null(), null(), 0, null());
    say!("  an event without a handle: {done}");
    say!(
        "  without a handle, its name: {}",
        EventSetInformation(0, 2, TRAITS.as_ptr().cast(), 5)
    );
    say!("  given back: {}", EventUnregister(its as _));
    say!("  the second one: {}", EventUnregister(second as _));
    say!("  no handle: {}", EventUnregister(0));
}

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryInformationFile(
        file: HANDLE,
        block: *mut StatusBlock,
        to: *mut c_void,
        len: u32,
        class: u32,
    ) -> i32;
}
#[repr(C)]
struct StatusBlock {
    status: u32,
    rest: u32,
    information: u64,
}
const FRAMES: usize = 60;
type Captures = unsafe extern "system" fn(u32, u32, *mut *mut c_void, *mut u32) -> u16;
/// `RtlCaptureStackBackTrace` of `ntdll.dll`, where Node's program has it from.
static mut CAPTURES: Option<Captures> = None;
unsafe fn captures(skip: u32, count: u32, to: *mut *mut c_void, hash: *mut u32) -> u16 {
    match CAPTURES {
        Some(its) => its(skip, count, to, hash),
        None => ExitProcess(102),
    }
}
/// So many frames of its own lie above the caller's.
#[inline(never)]
unsafe fn deeper(more: u32, skip: u32, count: u32, to: &mut [*mut c_void; FRAMES]) -> (u16, u32) {
    if more > 0 {
        let its = deeper(more - 1, skip, count, to);
        // Something is left to do here, so this frame stays.
        core::hint::black_box(&its);
        return its;
    }
    let mut hash = 0;
    let its = captures(skip, count, to.as_mut_ptr(), &mut hash);
    (its, hash)
}
unsafe fn frames() {
    let its = GetProcAddress(
        GetModuleHandleW(w!("ntdll.dll")),
        s!("RtlCaptureStackBackTrace"),
    );
    let Some(its) = its else {
        return say!("its own stack: the function isn't there");
    };
    CAPTURES = Some(core::mem::transmute::<
        unsafe extern "system" fn() -> isize,
        Captures,
    >(its));
    let mut first = [null_mut(); FRAMES];
    let (count, hash) = deeper(0, 0, FRAMES as u32, &mut first);
    let here = GetModuleHandleW(null()) as usize;
    let is_ours = |at: *mut c_void| (at as usize).wrapping_sub(here) < 0x10_0000;
    say!(
        "its own stack: some frames {}, the first is the program's {}, a sum {}",
        count > 1,
        is_ours(first[0]),
        hash != 0
    );
    let mut same = [null_mut(); FRAMES];
    let (again, its_hash) = deeper(0, 0, FRAMES as u32, &mut same);
    say!(
        "  once more: as many {}, the same sum {}",
        again == count,
        its_hash == hash
    );
    let mut more = [null_mut(); FRAMES];
    let (deep, _) = deeper(3, 0, FRAMES as u32, &mut more);
    say!(
        "  three calls deeper: {} more",
        i32::from(deep) - i32::from(count)
    );
    let mut less = [null_mut(); FRAMES];
    let (left, _) = deeper(3, 3, FRAMES as u32, &mut less);
    say!(
        "  without the first three: {} fewer, and it begins with the fourth {}",
        i32::from(deep) - i32::from(left),
        less[0] == more[3]
    );
    let (two, _) = deeper(3, 0, 2, &mut less);
    say!(
        "  room for two: {two}, the third place is as before {}",
        less[2] == more[5]
    );
    let (none, _) = deeper(0, 0, 0, &mut less);
    say!("  no room: {none}");
    let (none, _) = deeper(0, 1000, FRAMES as u32, &mut less);
    say!("  without the first thousand: {none}");
    let its = captures(0, 2, less.as_mut_ptr(), null_mut());
    say!("  nobody wants the sum: {its}");
}

/// Milliseconds since the machine began, as the other clock has them.
unsafe fn the_other_clock() -> u32 {
    let (mut now, mut a_second) = (0, 0);
    QueryPerformanceCounter(&mut now);
    QueryPerformanceFrequency(&mut a_second);
    (now / (a_second / 1000)) as u32
}
unsafe fn a_clock() {
    let (first, other) = (timeGetTime(), the_other_clock());
    say!(
        "the clock: within a second of the other one {}",
        first.wrapping_sub(other).wrapping_add(1000) < 2000
    );
    Sleep(50);
    let took = timeGetTime().wrapping_sub(first);
    say!(
        "  after 50 ms: at least 40 {}, and no minute {}",
        took >= 40,
        took < 60_000
    );
}

unsafe fn how_much_memory() {
    let mut its: MEMORYSTATUSEX = zeroed();
    for len in [0, 63, 65, 64] {
        its = zeroed();
        its.dwLength = len;
        let (done, error) = after!(GlobalMemoryStatusEx(&mut its));
        say!(
            "memory, asked with {len} bytes: {done} error {error}, and then {}",
            its.dwLength
        )
    }
    say!(
        "  in use, of a hundred: {}, some is there {}, no more is free {}",
        its.dwMemoryLoad <= 100,
        its.ullTotalPhys > 0,
        its.ullAvailPhys <= its.ullTotalPhys
    );
    say!(
        "  what may be committed: at least as much {}, no more is free {}",
        its.ullTotalPageFile >= its.ullTotalPhys,
        its.ullAvailPageFile <= its.ullTotalPageFile
    );
    say!(
        "  addresses: {:#x}, fewer are free {}, more of them {}",
        its.ullTotalVirtual,
        its.ullAvailVirtual < its.ullTotalVirtual,
        its.ullAvailExtendedVirtual
    );
    let used = (its.ullTotalPhys - its.ullAvailPhys) * 100 / its.ullTotalPhys;
    say!(
        "  the hundredth part fits both numbers {}",
        used.abs_diff(its.dwMemoryLoad.into()) <= 1
    );
}

/// `LOCALE_SNAME`.
const NAME: u32 = 0x5c;
unsafe fn the_language() {
    let asks = |question: &str, of: *const u16, kind: u32, room: i32| {
        let mut to = [0x2du16; 12];
        let (count, error) = after!(GetLocaleInfoEx(of, kind, to.as_mut_ptr(), room));
        let mut text = [0u8; 12];
        for (to, from) in text.iter_mut().zip(to) {
            *to = if from == 0 { b'0' } else { from as u8 }
        }
        say!(
            "{question}: {count} error {error} {}",
            core::str::from_utf8(&text).unwrap_or("other letters")
        )
    };
    asks("the user's language", null(), NAME, 12);
    asks("  only how long", null(), NAME, 0);
    asks("  too little room", null(), NAME, 3);
    asks("  no room for the zero", null(), NAME, 5);
    asks("  less than none", null(), NAME, -1);
    asks("  the machine's", w!("!x-sys-default-locale"), NAME, 12);
    asks("  the one that nobody speaks", w!(""), NAME, 12);
    asks("  by its name", w!("en-US"), NAME, 12);
    asks("  by its name in small letters", w!("en-us"), NAME, 12);
    asks("  a name that can't be", w!("?"), NAME, 12);
    asks("  a question that nobody has", null(), 0xffff, 12);
}

type Adds = unsafe extern "system" fn(
    *mut *mut c_void,
    *const IMAGE_RUNTIME_FUNCTION_ENTRY,
    u32,
    u32,
    usize,
    usize,
) -> u32;
type Grows = unsafe extern "system" fn(*mut c_void, u32);
type Deletes = unsafe extern "system" fn(*mut c_void);
/// `PAGE_READWRITE`.
const WRITE: u32 = 4;
/// `MEM_COMMIT`, `MEM_RESERVE`, `MEM_RESET` and `MEM_RELEASE`.
const COMMIT: u32 = 0x1000;
const RESERVE: u32 = 0x2000;
const RESET: u32 = 0x8_0000;
const RELEASE: u32 = 0x8000;
const PAGE: usize = 4096;
unsafe fn its_own_code() {
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let find = |name| GetProcAddress(ntdll, name);
    let (Some(adds), Some(grows), Some(deletes)) = (
        find(s!("RtlAddGrowableFunctionTable")),
        find(s!("RtlGrowFunctionTable")),
        find(s!("RtlDeleteGrowableFunctionTable")),
    ) else {
        return say!("a table for its own code: the functions aren't there");
    };
    let adds: Adds = core::mem::transmute(adds);
    let grows: Grows = core::mem::transmute(grows);
    let deletes: Deletes = core::mem::transmute(deletes);
    let at = VirtualAlloc(null(), 4 * PAGE, RESERVE | COMMIT, WRITE);
    let base = at as usize;
    // Nobody runs anything here. The first page has the list and what it says of a function: no steps, and no handler.
    at.cast::<[u8; 4]>().write([1, 0, 0, 0]);
    let list = at.byte_add(64).cast::<IMAGE_RUNTIME_FUNCTION_ENTRY>();
    for (nth, begins) in [0x1000, 0x1100, 0x1200].into_iter().enumerate() {
        let its = list.add(nth);
        (*its).BeginAddress = begins;
        (*its).EndAddress = begins + 0x80;
        (*its).Anonymous.UnwindInfoAddress = 0;
    }
    let finds = |question: &str, offset: usize| {
        let mut its_base = 0;
        let its = RtlLookupFunctionEntry((base + offset) as u64, &mut its_base, null_mut());
        let nth = if its.is_null() {
            -1
        } else {
            (its as isize - list as isize) / size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>() as isize
        };
        say!(
            "  {question}: entry {nth}, from its beginning {}",
            its_base as usize == base
        )
    };
    finds("before there is a table", 0x1010);
    let mut table = null_mut();
    let status = adds(&mut table, list, 1, 3, base, base + 4 * PAGE);
    say!(
        "a table for its own code: {status:#x}, one is there {}",
        !table.is_null()
    );
    finds("in the first function", 0x1010);
    finds("at its first byte", 0x1000);
    finds("at its last byte", 0x107f);
    finds("right behind it", 0x1080);
    finds("in the second one, which doesn't count yet", 0x1110);
    finds("behind all of it", 4 * PAGE);
    grows(table, 3);
    say!("the table has three now");
    finds("in the first function", 0x1010);
    finds("in the second one", 0x1110);
    finds("in the third one", 0x1210);
    let mut other = null_mut();
    let status = adds(&mut other, list.add(2), 1, 1, base, base + 4 * PAGE);
    say!(
        "a second table for the same code: {status:#x}, one is there {}",
        !other.is_null()
    );
    finds("in the third function, which both have", 0x1210);
    finds("in the first one, which only the first has", 0x1010);
    if status == 0 {
        deletes(other)
    }
    say!("the second table is gone");
    finds("in the first function", 0x1010);
    deletes(table);
    say!("the first one too");
    finds("in the first function", 0x1010);
    let mut table = null_mut();
    let status = adds(&mut table, list, 0, 3, base, base + 4 * PAGE);
    say!(
        "a table that begins without a function: {status:#x}, one is there {}",
        !table.is_null()
    );
    if status == 0 {
        finds("in the first function", 0x1010);
        deletes(table)
    }
    VirtualFree(at, 0, RELEASE);
}

unsafe fn shows(question: &str, at: *const c_void) {
    let mut its: MEMORY_BASIC_INFORMATION = zeroed();
    VirtualQuery(at, &mut its, size_of::<MEMORY_BASIC_INFORMATION>());
    say!(
        "  {question}: state {:#x} protection {:#x}, made with {:#x}, {:#x} bytes",
        its.State,
        its.Protect,
        its.AllocationProtect,
        its.RegionSize
    )
}
/// `PAGE_TARGETS_INVALID`, and `PAGE_TARGETS_NO_UPDATE` for `VirtualProtect`.
const NO_TARGETS: u32 = 0x4000_0000;
unsafe fn memory_that_runs() {
    for protection in [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x140] {
        let how = protection | NO_TARGETS;
        let (at, error) = after!(VirtualAlloc(null(), PAGE, RESERVE | COMMIT, how));
        say!("memory with {how:#x}: null {} error {error}", at.is_null());
        if !at.is_null() {
            shows("then", at);
            VirtualFree(at, 0, RELEASE);
        }
    }
    let at = VirtualAlloc(null(), 2 * PAGE, RESERVE, WRITE);
    for how in [0x40, 0x20, 0x10, 0x04, 0x02] {
        let how = how | NO_TARGETS;
        let (its, error) = after!(VirtualAlloc(at, PAGE, COMMIT, how));
        say!(
            "a page of it with {how:#x}: at its place {} error {error}",
            its == at
        );
        shows("then", at);
        let mut old = 0;
        let (done, error) = after!(VirtualProtect(at, PAGE, how, &mut old));
        say!("  changed to {how:#x}: {done} error {error} before {old:#x}");
        shows("then", at);
    }
    VirtualFree(at, 0, RELEASE);
}
unsafe fn memory_that_does_not_matter() {
    let at = VirtualAlloc(null(), 4 * PAGE, RESERVE, WRITE);
    VirtualAlloc(at, 2 * PAGE, COMMIT, WRITE);
    let resets = |question: &str, offset: usize, bytes: usize, how: u32, protection: u32| {
        let (its, error) = after!(VirtualAlloc(at.byte_add(offset), bytes, how, protection));
        let place = if its.is_null() {
            -1
        } else {
            its as isize - at as isize
        };
        say!("  {question}: at {place} error {error}")
    };
    say!("two pages of four, and they don't matter any more");
    resets("both", 0, 2 * PAGE, RESET, WRITE);
    shows("then", at);
    at.cast::<u8>().write_volatile(7);
    say!(
        "  a byte is written, and is there: {}",
        at.cast::<u8>().read_volatile()
    );
    resets("the second one", PAGE, PAGE, RESET, WRITE);
    resets("some bytes of it", PAGE + 100, 100, RESET, WRITE);
    resets(
        "100 bytes over the edge of both",
        PAGE - 50,
        100,
        RESET,
        WRITE,
    );
    resets("no bytes", 0, 0, RESET, WRITE);
    resets("one that isn't there", 2 * PAGE, PAGE, RESET, WRITE);
    resets(
        "one that is, and one that isn't",
        PAGE,
        2 * PAGE,
        RESET,
        WRITE,
    );
    resets("behind all of it", 4 * PAGE, PAGE, RESET, WRITE);
    for protection in [0, 1, 2, 0x20, 0x40, 0x104, 0x4000_0040, 3] {
        let (its, error) = after!(VirtualAlloc(at, PAGE, RESET, protection));
        say!(
            "  with the protection {protection:#x}: at its place {} error {error}",
            its == at
        )
    }
    shows("after all of these", at);
    resets("and committed at once", 0, PAGE, RESET | COMMIT, WRITE);
    resets("and reserved at once", 0, PAGE, RESET | RESERVE, WRITE);
    let (its, error) = after!(VirtualAlloc(null(), PAGE, RESET, WRITE));
    say!("  without a place: null {} error {error}", its.is_null());
    let mut old = 0;
    VirtualProtect(at, PAGE, 2, &mut old);
    resets("one that is only read", 0, PAGE, RESET, WRITE);
    VirtualProtect(at, PAGE, 1, &mut old);
    resets("one that nobody may touch", 0, PAGE, RESET, WRITE);
    shows("then", at);
    VirtualFree(at, 0, RELEASE);
}

/// `KEY_QUERY_VALUE` and `KEY_WOW64_64KEY`.
const LOOKS: u32 = 0x101;
unsafe fn keys() {
    let opens = |question: &str, under: HKEY, name: *const u16| {
        let mut its: HKEY = 5 as HKEY;
        let (answer, error) = after!(RegOpenKeyExW(under, name, 0, LOOKS, &mut its));
        say!(
            "{question}: {answer} error {error}, the place is as before {}, null {}",
            its == 5 as HKEY,
            its.is_null()
        );
        if answer == 0 {
            let (answer, error) = after!(RegCloseKey(its));
            say!("  closed: {answer} error {error}")
        }
    };
    opens(
        "a key that nobody has",
        HKEY_LOCAL_MACHINE,
        w!("SOFTWARE\\Nobody\\Has\\This"),
    );
    opens("  without a parent", null_mut(), w!("SOFTWARE\\Nobody"));
    opens(
        "the key with the name of this Windows",
        HKEY_LOCAL_MACHINE,
        w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
    );
}

/// `FileAccessInformation`.
const ACCESS: u32 = 8;
unsafe fn may(question: &str, of: HANDLE, len: u32) {
    let mut block = StatusBlock {
        status: 0xaaaa_aaaa,
        rest: 0,
        information: 0xaaaa_aaaa,
    };
    let mut to = [0xaaaa_aaaau32; 2];
    let answer = NtQueryInformationFile(of, &mut block, to.as_mut_ptr().cast(), len, ACCESS);
    let block = &raw const block;
    let to = &raw const to;
    say!(
        "{question}: {answer:#x} block {:#x} {:#x} rights {:#x} behind it {:#x}",
        (&raw const (*block).status).read_volatile(),
        (&raw const (*block).information).read_volatile(),
        (&raw const (*to)[0]).read_volatile(),
        (&raw const (*to)[1]).read_volatile()
    )
}
unsafe fn reads_bytes_and_waits(question: &str, of: HANDLE) {
    // `PIPE_READMODE_BYTE` and `PIPE_WAIT`.
    let mode = 0;
    let (done, error) = after!(SetNamedPipeHandleState(of, &mode, null(), null()));
    say!("  {question}, bytes and waiting: {done} error {error}");
    let (done, error) = after!(SetNamedPipeHandleState(of, null(), null(), null()));
    say!("  {question}, nothing changes: {done} error {error}")
}
unsafe fn what_its_handles_may() {
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    say!("its output is of kind {}", GetFileType(out));
    may("  it may", out, 4);
    may("  with too little room", out, 3);
    may("  with more room", out, 8);
    reads_bytes_and_waits("its output", out);
    let nul = CreateFileW(w!("NUL"), 0x8000_0000, 3, null(), 3, 0, null_mut());
    may("the device that has nothing, to read, may", nul, 4);
    reads_bytes_and_waits("that device", nul);
    CloseHandle(nul);
    let nul = CreateFileW(w!("NUL"), 0x4000_0000, 3, null(), 3, 0, null_mut());
    may("the same to write", nul, 4);
    CloseHandle(nul);
    let nul = CreateFileW(w!("NUL"), 0xc000_0000, 3, null(), 3, 0, null_mut());
    may("the same for both", nul, 4);
    CloseHandle(nul);
    may("a handle that isn't there", 0x7770 as HANDLE, 4);
    reads_bytes_and_waits("a handle that isn't there", 0x7770 as HANDLE);
}

/// So the library stays while the thread is in it. Here it's the program itself.
unsafe extern "system" fn ends_with_its_library(library: *mut c_void) -> u32 {
    FreeLibraryAndExitThread(library, 7)
}
unsafe fn a_thread_and_its_library() {
    for (question, library) in [
        (
            "a thread ends with the program's own library",
            GetModuleHandleW(null()),
        ),
        ("  with one that isn't there", null_mut()),
    ] {
        let mut code = 0;
        let its = CreateThread(
            null(),
            0,
            Some(ends_with_its_library),
            library,
            0,
            null_mut(),
        );
        let wait = WaitForSingleObject(its, TOO_LONG);
        GetExitCodeThread(its, &mut code);
        CloseHandle(its);
        say!("{question}: wait {wait:#x}, code {code}")
    }
}

unsafe fn its_processors() {
    let mut len = 0;
    let (done, error) = after!(GetLogicalProcessorInformation(null_mut(), &mut len));
    let each = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>() as u32;
    say!(
        "its processors, without room: {done} error {error}, some of {each} bytes {}",
        len > 0 && len % each == 0
    );
    static mut ALL: [SYSTEM_LOGICAL_PROCESSOR_INFORMATION; 512] = unsafe { zeroed() };
    let all = &mut *(&raw mut ALL);
    let mut short = len - 1;
    let (done, error) = after!(GetLogicalProcessorInformation(all.as_mut_ptr(), &mut short));
    say!(
        "  a byte too little: {done} error {error}, as many bytes {}",
        short == len
    );
    let wanted = len;
    let mut len = size_of_val(all) as u32;
    let (done, error) = after!(GetLogicalProcessorInformation(all.as_mut_ptr(), &mut len));
    say!(
        "  with room: {done} error {error}, as many bytes {}",
        len == wanted
    );
    let (mut own, mut all_of_them) = (0, 0);
    GetProcessAffinityMask(GetCurrentProcess(), &mut own, &mut all_of_them);
    let there = &all[..(len / each) as usize];
    // `RelationProcessorCore`, `RelationNumaNode`, `RelationCache` and `RelationProcessorPackage`.
    for (what, relation) in [("cores", 0), ("nodes", 1), ("caches", 2), ("packages", 3)] {
        let these = there.iter().filter(|its| its.Relationship == relation);
        let (count, masks) = these.fold((0, 0), |(count, masks), its| {
            (count + 1, masks | its.ProcessorMask)
        });
        say!(
            "  {what}: some {}, all processors have one {}",
            count > 0,
            masks == all_of_them
        )
    }
    say!(
        "  of another kind: {}",
        there.iter().any(|its| its.Relationship > 3)
    );
}

/// What has been given back is used once more. Each of these may end the program.
unsafe fn gone() {
    let mut its = 0;
    EventRegister(&OURS, None, null(), &mut its);
    say!("a provider is given back: {}", EventUnregister(its as _));
    say!(
        "  an event: {}",
        EventWriteTransfer(its as _, &EVENT, null(), null(), 0, null())
    );
    say!("  given back again: {}", EventUnregister(its as _));
    let mut its = 0usize;
    CryptAcquireContextW(&mut its, null(), null(), RSA_FULL, NO_KEYS | SILENT);
    say!(
        "random bytes are given back: {}",
        CryptReleaseContext(its, 0)
    );
    let mut bytes = [0u8; 4];
    let (done, error) = after!(CryptGenRandom(its, 4, bytes.as_mut_ptr()));
    say!("  some more: {done} error {error:#x}");
    let (done, error) = after!(CryptReleaseContext(its, 0));
    say!("  given back again: {done} error {error:#x}");
}
unsafe fn pipes() {
    let (mut reads, mut writes) = (null_mut(), null_mut());
    CreatePipe(&mut reads, &mut writes, null(), 0);
    for (question, its) in [
        ("the end that reads", reads),
        ("the end that writes", writes),
    ] {
        may(question, its, 4);
        reads_bytes_and_waits(question, its);
        for mode in [1, 2, 4] {
            let (done, error) = after!(SetNamedPipeHandleState(its, &mode, null(), null()));
            say!("  mode {mode}: {done} error {error}");
            let mut now = 0xaaaa;
            let (done, error) = after!(GetNamedPipeHandleStateW(
                its,
                &mut now,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                0
            ));
            say!("  then its mode is {now:#x}: {done} error {error}");
            let mode = 0;
            SetNamedPipeHandleState(its, &mode, null(), null());
        }
        CloseHandle(its);
    }
    let input = GetStdHandle(STD_INPUT_HANDLE);
    say!("its input is of kind {}", GetFileType(input));
    may("  it may", input, 4);
    reads_bytes_and_waits("its input", input);
}
unsafe fn names() {
    let (its, error) = after!(CreateFileMappingW(
        INVALID_HANDLE_VALUE,
        null(),
        WRITE,
        0,
        8,
        w!("carrick-question-memory")
    ));
    say!("memory with a name: null {} error {error}", its.is_null());
    // `FILE_MAP_ALL_ACCESS`.
    let view = MapViewOfFile(its, 0xf_001f, 0, 0, 8);
    say!("  it can be seen: {}", !view.Value.is_null());
    shows("there", view.Value);
    let (done, error) = after!(UnmapViewOfFile(view));
    say!("  gone: {done} error {error}");
    CloseHandle(its);
}

/// The first letter of the first argument, or 0.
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
            b'g' => gone(),
            b'p' => pipes(),
            b'n' => names(),
            _ => {
                random_bytes();
                events();
                frames();
                a_clock();
                how_much_memory();
                the_language();
                its_own_code();
                memory_that_runs();
                memory_that_does_not_matter();
                keys();
                what_its_handles_may();
                a_thread_and_its_library();
                its_processors();
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

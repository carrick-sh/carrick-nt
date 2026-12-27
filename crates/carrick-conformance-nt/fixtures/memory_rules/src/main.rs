//! Clean-room x86_64 Windows console fixture asking how memory behaves: where a
//! reservation lies, what committing and decommitting do, guard pages, views of
//! a section, and the page that every process shares with the kernel.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!   The address of the shared page is the one that Go's runtime (BSD license)
//!   reads, and its fields are on Microsoft Learn under `KUSER_SHARED_DATA`.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//! Addresses are printed only as distances, so that two runs can be compared.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, MapViewOfFileEx, UnmapViewOfFile, VirtualAlloc, VirtualFree,
    VirtualProtect, VirtualQuery, FILE_MAP_COPY, FILE_MAP_WRITE, MEMORY_BASIC_INFORMATION,
    MEMORY_MAPPED_VIEW_ADDRESS, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_EXECUTE_READ, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
    SEC_COMMIT, SEC_RESERVE,
};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemInfo, GetSystemTimeAsFileTime, SYSTEM_INFO,
};
use windows_sys::Win32::System::Threading::ExitProcess;

const PAGE: usize = 0x1000;
const MIB: usize = 0x10_0000;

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

type At = *mut u8;

// Each probe touches one byte. The handler below notes a fault there and goes on
// behind it.
global_asm!(
    ".globl probe_read",
    "probe_read:",
    "movzx eax, byte ptr [rcx]",
    ".globl probe_read_next",
    "probe_read_next:",
    "ret",
    ".globl probe_write",
    "probe_write:",
    "mov byte ptr [rcx], dl",
    ".globl probe_write_next",
    "probe_write_next:",
    "ret",
);

extern "system" {
    fn probe_read(at: *const u8) -> u32;
    fn probe_read_next();
    fn probe_write(at: *mut u8, byte: u8);
    fn probe_write_next();
}

static CODE: AtomicU32 = AtomicU32::new(0);
static KIND: AtomicU64 = AtomicU64::new(0);
static WHERE: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn note(what: *mut EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&*(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    let next = if context.Rip == probe_read as *const () as u64 {
        probe_read_next as *const () as u64
    } else if context.Rip == probe_write as *const () as u64 {
        probe_write_next as *const () as u64
    } else {
        return 0; // EXCEPTION_CONTINUE_SEARCH
    };
    CODE.store(record.ExceptionCode as u32, SeqCst);
    if record.NumberParameters >= 2 {
        KIND.store(record.ExceptionInformation[0] as u64, SeqCst);
        WHERE.store(record.ExceptionInformation[1] as u64, SeqCst);
    }
    context.Rip = next;
    -1 // EXCEPTION_CONTINUE_EXECUTION
}

/// Says what one touch gave: the byte, or the exception with its two arguments.
unsafe fn touched(question: &str, at: At, byte: u32) {
    let code = CODE.swap(0, SeqCst);
    if code == 0 {
        say!("{}: byte {:#x}", question, byte);
    } else {
        say!(
            "{}: {:#010x} kind {} at +{:#x}",
            question,
            code,
            KIND.load(SeqCst),
            WHERE.load(SeqCst).wrapping_sub(at as u64)
        );
    }
}

unsafe fn read(question: &str, at: At) {
    let byte = probe_read(at);
    touched(question, at, byte);
}

unsafe fn write(question: &str, at: At, byte: u8) {
    probe_write(at, byte);
    touched(question, at, byte.into());
}

unsafe fn alloc(at: At, bytes: usize, how: u32, protect: u32) -> At {
    VirtualAlloc(at as *const c_void, bytes, how, protect) as At
}

/// Says whether a call that answers with an address gave one, and where. A place
/// that Windows chose itself is another one in each run.
unsafe fn placed(question: &str, from: At, got: At) {
    if got.is_null() {
        say!("{}: error {}", question, GetLastError());
        return;
    }
    match (got as usize).wrapping_sub(from as usize) {
        near @ 0..=MIB => say!("{}: +{:#x}", question, near),
        _ => say!("{}: somewhere else", question),
    }
}

unsafe fn done(question: &str, result: i32) {
    if result == 0 {
        say!("{}: error {}", question, GetLastError());
    } else {
        say!("{}: done", question);
    }
}

unsafe fn protect(question: &str, at: At, bytes: usize, to: u32) {
    let mut old = 0u32;
    let result = VirtualProtect(at as *const c_void, bytes, to, &mut old);
    if result == 0 {
        say!("{}: error {} old {:#x}", question, GetLastError(), old);
    } else {
        say!("{}: old {:#x}", question, old);
    }
}

/// What Windows says about the region at `at`. Places are distances from `from`.
unsafe fn region(question: &str, from: At, at: At) {
    let mut it: MEMORY_BASIC_INFORMATION = zeroed();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    if VirtualQuery(at as *const c_void, &mut it, size) == 0 {
        say!("{}: error {}", question, GetLastError());
        return;
    }
    if it.State == 0x1_0000 {
        say!("{}: free", question); // MEM_FREE: the size depends on the neighbours.
        return;
    }
    say!(
        "{}: base +{:#x} size {:#x} state {:#x} protect {:#x} type {:#x} allocation +{:#x} {:#x}",
        question,
        (it.BaseAddress as usize).wrapping_sub(from as usize),
        it.RegionSize,
        it.State,
        it.Protect,
        it.Type,
        (it.AllocationBase as usize).wrapping_sub(from as usize),
        it.AllocationProtect
    );
}

unsafe fn system() {
    let mut info: SYSTEM_INFO = zeroed();
    GetSystemInfo(&mut info);
    say!(
        "page {:#x} granularity {:#x}",
        info.dwPageSize,
        info.dwAllocationGranularity
    );
    say!(
        "lowest {:#x} highest {:#x}",
        info.lpMinimumApplicationAddress as usize,
        info.lpMaximumApplicationAddress as usize
    );
}

unsafe fn reserving() {
    let base = alloc(null_mut(), MIB, MEM_RESERVE, PAGE_READWRITE);
    say!(
        "reserved: {:#x} above a multiple of 64 KiB",
        base as usize % 0x1_0000
    );
    region("  region", base, base);
    placed(
        "reserve it again",
        base,
        alloc(base, PAGE, MEM_RESERVE, PAGE_READWRITE),
    );
    placed(
        "reserve its middle again",
        base,
        alloc(base.add(MIB / 2), PAGE, MEM_RESERVE, PAGE_READWRITE),
    );
    done(
        "free a part with MEM_RELEASE",
        VirtualFree(base as *mut c_void, PAGE, MEM_RELEASE),
    );
    let middle = base.add(0x1_0000) as *mut c_void;
    done("free from the middle", VirtualFree(middle, 0, MEM_RELEASE));
    done("free", VirtualFree(base as *mut c_void, 0, MEM_RELEASE));
    region("  region", base, base);
    done(
        "free again",
        VirtualFree(base as *mut c_void, 0, MEM_RELEASE),
    );

    // The place was free a moment ago, and nobody else runs here.
    let odd = alloc(base.add(0x1_2345), PAGE, MEM_RESERVE, PAGE_READWRITE);
    placed("reserve 4 KiB at +0x12345", base, odd);
    region("  region", base, odd);
    region("  what is behind it", base, base.add(0x1_4000));
    placed(
        "reserve the rest of its 64 KiB",
        base,
        alloc(base.add(0x1_4000), PAGE, MEM_RESERVE, PAGE_READWRITE),
    );
    done("free", VirtualFree(odd as *mut c_void, 0, MEM_RELEASE));
    placed(
        "commit what isn't reserved",
        base,
        alloc(base, PAGE, MEM_COMMIT, PAGE_READWRITE),
    );
    placed(
        "reserve nothing",
        base,
        alloc(null_mut(), 0, MEM_RESERVE, PAGE_READWRITE),
    );
    placed(
        "reserve below 64 KiB",
        null_mut(),
        alloc(PAGE as At, PAGE, MEM_RESERVE, PAGE_READWRITE),
    );
}

unsafe fn committing() {
    let base = alloc(null_mut(), 16 * PAGE, MEM_RESERVE, PAGE_NOACCESS);
    read("read what is only reserved", base);
    protect("protect what is only reserved", base, PAGE, PAGE_READWRITE);
    placed(
        "commit 2 bytes across two pages",
        base,
        alloc(base.add(3 * PAGE - 1), 2, MEM_COMMIT, PAGE_READWRITE),
    );
    region("  before", base, base);
    region("  committed", base, base.add(2 * PAGE));
    region("  behind", base, base.add(4 * PAGE));
    let page = base.add(2 * PAGE);
    read("a fresh page", page);
    write("write it", page, 0x5a);
    placed(
        "commit all, as read only",
        base,
        alloc(base, 16 * PAGE, MEM_COMMIT, PAGE_READONLY),
    );
    region("  the page from before", base, page);
    read("  its byte", page);
    write("  write it", page, 0x5b);

    done(
        "decommit it",
        VirtualFree(page as *mut c_void, PAGE, MEM_DECOMMIT),
    );
    region("  region", base, page);
    read("  read it", page);
    done(
        "decommit it again",
        VirtualFree(page as *mut c_void, PAGE, MEM_DECOMMIT),
    );
    placed(
        "commit it again",
        base,
        alloc(page, PAGE, MEM_COMMIT, PAGE_READWRITE),
    );
    read("  its byte", page);

    protect(
        "protect three pages",
        base.add(PAGE),
        3 * PAGE,
        PAGE_EXECUTE_READ,
    );
    region("  region", base, base.add(PAGE));
    done(
        "decommit one",
        VirtualFree(page as *mut c_void, PAGE, MEM_DECOMMIT),
    );
    protect(
        "protect across a gap",
        base.add(PAGE),
        3 * PAGE,
        PAGE_READWRITE,
    );
    region("  the first of them", base, base.add(PAGE));
    protect("protect as write-copy", base, PAGE, PAGE_WRITECOPY);
    protect("take all rights away", base, PAGE, PAGE_NOACCESS);
    region("  region", base, base);
    read("  read it", base);
    done(
        "decommit all with size 0",
        VirtualFree(base as *mut c_void, 0, MEM_DECOMMIT),
    );
    region("  region", base, base);
    done("free", VirtualFree(base as *mut c_void, 0, MEM_RELEASE));
}

/// How many bytes wait in the pipe.
unsafe fn waiting(pipe: HANDLE) -> u32 {
    let mut bytes = 0u32;
    PeekNamedPipe(pipe, null_mut(), 0, null_mut(), &mut bytes, null_mut());
    bytes
}

unsafe fn moved(question: &str, pipe: HANDLE, result: i32, bytes: u32) {
    let error = if result == 0 { GetLastError() } else { 0 };
    say!(
        "{}: {} error {} bytes {} left {}",
        question,
        result,
        error,
        bytes,
        waiting(pipe)
    );
}

unsafe fn guards() {
    let base = alloc(
        null_mut(),
        4 * PAGE,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE | PAGE_GUARD,
    );
    region("guard pages", base, base);
    read("  first read", base.add(8));
    read("  second read", base.add(8));
    write("  first write to the next page", base.add(PAGE), 1);
    region("  the first two", base, base);
    region("  the others", base, base.add(2 * PAGE));
    protect(
        "  protect the third, plain",
        base.add(2 * PAGE),
        PAGE,
        PAGE_READWRITE,
    );

    let (mut from, mut into): (HANDLE, HANDLE) = (null_mut(), null_mut());
    CreatePipe(&mut from, &mut into, null(), 0);
    let plain = base;
    let guarded = base.add(3 * PAGE);
    let mut bytes = 0u32;
    let sent = WriteFile(into, guarded, 4, &mut bytes, null_mut());
    moved("write a pipe from a guard page", from, sent, bytes);
    region("  the page", base, guarded);
    let sent = WriteFile(into, plain, 8, &mut bytes, null_mut());
    moved("write a pipe from a plain page", from, sent, bytes);

    let mut old = 0u32;
    let again = PAGE_READWRITE | PAGE_GUARD;
    VirtualProtect(guarded as *const c_void, PAGE, again, &mut old);
    let got = ReadFile(from, guarded, 4, &mut bytes, null_mut());
    moved("read a pipe into a guard page", from, got, bytes);
    region("  the page", base, guarded);

    VirtualProtect(guarded as *const c_void, PAGE, PAGE_READONLY, &mut old);
    if waiting(from) > 0 {
        let got = ReadFile(from, guarded, 4, &mut bytes, null_mut());
        moved("read a pipe into a read-only page", from, got, bytes);
    }
    if waiting(from) > 0 {
        let got = ReadFile(from, guarded.sub(2), 4, &mut bytes, null_mut());
        moved("  half of it writable", from, got, bytes);
        read("  its first byte", guarded.sub(2));
    }
    let sent = WriteFile(into, guarded.add(PAGE - 2), 4, &mut bytes, null_mut());
    moved("write a pipe from half a buffer", from, sent, bytes);
    CloseHandle(from);
    CloseHandle(into);
    VirtualFree(base as *mut c_void, 0, MEM_RELEASE);
}

unsafe fn unmap(at: At) -> i32 {
    UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
        Value: at as *mut c_void,
    })
}

unsafe fn views() {
    let size = 0x2_0000u32;
    let kind = PAGE_READWRITE | SEC_COMMIT;
    let section = CreateFileMappingW(INVALID_HANDLE_VALUE, null(), kind, 0, size, null());
    let one = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 0).Value as At;
    let two = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0x1_0000, 0x1800).Value as At;
    region("a view of all", one, one);
    region("a view of 6 KiB from +64 KiB", two, two);
    write("write through the first", one.add(0x1_0010), 0x77);
    read("  read through the second", two.add(0x10));

    let odd = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0x1000, 0).Value as At;
    placed("a view from +4 KiB", one, odd);
    let over = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0x1_0000, 0x2_0000).Value as At;
    placed("a view beyond the end", one, over);
    let taken = MapViewOfFileEx(section, FILE_MAP_WRITE, 0, 0, 0, one as *const c_void).Value;
    placed("a view where one is", one, taken as At);

    let own = MapViewOfFile(section, FILE_MAP_COPY, 0, 0x1_0000, 0).Value as At;
    region("a view that copies", own, own);
    write("  write it", own.add(0x10), 0x78);
    region("  region", own, own);
    read("  read through the second", two.add(0x10));
    write("write the second, same page", two.add(0x11), 0x79);
    read("  read through the copy", own.add(0x11));

    protect("protect a page of the first", one, PAGE, PAGE_READONLY);
    region("  the first", one, one);
    done(
        "free a view with VirtualFree",
        VirtualFree(one as *mut c_void, 0, MEM_RELEASE),
    );
    CloseHandle(section);
    read("section closed, first view", one.add(0x1_0010));
    done("unmap from the middle", unmap(one.add(0x1_0000)));
    region("  region", one, one);
    done("unmap the second", unmap(two));
    done("unmap the copy", unmap(own));

    let kind = PAGE_READWRITE | SEC_RESERVE;
    let section = CreateFileMappingW(INVALID_HANDLE_VALUE, null(), kind, 0, size, null());
    let one = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 0).Value as At;
    let two = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 0).Value as At;
    region("a view of a reserved section", one, one);
    placed(
        "  commit a page in it",
        one,
        alloc(one, PAGE, MEM_COMMIT, PAGE_READWRITE),
    );
    region("  through the other view", two, two);
    let page = one as *mut c_void;
    done("  decommit it", VirtualFree(page, PAGE, MEM_DECOMMIT));
    unmap(one);
    unmap(two);
    CloseHandle(section);
}

/// The page that the kernel shows to every process.
unsafe fn shared_page() {
    let page = 0x7ffe_0000usize as At;
    region("the shared page", page, page);
    write("  write it", page, 1);
    // `InterruptTime` is at 8 and `SystemTime` at 0x14, each as three halves of
    // 32 bits: low, high, and high again.
    let half = |offset: usize| (page.add(offset) as *const u32).read_volatile();
    let time = |offset: usize| u64::from(half(offset + 4)) << 32 | u64::from(half(offset));
    say!("  both high halves agree: {}", half(0x18) == half(0x1c));
    let mut now: FILETIME = zeroed();
    GetSystemTimeAsFileTime(&mut now);
    let now = u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime);
    say!(
        "  its time is within a second: {}",
        now.abs_diff(time(0x14)) < 10_000_000
    );
    say!("  time since the start isn't 0: {}", time(8) != 0);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        AddVectoredExceptionHandler(1, Some(note));
        system();
        reserving();
        committing();
        guards();
        views();
        shared_page();
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

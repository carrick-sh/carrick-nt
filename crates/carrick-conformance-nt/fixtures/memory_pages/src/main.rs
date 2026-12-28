//! Clean-room x86_64 Windows console fixture asking what `VirtualAlloc`, `VirtualFree`,
//! `VirtualProtect` and `VirtualQuery` do: where memory lies, what each call refuses, what a page
//! allows, and guard pages. `memory_rules.exe` asks some of it too, but it also needs pipes and
//! views of a section.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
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
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
    MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::ExitProcess;

const PAGE: usize = 0x1000;
const MEM_TOP_DOWN: u32 = 0x10_0000;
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
/// Which page is being called.
static RUNS: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn note(what: *mut EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&*(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    if context.Rip == RUNS.load(SeqCst) {
        // It has only just been called. It goes on behind the call.
        CODE.store(record.ExceptionCode as u32, SeqCst);
        KIND.store(record.ExceptionInformation[0] as u64, SeqCst);
        WHERE.store(record.ExceptionInformation[1] as u64, SeqCst);
        context.Rip = *(context.Rsp as *const u64);
        context.Rsp += 8;
        return -1;
    }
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

/// If the write works, it says what is there now.
unsafe fn write(question: &str, at: At, byte: u8) {
    probe_write(at, byte);
    let there = if CODE.load(SeqCst) == 0 {
        probe_read(at)
    } else {
        0
    };
    touched(question, at, there);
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

    VirtualFree(base as *mut c_void, 0, MEM_RELEASE);
}

/// Calls the first byte of a page, which is a `ret`.
unsafe fn run(question: &str, at: At) {
    RUNS.store(at as u64, SeqCst);
    let page: unsafe extern "system" fn() = core::mem::transmute(at);
    page();
    RUNS.store(0, SeqCst);
    let code = CODE.swap(0, SeqCst);
    if code == 0 {
        say!("{}: it runs", question);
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

/// Whether there is a place, wherever that is.
unsafe fn anywhere(question: &str, bytes: usize, how: u32, protect: u32) -> At {
    let got = alloc(null_mut(), bytes, how, protect);
    if got.is_null() {
        say!("{}: error {}", question, GetLastError());
    } else {
        say!("{}: there", question);
        region("  region", got, got);
    }
    got
}
unsafe fn frees(at: At) {
    VirtualFree(at as *mut c_void, 0, MEM_RELEASE);
}

unsafe fn choosing() {
    let both = MEM_RESERVE | MEM_COMMIT;
    frees(anywhere("1 byte", 1, both, PAGE_READWRITE));
    frees(anywhere(
        "commit alone, anywhere",
        PAGE,
        MEM_COMMIT,
        PAGE_READWRITE,
    ));
    frees(anywhere(
        "from the top",
        PAGE,
        both | MEM_TOP_DOWN,
        PAGE_READWRITE,
    ));
    frees(anywhere(
        "64 GiB of places",
        64 << 30,
        MEM_RESERVE,
        PAGE_READWRITE,
    ));
    frees(anywhere(
        "more than there is",
        1 << 47,
        MEM_RESERVE,
        PAGE_READWRITE,
    ));
    frees(anywhere(
        "as many bytes as a number has",
        usize::MAX,
        MEM_RESERVE,
        PAGE_READWRITE,
    ));
    frees(anywhere(
        "neither reserve nor commit",
        PAGE,
        0,
        PAGE_READWRITE,
    ));
    // Whatever each of them means, one page is all that is asked for.
    for bit in 0..32 {
        let flag = 1u32 << bit;
        if flag & both == 0 {
            let got = alloc(null_mut(), PAGE, both | flag, PAGE_READWRITE);
            let error = if got.is_null() { GetLastError() } else { 0 };
            say!(
                "with flag {:#x}: there {} error {}",
                flag,
                !got.is_null(),
                error
            );
            frees(got);
        }
    }
    for (question, protect) in [
        ("no protection", 0),
        ("two protections", PAGE_READONLY | PAGE_READWRITE),
        ("a protection that isn't one", 0x1000_0000 | PAGE_READWRITE),
        ("guard alone", PAGE_GUARD),
        ("guard and no access", PAGE_GUARD | PAGE_NOACCESS),
        ("write-copy", PAGE_WRITECOPY),
        ("execute and write-copy", PAGE_EXECUTE_WRITECOPY),
    ] {
        frees(anywhere(question, PAGE, both, protect));
        frees(anywhere("  only reserved", PAGE, MEM_RESERVE, protect));
    }

    let base = alloc(null_mut(), MIB, MEM_RESERVE, PAGE_READWRITE);
    frees(base);
    // The place was free a moment ago, and nobody else runs here.
    let odd = alloc(base.add(0x1_2345), 2 * PAGE, both, PAGE_READWRITE);
    placed("reserve and commit 8 KiB at +0x12345", base, odd);
    region("  region", base, odd);
    frees(odd);
    let end = 0x7fff_ffff_0000usize as At;
    placed(
        "beyond the highest address",
        end,
        alloc(end, 2 * MIB, MEM_RESERVE, PAGE_READWRITE),
    );
    placed(
        "beyond all addresses",
        end,
        alloc(
            -(PAGE as isize) as At,
            2 * PAGE,
            MEM_RESERVE,
            PAGE_READWRITE,
        ),
    );
}

/// No bytes at all, at each kind of place.
unsafe fn nothing() {
    let base = alloc(null_mut(), MIB, MEM_RESERVE, PAGE_READWRITE);
    for (question, at) in [
        ("commit nothing at the beginning of a region", 0),
        ("  in the middle of a page", 0x2345),
    ] {
        placed(
            question,
            base,
            alloc(base.add(at), 0, MEM_COMMIT, PAGE_READWRITE),
        );
        region("  region", base, base.add(at));
    }
    frees(base);
    // The place was free a moment ago, and nobody else runs here.
    for (question, at) in [
        ("reserve nothing at a multiple of 64 KiB", 0x1_0000),
        ("  at a multiple of 4 KiB", 0x1_2000),
        ("  in the middle of a page", 0x1_2345),
    ] {
        for how in [MEM_RESERVE, MEM_RESERVE | MEM_COMMIT] {
            let got = alloc(base.add(at), 0, how, PAGE_READWRITE);
            placed(question, base, got);
            region("  region", base, base.add(at));
            frees(got);
        }
    }
}

/// The place for an answer lies in a page that the call itself changes, or in a guard page.
unsafe fn answers_in_the_way() {
    let base = alloc(
        null_mut(),
        2 * PAGE,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE,
    );
    let old = base.add(16) as *mut u32;
    for (question, before, to) in [
        (
            "the old protection goes to a page that becomes read-only",
            PAGE_READWRITE,
            PAGE_READONLY,
        ),
        ("  that loses all rights", PAGE_READWRITE, PAGE_NOACCESS),
        (
            "  that can be written to only then",
            PAGE_READONLY,
            PAGE_READWRITE,
        ),
        (
            "  that stays writable",
            PAGE_READWRITE,
            PAGE_EXECUTE_READWRITE,
        ),
        (
            "  that becomes a guard page",
            PAGE_READWRITE,
            PAGE_READWRITE | PAGE_GUARD,
        ),
        (
            "  that was a guard page",
            PAGE_READWRITE | PAGE_GUARD,
            PAGE_READWRITE,
        ),
    ] {
        let mut was = 0;
        VirtualProtect(base as *const c_void, PAGE, PAGE_READWRITE, &mut was);
        old.write(0x5555);
        VirtualProtect(base as *const c_void, PAGE, before, &mut was);
        done(
            question,
            VirtualProtect(base as *const c_void, PAGE, to, old),
        );
        region("  region", base, base);
        VirtualProtect(base as *const c_void, PAGE, PAGE_READWRITE, &mut was);
        say!("  what is there: {:#x}", old.read());
    }

    let other = base.add(PAGE);
    let guard = |to: u32| {
        let mut was = 0;
        VirtualProtect(other as *const c_void, PAGE, to, &mut was);
    };
    guard(PAGE_READWRITE | PAGE_GUARD);
    done(
        "the old protection goes to another page, which has a guard",
        VirtualProtect(
            base as *const c_void,
            PAGE,
            PAGE_READONLY,
            other as *mut u32,
        ),
    );
    region("  the changed page", base, base);
    region("  the one with the guard", base, other);
    guard(PAGE_READWRITE | PAGE_GUARD);
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    let got = VirtualQuery(base as *const c_void, other as *mut _, size);
    say!(
        "VirtualQuery answers into a guard page: {} error {}",
        got,
        GetLastError()
    );
    region("  the one with the guard", base, other);
    frees(base);
}

/// To commit a page that this program has from the beginning. Each keeps what it allows, so nothing changes if it works.
unsafe fn commit_what_is_there() {
    let here = 0u8;
    let page = |at: usize| (at & !(PAGE - 1)) as At;
    let stack = page(&raw const here as usize);
    placed(
        "commit a page of my stack",
        stack,
        alloc(stack, PAGE, MEM_COMMIT, PAGE_READWRITE),
    );
    let code = page(commit_what_is_there as *const () as usize);
    placed(
        "commit a page of my code",
        code,
        alloc(code, PAGE, MEM_COMMIT, PAGE_EXECUTE_READ),
    );
    region("  region", code, code);
}

/// Two regions, one right behind the other, each of 64 KiB.
unsafe fn neighbours() {
    let base = alloc(null_mut(), MIB, MEM_RESERVE, PAGE_READWRITE);
    frees(base);
    let kib_64 = 16 * PAGE;
    let first = alloc(base, kib_64, MEM_RESERVE, PAGE_READWRITE);
    let second = alloc(base.add(kib_64), kib_64, MEM_RESERVE, PAGE_READWRITE);
    placed("the first of two", base, first);
    placed("  the second", base, second);
    region("  the first", base, first);
    let last = second.sub(PAGE);
    placed(
        "commit the end of the first and the beginning of the second",
        base,
        alloc(last, 2 * PAGE, MEM_COMMIT, PAGE_READWRITE),
    );
    region("  the end of the first", base, last);
    region("  the beginning of the second", base, second);
    alloc(last, PAGE, MEM_COMMIT, PAGE_READWRITE);
    alloc(second, PAGE, MEM_COMMIT, PAGE_READWRITE);
    region("both committed, the first", base, last);
    protect("protect both", last, 2 * PAGE, PAGE_READONLY);
    region("  the end of the first", base, last);
    region("  the beginning of the second", base, second);
    done(
        "decommit both",
        VirtualFree(last as *mut c_void, 2 * PAGE, MEM_DECOMMIT),
    );
    region("  the end of the first", base, last);
    region("  the beginning of the second", base, second);
    done(
        "free the first",
        VirtualFree(first as *mut c_void, 0, MEM_RELEASE),
    );
    region("  the first", base, first);
    region("  the second", base, second);
    done(
        "free the second",
        VirtualFree(second as *mut c_void, 0, MEM_RELEASE),
    );
}

unsafe fn giving_back() {
    let base = alloc(
        null_mut(),
        16 * PAGE,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE,
    );
    let free = |question: &str, at: At, bytes: usize, how: u32| {
        done(question, VirtualFree(at as *mut c_void, bytes, how))
    };
    free("free with no kind", base, 0, 0);
    free("free with both kinds", base, 0, MEM_DECOMMIT | MEM_RELEASE);
    free("free with another kind", base, 0, MEM_RELEASE | 1);
    free("release with its size", base, 16 * PAGE, MEM_RELEASE);
    free(
        "decommit 2 bytes across two pages",
        base.add(3 * PAGE - 1),
        2,
        MEM_DECOMMIT,
    );
    region("  what is before", base, base);
    region("  the two", base, base.add(2 * PAGE));
    region("  what is behind", base, base.add(4 * PAGE));
    free(
        "decommit nothing in the middle",
        base.add(PAGE),
        0,
        MEM_DECOMMIT,
    );
    free(
        "decommit more than there is",
        base.add(8 * PAGE),
        16 * PAGE,
        MEM_DECOMMIT,
    );
    region("  region", base, base.add(8 * PAGE));
    free(
        "release a little behind its beginning",
        base.add(8),
        0,
        MEM_RELEASE,
    );
    region("  region", base, base);
    frees(base);
    free("decommit what is free", base, PAGE, MEM_DECOMMIT);
    free("release null", null_mut(), 0, MEM_RELEASE);
}

/// What each protection allows, and what the fault says.
unsafe fn protections() {
    let base = alloc(
        null_mut(),
        2 * PAGE,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE,
    );
    write("a `ret`", base, 0xc3);
    for (question, to) in [
        ("no access", PAGE_NOACCESS),
        ("read", PAGE_READONLY),
        ("read and write", PAGE_READWRITE),
        ("execute", PAGE_EXECUTE),
        ("execute and read", PAGE_EXECUTE_READ),
        ("execute, read and write", PAGE_EXECUTE_READWRITE),
        ("guard and execute", PAGE_GUARD | PAGE_EXECUTE_READ),
    ] {
        protect(question, base, PAGE, to);
        region("  region", base, base);
        run("  run it", base);
        read("  read it", base);
        write("  write it", base, 0xc3);
    }
    protect(
        "read, for 2 bytes across two pages",
        base.add(PAGE - 1),
        2,
        PAGE_READONLY,
    );
    region("  region", base, base);
    protect("no bytes", base, 0, PAGE_READWRITE);
    protect("no protection", base, PAGE, 0);
    protect(
        "two protections",
        base,
        PAGE,
        PAGE_READONLY | PAGE_READWRITE,
    );
    protect(
        "guard and no access",
        base,
        PAGE,
        PAGE_GUARD | PAGE_NOACCESS,
    );
    protect("more than there is", base, MIB, PAGE_READWRITE);
    region("  region", base, base);
    done(
        "no place for the old one",
        VirtualProtect(base as *const c_void, PAGE, PAGE_READWRITE, null_mut()),
    );
    region("  region", base, base);
    placed(
        "commit again, with a guard",
        base,
        alloc(base, PAGE, MEM_COMMIT, PAGE_READWRITE | PAGE_GUARD),
    );
    region("  region", base, base);
    frees(base);
}

unsafe fn asking() {
    let base = alloc(
        null_mut(),
        4 * PAGE,
        MEM_RESERVE | MEM_COMMIT,
        PAGE_READWRITE,
    );
    region("in the middle of a page", base, base.add(PAGE + 5));
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    let mut it: MEMORY_BASIC_INFORMATION = zeroed();
    let mut asks = |question: &str, at: At, len: usize| {
        let got = VirtualQuery(at as *const c_void, &mut it, len);
        if got == 0 {
            say!("{}: error {}", question, GetLastError());
        } else {
            say!("{}: {} bytes", question, got);
        }
        got
    };
    asks("room for one", base, size);
    asks("a byte too short", base, size - 1);
    asks("no room", base, 0);
    asks("more room", base, size + 8);
    asks("the highest address", 0x7fff_fffe_ffffusize as At, size);
    asks("above it", 0x7fff_ffff_0000usize as At, size);
    asks("the kernel's half", 0xffff_8000_0000_0000usize as At, size);
    let nowhere = VirtualQuery(base as *const c_void, null_mut(), size);
    say!(
        "no place for the answer: {} error {}",
        nowhere,
        GetLastError()
    );
    frees(base);

    let mut it: MEMORY_BASIC_INFORMATION = zeroed();
    VirtualQuery(null(), &mut it, size);
    say!(
        "null: base {:#x} state {:#x} protect {:#x} type {:#x} allocation {:#x} {:#x}",
        it.BaseAddress as usize,
        it.State,
        it.Protect,
        it.Type,
        it.AllocationBase as usize,
        it.AllocationProtect
    );
    let here = &raw const it;
    VirtualQuery(here as *const c_void, &mut it, size);
    say!(
        "my stack: state {:#x} protect {:#x} type {:#x} allocated with {:#x}",
        it.State,
        it.Protect,
        it.Type,
        it.AllocationProtect
    );
    VirtualQuery(it.AllocationBase, &mut it, size);
    say!(
        "  its lowest page: state {:#x} protect {:#x}",
        it.State,
        it.Protect
    );
    let code = asking as *const () as *const c_void;
    VirtualQuery(code, &mut it, size);
    say!(
        "my code: state {:#x} protect {:#x} type {:#x} allocated with {:#x}",
        it.State,
        it.Protect,
        it.Type,
        it.AllocationProtect
    );
    let first = it.AllocationBase as *const u8;
    say!(
        "  its file begins with {:#x} {:#x}",
        first.read(),
        first.add(1).read()
    );
    let file = first as At;
    done(
        "  free it",
        VirtualFree(file as *mut c_void, 0, MEM_RELEASE),
    );
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        AddVectoredExceptionHandler(1, Some(note));
        system();
        reserving();
        committing();
        guards();
        choosing();
        nothing();
        answers_in_the_way();
        commit_what_is_there();
        neighbours();
        giving_back();
        protections();
        asking();
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

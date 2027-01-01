//! Clean-room x86_64 Windows console fixture asking three things: what a program hears that wants more memory than any machine has, the same beside the limit of
//! a job, and what a name of blanks and points means where a file is opened. Node's own tests need the first and the last.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: V8 and Node's buffers (`test/pummel/test-buffer-large-size-*.js` in Node v26.15.1, MIT licence) take a block of some GiB and go on without if
//! they get none. OpenSSL opens the file that `OPENSSL_CONF` names, and `test/parallel/test-crypto-fips.js` names one space.
//!
//! Microsoft's page of VirtualAlloc says that memory is charged when it's committed, "from the overall size of memory and the paging files on disk". Such a file
//! may grow, so the exact limit isn't asked. 16 TiB fit into a program's addresses, and no page file takes them. Only one page is ever touched.
//!
//! The limit of a job is exact, so there the program can ask what counts. It makes a job with a limit for each program in it, goes into it, and after that into one with a
//! limit for all of them together. That comes last, because nobody leaves a job.
//!
//! What is known beforehand, so that a wrong question shows. `m`: 16 TiB of addresses are there, the second page can be committed after the refusal and keeps its byte, and a
//! protection that isn't one is error 87. `n`: no name is error 3, a point is `C:\`, and it's a folder and no file, error 5. `j`: a job can be made, 64 of 256 MiB are there,
//! and as many addresses as one likes.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. With a letter behind its name it asks only one
//! part: `m`, `n` or `j`. It starts nothing and writes no file.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileAttributesW, GetFullPathNameW, WriteFile, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, HeapReAlloc, VirtualAlloc, VirtualFree, VirtualQuery,
    HEAP_ZERO_MEMORY, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcess};

/// One line of text, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Line {
    const fn empty() -> Line {
        Line {
            bytes: [0; 256],
            len: 0,
        }
    }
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
        let mut line = Line::empty();
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line.bytes.as_ptr(), line.len as u32, &mut written, null_mut());
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
const PAGE: usize = 4096;
/// 16 TiB: an eighth of a program's addresses, and more than any machine has.
const TOO_MUCH: usize = 1 << 44;

/// Asks for memory, and says whether there is some. It gives back the place.
unsafe fn asks(what: &str, at: *mut u8, bytes: usize, how: u32, its: u32) -> *mut u8 {
    SetLastError(BEFORE);
    let got = VirtualAlloc(at as *const c_void, bytes, how, its) as *mut u8;
    let error = GetLastError();
    say!("{}: there {}, error {}", what, !got.is_null(), error);
    got
}
unsafe fn frees(at: *mut u8) {
    if !at.is_null() {
        VirtualFree(at as *mut c_void, 0, MEM_RELEASE);
    }
}
unsafe fn shows(what: &str, base: *mut u8, at: usize) {
    let mut its: MEMORY_BASIC_INFORMATION = zeroed();
    let place = base.add(at) as *const c_void;
    VirtualQuery(place, &mut its, size_of::<MEMORY_BASIC_INFORMATION>());
    say!(
        "  {}: +{:#x} size {:#x} state {:#x} protect {:#x}",
        what,
        (its.BaseAddress as usize).wrapping_sub(base as usize),
        its.RegionSize,
        its.State,
        its.Protect
    );
}
unsafe fn memory() {
    let both = MEM_RESERVE | MEM_COMMIT;
    let none = null_mut();
    for (what, how, its) in [
        ("reserve 16 TiB", MEM_RESERVE, PAGE_READWRITE),
        ("reserve and commit them", both, PAGE_READWRITE),
        ("  as commit alone", MEM_COMMIT, PAGE_READWRITE),
        ("  to read only", both, PAGE_READONLY),
        ("  without any right", both, PAGE_NOACCESS),
        ("  with a protection that isn't one", both, 3),
    ] {
        frees(asks(what, none, TOO_MUCH, how, its));
    }

    let all = asks(
        "reserve them again",
        none,
        TOO_MUCH,
        MEM_RESERVE,
        PAGE_READWRITE,
    );
    if !all.is_null() {
        asks(
            "commit all of them",
            all,
            TOO_MUCH,
            MEM_COMMIT,
            PAGE_READWRITE,
        );
        shows("after that", all, 0);
        let page = asks(
            "commit the second page",
            all.add(PAGE),
            PAGE,
            MEM_COMMIT,
            PAGE_READWRITE,
        );
        if !page.is_null() {
            page.write_volatile(0x5a);
        }
        asks(
            "commit all, to read only",
            all,
            TOO_MUCH,
            MEM_COMMIT,
            PAGE_READONLY,
        );
        shows("the first page", all, 0);
        shows("the second page", all, PAGE);
        shows("the third page", all, 2 * PAGE);
        if !page.is_null() {
            say!("  its byte: {:#x}", page.read_volatile());
        }
        asks(
            "commit from the middle past the end",
            all.add(TOO_MUCH / 2),
            TOO_MUCH,
            MEM_COMMIT,
            PAGE_READWRITE,
        );
        asks(
            "reserve and commit where that is",
            all,
            TOO_MUCH,
            both,
            PAGE_READWRITE,
        );
    }
    frees(all);
    let small = asks(
        "reserve 64 KiB",
        none,
        16 * PAGE,
        MEM_RESERVE,
        PAGE_READWRITE,
    );
    if !small.is_null() {
        asks(
            "commit 16 TiB from there",
            small,
            TOO_MUCH,
            MEM_COMMIT,
            PAGE_READWRITE,
        );
    }
    frees(small);

    let heap = GetProcessHeap();
    for (what, how) in [
        ("16 TiB of the heap", 0),
        ("  with zeros", HEAP_ZERO_MEMORY),
    ] {
        SetLastError(BEFORE);
        let got = HeapAlloc(heap, how, TOO_MUCH);
        let error = GetLastError();
        say!("{}: there {}, error {}", what, !got.is_null(), error);
        if !got.is_null() {
            HeapFree(heap, 0, got);
        }
    }
    let block = HeapAlloc(heap, HEAP_ZERO_MEMORY, 100) as *mut u8;
    if !block.is_null() {
        block.write_volatile(0x5a);
        SetLastError(BEFORE);
        let got = HeapReAlloc(heap, 0, block as *const c_void, TOO_MUCH);
        let error = GetLastError();
        say!(
            "a block grows to 16 TiB: there {}, error {}",
            !got.is_null(),
            error
        );
        if got.is_null() {
            say!("  its byte: {:#x}", block.read_volatile());
            HeapFree(heap, 0, block as *const c_void);
        }
    }
}

unsafe fn opens(what: &str, name: *const u16, flags: u32) {
    const READS: u32 = 0x8000_0000;
    let shared = FILE_SHARE_READ | FILE_SHARE_WRITE;
    SetLastError(BEFORE);
    let its = CreateFileW(
        name,
        READS,
        shared,
        null(),
        OPEN_EXISTING,
        flags,
        null_mut(),
    );
    let error = GetLastError();
    say!(
        "  {}: there {}, error {}",
        what,
        its != INVALID_HANDLE_VALUE,
        error
    );
    if its != INVALID_HANDLE_VALUE {
        CloseHandle(its);
    }
}
unsafe fn names() {
    const ROOT: [u16; 4] = [0x43, 0x3a, 0x5c, 0];
    SetCurrentDirectoryW(ROOT.as_ptr());
    for text in [
        "", " ", "  ", ".", " .", ". ", " . ", "..  ", "...", ". .", " \\", ".\\ ", "C: ", "C:\\ ",
        "\t",
    ] {
        let mut name = [0u16; 8];
        for (to, from) in name.iter_mut().zip(text.bytes()) {
            *to = from.into()
        }
        let name = name.as_ptr();
        say!("the name {:?}", text);
        opens("a file", name, 0);
        opens("or a folder", name, FILE_FLAG_BACKUP_SEMANTICS);
        SetLastError(BEFORE);
        let its = GetFileAttributesW(name);
        let error = GetLastError();
        say!(
            "  its attributes: there {}, error {}",
            its != u32::MAX,
            error
        );
        let mut to = [0u16; 64];
        SetLastError(BEFORE);
        let len = GetFullPathNameW(name, to.len() as u32, to.as_mut_ptr(), null_mut());
        let error = GetLastError();
        let mut whole = [0u8; 64];
        for (to, from) in whole.iter_mut().zip(&to[..(len as usize).min(64)]) {
            *to = u8::try_from(*from).unwrap_or(b'?')
        }
        let whole = core::str::from_utf8(&whole[..(len as usize).min(64)]).unwrap_or("?");
        say!("  all of it: {} {:?} error {}", len, whole, error);
    }
}

/// What a job lets each program commit, or all of them together.
const LIMIT: usize = 256 << 20;
const MIB: usize = 1 << 20;

/// Goes into a new job with this limit. The handle stays open.
unsafe fn goes_into_a_job(what: &str, flag: u32) {
    SetLastError(BEFORE);
    let job = CreateJobObjectW(null(), null());
    let mut its: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
    its.BasicLimitInformation.LimitFlags = flag;
    its.ProcessMemoryLimit = LIMIT;
    its.JobMemoryLimit = LIMIT;
    let set = SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        &its as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
        size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    );
    let joined = AssignProcessToJobObject(job, GetCurrentProcess());
    let error = GetLastError();
    say!(
        "{}: made {}, set {}, joined {}, error {}",
        what,
        !job.is_null(),
        set,
        joined,
        error
    );
}
unsafe fn in_a_job() {
    let both = MEM_RESERVE | MEM_COMMIT;
    let none = null_mut();
    goes_into_a_job(
        "a job with 256 MiB for each program",
        JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    );
    frees(asks(
        "  reserve 1 GiB",
        none,
        4 * LIMIT,
        MEM_RESERVE,
        PAGE_READWRITE,
    ));
    frees(asks(
        "  commit 64 MiB",
        none,
        64 * MIB,
        both,
        PAGE_READWRITE,
    ));
    frees(asks("  commit 256 MiB", none, LIMIT, both, PAGE_READWRITE));
    let most = asks("  commit 160 MiB", none, 160 * MIB, both, PAGE_READWRITE);
    frees(asks(
        "  and 160 more",
        none,
        160 * MIB,
        both,
        PAGE_READWRITE,
    ));
    frees(asks(
        "  and 160 without any right",
        none,
        160 * MIB,
        both,
        PAGE_NOACCESS,
    ));
    frees(asks(
        "  and 160 of addresses",
        none,
        160 * MIB,
        MEM_RESERVE,
        PAGE_READWRITE,
    ));
    if !most.is_null() {
        asks(
            "  commit the first 160 again",
            most,
            160 * MIB,
            MEM_COMMIT,
            PAGE_READWRITE,
        );
        let gone = VirtualFree(most as *mut c_void, 128 * MIB, MEM_DECOMMIT);
        say!("  give 128 of them back: {}", gone);
    }
    frees(asks(
        "  and 160 more now",
        none,
        160 * MIB,
        both,
        PAGE_READWRITE,
    ));
    let heap = GetProcessHeap();
    SetLastError(BEFORE);
    let got = HeapAlloc(heap, 0, LIMIT);
    let error = GetLastError();
    say!(
        "  256 MiB of the heap: there {}, error {}",
        !got.is_null(),
        error
    );
    frees(most);
    frees(asks(
        "  160 once all is free",
        none,
        160 * MIB,
        both,
        PAGE_READWRITE,
    ));
    goes_into_a_job(
        "and a job with 256 MiB for all",
        JOB_OBJECT_LIMIT_JOB_MEMORY,
    );
    frees(asks(
        "  commit 64 MiB",
        none,
        64 * MIB,
        both,
        PAGE_READWRITE,
    ));
    frees(asks("  commit 256 MiB", none, LIMIT, both, PAGE_READWRITE));
}

/// The letter behind the program's name, or 0.
unsafe fn letter() -> u16 {
    let line: *const u16 = GetCommandLineW();
    let (mut at, mut quoted) = (0, false);
    while *line.add(at) != 0 && (quoted || *line.add(at) != 0x20) {
        quoted ^= *line.add(at) == 0x22;
        at += 1
    }
    while *line.add(at) == 0x20 {
        at += 1
    }
    *line.add(at)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let part = letter();
        if part == 0 || part == u16::from(b'm') {
            memory()
        }
        if part == 0 || part == u16::from(b'n') {
            names()
        }
        if part == 0 || part == u16::from(b'j') {
            in_a_job()
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking what follows if the first of two functions in a program's own `.tls` list has an exception that nobody takes. Does the second one still
//! hear, does the thread or the program go on, and is the program's filter asked?
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `end_asks-crashes.json` and `caught_ends-filter.json` have the program's end, and `fails_inside.json` has the lists of libraries with one function each. This has the program's start, and the
//! beginning and end of a thread.
//!
//! "Too late" means that it took more than five seconds.
#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SetUnhandledExceptionFilter, EXCEPTION_POINTERS, SEM_FAILCRITICALERRORS,
    SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, GetCurrentThreadId, GetExitCodeThread,
    ResumeThread, TerminateProcess, WaitForSingleObject, CREATE_SUSPENDED,
};

// The compiler may call these two, and there is no library that has them.
#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    core::arch::asm!("rep movsb", inout("rdi") to => _, inout("rsi") from => _, inout("rcx") len => _);
    to
}
#[no_mangle]
unsafe extern "C" fn memset(to: *mut u8, byte: i32, len: usize) -> *mut u8 {
    core::arch::asm!("rep stosb", inout("rdi") to => _, in("al") byte as u8, inout("rcx") len => _);
    to
}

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
const PROGRAM_BEGINS: u32 = 1;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;
/// How long somebody waits for what may never come.
const MAY_NOT_COME: u32 = 5_000;

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u8,
    ends: *const u8,
    index: *const AtomicU32,
    callbacks: *const [Option<Callback>; 3],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);
#[link_section = ".data"]
static mut FIRST: [u8; 8] = [1; 8];
static INDEX: AtomicU32 = AtomicU32::new(0);
static CALLBACKS: [Option<Callback>; 3] = [Some(first), Some(second), None];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: (&raw const FIRST).cast(),
    ends: unsafe { (&raw const FIRST).cast::<u8>().add(8) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 0,
};

/// At which reason the first function fails next.
static FAILS_AT: AtomicU32 = AtomicU32::new(PROGRAM_BEGINS);
/// The program's own two threads. Windows has some of its own in a program, and they hear too.
static FIRST_ONE: AtomicU32 = AtomicU32::new(0);
static THE_ONE: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn filter(its: *const EXCEPTION_POINTERS) -> i32 {
    let code = (*(*its).ExceptionRecord).ExceptionCode;
    say!("  the filter hears {:#x}", code as u32);
    // "EXCEPTION_CONTINUE_SEARCH".
    0
}
fn is_ours() -> bool {
    let me = unsafe { GetCurrentThreadId() };
    [&FIRST_ONE, &THE_ONE]
        .iter()
        .any(|its| its.load(SeqCst) == me)
}
unsafe extern "system" fn first(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == PROGRAM_BEGINS {
        FIRST_ONE.store(GetCurrentThreadId(), SeqCst);
        // Nobody can answer a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        SetUnhandledExceptionFilter(Some(filter));
        say!("the first function fails as the program starts");
    }
    if is_ours() {
        say!("  the first function hears {reason}");
        if FAILS_AT.load(SeqCst) == reason {
            FAILS_AT.store(BEFORE, SeqCst);
            // No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
            asm!("mov eax, [{}]", in(reg) 0x1000usize, out("eax") _)
        }
    }
}
unsafe extern "system" fn second(_: *mut c_void, reason: u32, _: *mut c_void) {
    if is_ours() {
        say!("  the second one hears {reason}")
    }
}
unsafe extern "system" fn runs(_: *mut c_void) -> u32 {
    say!("  the thread runs");
    9
}
unsafe fn thread(question: &str, fails_at: u32) {
    say!("{question}");
    let mut number = 0;
    let its = CreateThread(null(), 0, Some(runs), null(), CREATE_SUSPENDED, &mut number);
    THE_ONE.store(number, SeqCst);
    FAILS_AT.store(fails_at, SeqCst);
    ResumeThread(its);
    over(its);
}
unsafe fn over(thread: HANDLE) {
    let wait = WaitForSingleObject(thread, MAY_NOT_COME);
    let is = match wait {
        0 => "in time",
        0x102 => "too late",
        _ => "no wait",
    };
    let mut code = BEFORE;
    GetExitCodeThread(thread, &mut code);
    say!("  the thread ends {is}, code {code}");
    if wait != 0 {
        TerminateProcess(GetCurrentProcess(), 9);
    }
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        say!("  the program runs");
        thread("it fails as a thread begins", THREAD_BEGINS);
        thread("it fails as a thread ends", THREAD_ENDS);
        thread("nobody fails", BEFORE);
        say!("the program ends");
        ExitProcess(5)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

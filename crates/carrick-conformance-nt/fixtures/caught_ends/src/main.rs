//! Clean-room x86_64 Windows console fixture asking what is left of a program's end if the program catches it. It calls `ExitProcess` with 5 below a frame
//! with a handler. The function that the program's file names for the end reads where nothing is, the frame takes that exception, and the program goes on behind
//! its call of `ExitProcess`. Then it does what the word says:
//!
//! - `filter`: it reads where nothing is once more, and no frame takes that. Is its filter asked, and with which code does it end?
//! - `heap`: it gives a block back twice. Before an `ExitProcess` that ends a program at once, and on the way out it doesn't.
//! - `again`: it calls `ExitProcess` with 6. Do the two functions hear of the end once more, and which code counts?
//! - `thread`: it makes a thread and waits for it. Does the thread run?
//! - `returns`: its first function returns 8.
//!
//! Who needs it: our kernel has to know whether a program is on its way out, because a broken heap and the filter depend on that.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output says what the program saw and never whether that is right: the recording from Windows is the answer.

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RtlUnwindEx, SetUnhandledExceptionFilter, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_POINTERS,
    EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapFree};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetExitCodeThread, WaitForSingleObject,
};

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
static CALLBACKS: [Option<Callback>; 3] = [Some(breaks), Some(hears), None];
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

/// What the program does after its end: the second letter of the word. Before that it's 0.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// The first one.
static WORD: AtomicU32 = AtomicU32::new(0);
/// `DLL_PROCESS_DETACH`.
const ENDS: u32 = 0;

global_asm!(
    ".globl ends_below_a_frame",
    ".seh_proc ends_below_a_frame",
    "ends_below_a_frame:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "mov ecx, 5",
    "call {ends}",
    "xor eax, eax",
    ".globl lands_here",
    "lands_here:",
    "add rsp, 0x28",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
    ends = sym ends_with,
);
unsafe extern "system" fn ends_with(code: u32) -> ! {
    ExitProcess(code)
}
extern "system" {
    fn ends_below_a_frame() -> usize;
    fn lands_here();
}
#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let (code, flags) = ((*record).ExceptionCode, (*record).ExceptionFlags);
    say!("  the frame hears {:#x} flags {:#x}", code as u32, flags);
    // "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND".
    if flags & 6 == 0 {
        say!("  and takes it");
        let told = &*told;
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            record,
            0x77 as *const c_void,
            told.ContextRecord,
            told.HistoryTable,
        )
    }
    // "ExceptionContinueSearch".
    1
}
unsafe extern "system" fn filter(its: *const EXCEPTION_POINTERS) -> i32 {
    let code = (*(*its).ExceptionRecord).ExceptionCode;
    say!("  the filter hears {:#x}", code as u32);
    0
}
const BEFORE: u32 = 777;
/// How often each function has heard of the end.
static HEARD: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
unsafe fn reads_nowhere() {
    asm!("mov eax, [{}]", in(reg) 0x1000usize, out("eax") _)
}
unsafe extern "system" fn breaks(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == ENDS {
        let nth = HEARD[0].fetch_add(1, SeqCst);
        say!("the first function hears of the end, {} times before", nth);
        if nth == 0 {
            reads_nowhere()
        }
    }
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == ENDS {
        let nth = HEARD[1].fetch_add(1, SeqCst);
        say!("the second function hears of the end, {} times before", nth)
    }
}
unsafe extern "system" fn runs(_: *mut c_void) -> u32 {
    say!("  the thread runs");
    9
}
#[inline(never)]
unsafe fn goes_on() -> u32 {
    match PLAN.load(SeqCst) as u8 {
        b'i' => {
            say!("it reads where nothing is");
            reads_nowhere();
            say!("  it goes on")
        }
        b'e' if WORD.load(SeqCst) == u32::from(b'h') => {
            let heap = GetProcessHeap();
            let block = HeapAlloc(heap, 0, 64);
            SetLastError(BEFORE);
            let is = HeapFree(heap, 0, block);
            say!("a block goes: {} error {}", is, GetLastError());
            SetLastError(BEFORE);
            let is = HeapFree(heap, 0, block);
            say!("  and once more: {} error {}", is, GetLastError())
        }
        b'g' => {
            say!("it calls ExitProcess once more");
            ExitProcess(6)
        }
        b'h' => {
            SetLastError(BEFORE);
            let its = CreateThread(null(), 0, Some(runs), null(), 0, null_mut());
            let error = GetLastError();
            say!("a new thread: there {} error {}", !its.is_null(), error);
            if !its.is_null() {
                let is = WaitForSingleObject(its, 2000);
                let mut code = 0;
                GetExitCodeThread(its, &mut code);
                say!("  a wait of two seconds {:#x}, and its code {}", is, code)
            }
        }
        _ => {}
    }
    8
}
/// The first two letters of the program's one word, or 0.
unsafe fn word() -> [u16; 2] {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return [*line.add(at + 1), *line.add(at + 2)];
        }
        at += 1
    }
    [0; 2]
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> u32 {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
        let [first, second] = word().map(u32::from);
        WORD.store(first, SeqCst);
        PLAN.store(second, SeqCst);
        let is = ends_below_a_frame();
        say!("it goes on behind its end with {:#x}", is);
        goes_on()
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

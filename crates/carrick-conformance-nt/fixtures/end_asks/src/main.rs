//! Clean-room x86_64 Windows console fixture asking who hears what if something goes wrong while a program ends. It calls `ExitProcess` with 5, and the function
//! that the program's file names for that does what the word says:
//!
//! - `heap`: it gives the heap blocks that it doesn't have, and says what each call gives back. `end_breaks.exe heap` has shown that the program goes on.
//! - `crashes`: it reads where nothing is, below a frame with a handler, and there is a vectored handler too. Neither of them takes the exception.
//! - `caught`: the same, and the frame takes the exception.
//!
//! Who needs it: whoever starts a program and looks at its exit code, such as `go test`.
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

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RtlUnwindEx, SetUnhandledExceptionFilter, CONTEXT,
    DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, HeapReAlloc, HeapSize,
};
use windows_sys::Win32::System::Threading::ExitProcess;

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

/// What the function does when the program ends: the second letter of the word. Before that it's 0.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// `DLL_PROCESS_DETACH`.
const ENDS: u32 = 0;

global_asm!(
    ".globl has_a_handler",
    ".seh_proc has_a_handler",
    "has_a_handler:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    // No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
    "mov ecx, 0x1000",
    "mov eax, [rcx]",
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
);
extern "system" {
    fn has_a_handler() -> usize;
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
    if flags & 6 == 0 && PLAN.load(SeqCst) == u32::from(b'a') {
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
unsafe extern "system" fn vectored(its: *mut EXCEPTION_POINTERS) -> i32 {
    let code = (*(*its).ExceptionRecord).ExceptionCode;
    say!("  the vectored handler hears {:#x}", code as u32);
    // "EXCEPTION_CONTINUE_SEARCH".
    0
}
unsafe extern "system" fn filter(its: *const EXCEPTION_POINTERS) -> i32 {
    let code = (*(*its).ExceptionRecord).ExceptionCode;
    say!("  the filter hears {:#x}", code as u32);
    0
}
const BEFORE: u32 = 777;
#[inline(never)]
unsafe fn asks_the_heap() {
    let heap = GetProcessHeap();
    let block = HeapAlloc(heap, 0, 64);
    let middle = block.cast::<u8>().add(16).cast::<c_void>();
    HeapFree(heap, 0, HeapAlloc(heap, 0, 64));
    SetLastError(BEFORE);
    let is = HeapFree(heap, 0, middle);
    say!(
        "the middle of a block goes: {} error {}",
        is,
        GetLastError()
    );
    SetLastError(BEFORE);
    let is = HeapSize(heap, 0, middle);
    say!("  its length: {:#x} error {}", is, GetLastError());
    SetLastError(BEFORE);
    let is = HeapReAlloc(heap, 0, middle, 128);
    say!(
        "  it gets longer: null {} error {}",
        is.is_null(),
        GetLastError()
    );
    SetLastError(BEFORE);
    let is = HeapFree(heap, 0, block);
    say!("the block itself goes: {} error {}", is, GetLastError());
    SetLastError(BEFORE);
    let is = HeapFree(heap, 0, block);
    say!("  and once more: {} error {}", is, GetLastError());
    SetLastError(BEFORE);
    let is = HeapFree(heap, 0, null());
    say!("nothing goes: {} error {}", is, GetLastError());
    let more = HeapAlloc(heap, 0, 64);
    say!("there is still memory: {}", !more.is_null())
}
unsafe extern "system" fn breaks(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason != ENDS {
        return;
    }
    match PLAN.load(SeqCst) as u8 {
        0 => return,
        b'e' => asks_the_heap(),
        _ => {
            say!("it reads where nothing is");
            let is = has_a_handler();
            say!("  it goes on with {:#x}", is)
        }
    }
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == ENDS {
        say!("the second function hears of the end")
    }
}
/// The second letter of the program's one word, or 0.
unsafe fn word() -> u16 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return *line.add(at + 2);
        }
        at += 1
    }
    0
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
        AddVectoredExceptionHandler(1, Some(vectored));
        PLAN.store(word().into(), SeqCst);
        ExitProcess(5)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

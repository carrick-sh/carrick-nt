//! Clean-room x86_64 Windows console fixture asking with which code a program ends that breaks while it ends. It calls `ExitProcess` with 5, and the
//! first of two functions that the program's file names for that does what the word says:
//!
//! - `fastfail`: `__fastfail`, which is `int 0x29`.
//! - `heap`: it gives a block of the heap back twice.
//! - `raise`: `RaiseFailFastException`.
//! - `crashes`: it reads where nothing is.
//!
//! The exit code is the answer. The program also has a filter for what nobody handles, and the second function says that it hears of the end. So the
//! lines say whether either of them is asked. `end_edges.exe crashes` had one function and no filter.
//!
//! Who needs it: whoever starts a program and looks at its exit code, such as `go test`. A Rust program for Windows aborts with `__fastfail`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::{self, Write};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseFailFastException, SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc, HeapFree};
use windows_sys::Win32::System::Threading::ExitProcess;

struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(fmt::Error)? = byte;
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

/// What the function does when the program ends: the first letter of the word. Before that it's 0.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;
/// `DLL_PROCESS_DETACH`.
const ENDS: u32 = 0;

unsafe extern "system" fn breaks(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason != ENDS {
        return;
    }
    match PLAN.swap(0, SeqCst) as u8 {
        0 => return,
        b'f' => {
            say!("it says __fastfail");
            // 7 is "FAST_FAIL_FATAL_APP_EXIT".
            asm!("int 0x29", in("ecx") 7u32)
        }
        b'h' => {
            say!("it gives a block back twice");
            let heap = GetProcessHeap();
            let block = HeapAlloc(heap, 0, 64);
            HeapFree(heap, 0, block);
            HeapFree(heap, 0, block);
        }
        b'r' => {
            say!("it calls RaiseFailFastException");
            RaiseFailFastException(null(), null(), 0)
        }
        _ => {
            say!("it reads where nothing is");
            let _ = (NOWHERE as *const u32).read_volatile();
        }
    }
    say!("  and goes on")
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == ENDS {
        say!("the second function hears of the end")
    }
}
unsafe extern "system" fn filter(its: *const EXCEPTION_POINTERS) -> i32 {
    let code = (*(*its).ExceptionRecord).ExceptionCode;
    say!("the filter is asked about {:#x}", code as u32);
    // "EXCEPTION_CONTINUE_SEARCH"
    0
}
/// The first letter of the program's one word, or 0.
unsafe fn word() -> u16 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return *line.add(at + 1);
        }
        at += 1
    }
    0
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
        PLAN.store(word().into(), SeqCst);
        ExitProcess(5)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

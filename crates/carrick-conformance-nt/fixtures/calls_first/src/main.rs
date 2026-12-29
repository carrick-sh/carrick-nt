//! Clean-room x86_64 Windows console fixture asking about an unwind that calls a function before the frames go: `RtlUnwindEx` with a record whose code is
//! `STATUS_UNWIND_CONSOLIDATE`. Microsoft's page for `RtlRestoreContext` describes it. A `catch` in C++ runs that way, because what was thrown still lies in one of
//! the frames.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output says what the program saw and never whether that is right: the recording from Windows is the answer.
//!
//! There are three frames with the same handler. Number 1 takes every exception, 2 and 3 are inside of it, and 3 calls what raises the first one.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, RtlUnwindEx, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Threading::ExitProcess;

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

impl Line {
    fn new() -> Self {
        Line {
            bytes: [0; 256],
            len: 0,
        }
    }

    unsafe fn say(mut self) {
        let _ = self.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            self.bytes.as_ptr(),
            self.len as u32,
            &mut written,
            null_mut(),
        );
    }
}

macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line::new();
        let _ = write!(line, $($text)*);
        line.say();
    }};
}

global_asm!(
    ".globl frame_1",
    ".seh_proc frame_1",
    "frame_1:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "mov ebx, 0x1111",
    "call frame_2",
    ".globl after_call",
    "after_call:",
    "mov ecx, 0",
    "jmp 3f",
    ".globl lands_here",
    "lands_here:",
    "mov ecx, 1",
    "jmp 3f",
    ".globl lands_there",
    "lands_there:",
    "mov ecx, 2",
    "3:",
    "mov dword ptr [rip + WHERE], ecx",
    "mov qword ptr [rip + ITS_RAX], rax",
    "mov qword ptr [rip + ITS_RBX], rbx",
    "add rsp, 0x20",
    "pop rbx",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    // Both have a value of their own in a register that the frame above wants back.
    ".globl frame_2",
    ".seh_proc frame_2",
    "frame_2:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "mov ebx, 0x2222",
    "call frame_3",
    "nop",
    "add rsp, 0x20",
    "pop rbx",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
    ".globl frame_3",
    ".seh_proc frame_3",
    "frame_3:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x30",
    ".seh_stackalloc 0x30",
    ".seh_endprologue",
    "mov ebx, 0x3333",
    // What somebody has thrown would lie here.
    "mov qword ptr [rsp + 0x28], 0x7777",
    "lea rax, [rsp + 0x28]",
    "mov qword ptr [rip + THROWN], rax",
    "call raises_first",
    "nop",
    "add rsp, 0x30",
    "pop rbx",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 3",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn frame_1();
    fn after_call();
    fn lands_here();
    fn lands_there();
}
/// Where frame 1 went on, and what it had in two registers there.
#[no_mangle]
static WHERE: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static ITS_RAX: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
static ITS_RBX: AtomicU64 = AtomicU64::new(0);
/// Something in frame 3.
#[no_mangle]
static THROWN: AtomicU64 = AtomicU64::new(0);

const FIRST: u32 = 0xe000_0001;
#[no_mangle]
unsafe extern "system" fn raises_first() {
    RaiseException(FIRST, 0, 0, null());
}
/// "STATUS_UNWIND_CONSOLIDATE" in the public header.
const CALLS_FIRST: u32 = 0x8000_0029;
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND" there.
const LEFT: u32 = 0x2 | 0x4;
const RETURNED: usize = 0x77;

/// What the function does that is called before the frames go.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    /// It isn't called: the record has no arguments.
    IsNotCalled,
    /// It says that the program goes on where the unwind wanted to.
    GoesHere,
    GoesThere,
    /// It raises another exception so often, each time out of the function that the one before has called.
    Raises(u32),
}
static QUESTIONS: [(&str, Does); 5] = [
    ("it's called, and says the same place", Does::GoesHere),
    ("it says another place", Does::GoesThere),
    ("the record has no arguments", Does::IsNotCalled),
    ("an exception comes out of it", Does::Raises(1)),
    ("  and another one out of the next", Does::Raises(2)),
];
static NOW: AtomicU32 = AtomicU32::new(0);
/// How many exceptions frame 1 has taken for this question. No question needs eight.
static TAKEN: AtomicU32 = AtomicU32::new(0);
static CALLED: AtomicU32 = AtomicU32::new(0);
fn does() -> Does {
    QUESTIONS[NOW.load(SeqCst) as usize].1
}

unsafe extern "system" fn is_called(record: *mut EXCEPTION_RECORD) -> usize {
    let nth = CALLED.fetch_add(1, SeqCst) + 1;
    let here = 0u8;
    let thrown = THROWN.load(SeqCst);
    let below = (&raw const here as u64) < thrown;
    let its = &*record;
    say!(
        "    called: {:#010x} with {} arguments, the last {:#x}",
        its.ExceptionCode as u32,
        its.NumberParameters,
        its.ExceptionInformation[2]
    );
    // Only the first exception has a frame 3. Later ones come from here.
    say!(
        "      it runs below frame 3: {}, and there is still {:#x}",
        below,
        *(thrown as *const u64)
    );
    match does() {
        Does::GoesThere => lands_there as *const () as usize,
        Does::Raises(times) if nth <= times => {
            say!("      it raises another");
            RaiseException(FIRST + nth, 0, 0, null());
            0
        }
        _ => lands_here as *const () as usize,
    }
}

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let told = &*told;
    let who = *(told.HandlerData as *const u32);
    let (code, flags) = ((*record).ExceptionCode as u32, (*record).ExceptionFlags);
    say!("  frame {} hears {:#010x} flags {:#x}", who, code, flags);
    if who == 1 {
        let at = told.ControlPc;
        let place = if at == after_call as *const () as u64 {
            "after its call"
        } else if at == lands_here as *const () as u64 {
            "where the first unwind wanted to go"
        } else {
            "elsewhere"
        };
        say!("    it's {}", place);
    }
    if who == 1 && flags & LEFT == 0 {
        if TAKEN.fetch_add(1, SeqCst) == 8 {
            say!("  it never ends");
            ExitProcess(3)
        }
        say!("  frame 1 takes it");
        let mut calls: EXCEPTION_RECORD = zeroed();
        calls.ExceptionCode = CALLS_FIRST as i32;
        calls.NumberParameters = if does() == Does::IsNotCalled { 0 } else { 3 };
        calls.ExceptionInformation[0] = is_called as *const () as usize;
        calls.ExceptionInformation[2] = 0x99;
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            &calls,
            RETURNED as *const c_void,
            told.ContextRecord,
            told.HistoryTable,
        );
        say!("  the unwinding came back");
    }
    // "ExceptionContinueSearch".
    1
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for (nth, (text, _)) in QUESTIONS.iter().enumerate() {
            say!("{}", text);
            NOW.store(nth as u32, SeqCst);
            CALLED.store(0, SeqCst);
            TAKEN.store(0, SeqCst);
            frame_1();
            // Whether the first unwind's value is in `rax` after a call, only Windows can say.
            say!(
                "  it goes on at place {}: rax {} rbx {:#x}",
                WHERE.load(SeqCst),
                match ITS_RAX.load(SeqCst) as usize {
                    RETURNED => "as the unwind said",
                    its if its == lands_here as *const () as usize
                        || its == lands_there as *const () as usize =>
                        "as the function said",
                    _ => "something else",
                },
                ITS_RBX.load(SeqCst)
            );
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

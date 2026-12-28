//! Clean-room x86_64 Windows console fixture asking how a program ends when nobody takes its
//! exception: who hears of it, and with which code it ends.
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
//! It needs a word, because each way ends the program, and the exit code is a part of the answer: `no-filter`, `filter-asks`,
//! `filter-takes`, `nowhere`, `raises-when-left`, `filter-changes-code`, `frame-changes-code`, `filter-changes-registers`,
//! `leaves-all`, `leaves-all-alone`.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RaiseException, RtlUnwindEx, SetUnhandledExceptionFilter, CONTEXT,
    DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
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

/// What the program does, one bit each.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// The filter says that it has taken the exception. Otherwise it says "ask the next one".
const FILTER_TAKES: u32 = 1;
/// The handler from the list lets the program go on at a place that no address has, once.
const GOES_NOWHERE: u32 = 2;
/// Frame 2 raises another exception when it hears that the program leaves it, once.
const RAISES_WHEN_LEFT: u32 = 4;
/// The filter writes another code into the record, or frame 2 does when it's left.
const FILTER_CHANGES_CODE: u32 = 8;
const FRAME_CHANGES_CODE: u32 = 16;
/// The filter writes other registers.
const FILTER_CHANGES_REGISTERS: u32 = 32;
/// Frame 1 leaves all frames: `RtlUnwindEx` without a frame. With the record that it was given, or without one.
const LEAVES_ALL: u32 = 64;
const LEAVES_ALL_ALONE: u32 = 128;

fn is_planned(plan: u32) -> bool {
    PLAN.load(SeqCst) & plan != 0
}
/// Is this planned? If so, it's done.
fn once(plan: u32) -> bool {
    PLAN.fetch_and(!plan, SeqCst) & plan != 0
}
/// How often anybody was asked. If nothing else ends this, the program does.
static HEARD: AtomicU32 = AtomicU32::new(0);
const ENOUGH: u32 = 40;
macro_rules! hear {
    ($($text:tt)*) => {{
        if HEARD.fetch_add(1, SeqCst) == ENOUGH {
            say!("  asked {} times, and still no end", ENOUGH);
            ExitProcess(3);
        }
        say!($($text)*);
    }};
}

const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;
const EXECUTE_HANDLER: i32 = 1;
const ASK_THE_NEXT: u32 = 1;
const ONE: u32 = 0xe000_0001;
const TWO: u32 = 0xe000_0002;
const CHANGED: u32 = 0xe000_00cc;
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND".
const UNWINDS: u32 = 0x2 | 0x4;
/// Nobody has such an address, on any CPU of today.
const NOWHERE: u64 = 0x0100_0000_0000_0000;
/// The stack pointer of the program at its first exception.
static STACK: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn first(what: *mut EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&*(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    let code = record.ExceptionCode as u32;
    hear!(
        "  the list hears {:#010x} flags {:#x}",
        code,
        record.ExceptionFlags
    );
    if once(GOES_NOWHERE) {
        STACK.store(context.Rsp, SeqCst);
        say!("  it goes on at a place that no address has");
        context.Rip = NOWHERE;
        return CONTINUE_EXECUTION;
    }
    if STACK.load(SeqCst) != 0 {
        let failed = undefined as *const () as u64;
        let base = GetModuleHandleW(null()) as u64;
        let is_ours = |at: u64| at.wrapping_sub(base) < 0x10_0000;
        for (what, at) in [
            ("its program counter", context.Rip),
            ("the record's address", record.ExceptionAddress as u64),
        ] {
            say!(
                "    {}: that place {}, the first exception's {}, 0 {}, in this program {}",
                what,
                at == NOWHERE,
                at == failed,
                at == 0,
                is_ours(at)
            );
        }
        say!(
            "    the same stack pointer: {}",
            context.Rsp == STACK.load(SeqCst)
        );
        say!("    arguments: {}", record.NumberParameters);
        for nth in 0..(record.NumberParameters as usize).min(4) {
            say!("      {:#x}", record.ExceptionInformation[nth]);
        }
    }
    CONTINUE_SEARCH
}

unsafe extern "system" fn filter(what: *const EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&mut *(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    let code = record.ExceptionCode as u32;
    hear!(
        "  the filter hears {:#010x} flags {:#x}",
        code,
        record.ExceptionFlags
    );
    if is_planned(FILTER_CHANGES_CODE) {
        say!("  it writes another code");
        record.ExceptionCode = CHANGED as i32;
    }
    if is_planned(FILTER_CHANGES_REGISTERS) {
        say!("  it writes other registers");
        context.Rip = NOWHERE;
        context.Rsp = 0x10008;
        context.Rbp = 0;
    }
    if is_planned(FILTER_TAKES) {
        say!("  it says: taken");
        return EXECUTE_HANDLER;
    }
    CONTINUE_SEARCH
}

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    _frame: *mut c_void,
    _context: *mut CONTEXT,
    dispatcher: *mut c_void,
) -> u32 {
    let told = &*(dispatcher as *const DISPATCHER_CONTEXT);
    let who = *(told.HandlerData as *const u32);
    let flags = (*record).ExceptionFlags;
    let code = (*record).ExceptionCode as u32;
    hear!("  frame {} hears {:#010x} flags {:#x}", who, code, flags);
    let is_left = flags & UNWINDS != 0;
    if who == 2 && is_left && once(RAISES_WHEN_LEFT) {
        say!("  it raises another");
        RaiseException(TWO, 0, 0, null());
        say!("  it goes on after that");
    }
    if who == 2 && is_left && is_planned(FRAME_CHANGES_CODE) {
        say!("  it writes another code");
        (*record).ExceptionCode = CHANGED as i32;
    }
    if who == 1 && !is_left {
        let its = if once(LEAVES_ALL) {
            record
        } else if once(LEAVES_ALL_ALONE) {
            null_mut()
        } else {
            return ASK_THE_NEXT;
        };
        say!("  it leaves all frames");
        RtlUnwindEx(null(), null(), its, null(), told.ContextRecord, null());
        say!("  that came back");
    }
    ASK_THE_NEXT
}

// Two frames that run, and call what `rcx` says.
global_asm!(
    ".seh_proc outer",
    "outer:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "call inner",
    "outer_back:",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    ".seh_proc inner",
    "inner:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "call rcx",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
    // Only a leaf, so whoever searches finds frame 2 from here.
    "undefined:",
    "ud2",
    "ret",
);
type Calls = unsafe extern "system" fn();
extern "system" {
    fn outer(calls: Calls);
    fn undefined();
}
unsafe extern "system" fn raises() {
    RaiseException(ONE, 0, 0, null());
}

/// The program's first argument, without its marks.
struct Word {
    letters: [u8; 32],
    len: usize,
}
impl Word {
    unsafe fn read() -> Word {
        let mut at = GetCommandLineW();
        let quoted = *at == u16::from(b'"');
        if quoted {
            at = at.add(1);
        }
        let ends = if quoted { b'"' } else { b' ' };
        while *at != 0 && *at != u16::from(ends) {
            at = at.add(1);
        }
        while *at == u16::from(b'"') || *at == u16::from(b' ') {
            at = at.add(1);
        }
        let mut word = Word {
            letters: [0; 32],
            len: 0,
        };
        for letter in word.letters.iter_mut() {
            if *at == 0 || *at == u16::from(b'"') || *at == u16::from(b' ') {
                break;
            }
            *letter = *at as u8;
            word.len += 1;
            at = at.add(1);
        }
        word
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let word = Word::read();
        let (plan, calls) = match &word.letters[..word.len] {
            b"no-filter" | b"filter-asks" => (0, raises as Calls),
            b"filter-takes" => (FILTER_TAKES, raises as Calls),
            b"nowhere" => (GOES_NOWHERE, undefined as Calls),
            b"raises-when-left" => (RAISES_WHEN_LEFT, raises as Calls),
            b"filter-changes-code" => (FILTER_CHANGES_CODE, raises as Calls),
            b"frame-changes-code" => (FRAME_CHANGES_CODE, raises as Calls),
            b"filter-changes-registers" => (FILTER_CHANGES_REGISTERS, raises as Calls),
            b"leaves-all" => (LEAVES_ALL, raises as Calls),
            b"leaves-all-alone" => (LEAVES_ALL_ALONE, raises as Calls),
            _ => ExitProcess(2),
        };
        PLAN.store(plan, SeqCst);
        AddVectoredExceptionHandler(1, Some(first));
        if &word.letters[..word.len] != b"no-filter" {
            SetUnhandledExceptionFilter(Some(filter));
        }
        say!("frame 2 has an exception");
        outer(calls);
        say!("  the program goes on");
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

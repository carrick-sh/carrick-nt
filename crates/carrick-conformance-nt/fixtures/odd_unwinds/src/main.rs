//! Clean-room x86_64 Windows console fixture asking about odd turns of an unwind. The program does what the word says:
//!
//! - `nowhere`: it calls address 0x1000 and then address 0, each in a frame that takes the exception.
//! - `keeps`: an unwind calls a function first (`STATUS_UNWIND_CONSOLIDATE`, as in `calls_first.exe`), an exception comes out of that one, and the
//!   frame takes it too. Has the frame all registers then that a function keeps?
//! - `changes`: a frame between hears that it is left, and puts another function into the record.
//! - `takes`: it takes the code away.
//! - `puts`: the record has an ordinary code, and it puts this one there.
//! - `bad`: the function gives back an address without code.
//!
//! Who needs it: programs in C++ catch their exceptions with this code, and Node and Chrome are such programs. A Go program that calls a function that isn't there calls
//! address 0.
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
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RaiseException, RtlUnwindEx, CONTEXT, DISPATCHER_CONTEXT,
    EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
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
global_asm!(
    // Every register that a function keeps goes to the stack, and gets a value that says whose it is.
    ".macro keeps_all whose",
    "push rbx",
    ".seh_pushreg rbx",
    "push rbp",
    ".seh_pushreg rbp",
    "push rsi",
    ".seh_pushreg rsi",
    "push rdi",
    ".seh_pushreg rdi",
    "push r12",
    ".seh_pushreg r12",
    "push r13",
    ".seh_pushreg r13",
    "push r14",
    ".seh_pushreg r14",
    "push r15",
    ".seh_pushreg r15",
    "sub rsp, 0xd8",
    ".seh_stackalloc 0xd8",
    ".irp nth, 6,7,8,9,10,11,12,13,14,15",
    "movaps [rsp + 0x30 + 16 * (\\nth - 6)], xmm\\nth",
    ".seh_savexmm xmm\\nth, 0x30 + 16 * (\\nth - 6)",
    ".endr",
    ".seh_endprologue",
    "mov ebx, \\whose + 1",
    "mov ebp, \\whose + 2",
    "mov esi, \\whose + 3",
    "mov edi, \\whose + 4",
    "mov r12d, \\whose + 5",
    "mov r13d, \\whose + 6",
    "mov r14d, \\whose + 7",
    "mov r15d, \\whose + 8",
    ".irp nth, 6,7,8,9,10,11,12,13,14,15",
    "mov eax, \\whose + 3 + \\nth",
    "movd xmm\\nth, eax",
    ".endr",
    ".endm",
    ".macro gives_all",
    ".irp nth, 6,7,8,9,10,11,12,13,14,15",
    "movaps xmm\\nth, [rsp + 0x30 + 16 * (\\nth - 6)]",
    ".endr",
    "add rsp, 0xd8",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "pop rbx",
    "ret",
    ".endm",
    // It takes every exception. Its argument is what frame 2 calls.
    ".globl frame_1",
    ".seh_proc frame_1",
    "frame_1:",
    "keeps_all 0x100",
    "call frame_2",
    "mov eax, 0",
    "jmp 3f",
    ".globl lands_here",
    "lands_here:",
    "mov eax, 1",
    "3:",
    "mov dword ptr [rip + WHERE], eax",
    "mov dword ptr [rip + FOUND], ebx",
    "mov dword ptr [rip + FOUND + 4], ebp",
    "mov dword ptr [rip + FOUND + 8], esi",
    "mov dword ptr [rip + FOUND + 12], edi",
    "mov dword ptr [rip + FOUND + 16], r12d",
    "mov dword ptr [rip + FOUND + 20], r13d",
    "mov dword ptr [rip + FOUND + 24], r14d",
    "mov dword ptr [rip + FOUND + 28], r15d",
    ".irp nth, 6,7,8,9,10,11,12,13,14,15",
    "movd dword ptr [rip + FOUND + 32 + 4 * (\\nth - 6)], xmm\\nth",
    ".endr",
    "gives_all",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    ".globl frame_2",
    ".seh_proc frame_2",
    "frame_2:",
    "keeps_all 0x200",
    "call rcx",
    "nop",
    "gives_all",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn frame_1(calls: usize);
    fn lands_here();
}
/// Where frame 1 went on, and what it had in its registers there.
#[no_mangle]
static WHERE: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static FOUND: [AtomicU32; 18] = [const { AtomicU32::new(0) }; 18];

const FIRST: u32 = 0xe000_0001;
unsafe extern "system" fn raises_first() {
    RaiseException(FIRST, 0, 0, null());
}
/// "STATUS_UNWIND_CONSOLIDATE" in the public header.
const CALLS_FIRST: i32 = 0x8000_0029_u32 as i32;
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND" there.
const LEFT: u32 = 0x2 | 0x4;
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;

/// The first letter of the word.
static WORD: AtomicU32 = AtomicU32::new(0);
fn word() -> u8 {
    WORD.load(SeqCst) as u8
}
/// How many exceptions frame 1 has taken. No word needs four.
static TAKEN: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn is_called(_: *mut EXCEPTION_RECORD) -> usize {
    say!("  the first function is called");
    match word() {
        b'k' => {
            say!("    it raises another");
            RaiseException(FIRST + 1, 0, 0, null());
            0
        }
        b'b' => NOWHERE,
        _ => lands_here as *const () as usize,
    }
}
unsafe extern "system" fn is_called_too(_: *mut EXCEPTION_RECORD) -> usize {
    say!("  the other function is called");
    lands_here as *const () as usize
}
unsafe extern "system" fn vectored(its: *mut EXCEPTION_POINTERS) -> i32 {
    let its = &*(*its).ExceptionRecord;
    let at = its.ExceptionAddress as usize;
    if word() == b'b' && at == NOWHERE {
        say!(
            "  the next instruction is at {:#x}: {:#x}",
            at,
            its.ExceptionCode as u32
        );
        ExitProcess(9)
    }
    // "EXCEPTION_CONTINUE_SEARCH".
    0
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
    let its = &mut *record;
    let (code, flags) = (its.ExceptionCode as u32, its.ExceptionFlags);
    say!("  frame {} hears {:#010x} flags {:#x}", who, code, flags);
    if who == 2 && flags & LEFT != 0 {
        match word() {
            b'c' => its.ExceptionInformation[0] = is_called_too as *const () as usize,
            b't' => its.ExceptionCode = FIRST as i32,
            b'p' => {
                its.ExceptionCode = CALLS_FIRST;
                its.NumberParameters = 3;
                its.ExceptionInformation[0] = is_called_too as *const () as usize
            }
            _ => {}
        }
    }
    if who == 1 && flags & LEFT == 0 {
        let nth = TAKEN.fetch_add(1, SeqCst);
        if nth == 4 {
            say!("  it never ends");
            ExitProcess(3)
        }
        say!("  frame 1 takes it");
        let mut calls: EXCEPTION_RECORD = zeroed();
        calls.ExceptionCode = FIRST as i32;
        // The second exception of `keeps` is taken as any other one.
        if nth == 0 && !matches!(word(), b'n' | b'p') {
            calls.ExceptionCode = CALLS_FIRST;
            calls.NumberParameters = 3;
            calls.ExceptionInformation[0] = is_called as *const () as usize
        }
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            &calls,
            null(),
            told.ContextRecord,
            told.HistoryTable,
        );
        say!("  the unwinding came back");
    }
    // "ExceptionContinueSearch".
    1
}
#[inline(never)]
unsafe fn runs(question: &str, calls: usize) {
    say!("{}", question);
    TAKEN.store(0, SeqCst);
    WHERE.store(9, SeqCst);
    frame_1(calls);
    let kept = |(nth, its): (usize, &AtomicU32)| its.load(SeqCst) == 0x101 + nth as u32;
    let kept = FOUND.iter().enumerate().filter(|its| kept(*its)).count();
    say!(
        "  frame 1 goes on at place {}, and {} of 18 registers are its own",
        WHERE.load(SeqCst),
        kept
    );
}
/// The first letter of the program's one word, or 0.
unsafe fn asked() -> u16 {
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
        WORD.store(asked().into(), SeqCst);
        AddVectoredExceptionHandler(1, Some(vectored));
        if word() == b'n' {
            runs("it calls 0x1000", NOWHERE);
            runs("it calls 0", 0);
        } else {
            runs("it raises one", raises_first as *const () as usize);
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

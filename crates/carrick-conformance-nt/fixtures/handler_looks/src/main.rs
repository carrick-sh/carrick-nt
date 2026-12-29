//! Clean-room x86_64 Windows console fixture asking what a handler of a frame sees of what the first handlers changed, and how far below the
//! failed instruction each of them begins.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! Distances are said as the power of 2 that they fit into, because a CPU with more registers needs more room for them.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredContinueHandler, AddVectoredExceptionHandler, RaiseException, CONTEXT,
    DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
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

const CONTINUE_SEARCH: i32 = 0;
/// What a frame's handler answers.
const GO_ON: u32 = 0;
const ASK_THE_NEXT: u32 = 1;
/// The carry flag, the one for zero and the one for the sign. No sum is zero and below it, so nobody but our handler sets all of them.
const FLAGS: u32 = 0xc1;
/// As a program begins with it, and then with the two bits that say how it rounds.
const AS_IT_BEGINS: u32 = 0x1f80;
const ROUNDS_UP: u32 = 0x5f80;
const ROUNDS_DOWN: u32 = 0x3f80;
const UNDEFINED: i32 = 0xc000_001d_u32 as i32;

/// Whether the first handler changes what it was given, and then the second one.
static CHANGES: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// Where the failed instruction had its stack, and where the handlers began.
static STACK: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
static BEGAN: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// What the program had after it went on: its flags and `mxcsr`, `rbx`, `r10`, and half of `xmm6` and `xmm0`.
#[no_mangle]
static HAS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

global_asm!(
    ".globl first_begins",
    "first_begins:",
    "mov [rip + BEGAN], rsp",
    "jmp first",
    "second_begins:",
    "jmp second",
    "frame_begins:",
    "mov [rip + BEGAN + 8], rsp",
    "jmp frame",
    "continue_begins:",
    "mov [rip + BEGAN + 16], rsp",
    "jmp continues",
    // One frame. It has values of its own in some registers, and fails.
    ".seh_proc fails",
    "fails:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 64",
    ".seh_stackalloc 64",
    "movaps [rsp + 32], xmm6",
    ".seh_savexmm xmm6, 32",
    ".seh_endprologue",
    "mov ebx, 0x1111",
    "mov r10d, 0x2222",
    "mov eax, 0x3333",
    "movq xmm6, rax",
    "mov eax, 0x4444",
    "movq xmm0, rax",
    "test ecx, ecx",
    "jnz 2f",
    "xor eax, eax",
    "ud2",
    "jmp 3f",
    "2:",
    "call raises",
    "3:",
    "lahf",
    "movzx eax, ah",
    "mov [rip + HAS], rax",
    "stmxcsr [rip + HAS + 8]",
    "mov [rip + HAS + 16], rbx",
    "mov [rip + HAS + 24], r10",
    "movq [rip + HAS + 32], xmm6",
    "movq [rip + HAS + 40], xmm0",
    "mov dword ptr [rsp + 48], 0x1f80",
    "ldmxcsr [rsp + 48]",
    "cld",
    "movaps xmm6, [rsp + 32]",
    "add rsp, 64",
    "pop rbx",
    "ret",
    ".seh_handler frame_begins, @except",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn first_begins(what: *mut EXCEPTION_POINTERS) -> i32;
    fn second_begins(what: *mut EXCEPTION_POINTERS) -> i32;
    fn continue_begins(what: *mut EXCEPTION_POINTERS) -> i32;
    fn fails(raises: u32);
}
#[no_mangle]
unsafe extern "system" fn raises() {
    RaiseException(0xe000_0001, 0, 0, null());
}

/// Whose value it is, and never the value: Windows' own can be an address, and that is another one in each run.
fn whose(value: u64, ours: [u64; 3]) -> &'static str {
    let [program, first, second] = ours;
    if value == program {
        "the program's"
    } else if value == first {
        "the first handler's"
    } else if value == second {
        "the second handler's"
    } else {
        "another"
    }
}
/// No register has it.
const NOBODYS: u64 = 0x5555;
fn mxcsr(value: u32) -> &'static str {
    let ours = [AS_IT_BEGINS, ROUNDS_UP, ROUNDS_DOWN];
    whose(value.into(), ours.map(u64::from))
}
fn rbx(value: u64) -> &'static str {
    whose(value, [0x1111, 0xaaaa, NOBODYS])
}
fn r10(value: u64) -> &'static str {
    whose(value, [0x2222, 0xbbbb, NOBODYS])
}
fn xmm6(value: u64) -> &'static str {
    whose(value, [0x3333, 0xcccc, NOBODYS])
}
fn xmm0(value: u64) -> &'static str {
    whose(value, [0x4444, 0xdddd, NOBODYS])
}

unsafe fn sees(who: &str, its: &CONTEXT) {
    say!(
        "  {} sees the first one's flags: {}, mxcsr {} and {}",
        who,
        its.EFlags & FLAGS == FLAGS,
        mxcsr(its.MxCsr),
        mxcsr(its.Anonymous.FltSave.MxCsr)
    );
    say!(
        "    rbx {}, r10 {}, xmm6 {}, xmm0 {}",
        rbx(its.Rbx),
        r10(its.R10),
        xmm6(its.Anonymous.Anonymous.Xmm6.Low),
        xmm0(its.Anonymous.Anonymous.Xmm0.Low)
    );
}
#[no_mangle]
unsafe extern "system" fn first(what: *mut EXCEPTION_POINTERS) -> i32 {
    let its = &mut *(*what).ContextRecord;
    STACK.store(its.Rsp, SeqCst);
    if CHANGES[0].load(SeqCst) {
        its.EFlags |= FLAGS;
        its.MxCsr = ROUNDS_UP;
        its.Rbx = 0xaaaa;
        its.R10 = 0xbbbb;
        its.Anonymous.Anonymous.Xmm6.Low = 0xcccc;
        its.Anonymous.Anonymous.Xmm0.Low = 0xdddd;
    }
    CONTINUE_SEARCH
}
#[no_mangle]
unsafe extern "system" fn second(what: *mut EXCEPTION_POINTERS) -> i32 {
    let its = &mut *(*what).ContextRecord;
    if QUIET.load(SeqCst) {
        return CONTINUE_SEARCH;
    }
    sees("the second handler", its);
    if CHANGES[1].load(SeqCst) {
        its.Anonymous.FltSave.MxCsr = ROUNDS_DOWN;
    }
    CONTINUE_SEARCH
}
#[no_mangle]
unsafe extern "system" fn continues(what: *mut EXCEPTION_POINTERS) -> i32 {
    if !QUIET.load(SeqCst) {
        sees("a continue handler", &*(*what).ContextRecord);
    }
    CONTINUE_SEARCH
}
/// Nobody speaks while the distances are measured.
static QUIET: AtomicBool = AtomicBool::new(false);
#[no_mangle]
unsafe extern "system" fn frame(
    record: *mut EXCEPTION_RECORD,
    _frame: *mut c_void,
    its: *mut CONTEXT,
    dispatcher: *mut c_void,
) -> u32 {
    let told = &*(dispatcher as *const DISPATCHER_CONTEXT);
    // Only the first pass.
    if (*record).ExceptionFlags & 0x6 != 0 {
        return ASK_THE_NEXT;
    }
    if !QUIET.load(SeqCst) {
        sees("the frame's handler", &*its);
        let same = core::ptr::eq(told.ContextRecord, its);
        say!("    and its dispatcher has the same one: {}", same);
        if !same {
            sees("  that one", &*told.ContextRecord);
        }
    }
    if (*record).ExceptionCode == UNDEFINED {
        // Behind the instruction, which has two bytes.
        (*its).Rip += 2;
    }
    GO_ON
}

unsafe fn asks(question: &str, changes: [bool; 2], raises: u32) {
    say!("{}", question);
    CHANGES[0].store(changes[0], SeqCst);
    CHANGES[1].store(changes[1], SeqCst);
    fails(raises);
    let has = |nth: usize| HAS[nth].load(SeqCst);
    if raises == 0 {
        say!(
            "  the program has the first one's flags: {}, mxcsr {}",
            has(0) & u64::from(FLAGS) == u64::from(FLAGS),
            mxcsr(has(1) as u32)
        );
        say!(
            "    rbx {}, r10 {}, xmm6 {}, xmm0 {}",
            rbx(has(2)),
            r10(has(3)),
            xmm6(has(4)),
            xmm0(has(5))
        );
    } else {
        // The other registers are the function's own, which raises it.
        say!(
            "  the program has rbx {}, xmm6 {}",
            rbx(has(2)),
            xmm6(has(4))
        );
    }
}
unsafe fn distances(question: &str, raises: u32) {
    CHANGES[0].store(false, SeqCst);
    CHANGES[1].store(false, SeqCst);
    fails(raises);
    let far = |nth: usize| STACK.load(SeqCst).wrapping_sub(BEGAN[nth].load(SeqCst));
    say!(
        "{}: the first handler {}, the frame's {}, a continue handler {}",
        question,
        far(0).next_power_of_two(),
        far(1).next_power_of_two(),
        far(2).next_power_of_two()
    );
    say!(
        "  their stacks end with {:#x} {:#x} {:#x}",
        at(0),
        at(1),
        at(2)
    );
}
fn at(nth: usize) -> u64 {
    BEGAN[nth].load(SeqCst) % 16
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        AddVectoredExceptionHandler(1, Some(second_begins));
        AddVectoredExceptionHandler(1, Some(first_begins));
        AddVectoredContinueHandler(1, Some(continue_begins));
        asks("nobody changes anything", [false, false], 0);
        asks("the first handler changes registers", [true, false], 0);
        asks("  and the second one the other mxcsr", [true, true], 0);
        asks("only the second one the other mxcsr", [false, true], 0);
        asks("an exception that is raised", [false, false], 1);
        asks(
            "  and the first handler changes registers",
            [true, false],
            1,
        );
        QUIET.store(true, SeqCst);
        distances("a failed instruction", 0);
        distances("an exception that is raised", 1);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

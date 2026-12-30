//! Clean-room x86_64 Windows console fixture asking about the edges of a step up a stack, and of changing where a thread is: unwind data of version 2, how much of a stack an exception takes,
//! what a handler changes while a frame is left, a jump out of functions, and a thread that is put elsewhere while it waits.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! How unwind data of version 2 looks comes from LLVM, which writes it (`llvm/lib/MC/MCWin64EH.cpp` and `llvm/include/llvm/Support/Win64EH.h` at the tag `llvmorg-21.1.0`, Apache-2.0 with LLVM's exception): codes with
//! the number 6 come first. The first of them says how long each epilogue is, counted from behind the instruction that gives back the frame, and whether one is at the end of the function.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! Each word is a question of its own, because some may end the program. Without one it asks about `two`:
//! - `two`: unwind data of version 2, step by step through an epilogue, also one that only the data knows. The same with version 1. Nobody runs that code.
//! - `three`: a version that nobody has.
//! - `depth`: how far below a failed instruction the program's first handler has its stack.
//! - `changes`: a handler changes registers while its own frame is the one that stays.
//! - `jumps`: `RtlRestoreContext` with the code for a long jump, and where to.
//! - `elsewhere`: a thread waits, is suspended, put elsewhere and let go.
//! - `parts`: whom `RtlLookupFunctionEntry` finds in a later part of a function.

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::{s, w};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, GetThreadContext, RaiseException, RtlCaptureContext,
    RtlLookupFunctionEntry, RtlRestoreContext, RtlUnwindEx, RtlVirtualUnwind, SetThreadContext,
    CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
    IMAGE_RUNTIME_FUNCTION_ENTRY,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::VirtualAlloc;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, ResumeThread, SetEvent, SuspendThread,
    WaitForSingleObject, INFINITE,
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

#[repr(C, align(16))]
struct Registers(CONTEXT);

const PAGE: usize = 4096;
/// `MEM_COMMIT` and `MEM_RESERVE`, `PAGE_READWRITE` and `PAGE_EXECUTE_READWRITE`.
const NEW: u32 = 0x3000;
const WRITE: u32 = 4;
const RUN: u32 = 0x40;
unsafe fn pages(count: usize, protection: u32) -> usize {
    let at = VirtualAlloc(null(), count * PAGE, NEW, protection) as usize;
    if at == 0 {
        say!("no memory");
        ExitProcess(2)
    }
    at
}
unsafe fn writes(at: usize, bytes: &[u8]) {
    for (nth, byte) in bytes.iter().enumerate() {
        ((at + nth) as *mut u8).write_volatile(*byte)
    }
}

/// `push rbp`, `push rbx`, `sub rsp, 0x28`, `nop`, `add rsp, 0x28`, `pop rbx`, `pop rbp` and `ret`.
const CODE: [u8; 14] = [
    0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x90, 0x48, 0x83, 0xc4, 0x28, 0x5b, 0x5d, 0xc3,
];
/// The same, but nobody who only looks at the instructions sees that they are an epilogue.
const HIDDEN: [u8; 14] = [
    0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
];
/// Where a step begins, and how many bytes of the frame have gone there.
const STEPS: [(usize, usize); 9] = [
    (0, 0x38),
    (1, 0x30),
    (2, 0x28),
    (6, 0),
    (7, 0),
    (11, 0x28),
    (12, 0x30),
    (13, 0x38),
    (14, 0x38),
];
/// `sub rsp, 0x28` ends behind byte 6, `push rbx` behind byte 2, and `push rbp` behind byte 1.
const FRAME: [[u8; 2]; 3] = [[6, 4 << 4 | 2], [2, 3 << 4], [1, 5 << 4]];
const SAID: usize = 0x80;
const PLACE: usize = 0x100;
/// Each step of the function, as somebody sees it who asks `RtlVirtualUnwind` alone. No handler is there.
unsafe fn steps(question: &str, version: u8, epilogues: &[[u8; 2]], code: &[u8; 14]) {
    say!("{question}");
    let base = pages(1, WRITE);
    let count = epilogues.len() + FRAME.len();
    writes(base + SAID, &[version, 6, count as u8, 0]);
    for (nth, its) in epilogues.iter().chain(&FRAME).enumerate() {
        writes(base + SAID + 4 + 2 * nth, its)
    }
    writes(base + PLACE, code);
    let mut entry: IMAGE_RUNTIME_FUNCTION_ENTRY = zeroed();
    entry.BeginAddress = PLACE as u32;
    // One byte more, so that each step has a place in it.
    entry.EndAddress = (PLACE + code.len()) as u32;
    entry.Anonymous.UnwindInfoAddress = SAID as u32;
    // Each word of its stack says where it is.
    let mut stack = [0u64; 32];
    for (nth, word) in stack.iter_mut().enumerate() {
        *word = 0x1000 + 8 * nth as u64
    }
    let frame = stack.as_ptr() as u64;
    for (at, gone) in STEPS {
        if at >= code.len() {
            continue;
        }
        let mut context: Registers = zeroed();
        let its = &mut context.0;
        its.Rip = (base + PLACE + at) as u64;
        its.Rsp = frame + gone as u64;
        its.Rbx = 0xb;
        its.Rbp = 0x5;
        let mut data = null_mut();
        let mut established = 0u64;
        let handler = RtlVirtualUnwind(
            0,
            base as u64,
            its.Rip,
            &entry,
            its,
            &mut data,
            &mut established,
            null_mut(),
        );
        say!(
            "  at byte {at}: goes on at {:#x} with the stack at {:#x}, rbx {:#x} rbp {:#x}, its frame at {:#x} handler {}",
            its.Rip,
            its.Rsp.wrapping_sub(frame),
            its.Rbx,
            its.Rbp,
            // It isn't written if nobody finds a way.
            if established == 0 { 0xffff } else { established.wrapping_sub(frame) },
            handler.is_some()
        )
    }
}
unsafe fn two() {
    // Three bytes from `pop rbx` on, and one at the end. The second code only makes their number even.
    let at_the_end = [[3, 1 << 4 | 6], [0, 6]];
    steps("version 1", 1, &[], &CODE);
    steps("version 2 without a word of an epilogue", 2, &[], &CODE);
    steps("version 2 with one at the end", 2, &at_the_end, &CODE);
    steps("version 1, and nobody sees an epilogue", 1, &[], &HIDDEN);
    steps(
        "version 2 says that there is one at the end",
        2,
        &at_the_end,
        &HIDDEN,
    );
    // It isn't at the end, but begins 3 bytes before it.
    steps(
        "version 2 says how far it is from the end",
        2,
        &[[3, 6], [3, 6]],
        &HIDDEN,
    );
    steps(
        "version 2 says that there is none, and the instructions are one",
        2,
        &[[0, 6], [0, 6]],
        &CODE,
    )
}

/// Where the stack was as an instruction failed, and in the program's first handler.
static DEEP: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn looks(its: *mut EXCEPTION_POINTERS) -> i32 {
    let here: usize;
    asm!("mov {}, rsp", out(reg) here, options(nomem, nostack));
    let context = &mut *(*its).ContextRecord;
    DEEP.store(context.Rsp as usize - here, SeqCst);
    // Behind `ud2`, and on.
    context.Rip += 2;
    -1
}
unsafe fn depth() {
    AddVectoredExceptionHandler(1, Some(looks));
    asm!("ud2");
    say!(
        "from a failed instruction down to the first handler's stack: {:#x} bytes",
        DEEP.load(SeqCst)
    );
    let mut here: Registers = zeroed();
    RtlCaptureContext(&mut here.0);
    say!(
        "a record of all registers has {:#x} bytes",
        size_of::<CONTEXT>()
    )
}

global_asm!(
    // It calls its first argument with its second one. Its handler hears of everything.
    ".globl below",
    ".seh_proc below",
    "below:",
    "push rbx",
    ".seh_pushreg rbx",
    "push rbp",
    ".seh_pushreg rbp",
    "push rsi",
    ".seh_pushreg rsi",
    "push r12",
    ".seh_pushreg r12",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "mov ebx, 0x101",
    "mov ebp, 0x102",
    "mov esi, 0x103",
    "mov r12d, 0x104",
    "mov rax, rcx",
    "mov rcx, rdx",
    "call rax",
    "xor eax, eax",
    "jmp 3f",
    ".globl lands_here",
    "lands_here:",
    "3:",
    "mov qword ptr [rip + FOUND], rax",
    "mov qword ptr [rip + FOUND + 8], rbx",
    "mov qword ptr [rip + FOUND + 16], rbp",
    "mov qword ptr [rip + FOUND + 24], rsi",
    "mov qword ptr [rip + FOUND + 32], r12",
    "mov qword ptr [rip + FOUND + 40], rdx",
    "mov qword ptr [rip + FOUND + 48], r9",
    "movq qword ptr [rip + FOUND + 56], xmm3",
    "add rsp, 0x28",
    "pop r12",
    "pop rsi",
    "pop rbp",
    "pop rbx",
    "ret",
    ".seh_handler below_hears, @except, @unwind",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn below(code: usize, calls: usize);
    fn lands_here();
}
/// `rax`, `rbx`, `rbp`, `rsi`, `r12`, `rdx`, `r9` and half of `xmm3`, where it went on.
#[no_mangle]
static FOUND: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// What a function may lose has no value that is the same in each run. So of that it says only whether it's the one that somebody has set.
unsafe fn found(question: &str, set: [u64; 3]) {
    let [rax, rbx, rbp, rsi, r12, lost @ ..] = &FOUND;
    say!(
        "{question}: rax {:#x} rbx {:#x} rbp {:#x} rsi {:#x} r12 {:#x}",
        rax.load(SeqCst),
        rbx.load(SeqCst),
        rbp.load(SeqCst),
        rsi.load(SeqCst),
        r12.load(SeqCst)
    );
    let [rdx, r9, xmm3] = [0, 1, 2].map(|nth| lost[nth].load(SeqCst) == set[nth]);
    say!("    rdx as set {rdx}, r9 {r9}, xmm3 {xmm3}")
}
/// `EXCEPTION_UNWINDING` and `EXCEPTION_TARGET_UNWIND`.
const LEFT: u32 = 2;
const STAYS: u32 = 0x20;
#[no_mangle]
unsafe extern "system" fn below_hears(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let flags = (*record).ExceptionFlags;
    if flags & LEFT == 0 {
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            record,
            0x777 as *const c_void,
            (*told).ContextRecord,
            (*told).HistoryTable,
        );
        say!("  the unwinding came back")
    }
    say!(
        "  the frame hears of it, and it's the one that stays: {}",
        flags & STAYS != 0
    );
    let its = &mut *(*told).ContextRecord;
    its.Rax = 0xa1;
    its.Rbx = 0xa2;
    its.Rsi = 0xa3;
    its.R12 = 0xa4;
    its.Rdx = 0xa5;
    its.R9 = 0xa6;
    its.Anonymous.Anonymous.Xmm3.Low = 0xa7;
    1
}
unsafe extern "system" fn raises() {
    RaiseException(0xe000_0001, 0, 0, null())
}
unsafe fn changes() {
    say!("a handler changes registers of the frame that stays");
    below(raises as *const () as usize, 0);
    found("  it goes on with", [0xa5, 0xa6, 0xa7])
}

/// `_JUMP_BUFFER` of x86-64: the frame, eight registers, the stack among them, where it goes on, two control words, and ten more registers.
///
/// "ExceptionInformation[0] ... a pointer to the `_JUMP_BUFFER` structure" (Microsoft Learn, `RtlRestoreContext`).
#[repr(C, align(16))]
struct Jump {
    frame: u64,
    rbx: u64,
    rsp: u64,
    rbp: u64,
    rsi: u64,
    rdi: u64,
    r12: u64,
    r13: u64,
    r14: u64,
    r15: u64,
    rip: u64,
    mxcsr: u32,
    fpcsr: u16,
    spare: u16,
    more: [[u64; 2]; 10],
}
/// `STATUS_LONGJUMP`.
const LONG_JUMP: u32 = 0x8000_0026;
#[no_mangle]
unsafe extern "system" fn goes_far() {
    let mut context: Registers = zeroed();
    let here = &mut context.0;
    // "CONTEXT_ALL" of x86-64.
    here.ContextFlags = 0x10_001f;
    RtlCaptureContext(here);
    let stack = STACK.load(SeqCst) as u64;
    let jump = Jump {
        frame: 0,
        rbx: 0xb1,
        rsp: stack,
        rbp: 0xb2,
        rsi: 0xb3,
        rdi: here.Rdi,
        r12: 0xb4,
        r13: here.R13,
        r14: here.R14,
        r15: here.R15,
        rip: lands_here as *const () as usize as u64,
        mxcsr: 0x1f80,
        fpcsr: 0x27f,
        spare: 0,
        more: [[0; 2]; 10],
    };
    let mut record: EXCEPTION_RECORD = zeroed();
    record.ExceptionCode = LONG_JUMP as i32;
    record.NumberParameters = 1;
    record.ExceptionInformation[0] = &raw const jump as usize;
    here.Rax = 0xb5;
    here.Rdx = 0xb6;
    here.R9 = 0xb7;
    here.Anonymous.Anonymous.Xmm3.Low = 0xb8;
    RtlRestoreContext(here, &record)
}
/// The stack pointer of `below` as it calls.
#[no_mangle]
static STACK: AtomicUsize = AtomicUsize::new(0);
// The return address is the last word that `below` has written.
global_asm!(
    ".globl keeps_the_stack",
    "keeps_the_stack:",
    "lea rax, [rsp + 8]",
    "mov qword ptr [rip + STACK], rax",
    "jmp goes_far",
);
extern "system" {
    fn keeps_the_stack();
}
unsafe fn jumps() {
    say!("a jump far out of a function");
    below(keeps_the_stack as *const () as usize, 0);
    found("  it goes on with", [0xb6, 0xb7, 0xb8])
}

/// What the thread had in `rax`, `rbx` and `rcx` elsewhere.
#[no_mangle]
static CAME: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static EVENTS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
unsafe fn event(nth: usize) -> HANDLE {
    EVENTS[nth].load(SeqCst) as HANDLE
}
unsafe extern "system" fn waits(_: *mut c_void) -> u32 {
    let came = WaitForSingleObject(event(0), INFINITE);
    say!("  it comes back from its wait with {came:#x}");
    0
}
// Where the thread is put. Its stack is as it was in the wait, so it's made even first.
global_asm!(
    ".globl elsewhere",
    "elsewhere:",
    "mov qword ptr [rip + CAME], rax",
    "mov qword ptr [rip + CAME + 8], rbx",
    "mov qword ptr [rip + CAME + 16], rcx",
    "and rsp, -16",
    "sub rsp, 0x20",
    "call is_elsewhere",
    "ud2",
);
extern "system" {
    fn elsewhere();
}
#[no_mangle]
unsafe extern "system" fn is_elsewhere() -> ! {
    SetEvent(event(1));
    ExitThread(5)
}
/// The thread sleeps in its wait once this many milliseconds have gone. There is nothing that tells.
const A_WHILE: u32 = 1_000;
unsafe fn moved() {
    for one in &EVENTS {
        one.store(CreateEventW(null(), 1, 0, null()) as usize, SeqCst)
    }
    let its = CreateThread(null(), 0, Some(waits), null(), 0, null_mut());
    WaitForSingleObject(its, A_WHILE);
    say!("a thread waits, is suspended, and put elsewhere");
    SuspendThread(its);
    let mut context: Registers = zeroed();
    // `CONTEXT_CONTROL` and `CONTEXT_INTEGER` of x86-64.
    context.0.ContextFlags = 0x10_0003;
    let done = GetThreadContext(its, &mut context.0);
    context.0.Rip = elsewhere as *const () as usize as u64;
    context.0.Rax = 0xc1;
    context.0.Rbx = 0xc2;
    context.0.Rcx = 0xc3;
    let set = SetThreadContext(its, &context.0);
    say!("  its registers: {done}, and set {set}");
    ResumeThread(its);
    let came = WaitForSingleObject(event(1), A_WHILE);
    say!("  it's there before its wait is over: {}", came == 0);
    SetEvent(event(0));
    let came = WaitForSingleObject(its, 10 * A_WHILE);
    let [rax, rbx, rcx] = &CAME;
    say!(
        "  it ends {}, and had rax {:#x} rbx {:#x} rcx {:#x}",
        came == 0,
        rax.load(SeqCst),
        rbx.load(SeqCst),
        rcx.load(SeqCst)
    )
}

type Adds = unsafe extern "system" fn(
    *mut *mut c_void,
    *const IMAGE_RUNTIME_FUNCTION_ENTRY,
    u32,
    u32,
    usize,
    usize,
) -> u32;
/// Four functions in a table of its own: a whole one, a later part of it (`UNW_FLAG_CHAININFO`), one whose place for unwind data has its lowest bit set and says where another entry is, and one
/// of those that goes on in the later part.
unsafe fn parts() {
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let Some(adds) = GetProcAddress(ntdll, s!("RtlAddGrowableFunctionTable")) else {
        return say!("the function isn't there");
    };
    let adds = transmute::<unsafe extern "system" fn() -> isize, Adds>(adds);
    let base = pages(2, RUN);
    const LIST: usize = 0x40;
    const WHOLE: usize = 0x100;
    const PART: usize = 0x120;
    writes(base + WHOLE, &[1, 6, 3, 0]);
    for (nth, its) in FRAME.iter().enumerate() {
        writes(base + WHOLE + 4 + 2 * nth, its)
    }
    // Version 1 and the flag 4, without a code of its own. The first entry follows.
    writes(base + PART, &[1 | 4 << 3, 0, 0, 0]);
    let entry = |nth: usize, said: usize| {
        let begins = PAGE + 0x100 * nth;
        [begins, begins + 0x100, said].map(|its| its as u32)
    };
    let all = [
        entry(0, WHOLE),
        entry(1, PART),
        entry(2, LIST | 1),
        entry(3, LIST + 12 | 1),
    ];
    let list = (base + LIST) as *mut [u32; 3];
    for (nth, its) in all.into_iter().enumerate() {
        list.add(nth).write(its)
    }
    ((base + PART + 4) as *mut [u32; 3]).write(all[0]);
    // Only `nop`, so nobody takes a place in it for an epilogue.
    for at in 0..0x400 {
        writes(base + PAGE + at, &[0x90])
    }
    let mut table = null_mut();
    let status = adds(&mut table, list.cast(), 4, 4, base, base + 2 * PAGE);
    say!("a table with later parts of a function: {status:#x}");
    let mut stack = [0u64; 32];
    for (nth, word) in stack.iter_mut().enumerate() {
        *word = 0x1000 + 8 * nth as u64
    }
    let frame = stack.as_ptr() as u64;
    for nth in 0..4 {
        let at = (base + PAGE + 0x100 * nth + 0x40) as u64;
        let mut begins = 1;
        let its = RtlLookupFunctionEntry(at, &mut begins, null_mut());
        if its.is_null() {
            say!("  function {nth}: nobody is found");
            continue;
        }
        let far = (its as usize).wrapping_sub(base + LIST);
        say!(
            "  function {nth}: {far:#x} bytes behind the list's beginning, from {:#x} to {:#x}, said at {:#x}",
            (*its).BeginAddress,
            (*its).EndAddress,
            (*its).Anonymous.UnwindInfoAddress
        );
        let mut context: Registers = zeroed();
        let up = &mut context.0;
        (up.Rip, up.Rsp) = (at, frame);
        let mut data = null_mut();
        let mut established = 0u64;
        RtlVirtualUnwind(
            0,
            begins,
            at,
            its,
            up,
            &mut data,
            &mut established,
            null_mut(),
        );
        say!(
            "    its caller is at {:#x} with the stack at {:#x}",
            up.Rip,
            up.Rsp.wrapping_sub(frame)
        )
    }
}

/// The first two letters of the program's word, or zeros.
unsafe fn word() -> u8 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' '.into() && *line.add(at + 1) > b' '.into() {
            let (first, second) = (*line.add(at + 1) as u8, *line.add(at + 2) as u8);
            // `two` and `three` begin with the same one.
            return if first == b't' && second == b'h' {
                b'3'
            } else {
                first
            };
        }
        at += 1
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match word() {
            b'3' => steps("version 3", 3, &[], &CODE),
            b'd' => depth(),
            b'c' => changes(),
            b'j' => jumps(),
            b'e' => moved(),
            b'p' => parts(),
            _ => two(),
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

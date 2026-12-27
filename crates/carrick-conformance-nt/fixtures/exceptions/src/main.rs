//! Clean-room x86_64 Windows console fixture asking what a program hears of its
//! own faults: the record, the registers, who is asked in which order, and how a
//! process ends if nobody answers.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//! Places in code are distances from the instruction that faults.
//!
//! Without an argument it asks everything that it can survive, and ends with 0.
//! With one, it ends in one way, and the exit code is the answer. Record each of
//! them: `fault`, `break`, `raise`, `filter`, `fastfail`, `overflow`,
//! `terminate`.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredContinueHandler, AddVectoredExceptionHandler, RaiseException,
    SetUnhandledExceptionFilter, CONTEXT, CONTEXT_ALL_AMD64, EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READONLY};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, TerminateProcess, WaitForSingleObject, INFINITE,
};

const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;
const EXECUTE_HANDLER: i32 = 1;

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

// Each probe has one instruction that faults, at `NAME_at`, and goes on at
// `NAME_next`. The compiler never sees inside. `eflags` is printed, so the last
// instruction before the fault is `cmp eax, eax`, which gives every arithmetic
// flag a value. `xor` leaves one of them undefined. After `sub rsp` they would say
// something about the stack's address, and that is another one in each run.
macro_rules! probe {
    ($name:ident, $at:ident, $next:ident, [$($before:literal),*], $fault:literal, [$($after:literal),*]) => {
        global_asm!(
            concat!(".globl ", stringify!($name)),
            concat!(stringify!($name), ":"),
            $($before,)*
            concat!(".globl ", stringify!($at)),
            concat!(stringify!($at), ":"),
            $fault,
            concat!(".globl ", stringify!($next)),
            concat!(stringify!($next), ":"),
            $($after,)*
            "ret",
        );
        #[allow(dead_code)]
        extern "system" {
            fn $name(with: *const c_void);
            fn $at();
            fn $next();
        }
    };
}

probe!(
    read_null,
    read_null_at,
    read_null_next,
    ["xor eax, eax", "cmp eax, eax"],
    "mov al, byte ptr [rax]",
    []
);
probe!(
    write_null,
    write_null_at,
    write_null_next,
    ["xor eax, eax", "cmp eax, eax"],
    "mov byte ptr [rax + 8], al",
    []
);
probe!(
    write_page,
    write_page_at,
    write_page_next,
    ["cmp eax, eax"],
    "mov byte ptr [rcx + 5], al",
    []
);
probe!(
    read_high,
    read_high_at,
    read_high_next,
    ["mov rax, 0xffff800000000010", "cmp eax, eax"],
    "mov al, byte ptr [rax]",
    []
);
probe!(
    read_noncanonical,
    read_noncanonical_at,
    read_noncanonical_next,
    ["mov rax, 0x8000000000000000", "cmp eax, eax"],
    "mov al, byte ptr [rax]",
    []
);
probe!(
    read_misaligned,
    read_misaligned_at,
    read_misaligned_next,
    ["cmp eax, eax"],
    "movaps xmm0, xmmword ptr [rcx + 1]",
    []
);
probe!(
    run_page,
    run_page_at,
    run_page_next,
    ["sub rsp, 40", "cmp eax, eax"],
    "call rcx",
    ["add rsp, 40"]
);
probe!(
    break_short,
    break_short_at,
    break_short_next,
    ["cmp eax, eax"],
    ".byte 0xcc",
    []
);
probe!(
    break_long,
    break_long_at,
    break_long_next,
    ["cmp eax, eax"],
    ".byte 0xcd, 0x03",
    []
);
probe!(
    other_interrupt,
    other_interrupt_at,
    other_interrupt_next,
    ["cmp eax, eax"],
    ".byte 0xcd, 0x80",
    []
);
probe!(
    undefined,
    undefined_at,
    undefined_next,
    ["cmp eax, eax"],
    "ud2",
    []
);
probe!(
    privileged,
    privileged_at,
    privileged_next,
    ["cmp eax, eax"],
    "hlt",
    []
);
probe!(
    divide,
    divide_at,
    divide_next,
    ["mov eax, 1", "xor edx, edx", "xor ecx, ecx", "cmp eax, eax"],
    "div ecx",
    []
);
probe!(
    divide_too_large,
    divide_too_large_at,
    divide_too_large_next,
    ["mov eax, 0x80000000", "cdq", "mov ecx, -1", "cmp eax, eax"],
    "idiv ecx",
    []
);
probe!(
    step,
    step_at,
    step_next,
    [
        "cmp eax, eax",
        "pushfq",
        "or dword ptr [rsp], 0x100",
        "popfq"
    ],
    "nop",
    ["nop"]
);
probe!(
    sse,
    sse_at,
    sse_next,
    [
        "sub rsp, 8",
        "mov dword ptr [rsp], 0x1d80",
        "ldmxcsr dword ptr [rsp]",
        "mov dword ptr [rsp], 0x3f800000",
        "movss xmm0, dword ptr [rsp]",
        "xorps xmm1, xmm1",
        "cmp eax, eax"
    ],
    "divss xmm0, xmm1",
    [
        "mov dword ptr [rsp], 0x1f80",
        "ldmxcsr dword ptr [rsp]",
        "add rsp, 8"
    ]
);
probe!(
    x87,
    x87_at,
    x87_next,
    [
        "sub rsp, 8",
        "mov word ptr [rsp], 0x037b",
        "fninit",
        "fldcw word ptr [rsp]",
        "fld1",
        "fldz",
        "fdivp",
        "cmp eax, eax"
    ],
    "fwait",
    ["fninit", "add rsp, 8"]
);
probe!(
    far_down,
    far_down_at,
    far_down_next,
    ["cmp eax, eax"],
    "mov byte ptr [rsp - 0x80000], al",
    []
);
probe!(
    all_the_way,
    all_the_way_at,
    all_the_way_next,
    [
        "mov r11, rsp",
        "2:",
        "sub rsp, 0x1000",
        "jmp 3f",
        "4:",
        "jmp 2b",
        "3:"
    ],
    "mov byte ptr [rsp], al",
    ["cmp rsp, r11", "jb 4b"]
);

/// The one fault that is expected now: where, and where to go on.
static AT: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(0);
/// A page that holds no code and can't be written.
static PAGE: AtomicU64 = AtomicU64::new(0);

/// What the first handler was told.
static CODE: AtomicU32 = AtomicU32::new(0);
static FLAGS: AtomicU32 = AtomicU32::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);
static ARGUMENTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static ADDRESS: AtomicU64 = AtomicU64::new(0);
static RIP: AtomicU64 = AtomicU64::new(0);
static STACK: AtomicU64 = AtomicU64::new(0);
static EFLAGS: AtomicU32 = AtomicU32::new(0);
static KINDS: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn note(what: *mut EXCEPTION_POINTERS) -> i32 {
    let at = AT.swap(0, SeqCst);
    if at == 0 {
        return CONTINUE_SEARCH;
    }
    let (record, context) = (&*(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    CODE.store(record.ExceptionCode as u32, SeqCst);
    FLAGS.store(record.ExceptionFlags, SeqCst);
    COUNT.store(record.NumberParameters, SeqCst);
    for (to, from) in ARGUMENTS.iter().zip(&record.ExceptionInformation) {
        to.store(*from as u64, SeqCst);
    }
    ADDRESS.store(record.ExceptionAddress as u64, SeqCst);
    RIP.store(context.Rip, SeqCst);
    STACK.store(context.Rsp, SeqCst);
    EFLAGS.store(context.EFlags, SeqCst);
    KINDS.store(context.ContextFlags, SeqCst);
    if context.Rip == PAGE.load(SeqCst) {
        context.Rsp += 8; // The return address of the call that went there.
    }
    context.EFlags &= !0x100; // No more single steps.
    context.Rip = NEXT.load(SeqCst);
    CONTINUE_EXECUTION
}

/// A number, or a distance if it lies in our page or below the stack pointer of
/// the fault. The stack is somewhere else in each run.
struct Known(u64);

impl core::fmt::Display for Known {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0.wrapping_sub(PAGE.load(SeqCst)) {
            into @ 0..=0xfff => return write!(f, "page+{into:#x}"),
            _ => {}
        }
        match STACK.load(SeqCst).wrapping_sub(self.0) {
            below @ 0..=0xf_ffff => write!(f, "rsp-{below:#x}"),
            _ => write!(f, "{:#x}", self.0),
        }
    }
}

type Probe = unsafe extern "system" fn(*const c_void);
type Label = unsafe extern "system" fn();

unsafe fn expect(at: Label, next: Label) {
    CODE.store(0, SeqCst);
    NEXT.store(next as *const () as u64, SeqCst);
    AT.store(at as *const () as u64, SeqCst);
}

unsafe fn say_seen(question: &str, at: Label) {
    AT.store(0, SeqCst);
    let code = CODE.load(SeqCst);
    if code == 0 {
        say!("{}: nothing happened", question);
        return;
    }
    let from_at = |place: u64| place.wrapping_sub(at as *const () as u64) as i64;
    say!(
        "{}: {:#010x} flags {:#x} eflags {:#x}",
        question,
        code,
        FLAGS.load(SeqCst),
        EFLAGS.load(SeqCst)
    );
    let (address, rip) = (ADDRESS.load(SeqCst), RIP.load(SeqCst));
    if rip == PAGE.load(SeqCst) {
        say!("  address {} rip {}", Known(address), Known(rip));
    } else {
        say!(
            "  address at{:+} rip at{:+}",
            from_at(address),
            from_at(rip)
        );
    }
    match COUNT.load(SeqCst) {
        0 => say!("  no arguments"),
        1 => say!("  1 argument: {}", Known(ARGUMENTS[0].load(SeqCst))),
        count => say!(
            "  {} arguments: {} {}",
            count,
            Known(ARGUMENTS[0].load(SeqCst)),
            Known(ARGUMENTS[1].load(SeqCst))
        ),
    }
}

unsafe fn ask(question: &str, run: Probe, at: Label, next: Label) {
    expect(at, next);
    run(PAGE.load(SeqCst) as *const c_void);
    say_seen(question, at);
}

unsafe fn faults() {
    ask("read 0", read_null, read_null_at, read_null_next);
    // The documented kinds only. Others may depend on what the CPU has.
    say!(
        "  registers told: {:#x}",
        KINDS.load(SeqCst) & CONTEXT_ALL_AMD64
    );
    ask("write 8", write_null, write_null_at, write_null_next);
    ask(
        "write a read-only page",
        write_page,
        write_page_at,
        write_page_next,
    );
    ask(
        "run a page without code",
        run_page,
        run_page_at,
        run_page_next,
    );
    ask(
        "read the kernel's half",
        read_high,
        read_high_at,
        read_high_next,
    );
    ask(
        "read a place that no address has",
        read_noncanonical,
        read_noncanonical_at,
        read_noncanonical_next,
    );
    ask(
        "aligned read at an odd place",
        read_misaligned,
        read_misaligned_at,
        read_misaligned_next,
    );
    ask("int3", break_short, break_short_at, break_short_next);
    ask(
        "int 3 in two bytes",
        break_long,
        break_long_at,
        break_long_next,
    );
    ask(
        "int 0x80",
        other_interrupt,
        other_interrupt_at,
        other_interrupt_next,
    );
    ask("ud2", undefined, undefined_at, undefined_next);
    ask("hlt", privileged, privileged_at, privileged_next);
    ask("divide by 0", divide, divide_at, divide_next);
    ask(
        "divide, too large",
        divide_too_large,
        divide_too_large_at,
        divide_too_large_next,
    );
    ask("one step", step, step_at, step_next);
    ask("sse divide by 0", sse, sse_at, sse_next);
    ask("x87 divide by 0", x87, x87_at, x87_next);
}

unsafe extern "system" fn uses_all(_: *mut c_void) -> u32 {
    expect(all_the_way_at, all_the_way_next_thread);
    all_the_way(null());
    0
}

global_asm!(
    ".globl all_the_way_next_thread",
    "all_the_way_next_thread:",
    "mov rsp, r11",
    "ret",
);
extern "system" {
    /// Ends `all_the_way` with the stack that it began with.
    fn all_the_way_next_thread();
}

unsafe fn stacks() {
    ask(
        "write the stack 512 KiB further down",
        far_down,
        far_down_at,
        far_down_next,
    );
    let thread = CreateThread(null(), 0, Some(uses_all), null(), 0, null_mut());
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    let code = CODE.load(SeqCst);
    say!("use the whole stack, page by page: {:#010x}", code);
    say!("  arguments: {}", COUNT.load(SeqCst));
}

/// Who was asked, in order.
static ASKED: [AtomicU32; 12] = [const { AtomicU32::new(0) }; 12];
static PLACE: AtomicUsize = AtomicUsize::new(0);

fn asked(who: u32) {
    if let Some(slot) = ASKED.get(PLACE.fetch_add(1, SeqCst)) {
        slot.store(who, SeqCst);
    }
}

unsafe fn say_asked(question: &str) {
    let mut seen = [0u32; 12];
    for (seen, slot) in seen.iter_mut().zip(&ASKED) {
        *seen = slot.swap(0, SeqCst);
    }
    let count = PLACE.swap(0, SeqCst).min(seen.len());
    say!("{}: {:x?}", question, &seen[..count]);
}

unsafe extern "system" fn vectored_first(_: *mut EXCEPTION_POINTERS) -> i32 {
    asked(1);
    CONTINUE_SEARCH
}
unsafe extern "system" fn vectored_last(_: *mut EXCEPTION_POINTERS) -> i32 {
    asked(2);
    CONTINUE_SEARCH
}
unsafe extern "system" fn vectored_continue(_: *mut EXCEPTION_POINTERS) -> i32 {
    asked(5);
    CONTINUE_SEARCH
}
unsafe extern "system" fn unhandled(_: *const EXCEPTION_POINTERS) -> i32 {
    asked(4);
    CONTINUE_EXECUTION
}

/// Which answer the frame's handler gives: 0 goes on with the program, 1 asks
/// the next frame.
static FRAME_SAYS: AtomicU32 = AtomicU32::new(1);

#[no_mangle]
unsafe extern "system" fn frame_handler(
    record: *mut EXCEPTION_RECORD,
    _frame: *mut c_void,
    _context: *mut CONTEXT,
    _dispatcher: *mut c_void,
) -> u32 {
    let record = &*record;
    asked(3);
    asked(0x100 | record.ExceptionFlags);
    CODE.store(record.ExceptionCode as u32, SeqCst);
    COUNT.store(record.NumberParameters, SeqCst);
    for (to, from) in ARGUMENTS.iter().zip(&record.ExceptionInformation) {
        to.store(*from as u64, SeqCst);
    }
    FRAME_SAYS.load(SeqCst)
}

// A function with a handler of its own, as a compiler writes it.
global_asm!(
    ".globl framed",
    ".def framed; .scl 2; .type 32; .endef",
    ".seh_proc framed",
    "framed:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "call rcx",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler frame_handler, @except",
    ".seh_endproc",
);
extern "system" {
    /// Calls `run` in a frame whose handler is `frame_handler`.
    fn framed(run: unsafe extern "system" fn());
}

unsafe extern "system" fn raises() {
    RaiseException(0xe000_0001, 0, 0, null());
    asked(6);
}

/// 1 and 2: the vectored handlers. 3: the frame's, and then 0x100 with the
/// record's flags. 4: the filter for what nobody handles. 5: the continue handler. 6: the
/// program goes on.
unsafe fn order() {
    AddVectoredExceptionHandler(1, Some(vectored_first));
    AddVectoredExceptionHandler(0, Some(vectored_last));
    AddVectoredContinueHandler(1, Some(vectored_continue));
    SetUnhandledExceptionFilter(Some(unhandled));
    framed(raises);
    say_asked("asked, and the last one goes on");
    FRAME_SAYS.store(0, SeqCst);
    framed(raises);
    say_asked("asked, and the frame goes on");

    framed(raises_with_arguments);
    say_asked("raised with two arguments");
    say!(
        "  the frame saw {:#x} with {}: {:#x} {:#x}",
        CODE.load(SeqCst),
        COUNT.load(SeqCst),
        ARGUMENTS[0].load(SeqCst),
        ARGUMENTS[1].load(SeqCst)
    );
}

unsafe extern "system" fn raises_with_arguments() {
    let arguments = [0x11usize, 0x22];
    RaiseException(0xe000_1234, 0, 2, arguments.as_ptr());
}

unsafe extern "system" fn executes_handler(_: *const EXCEPTION_POINTERS) -> i32 {
    say!("the filter was asked");
    EXECUTE_HANDLER
}

unsafe extern "system" fn says_so(what: *mut EXCEPTION_POINTERS) -> i32 {
    say!(
        "a vectored handler was asked: {:#010x}",
        (*(*what).ExceptionRecord).ExceptionCode as u32
    );
    CONTINUE_SEARCH
}

/// The first letters of the program's first argument.
unsafe fn argument() -> [u8; 3] {
    let mut at = GetCommandLineW();
    let quoted = *at == u16::from(b'"');
    if quoted {
        at = at.add(1);
    }
    let end = if quoted { b'"' } else { b' ' };
    while *at != 0 && *at != u16::from(end) {
        at = at.add(1);
    }
    while *at == u16::from(b'"') || *at == u16::from(b' ') {
        at = at.add(1);
    }
    let mut first = [0u8; 3];
    for letter in first.iter_mut() {
        if *at == 0 {
            break;
        }
        *letter = *at as u8;
        at = at.add(1);
    }
    first
}

unsafe fn fast_fail() {
    core::arch::asm!("int 0x29", in("ecx") 7u32);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let how = argument();
        if how != [0; 3] {
            AddVectoredExceptionHandler(1, Some(says_so));
        }
        match &how {
            [0, ..] => {
                let page = VirtualAlloc(null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READONLY);
                PAGE.store(page as u64, SeqCst);
                AddVectoredExceptionHandler(1, Some(note));
                stacks();
                faults();
                order();
            }
            b"fau" => read_null(null()),
            b"bre" => break_short(null()),
            b"rai" => RaiseException(0xe000_1234, 0, 0, null()),
            b"fil" => {
                SetUnhandledExceptionFilter(Some(executes_handler));
                read_null(null());
            }
            b"fas" => fast_fail(),
            b"ove" => all_the_way(null()),
            b"ter" => {
                TerminateProcess(GetCurrentProcess(), 0x1234_5678);
            }
            _ => ExitProcess(2),
        }
        say!("the program went on");
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

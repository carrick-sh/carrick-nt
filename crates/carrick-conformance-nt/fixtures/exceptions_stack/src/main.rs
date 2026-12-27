//! Clean-room x86_64 Windows console fixture asking what happens if a program goes
//! far down its stack, or uses all of it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! Without an argument it asks what it can survive, and ends with 0. With
//! `overflow` it uses the whole stack, and the exit code is the answer. Record
//! both.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, WaitForSingleObject, INFINITE,
};

const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;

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
/// What the first handler was told.
static CODE: AtomicU32 = AtomicU32::new(0);
static FLAGS: AtomicU32 = AtomicU32::new(0);
static COUNT: AtomicU32 = AtomicU32::new(0);
static ARGUMENTS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static ADDRESS: AtomicU64 = AtomicU64::new(0);
static RIP: AtomicU64 = AtomicU64::new(0);
static STACK: AtomicU64 = AtomicU64::new(0);
static EFLAGS: AtomicU32 = AtomicU32::new(0);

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
    context.Rip = NEXT.load(SeqCst);
    CONTINUE_EXECUTION
}

/// A number, or a distance if it lies below the stack pointer of the fault. The stack is somewhere else in each run.
struct Known(u64);

impl core::fmt::Display for Known {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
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
    say!(
        "  address at{:+} rip at{:+}",
        from_at(address),
        from_at(rip)
    );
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
    run(null());
    say_seen(question, at);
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

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match &argument() {
            [0, ..] => {
                AddVectoredExceptionHandler(1, Some(note));
                stacks();
            }
            b"ove" => {
                AddVectoredExceptionHandler(1, Some(says_so));
                all_the_way(null());
                say!("the program went on");
            }
            _ => ExitProcess(2),
        }
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

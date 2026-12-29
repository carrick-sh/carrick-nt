//! Clean-room x86_64 Windows console fixture asking what follows if a function that hears of its thread's end has an exception, and the thread has a frame around `ExitThread` that
//! takes exceptions. Does the thread go on, and can others begin and end?
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! `ends_inside.exe frame` asks the same with the same words (`ends_inside-frame.json`). That program also starts others, which can't happen here yet, so it can't start here. This
//! one has only what the question needs.
//!
//! "Too late" means that it took more than five seconds. One more thread is there from the beginning, and ends the program with 9 if it stands still for good.
#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RtlUnwindEx, SetErrorMode, CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_RECORD,
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, GetCurrentThreadId,
    GetExitCodeThread, ResumeThread, SetEvent, Sleep, TerminateProcess, WaitForMultipleObjects,
    WaitForSingleObject, CREATE_SUSPENDED,
};

// The compiler may call these two, and there is no library that has them.
#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    core::arch::asm!("rep movsb", inout("rdi") to => _, inout("rsi") from => _, inout("rcx") len => _);
    to
}
#[no_mangle]
unsafe extern "C" fn memset(to: *mut u8, byte: i32, len: usize) -> *mut u8 {
    core::arch::asm!("rep stosb", inout("rdi") to => _, in("al") byte as u8, inout("rcx") len => _);
    to
}

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 512],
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
        let mut line = Line { bytes: [0; 512], len: 0 };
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
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// So long a step may take that always comes.
const TOO_LONG: u32 = 20_000;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u8,
    ends: *const u8,
    index: *const AtomicU32,
    callbacks: *const [Option<Callback>; 2],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);
#[link_section = ".data"]
static mut FIRST: [u8; 8] = [1; 8];
static INDEX: AtomicU32 = AtomicU32::new(0);
static CALLBACKS: [Option<Callback>; 2] = [Some(hears), None];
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

/// The thread that ends below a frame, and one whose beginning somebody waits for.
static THE_ONE: AtomicU32 = AtomicU32::new(0);
static BEGINS_NOW: AtomicU32 = AtomicU32::new(0);
/// How often the function has heard that the first one ends.
static ENDS_HEARD: AtomicU32 = AtomicU32::new(0);
/// The first thread goes on, somebody has begun, and somebody may go on.
static LANDED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HAS_BEGUN: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// How long somebody waits for what may never come, and the whole program.
const MAY_NOT_COME: u32 = 5_000;
const ALL_OF_IT: u32 = 60_000;

/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
unsafe fn reads_nowhere() {
    asm!("mov eax, [{}]", in(reg) 0x1000usize, out("eax") _)
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    let me = GetCurrentThreadId();
    if reason == 0 {
        say!("the program's end is heard")
    } else if reason == THREAD_ENDS && THE_ONE.load(SeqCst) == me {
        let nth = ENDS_HEARD.fetch_add(1, SeqCst);
        say!("the function hears that the thread ends, {nth} times before");
        if nth == 0 {
            reads_nowhere()
        }
    } else if reason == THREAD_BEGINS && BEGINS_NOW.load(SeqCst) == me {
        SetEvent(HAS_BEGUN.load(SeqCst));
    }
}

global_asm!(
    ".globl ends_below_a_frame",
    ".seh_proc ends_below_a_frame",
    "ends_below_a_frame:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "call {ends}",
    "nop",
    ".globl lands_here",
    "lands_here:",
    "add rsp, 0x28",
    "ret",
    ".seh_handler takes, @except, @unwind",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
    ends = sym ends,
);
unsafe extern "system" fn ends() -> ! {
    ExitThread(7)
}
extern "system" {
    fn ends_below_a_frame();
    fn lands_here();
}
#[no_mangle]
unsafe extern "system" fn takes(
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
            null(),
            told.ContextRecord,
            told.HistoryTable,
        )
    }
    // "ExceptionContinueSearch".
    1
}

/// It ends below its frame. If it goes on there, it says so, and returns once it may.
unsafe extern "system" fn the_one(may_go: *mut c_void) -> u32 {
    ends_below_a_frame();
    say!("  the thread goes on behind its end");
    SetEvent(LANDED.load(SeqCst));
    WaitForSingleObject(may_go, ALL_OF_IT);
    8
}
unsafe extern "system" fn returns_at_once(_: *mut c_void) -> u32 {
    9
}
/// It returns once it may, and says that it runs.
unsafe extern "system" fn returns_later(both: *mut c_void) -> u32 {
    let [runs, may_go] = *both.cast::<[HANDLE; 2]>();
    SetEvent(runs);
    WaitForSingleObject(may_go, ALL_OF_IT);
    9
}
unsafe extern "system" fn watches(_: *mut c_void) -> u32 {
    SetEvent(HAS_BEGUN.load(SeqCst));
    Sleep(ALL_OF_IT);
    say!("it still waits");
    TerminateProcess(GetCurrentProcess(), 9);
    0
}
unsafe fn event() -> HANDLE {
    CreateEventW(null(), 0, 0, null())
}
unsafe fn comes(its: HANDLE) -> &'static str {
    match WaitForSingleObject(its, MAY_NOT_COME) {
        0 => "in time",
        0x102 => "too late",
        _ => "no wait",
    }
}
unsafe fn over(question: &str, thread: HANDLE) {
    let is = comes(thread);
    let mut code = BEFORE;
    GetExitCodeThread(thread, &mut code);
    say!("{question}: {is}, code {code}")
}
/// A new thread: does its function hear that it begins, and does it end?
unsafe fn another(question: &str) {
    let mut number = 0;
    let its = CreateThread(
        null(),
        0,
        Some(returns_at_once),
        null(),
        CREATE_SUSPENDED,
        &mut number,
    );
    BEGINS_NOW.store(number, SeqCst);
    ResumeThread(its);
    say!("{question} begins: {}", comes(HAS_BEGUN.load(SeqCst)));
    over("  and it ends", its)
}
unsafe fn frame() -> ! {
    LANDED.store(event(), SeqCst);
    HAS_BEGUN.store(event(), SeqCst);
    CreateThread(null(), 0, Some(watches), null(), 0, null_mut());
    // It has to run before the question begins, or it could wait behind somebody.
    WaitForSingleObject(HAS_BEGUN.load(SeqCst), TOO_LONG);
    let both = [event(), event()];
    let before = CreateThread(
        null(),
        0,
        Some(returns_later),
        (&raw const both).cast(),
        0,
        null_mut(),
    );
    WaitForSingleObject(both[0], TOO_LONG);

    let may_go = event();
    let mut number = 0;
    let its = CreateThread(
        null(),
        0,
        Some(the_one),
        may_go,
        CREATE_SUSPENDED,
        &mut number,
    );
    THE_ONE.store(number, SeqCst);
    say!("a thread ends below a frame that takes exceptions");
    ResumeThread(its);
    let either = [LANDED.load(SeqCst), its];
    match WaitForMultipleObjects(2, either.as_ptr(), 0, MAY_NOT_COME) {
        0 => say!("it's there"),
        1 => say!("it has gone"),
        _ => say!("neither of both in time"),
    }
    another("another thread");
    SetEvent(both[1]);
    over("one that was there before ends", before);
    SetEvent(may_go);
    over("the thread itself ends", its);
    another("after that another one");
    say!("the program ends");
    ExitProcess(5)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can answer a window.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        frame()
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

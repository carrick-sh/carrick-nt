//! Clean-room x86_64 Windows console fixture asking what the function of a program's file finds when it hears that the program ends: whether the
//! other threads have gone by then, with which code, and what it can still do.
//!
//! - Without a word it asks about three threads: one computes, one waits for good, and one is suspended and has never begun.
//! - With `makes` it makes a new thread.
//! - With `twice` it calls `ExitProcess` with another code.
//!
//! Each wait has a limit, so the program ends whatever the answers are.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::{self, Write};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentThreadId, GetExitCodeThread, SetEvent,
    Sleep, WaitForSingleObject, CREATE_SUSPENDED, INFINITE,
};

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

const LISTENS: u32 = 1;
const MAKES: u32 = 2;
const TWICE: u32 = 3;
/// What the function does when the program ends. Before that it's 0.
static PLAN: AtomicU32 = AtomicU32::new(0);
static ENDS_IT: AtomicU32 = AtomicU32::new(0);
static STEPS: AtomicU32 = AtomicU32::new(0);
static THREADS: [AtomicPtr<c_void>; 3] = [const { AtomicPtr::new(null_mut()) }; 3];
const NAMES: [&str; 3] = [
    "the one that computes",
    "the one that waits",
    "the one that has never begun",
];
/// Long enough for a thread that goes on to end or to be seen.
const LIMIT: u32 = 2_000;

unsafe fn asks(name: &str, thread: *mut c_void) {
    let waited = WaitForSingleObject(thread, LIMIT);
    let mut code = 99;
    let done = GetExitCodeThread(thread, &mut code);
    say!("  {}: a wait says {}, code {} {}", name, waited, done, code);
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    let plan = PLAN.load(SeqCst);
    if plan == 0 {
        return;
    }
    let is_it = GetCurrentThreadId() == ENDS_IT.load(SeqCst);
    say!(
        "the function hears {}, on the thread that ends the program {}",
        reason,
        is_it
    );
    if reason != 0 {
        return;
    }
    match plan {
        MAKES => {
            let thread = CreateThread(null(), 0, Some(steps_once), null(), 0, null_mut());
            say!("  a new thread is there: {}", !thread.is_null());
            if !thread.is_null() {
                asks("the new one", thread);
                say!("  it has taken a step: {}", STEPS.load(SeqCst) != 0)
            }
        }
        TWICE => {
            PLAN.store(LISTENS, SeqCst);
            say!("  it ends the program with 9");
            ExitProcess(9)
        }
        _ => {
            for (name, thread) in NAMES.iter().zip(&THREADS) {
                asks(name, thread.load(SeqCst))
            }
            let before = STEPS.load(SeqCst);
            Sleep(200);
            say!(
                "  the first one still computes: {}",
                STEPS.load(SeqCst) != before
            )
        }
    }
}
unsafe extern "system" fn steps_once(_: *mut c_void) -> u32 {
    STEPS.fetch_add(1, SeqCst);
    3
}
unsafe extern "system" fn computes(is_there: *mut c_void) -> u32 {
    SetEvent(is_there);
    loop {
        STEPS.fetch_add(1, SeqCst);
        core::hint::spin_loop()
    }
}
unsafe extern "system" fn waits(is_there: *mut c_void) -> u32 {
    SetEvent(is_there);
    WaitForSingleObject(CreateEventW(null(), 1, 0, null()), INFINITE);
    4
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
        let plan = match word() as u8 {
            b'm' => MAKES,
            b't' => TWICE,
            _ => LISTENS,
        };
        if plan == LISTENS {
            let first: unsafe extern "system" fn(*mut c_void) -> u32 = computes;
            for (place, (does, how)) in
                THREADS
                    .iter()
                    .zip([(first, 0), (waits, 0), (waits, CREATE_SUSPENDED)])
            {
                let is_there = CreateEventW(null(), 1, 0, null());
                let thread = CreateThread(null(), 0, Some(does), is_there, how, null_mut());
                if how == 0 {
                    WaitForSingleObject(is_there, INFINITE);
                }
                place.store(thread, SeqCst)
            }
        }
        ENDS_IT.store(GetCurrentThreadId(), SeqCst);
        say!("the program ends with 5");
        PLAN.store(plan, SeqCst);
        ExitProcess(5)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

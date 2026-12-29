//! Clean-room x86_64 Windows console fixture asking about the edges of a program's end: what other threads can still hear of it, and what
//! happens if the function of the program's file does something unusual then. `last_words` asks the first questions.
//!
//! - Without a word one thread waits, 20 others wait for its end, and 20 more ask for its code again and again. Then the program ends, and the
//!   function says whether any of them has heard that it ended, and with which code. All 41 begin before that.
//! - With `makes` it makes a new thread, and says which error is left.
//! - With `crashes` it reads where nothing is. The exit code is the answer.
//! - With `terminates` it calls `TerminateProcess` for its own program, with another code. The exit code is the answer.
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
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcess, GetExitCodeThread, Sleep,
    TerminateProcess, WaitForSingleObject, INFINITE,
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
const CRASHES: u32 = 3;
const TERMINATES: u32 = 4;
/// What the function does when the program ends. Before that it's 0.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// `STILL_ACTIVE`.
const RUNS: u32 = 259;
/// No code that anybody gives.
const NOTHING: u32 = 777;
/// The thread that all others ask about.
static ITS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// How many of the others have begun, and how many have heard of the end.
static BEGUN: AtomicU32 = AtomicU32::new(0);
static HEARD: AtomicU32 = AtomicU32::new(0);
/// One code that somebody has heard and that isn't the program's.
static ANOTHER: AtomicU32 = AtomicU32::new(NOTHING);
/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;

unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    let plan = PLAN.load(SeqCst);
    if plan == 0 || reason != 0 {
        return;
    }
    PLAN.store(0, SeqCst);
    match plan {
        MAKES => {
            SetLastError(NOTHING);
            let thread = CreateThread(null(), 0, Some(waits), null(), 0, null_mut());
            say!(
                "a new thread is there: {}, error {}",
                !thread.is_null(),
                GetLastError()
            )
        }
        CRASHES => {
            say!("it reads where nothing is");
            let _ = (NOWHERE as *const u32).read_volatile();
            say!("  and goes on")
        }
        TERMINATES => {
            say!("it calls TerminateProcess with 9");
            let done = TerminateProcess(GetCurrentProcess(), 9);
            say!("  and goes on: {}", done)
        }
        _ => {
            say!(
                "somebody has heard that the thread ended: {}",
                HEARD.load(SeqCst) != 0
            );
            say!("  with another code than 5: {}", ANOTHER.load(SeqCst))
        }
    }
}
unsafe extern "system" fn waits(_: *mut c_void) -> u32 {
    WaitForSingleObject(CreateEventW(null(), 1, 0, null()), INFINITE);
    4
}
/// `None` as long as it runs.
unsafe fn asks() -> Option<u32> {
    let mut code = NOTHING;
    GetExitCodeThread(ITS.load(SeqCst), &mut code);
    (code != RUNS).then_some(code)
}
unsafe fn has_heard(code: u32) {
    if code != 5 {
        ANOTHER.store(code, SeqCst)
    }
    HEARD.fetch_add(1, SeqCst);
}
unsafe extern "system" fn waits_for_it(_: *mut c_void) -> u32 {
    BEGUN.fetch_add(1, SeqCst);
    WaitForSingleObject(ITS.load(SeqCst), INFINITE);
    has_heard(asks().unwrap_or(RUNS));
    0
}
unsafe extern "system" fn asks_for_it(_: *mut c_void) -> u32 {
    BEGUN.fetch_add(1, SeqCst);
    loop {
        if let Some(code) = asks() {
            has_heard(code);
            return 0;
        }
    }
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
            b'c' => CRASHES,
            b't' => TERMINATES,
            _ => LISTENS,
        };
        if plan == LISTENS {
            let its = CreateThread(null(), 0, Some(waits), null(), 0, null_mut());
            ITS.store(its, SeqCst);
            for nth in 0..40 {
                let does: unsafe extern "system" fn(*mut c_void) -> u32 = if nth % 2 == 0 {
                    waits_for_it
                } else {
                    asks_for_it
                };
                CloseHandle(CreateThread(null(), 0, Some(does), null(), 0, null_mut()));
            }
            while BEGUN.load(SeqCst) < 40 {
                Sleep(1)
            }
        }
        say!("the program ends with 5");
        PLAN.store(plan, SeqCst);
        ExitProcess(5)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

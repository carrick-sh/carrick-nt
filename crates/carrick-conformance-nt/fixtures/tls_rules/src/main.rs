//! Clean-room x86_64 Windows console fixture asking what a program's own thread-local data does: the
//! data in its file, and the functions that its file names for each thread.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the directory, the callbacks and what they are told.
//! - That the list of a thread's blocks is at `gs:[0x58]`, we know from what LLVM makes of a thread-local variable (Apache-2.0 with LLVM
//!   exceptions): `llvm/lib/Target/X86/X86ISelLowering.cpp`.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! A callback notes how it was called, and the program says it later. From the moment at which the program ends, it says so at once.
//! With the word `terminate` the program ends itself with `TerminateProcess`, and with `returns` its entry point returns.

#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, GetCurrentThreadId,
    SetEvent, TerminateProcess, WaitForSingleObject, INFINITE,
};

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

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u8,
    ends: *const u8,
    index: *const AtomicU32,
    callbacks: *const [Option<Callback>; 3],
    zeros: u32,
    /// "Bits 20 to 23 are the alignment". 7 of them is 64 bytes.
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);

const LEN: usize = 16;
const ZEROS: usize = 32;
/// What each thread's data begins with. The program can change it.
#[link_section = ".data"]
static mut FIRST: [u8; LEN] = *b"thread-local one";
static INDEX: AtomicU32 = AtomicU32::new(777);
static CALLBACKS: [Option<Callback>; 3] = [Some(first), Some(second), None];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: (&raw const FIRST).cast(),
    ends: unsafe { (&raw const FIRST).cast::<u8>().add(LEN) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: ZEROS as u32,
    kind: 7 << 20,
};

/// This thread's data.
unsafe fn mine() -> *mut u8 {
    let all: *const *mut u8;
    asm!("mov {}, gs:[0x58]", out(reg) all, options(nostack, readonly));
    if all.is_null() {
        return null_mut();
    }
    *all.add(INDEX.load(SeqCst) as usize)
}
unsafe fn text(of: &[u8]) -> &str {
    core::str::from_utf8(of).unwrap_or("?")
}

#[derive(Clone, Copy)]
struct Called {
    which: u32,
    reason: u32,
    thread: u32,
    has_data: bool,
    is_mine: bool,
    more: bool,
}
const NOTES: usize = 32;
static mut CALLS: [Called; NOTES] = [Called {
    which: 0,
    reason: 0,
    thread: 0,
    has_data: false,
    is_mine: false,
    more: false,
}; NOTES];
static COUNT: AtomicUsize = AtomicUsize::new(0);
/// The number of the first thread. Before the entry point has begun it's 0.
static MAIN: AtomicU32 = AtomicU32::new(0);
static AT_THE_END: AtomicU32 = AtomicU32::new(0);

unsafe fn called(which: u32, image: *mut c_void, reason: u32, more: *mut c_void) {
    let data = mine();
    let its = Called {
        which,
        reason,
        thread: GetCurrentThreadId(),
        // The program changes the first letter and the last one.
        has_data: !data.is_null()
            && core::slice::from_raw_parts(data.add(1), LEN - 2) == b"hread-local on",
        is_mine: image == GetModuleHandleW(null()),
        more: !more.is_null(),
    };
    if AT_THE_END.load(SeqCst) != 0 {
        its.says();
        return;
    }
    let nth = COUNT.fetch_add(1, SeqCst);
    if nth < NOTES {
        (&raw mut CALLS).cast::<Called>().add(nth).write(its)
    }
}
impl Called {
    unsafe fn says(&self) {
        let main = MAIN.load(SeqCst);
        say!(
            "  callback {} hears {}, on the first thread {}, its data is there {}, with the program's place {}, with something more {}",
            self.which,
            self.reason,
            self.thread == main,
            self.has_data,
            self.is_mine,
            self.more
        )
    }
}
unsafe fn calls(question: &str) {
    say!("{}: {} calls", question, COUNT.load(SeqCst));
    for nth in 0..COUNT.swap(0, SeqCst).min(NOTES) {
        (*(&raw const CALLS).cast::<Called>().add(nth)).says()
    }
}
unsafe extern "system" fn first(image: *mut c_void, reason: u32, more: *mut c_void) {
    called(1, image, reason, more)
}
unsafe extern "system" fn second(image: *mut c_void, reason: u32, more: *mut c_void) {
    called(2, image, reason, more)
}

/// It doesn't say whether the bytes behind the data are zeros, though the directory asks for `ZEROS` of them: on Windows Server 2025 a new
/// thread had them in 15 runs of 20 and not in 5. This program never writes there, so the answer is no rule.
unsafe fn data(question: &str) {
    let its = mine();
    if its.is_null() {
        say!("{}: there is none", question);
        return;
    }
    say!(
        "{}: `{}`, its place modulo 64 is {}",
        question,
        text(core::slice::from_raw_parts(its, LEN)),
        its as usize % 64
    );
}
static THEIRS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "system" fn a_thread(first: *mut c_void) -> u32 {
    data("a new thread's data");
    say!(
        "  it lies where the first thread's is {}",
        mine().cast() == first
    );
    *mine() = b'T';
    data("  it has changed it");
    THEIRS.store(mine() as usize, SeqCst);
    0
}
unsafe extern "system" fn one_more(_: *mut c_void) -> u32 {
    data("the program has changed what each begins with: a new thread's data");
    ExitThread(0)
}
unsafe extern "system" fn waits(event: *mut c_void) -> u32 {
    SetEvent(event);
    WaitForSingleObject(CreateEventW(null(), 1, 0, null()), INFINITE);
    0
}
unsafe fn runs(what: unsafe extern "system" fn(*mut c_void) -> u32, with: *mut c_void) {
    let thread = CreateThread(null(), 0, Some(what), with, 0, null_mut());
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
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
pub extern "C" fn mainCRTStartup() -> u32 {
    unsafe {
        MAIN.store(GetCurrentThreadId(), SeqCst);
        calls("before the program's first instruction");
        say!("the number of the program's data: {}", INDEX.load(SeqCst));
        data("the first thread's data");
        *mine() = b'F';
        data("  it has changed it");
        runs(a_thread, mine().cast());
        calls("a thread has come and gone");
        data("the first thread's data after that");
        FIRST[LEN - 1] = b'2';
        runs(one_more, null_mut());
        calls("one that ends with ExitThread");

        let word = word();
        if word == b'r' as u16 {
            AT_THE_END.store(1, SeqCst);
            say!("the entry point returns 5, and there is no other thread");
            return 5;
        }
        let event = CreateEventW(null(), 1, 0, null());
        CloseHandle(CreateThread(null(), 0, Some(waits), event, 0, null_mut()));
        WaitForSingleObject(event, INFINITE);
        calls("a thread that goes on until the program ends");
        AT_THE_END.store(1, SeqCst);
        if word == b't' as u16 {
            say!("the program ends with TerminateProcess");
            TerminateProcess(GetCurrentProcess(), 3);
        }
        say!("the program ends with ExitProcess");
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

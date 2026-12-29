//! Clean-room x86_64 Windows console fixture asking whether the functions that hear of a program's threads run one at a time, and who waits for them.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the directory and what its functions are told.
//!
//! Who needs it: every program with a library that has an entry point, such as an ordinary Rust or C++ program. "Dynamic-Link Library Best Practices" says that
//! entry points run while a lock is held, and that whoever waits there for another thread can wait for good. It doesn't say what holds for a function in a
//! `.tls` list, or who else waits for that lock.
//!
//! In each question a function stands still in the middle, for three seconds at most, and somebody else does something meanwhile. "In time" means that this was
//! done before the three seconds were over. So nobody had to wait for the function.
//!
//! Windows can have threads of its own in this program, and the functions hear of those too. They don't count: only threads with a task do something.
//!
//! Without a word come all questions after which the program can go on. Each word is a question that may leave it standing:
//!
//! - `exits`: the program ends while another thread is in such a function. That thread says so if it comes to its end there.
//! - `forever`: the same, and the function never comes to its end.
//! - `suspended`: the same, and the other thread is suspended in its function.
//! - `itself`: the same, and the other thread ends the program from inside its function, a little later and with a code of its own.
//! - `leaves`: a function ends its own thread. Then another thread begins, and the program ends.
//!
//! With a word, the function that hears of the program's end says so.
//!
//! **To stand still for good is an answer too.** One more thread is there from the beginning, and only sleeps. If the program hasn't ended by itself after 30
//! seconds, or 90 without a word, that thread says so and calls `TerminateProcess`, which asks no function. The code is 9 then.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, GetCurrentThreadId,
    GetExitCodeThread, ResetEvent, ResumeThread, SetEvent, Sleep, SuspendThread, TerminateProcess,
    WaitForSingleObject, CREATE_SUSPENDED, INFINITE,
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
    callbacks: *const [Option<Callback>; 2],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);
#[link_section = ".data"]
static mut FIRST: [u8; 8] = *b"its data";
static INDEX: AtomicU32 = AtomicU32::new(777);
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

/// The reasons that a function is told.
const PROGRAM_BEGINS: u32 = 1;
const BEGINS: u32 = 2;
const ENDS: u32 = 3;
const PROGRAM_ENDS: u32 = 0;
/// How long a function stands still at most, in milliseconds.
const STILL: u32 = 3_000;
/// Only if something is wrong. Each other wait ends much sooner.
const TOO_LONG: u32 = 20_000;
/// So long the program may take in all, without a word and with one.
const ALL_QUESTIONS: usize = 90_000;
const ONE_QUESTION: usize = 30_000;
/// How long somebody waits for a thread that may never run.
const MAY_NOT_RUN: u32 = 5_000;

/// What a function does for one thread and one reason.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
enum Does {
    /// It says that it's inside, and stands still until somebody else is done.
    Stands = 1,
    /// It's done as soon as it's called.
    IsDone,
    /// It starts a thread whose function is done as soon as it runs, and stands still.
    Starts,
    /// It ends its own thread.
    Leaves,
    /// It stands still, and says that it has come to its end.
    Says,
    /// It stands still for good.
    Stays,
    /// It stands still, and then ends the program.
    EndsTheProgram,
}
struct Task {
    thread: AtomicU32,
    reason: AtomicU32,
    does: AtomicU32,
}
const NO_TASK: Task = Task {
    thread: AtomicU32::new(0),
    reason: AtomicU32::new(0),
    does: AtomicU32::new(0),
};
static TASKS: [Task; 2] = [NO_TASK; 2];
static INSIDE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static DONE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
/// What the wait of whoever stood still has said. 777 if nobody has.
static WAITED: AtomicU32 = AtomicU32::new(777);
/// The same for a thread that was started before the program's first instruction.
static AT_THE_START: AtomicU32 = AtomicU32::new(777);
/// How often a function has heard that a thread with a task ends.
static HEARD_THE_END: AtomicU32 = AtomicU32::new(0);

unsafe fn event() -> HANDLE {
    CreateEventW(null(), 1, 0, null())
}
unsafe fn stands() {
    SetEvent(INSIDE.load(SeqCst));
    WAITED.store(WaitForSingleObject(DONE.load(SeqCst), STILL), SeqCst)
}
unsafe extern "system" fn is_done(_: *mut c_void) -> u32 {
    SetEvent(DONE.load(SeqCst));
    0
}
/// The thread that a function has started.
static STARTED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
unsafe fn starts_and_stands() {
    let its = CreateThread(null(), 0, Some(is_done), null(), 0, null_mut());
    STARTED.store(its, SeqCst);
    stands()
}
/// It may have been late, and it must not be done in the middle of the next question.
unsafe fn started_is_over() {
    over(STARTED.load(SeqCst));
}
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    if reason == PROGRAM_BEGINS {
        INSIDE.store(event(), SeqCst);
        DONE.store(event(), SeqCst);
        starts_and_stands();
        AT_THE_START.store(WAITED.load(SeqCst), SeqCst);
        return;
    }
    if reason == PROGRAM_ENDS && word() != 0 {
        say!("the program's end is heard");
        return;
    }
    let me = GetCurrentThreadId();
    for task in &TASKS {
        if task.thread.load(SeqCst) != me {
            continue;
        }
        if reason == ENDS {
            HEARD_THE_END.fetch_add(1, SeqCst);
        }
        if task.reason.load(SeqCst) != reason {
            continue;
        }
        let does = task.does.load(SeqCst);
        if does == Does::Stands as u32 {
            stands()
        } else if does == Does::IsDone as u32 {
            SetEvent(DONE.load(SeqCst));
        } else if does == Does::Starts as u32 {
            starts_and_stands()
        } else if does == Does::Leaves as u32 {
            ExitThread(7)
        } else if does == Does::Says as u32 {
            stands();
            say!("the other thread's function comes to its end")
        } else if does == Does::Stays as u32 {
            SetEvent(INSIDE.load(SeqCst));
            WaitForSingleObject(DONE.load(SeqCst), INFINITE);
        } else if does == Does::EndsTheProgram as u32 {
            stands();
            say!("the other thread's function ends the program");
            ExitProcess(6)
        }
    }
}

/// It gets two events: it sets the first as soon as it runs, and then waits for the second. Without them it's over at once.
unsafe extern "system" fn returns(events: *mut c_void) -> u32 {
    if let Some([runs, goes]) = events.cast::<[HANDLE; 2]>().as_ref() {
        SetEvent(*runs);
        WaitForSingleObject(*goes, TOO_LONG);
    }
    5
}
/// A thread that hasn't begun yet, and what a function does when it hears of it.
unsafe fn made(nth: usize, reason: u32, does: Does, events: *const [HANDLE; 2]) -> HANDLE {
    let mut number = 0;
    let its = CreateThread(
        null(),
        0,
        Some(returns),
        events.cast(),
        CREATE_SUSPENDED,
        &mut number,
    );
    TASKS[nth].reason.store(reason, SeqCst);
    TASKS[nth].does.store(does as u32, SeqCst);
    TASKS[nth].thread.store(number, SeqCst);
    its
}
unsafe fn anew() {
    for task in &TASKS {
        task.thread.store(0, SeqCst)
    }
    ResetEvent(INSIDE.load(SeqCst));
    ResetEvent(DONE.load(SeqCst));
    WAITED.store(777, SeqCst);
    HEARD_THE_END.store(0, SeqCst)
}
/// Whatever has been done was in time, or it wasn't.
unsafe fn in_time(waited: u32) -> &'static str {
    match waited {
        0 => "in time",
        0x102 => "too late",
        _ => "nobody has waited",
    }
}
unsafe fn over(thread: HANDLE) -> u32 {
    let mut code = 777;
    if WaitForSingleObject(thread, TOO_LONG) != 0 {
        say!("  a thread doesn't end")
    }
    GetExitCodeThread(thread, &mut code);
    CloseHandle(thread);
    code
}
/// The first thread's function stands still, and then the second thread goes on. If that one should end, it has begun long before.
unsafe fn two(question: &str, first: u32, second: u32) {
    anew();
    let events = [event(), event()];
    let of_b = if second == ENDS {
        &raw const events
    } else {
        null()
    };
    let a = made(0, first, Does::Stands, null());
    let b = made(1, second, Does::IsDone, of_b);
    if second == ENDS {
        ResumeThread(b);
        WaitForSingleObject(events[0], TOO_LONG);
    }
    ResumeThread(a);
    WaitForSingleObject(INSIDE.load(SeqCst), TOO_LONG);
    if second == ENDS {
        SetEvent(events[1]);
    } else {
        ResumeThread(b);
    }
    let codes = [over(a), over(b)];
    let waited = in_time(WAITED.load(SeqCst));
    say!("{}: {}, codes {} {}", question, waited, codes[0], codes[1]);
    events.map(|its| CloseHandle(its));
}
/// A thread's function stands still, and the first thread does something.
unsafe fn meanwhile(question: &str, what: unsafe fn() -> bool) {
    anew();
    let a = made(0, BEGINS, Does::Stands, null());
    ResumeThread(a);
    WaitForSingleObject(INSIDE.load(SeqCst), TOO_LONG);
    let worked = what();
    SetEvent(DONE.load(SeqCst));
    over(a);
    let waited = in_time(WAITED.load(SeqCst));
    say!("{}: {}, it works {}", question, waited, worked);
}
const fn wide<const LEN: usize>(text: &[u8; LEN]) -> [u16; LEN] {
    let mut all = [0; LEN];
    let mut at = 0;
    while at < LEN {
        all[at] = text[at] as u16;
        at += 1
    }
    all
}
static KERNEL32: [u16; 13] = wide(b"kernel32.dll\0");
static NOBODY: [u16; 12] = wide(b"nobodys.dll\0");
unsafe fn finds_library() -> bool {
    !GetModuleHandleW(KERNEL32.as_ptr()).is_null()
}
unsafe fn finds_function() -> bool {
    let its = GetModuleHandleW(null());
    GetProcAddress(its, c"nobody".as_ptr().cast()).is_none()
}
unsafe fn loads_library() -> bool {
    let its = LoadLibraryW(KERNEL32.as_ptr());
    !its.is_null() && FreeLibrary(its) != 0
}
unsafe fn loads_nothing() -> bool {
    LoadLibraryW(NOBODY.as_ptr()).is_null()
}
unsafe fn makes_thread() -> bool {
    let its = CreateThread(
        null(),
        0,
        Some(returns),
        null(),
        CREATE_SUSPENDED,
        null_mut(),
    );
    ResumeThread(its) == 1 && CloseHandle(its) != 0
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
unsafe extern "system" fn watches(most: *mut c_void) -> u32 {
    SetEvent(DONE.load(SeqCst));
    Sleep(most as usize as u32);
    say!("it still waits");
    TerminateProcess(GetCurrentProcess(), 9);
    0
}
/// Another thread is in its function, and the program ends.
unsafe fn ends_meanwhile(does: Does, is_suspended: bool) -> ! {
    anew();
    let a = made(0, BEGINS, does, null());
    ResumeThread(a);
    WaitForSingleObject(INSIDE.load(SeqCst), TOO_LONG);
    if is_suspended {
        let before = SuspendThread(a);
        say!("the other thread is suspended, {before} times before")
    }
    say!("the program ends while another thread is in its function");
    ExitProcess(5)
}
/// A function ends its own thread, and then another thread begins.
unsafe fn leaves() -> ! {
    anew();
    let a = made(0, BEGINS, Does::Leaves, null());
    ResumeThread(a);
    let code = over(a);
    let heard = HEARD_THE_END.load(SeqCst);
    say!("a function ends its own thread: code {code}, {heard} hear of its end");
    let b = made(1, BEGINS, Does::IsDone, null());
    ResumeThread(b);
    let its = WaitForSingleObject(DONE.load(SeqCst), MAY_NOT_RUN);
    say!("the function of the next thread that begins: {}", in_time(its));
    let its = WaitForSingleObject(b, MAY_NOT_RUN);
    say!("and that thread ends: {}", in_time(its));
    say!("the program ends");
    ExitProcess(5)
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        started_is_over();
        let word = word();
        let most = if word == 0 {
            ALL_QUESTIONS
        } else {
            ONE_QUESTION
        };
        anew();
        CreateThread(null(), 0, Some(watches), most as *const c_void, 0, null_mut());
        // It has to run before a question begins, or it could wait behind that one's thread.
        WaitForSingleObject(DONE.load(SeqCst), TOO_LONG);
        match u8::try_from(word) {
            Ok(b'e') => ends_meanwhile(Does::Says, false),
            Ok(b'f') => ends_meanwhile(Does::Stays, false),
            Ok(b's') => ends_meanwhile(Does::Stays, true),
            Ok(b'i') => ends_meanwhile(Does::EndsTheProgram, false),
            Ok(b'l') => leaves(),
            _ => {}
        }
        let start = in_time(AT_THE_START.load(SeqCst));
        say!("the program begins, and a function starts a thread and waits until it runs: {start}");
        two("one begins while another one begins", BEGINS, BEGINS);
        two("one begins while another one ends", ENDS, BEGINS);
        two("one ends while another one begins", BEGINS, ENDS);
        two("one ends while another one ends", ENDS, ENDS);

        anew();
        let a = made(0, BEGINS, Does::Starts, null());
        ResumeThread(a);
        over(a);
        let waited = in_time(WAITED.load(SeqCst));
        started_is_over();
        say!("a thread begins, and its function starts another one and waits until it runs: {waited}");

        meanwhile("GetModuleHandleW meanwhile", finds_library);
        meanwhile("GetProcAddress for a name that isn't there", finds_function);
        meanwhile("LoadLibraryW for one that is there", loads_library);
        meanwhile("LoadLibraryW for one that isn't", loads_nothing);
        meanwhile("CreateThread and ResumeThread", makes_thread);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

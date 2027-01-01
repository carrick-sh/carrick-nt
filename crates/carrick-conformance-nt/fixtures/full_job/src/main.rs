//! Clean-room x86_64 Windows console fixture asking what a program hears if its job has no room for another program, and what it hears if there is no memory for
//! another thread.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: whoever starts several programs together with us can limit their threads and processes, as with Docker's `--pids-limit`. Windows has no such limit for threads.
//! What comes nearest is a job with `ActiveProcessLimit`, which counts programs alone. So this asks for the number that `CreateProcessW` gives there,
//! whether a thread still comes, and with which number `CreateThread` fails for the one reason that a program can bring about by itself: no memory for the stack.
//!
//! Microsoft's page of `JOBOBJECT_BASIC_LIMIT_INFORMATION` says that a program which would be one too many is ended as it joins. So whoever joins here is always another
//! program and never this one.
//!
//! Parts, in this order. `j`: a job for one program, and two that want to join. `p`: this program goes into a job for two, and starts others. `t`: it goes into a job
//! with 64 MiB for each program, takes all of it, and wants a thread. Nobody leaves a job, so `p` and `t` come last. Each job lies inside the one before.
//!
//! What is known beforehand, so that a wrong question shows: the first one joins, the first child starts, a thread comes as long as there is memory, and again once there is
//! some. A program's place may be free a little later than its handle says that it has ended, so that is looked at after a second.
//!
//! While no memory is left, this program writes nothing, and it has touched the pages of its stack before.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. With a letter behind its name it asks only one part. It starts
//! only itself, and each child ends by itself after a minute. It writes no file. It ends with 9 if something can't be asked, and says what. Then it's no recording.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess, GetExitCodeProcess,
    GetExitCodeThread, SetEvent, Sleep, WaitForSingleObject, PROCESS_INFORMATION,
    STACK_SIZE_PARAM_IS_A_RESERVATION, STARTUPINFOW,
};

/// One line of text, written with one call.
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
/// Only the first program writes.
#[inline(never)]
unsafe fn writes_line(text: core::fmt::Arguments<'_>) {
    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    let _ = line.write_fmt(text);
    let _ = line.write_str("\r\n");
    let mut written = 0u32;
    WriteFile(
        GetStdHandle(STD_OUTPUT_HANDLE),
        line.bytes.as_ptr(),
        line.len as u32,
        &mut written,
        null_mut(),
    );
}
macro_rules! say {
    ($($text:tt)*) => { writes_line(format_args!($($text)*)) };
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Whatever can happen has happened by then, in milliseconds.
const A_WHILE: u32 = 1_000;
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 20_000;
/// When a child gives up by itself.
const A_MINUTE: u32 = 60_000;
/// What a child ends with that has been told to, and one that nobody has told.
const TOLD: u32 = 5;
const GAVE_UP: u32 = 99;
/// What the thread ends with.
const DONE: u32 = 6;
const MIB: usize = 1 << 20;
const PAGE: usize = 4096;

/// This can't be asked here, so there is no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("can't be asked: {}, error {}", what, GetLastError());
        ExitProcess(9)
    }
}
/// What a call that says yes or no has said.
#[derive(Clone, Copy)]
struct Said {
    yes: bool,
    error: u32,
}
impl core::fmt::Display for Said {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.yes {
            to.write_str("yes")
        } else {
            write!(to, "no, error {}", self.error)
        }
    }
}
macro_rules! asks {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let yes = $call != 0;
        Said {
            yes,
            error: GetLastError(),
        }
    }};
}
unsafe fn came(what: HANDLE, within: u32) -> bool {
    WaitForSingleObject(what, within) == 0
}

// Jobs.

unsafe fn job(limits: u32, programs: u32, memory: usize) -> HANDLE {
    let its = CreateJobObjectW(null(), null());
    needs("a job", !its.is_null());
    let mut limited: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
    limited.BasicLimitInformation.LimitFlags = limits;
    limited.BasicLimitInformation.ActiveProcessLimit = programs;
    limited.ProcessMemoryLimit = memory;
    let set = SetInformationJobObject(
        its,
        JobObjectExtendedLimitInformation,
        (&raw const limited).cast(),
        size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    );
    needs("a job's limit", set != 0);
    its
}
unsafe fn joins(job: HANDLE, process: HANDLE) -> Said {
    asks!(AssignProcessToJobObject(job, process))
}
unsafe fn is_in(process: HANDLE, job: HANDLE) -> bool {
    let mut its = 0;
    let said = IsProcessInJob(process, job, &mut its);
    needs("who is in a job", said != 0);
    its != 0
}

// Children.

/// A program that waits until it's told to end.
struct Child {
    process: HANDLE,
    stop: HANDLE,
}
impl Child {
    /// It says what `CreateProcessW` has said, and whether the record about the new program is still as it was.
    unsafe fn starts() -> Result<Child, (u32, bool)> {
        let inherited = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 1,
        };
        let stop = CreateEventW(&inherited, 1, 0, null());
        needs("an event", !stop.is_null());
        let mut path = [0u16; 320];
        let len = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
        needs("this program's path", len > 0 && len < 319);
        let mut text = Line {
            bytes: [0; 256],
            len: 0,
        };
        let _ = write!(text, "x x{}", stop as usize);
        let mut line = [0u16; 64];
        for (to, from) in line[..63].iter_mut().zip(&text.bytes[..text.len]) {
            *to = u16::from(*from)
        }
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        let mut its: PROCESS_INFORMATION = zeroed();
        its.dwProcessId = BEFORE;
        let said = asks!(CreateProcessW(
            path.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            0,
            null(),
            null(),
            &how,
            &mut its,
        ));
        if !said.yes {
            CloseHandle(stop);
            let untouched =
                its.hProcess.is_null() && its.hThread.is_null() && its.dwProcessId == BEFORE;
            return Err((said.error, untouched));
        }
        CloseHandle(its.hThread);
        Ok(Child {
            process: its.hProcess,
            stop,
        })
    }
    unsafe fn code(&self) -> u32 {
        let mut its = BEFORE;
        needs(
            "a program's code",
            GetExitCodeProcess(self.process, &mut its) != 0,
        );
        its
    }
    /// It's told to end, and has ended when this returns. Its handle stays.
    unsafe fn ends(&self) {
        SetEvent(self.stop);
        needs("a program's end", came(self.process, TOO_LONG));
    }
    /// Whether it still goes on after a while, and if so, what it ends with once it's told.
    unsafe fn fate(&self, who: &str) {
        if came(self.process, A_WHILE) {
            say!("  {} has ended by itself, with {:#x}", who, self.code());
        } else {
            self.ends();
            say!(
                "  {} goes on, and ends with {:#x} when it's told",
                who,
                self.code()
            );
        }
    }
    unsafe fn goes(self) {
        CloseHandle(self.process);
        CloseHandle(self.stop);
    }
}
/// One that must be there, because what is asked comes only after it.
unsafe fn one_that_waits() -> Child {
    match Child::starts() {
        Ok(its) => its,
        Err((error, _)) => {
            say!("can't be asked: a program doesn't start, error {}", error);
            ExitProcess(9)
        }
    }
}
unsafe fn says_start(question: &str) -> Option<Child> {
    match Child::starts() {
        Ok(its) => {
            say!("  {}: yes", question);
            Some(its)
        }
        Err((error, untouched)) => {
            say!(
                "  {}: no, error {}, its record is as it was {}",
                question,
                error,
                untouched
            );
            None
        }
    }
}

// Threads.

unsafe extern "system" fn ends_at_once(_: *mut c_void) -> u32 {
    DONE
}
/// Whether a thread comes. If it does, it has ended when this returns. It writes nothing.
unsafe fn a_thread(stack: usize, flags: u32) -> (Said, u32) {
    SetLastError(BEFORE);
    let its = CreateThread(null(), stack, Some(ends_at_once), null(), flags, null_mut());
    let said = Said {
        yes: !its.is_null(),
        error: GetLastError(),
    };
    let mut code = BEFORE;
    if said.yes {
        needs("a thread's end", came(its, TOO_LONG));
        GetExitCodeThread(its, &mut code);
        CloseHandle(its);
    }
    (said, code)
}
/// How big the stack is, and how much of it is there from the start.
const STACKS: [(&str, usize, u32); 3] = [
    ("with the file's own stack", 0, 0),
    (
        "with a stack of 1 MiB",
        MIB,
        STACK_SIZE_PARAM_IS_A_RESERVATION,
    ),
    ("with a stack of 1 MiB that is there from the start", MIB, 0),
];
type Threads = [(Said, u32); STACKS.len()];
unsafe fn threads() -> Threads {
    STACKS.map(|(_, stack, flags)| a_thread(stack, flags))
}
unsafe fn says(question: &str, threads: &Threads) {
    say!("  {}", question);
    for ((how, ..), (said, code)) in STACKS.iter().zip(threads) {
        if said.yes {
            say!("    a thread {}: yes, it ends with {}", how, code)
        } else {
            say!("    a thread {}: {}", how, said)
        }
    }
}

// What is asked.

unsafe fn who_joins() {
    say!("a job for one program:");
    let its = job(JOB_OBJECT_LIMIT_ACTIVE_PROCESS, 1, 0);
    let (first, second) = (one_that_waits(), one_that_waits());
    say!("  the first one joins: {}", joins(its, first.process));
    say!("  the second one joins: {}", joins(its, second.process));
    second.fate("the second one");
    first.fate("the first one");
    Sleep(A_WHILE);
    let third = one_that_waits();
    say!(
        "  the first has ended, and a third one joins: {}",
        joins(its, third.process)
    );
    third.fate("the third one");
    for child in [first, second, third] {
        child.goes()
    }
    CloseHandle(its);
}
unsafe fn who_starts() {
    say!("this program is in a job for two:");
    let its = job(JOB_OBJECT_LIMIT_ACTIVE_PROCESS, 2, 0);
    needs("this program in a job", joins(its, GetCurrentProcess()).yes);
    let first = says_start("a child starts");
    needs("the first child", first.is_some());
    if let Some(first) = first {
        say!("  it's in the job: {}", is_in(first.process, its));
        for question in ["a second one starts", "the same once more"] {
            if let Some(more) = says_start(question) {
                more.fate("that one");
                more.goes()
            }
        }
        says("the job is full", &threads());
        first.fate("the first child");
        Sleep(A_WHILE);
        if let Some(next) =
            says_start("the first has ended, and its handle is open: another one starts")
        {
            next.fate("that one");
            next.goes()
        }
        first.goes()
    }
    CloseHandle(its);
}
/// So much is there for each program.
const ALL: usize = 64 * MIB;
/// The stack's pages have to be there before the memory has gone. Nobody could bring them then, and that would end the program.
#[inline(never)]
unsafe fn touches_the_stack(more: u32) -> u8 {
    let mut room = [0u8; 2048];
    let at = room.as_mut_ptr();
    at.write_volatile(1);
    let below = if more > 0 {
        touches_the_stack(more - 1)
    } else {
        0
    };
    at.read_volatile().wrapping_add(below)
}
/// Takes pieces of this size from `taken` on, until there is no more. It gives back how much is taken then, and the error.
unsafe fn takes(at: *mut u8, mut taken: usize, piece: usize) -> (usize, u32) {
    while taken + piece <= 2 * ALL {
        SetLastError(BEFORE);
        let got = VirtualAlloc(at.add(taken).cast(), piece, MEM_COMMIT, PAGE_READWRITE);
        if got.is_null() {
            return (taken, GetLastError());
        }
        taken += piece;
    }
    (taken, 0)
}
unsafe fn no_memory() {
    say!("this program is in a job with 64 MiB for each program:");
    let its = job(JOB_OBJECT_LIMIT_PROCESS_MEMORY, 0, ALL);
    needs("this program in a job", joins(its, GetCurrentProcess()).yes);
    let at: *mut u8 = VirtualAlloc(null(), 2 * ALL, MEM_RESERVE, PAGE_READWRITE).cast();
    needs("addresses", !at.is_null());
    touches_the_stack(64);
    says("there is memory", &threads());
    let (taken, error) = takes(at, 0, MIB);
    let (most, last) = takes(at, taken, PAGE);
    // Nothing is written from here until some memory is back.
    let without = threads();
    let back = VirtualFree(at.cast(), 4 * MIB, MEM_DECOMMIT);
    needs("memory that goes back", back != 0);
    say!(
        "  one MiB after the other until there is none: less than 64 {}, error {}",
        taken < ALL,
        error
    );
    say!(
        "  then one page after the other: less than 64 MiB {}, error {}",
        most < ALL,
        last
    );
    says("there is no memory", &without);
    says("4 MiB are back", &threads());
    VirtualFree(at.cast(), 0, MEM_RELEASE);
    CloseHandle(its);
}

/// What stands behind the program's name: a letter, and the number behind it.
unsafe fn word() -> (u16, usize) {
    let line: *const u16 = GetCommandLineW();
    let (mut at, mut quoted) = (0, false);
    while *line.add(at) != 0 && (quoted || *line.add(at) != 0x20) {
        quoted ^= *line.add(at) == 0x22;
        at += 1
    }
    while *line.add(at) == 0x20 {
        at += 1
    }
    let letter = *line.add(at);
    let mut number = 0usize;
    if letter != 0 {
        at += 1;
        while let digit @ 0x30..=0x39 = *line.add(at) {
            number = number
                .wrapping_mul(10)
                .wrapping_add(usize::from(digit - 0x30));
            at += 1
        }
    }
    (letter, number)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let (letter, number) = word();
        if letter == u16::from(b'x') {
            let told = came(number as HANDLE, A_MINUTE);
            ExitProcess(if told { TOLD } else { GAVE_UP })
        }
        let asked = |its: u8| letter == 0 || letter == u16::from(its);
        if asked(b'j') {
            who_joins()
        }
        if asked(b'p') {
            who_starts()
        }
        if asked(b't') {
            no_memory()
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

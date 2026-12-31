//! Clean-room x86_64 Windows console fixture asking how a program ends its children with itself, and how it hears of their end: job objects, waits that are
//! registered, and one small question about names.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: libuv (`src/win/process.c`, MIT licence). It puts itself and each child into a job that ends them all with its last handle
//! (`CreateJobObjectW`, `SetInformationJobObject`, `AssignProcessToJobObject`), hears of a child's end from `RegisterWaitForSingleObject`, takes the wait back
//! with `UnregisterWait` or `UnregisterWaitEx`, and asks `NeedCurrentDirectoryForExePathW` before it looks for a program. For `SIGQUIT` it also asks for the
//! name of the child's file (`GetModuleBaseNameW`).
//!
//! It starts itself, and nothing else. A child says nothing: it sets an event as soon as it runs, and then waits until it's told to end. It gives up after a
//! minute, so none stays behind. Whether something doesn't happen is looked at after half a second. What is likely to happen is waited for much longer, so a
//! slow machine doesn't change an answer.
//!
//! What the documents leave open isn't asked: a wait that is taken back twice, and an object that is closed while a wait is on it.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. With a letter behind its name it asks only one
//! part: `j`, `w`, `n` or `x`.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, GetLastError, SetHandleInformation,
    SetLastError, DUPLICATE_SAME_ACCESS, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
    WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    GetCommandLineW, NeedCurrentDirectoryForExePathW, SetEnvironmentVariableW,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_BREAKAWAY_OK as MAY_LEAVE,
    JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION as DIES_QUIETLY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE as ENDS_ALL,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK as CHILDREN_LEAVE,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::ProcessStatus::K32GetModuleBaseNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess,
    GetCurrentThreadId, GetExitCodeProcess, RegisterWaitForSingleObject, ResetEvent, ResumeThread,
    SetEvent, Sleep, TerminateProcess, UnregisterWait, UnregisterWaitEx, WaitForSingleObject,
    CREATE_SUSPENDED, INFINITE, PROCESS_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, STARTUPINFOW, WT_EXECUTEDEFAULT, WT_EXECUTEINWAITTHREAD, WT_EXECUTEONLYONCE,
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
/// Only the first thread of the first program writes.
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line.bytes.as_ptr(), line.len as u32, &mut written, null_mut());
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long to look at something that isn't likely to happen.
const A_WHILE: u32 = 500;
/// How long to wait for something that is likely to happen. It comes much sooner.
const TOO_LONG: u32 = 20_000;
/// When a child gives up by itself.
const A_MINUTE: u32 = 60_000;
/// A child that has been told to end, or a child that wasn't: neither is an answer of Windows.
const TOLD: u32 = 5;
const GAVE_UP: u32 = 99;
/// What libuv says of its job.
const AS_LIBUV: u32 = MAY_LEAVE | CHILDREN_LEAVE | DIES_QUIETLY | ENDS_ALL;

/// This can't be asked here, so there is no recording.
unsafe fn not_asked(what: &str) -> ! {
    say!("can't be asked: {}", what);
    ExitProcess(9)
}
fn yes(its: bool) -> &'static str {
    if its {
        "yes"
    } else {
        "no"
    }
}
/// What a call that says yes or no has said.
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
fn wide<const N: usize>(text: &[u8]) -> [u16; N] {
    let mut its = [0; N];
    for (to, from) in its[..N - 1].iter_mut().zip(text) {
        *to = u16::from(*from)
    }
    its
}
unsafe fn came(what: HANDLE, within: u32) -> bool {
    WaitForSingleObject(what, within) == 0
}
unsafe fn event(stays: bool) -> HANDLE {
    let its = CreateEventW(null(), stays.into(), 0, null());
    if its.is_null() {
        not_asked("there is no event")
    }
    its
}

// What a child is told, and what it tells.

/// What a new program does.
#[derive(Clone, Copy)]
enum Task {
    /// It takes the mutex if it's given one, says that it's here, and waits for `stop`. It never gives the mutex back.
    Waits = 1,
    /// It's given a job and a mutex. It starts one that waits with that mutex, says whether that one is in the job, and waits for `go`.
    Starts = 2,
    /// It's given a program. It makes a job, does what the bits say, and waits for `go`.
    Makes = 3,
    /// It says that it's here, waits for `stop`, and reads where nothing is.
    Breaks = 4,
    /// It registers a wait that never comes, and ends.
    Registers = 5,
    /// It asks one question that may end it.
    Dares = 6,
}
/// What one that makes a job does with it.
const ITSELF: usize = 1;
const THE_OTHER: usize = 2;
const CLOSES: usize = 4;

/// What the programs share. The handles have the same numbers in each of them.
#[derive(Clone, Copy)]
struct Shared {
    /// One that waits is there.
    here: HANDLE,
    /// Those that wait end.
    stop: HANDLE,
    /// Another one has done its work.
    told: HANDLE,
    /// It ends.
    go: HANDLE,
    /// Where the first program reads.
    to_first: HANDLE,
}
/// What only one of them is given: a job or a program, and a mutex.
#[derive(Clone, Copy)]
struct Given {
    thing: HANDLE,
    mutex: HANDLE,
}
const NOTHING: Given = Given {
    thing: null_mut(),
    mutex: null_mut(),
};
const NUMBERS: usize = 9;

unsafe fn starts(shared: &Shared, task: Task, bits: usize, given: Given) -> PROCESS_INFORMATION {
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
    let mut text = Line {
        bytes: [0; 256],
        len: 0,
    };
    let _ = write!(
        text,
        "x {} {} {} {} {} {} {} {} {}",
        task as u32,
        bits,
        given.thing as usize,
        given.mutex as usize,
        shared.here as usize,
        shared.stop as usize,
        shared.told as usize,
        shared.go as usize,
        shared.to_first as usize
    );
    let mut line: [u16; 256] = wide(&text.bytes[..text.len]);
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut child: PROCESS_INFORMATION = zeroed();
    if CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        CREATE_SUSPENDED,
        null(),
        null(),
        &how,
        &mut child,
    ) == 0
    {
        not_asked("a program doesn't start")
    }
    child
}
/// Lets it run, until it says that it's here.
unsafe fn runs(child: &PROCESS_INFORMATION, says: HANDLE) -> HANDLE {
    ResumeThread(child.hThread);
    if !came(says, TOO_LONG) {
        not_asked("a program says nothing")
    }
    CloseHandle(child.hThread);
    child.hProcess
}
unsafe fn one_that_waits(shared: &Shared) -> HANDLE {
    runs(&starts(shared, Task::Waits, 0, NOTHING), shared.here)
}
/// Another handle of the same, which goes along to the next program.
unsafe fn goes_along(its: HANDLE) -> HANDLE {
    let (me, mut copy) = (GetCurrentProcess(), null_mut());
    if DuplicateHandle(me, its, me, &mut copy, 0, 1, DUPLICATE_SAME_ACCESS) == 0 {
        not_asked("a handle can't go along")
    }
    copy
}
unsafe fn told(what: HANDLE) -> u32 {
    if came(what, A_MINUTE) {
        TOLD
    } else {
        GAVE_UP
    }
}
/// The new program. It gives back its exit code.
unsafe fn works(all: [usize; NUMBERS]) -> u32 {
    let [task, bits, thing, mutex, here, stop, told_, go, to_first] = all;
    let shared = Shared {
        here: here as HANDLE,
        stop: stop as HANDLE,
        told: told_ as HANDLE,
        go: go as HANDLE,
        to_first: to_first as HANDLE,
    };
    let given = Given {
        thing: thing as HANDLE,
        mutex: mutex as HANDLE,
    };
    if task == Task::Waits as usize {
        if !given.mutex.is_null() && !came(given.mutex, TOO_LONG) {
            return 9;
        }
        SetEvent(shared.here);
        told(shared.stop)
    } else if task == Task::Starts as usize {
        // The next one gets no handle of the job.
        if SetHandleInformation(given.thing, HANDLE_FLAG_INHERIT, 0) == 0 {
            return 9;
        }
        let with = Given {
            thing: null_mut(),
            ..given
        };
        let its = starts(&shared, Task::Waits, 0, with);
        let is = [is_in(its.hProcess, given.thing).as_bytes()[0]];
        runs(&its, shared.here);
        CloseHandle(given.thing);
        let mut written = 0;
        WriteFile(shared.to_first, is.as_ptr(), 1, &mut written, null_mut());
        SetEvent(shared.told);
        told(shared.go)
    } else if task == Task::Makes as usize {
        let its = job(AS_LIBUV);
        if bits & ITSELF != 0 && AssignProcessToJobObject(its, GetCurrentProcess()) == 0 {
            return 9;
        }
        if bits & THE_OTHER != 0 && AssignProcessToJobObject(its, given.thing) == 0 {
            return 9;
        }
        SetEvent(shared.told);
        if bits & CLOSES != 0 {
            CloseHandle(its);
        }
        told(shared.go)
    } else if task == Task::Breaks as usize {
        SetEvent(shared.here);
        told(shared.stop);
        // The first 64 KiB of a program are never there.
        u32::from((4096 as *const u8).read_volatile())
    } else if task == Task::Registers as usize {
        let its = call(null_mut());
        if !registers(its, event(true), INFINITE, WT_EXECUTEONLYONCE).yes {
            return 9;
        }
        SetEvent(shared.here);
        TOLD
    } else if task == Task::Dares as usize {
        dares(&shared, bits)
    } else {
        9
    }
}

// Jobs.

fn limited(limits: u32) -> JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    // SAFETY: numbers only, and 0 is one of each.
    let mut its: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    its.BasicLimitInformation.LimitFlags = limits;
    its
}
const LIMITS: u32 = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
unsafe fn sets(job: HANDLE, class: i32, limits: u32, len: u32) -> Said {
    // Longer than the record, for a length that is wrong.
    let its = [limited(limits), limited(0)];
    asks!(SetInformationJobObject(
        job,
        class,
        its.as_ptr().cast(),
        len
    ))
}
/// The limits that it has now, or all of them if it doesn't say.
unsafe fn has(job: HANDLE) -> u32 {
    let mut its = limited(0);
    if QueryInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        (&raw mut its).cast(),
        LIMITS,
        null_mut(),
    ) == 0
    {
        return u32::MAX;
    }
    its.BasicLimitInformation.LimitFlags
}
unsafe fn job(limits: u32) -> HANDLE {
    let its = CreateJobObjectW(null(), null());
    if its.is_null()
        || limits != 0 && !sets(its, JobObjectExtendedLimitInformation, limits, LIMITS).yes
    {
        not_asked("there is no job")
    }
    its
}
unsafe fn is_in(process: HANDLE, job: HANDLE) -> &'static str {
    let mut its = 0;
    if IsProcessInJob(process, job, &mut its) == 0 {
        return "it doesn't say";
    }
    yes(its != 0)
}
unsafe fn joins(job: HANDLE, process: HANDLE) -> Said {
    asks!(AssignProcessToJobObject(job, process))
}
unsafe fn code(process: HANDLE) -> u32 {
    let mut its = BEFORE;
    GetExitCodeProcess(process, &mut its);
    its
}
/// Whether it ends within that time, and with which code. If not, it's told to, and that code shows that it really went on.
unsafe fn fate(who: &str, process: HANDLE, tells: HANDLE, within: u32) {
    if came(process, within) {
        say!("  {} has ended, with {:#x}", who, code(process));
    } else {
        SetEvent(tells);
        if !came(process, TOO_LONG) {
            not_asked("a program doesn't end")
        }
        say!(
            "  {} goes on, and ends with {:#x} when it's told",
            who,
            code(process)
        );
    }
    CloseHandle(process);
}

#[inline(never)]
unsafe fn jobs_themselves() {
    say!("a job:");
    SetLastError(BEFORE);
    let its = CreateJobObjectW(null(), null());
    let error = GetLastError();
    let mut flags = BEFORE;
    GetHandleInformation(its, &mut flags);
    say!(
        "  made: {}, error {}, its handle's marks {}",
        yes(!its.is_null()),
        error,
        flags
    );
    say!("  its limits at first: {:#x}", has(its));
    let class = JobObjectExtendedLimitInformation;
    say!("  as libuv: {}", sets(its, class, AS_LIBUV, LIMITS));
    say!("  its limits then: {:#x}", has(its));
    for (what, len) in [
        ("one byte less", LIMITS - 1),
        ("one byte more", LIMITS + 1),
        ("no byte", 0),
    ] {
        say!("  {}: {}", what, sets(its, class, 0, len))
    }
    for (what, limits) in [
        ("ends all", ENDS_ALL),
        ("may leave", MAY_LEAVE),
        ("children leave", CHILDREN_LEAVE),
        ("dies quietly", DIES_QUIETLY),
        ("a limit that nobody knows", 0x8000_0000),
        ("none", 0),
    ] {
        let said = sets(its, class, limits, LIMITS);
        say!("  {}: {}, then it has {:#x}", what, said, has(its))
    }
    say!("  a class that nobody knows: {}", sets(its, 999, 0, LIMITS));
    CloseHandle(its);
}

#[inline(never)]
unsafe fn who_joins(shared: &Shared) {
    say!("who can be put into a job:");
    let (its, second) = (job(AS_LIBUV), job(0));
    for (what, rights) in [
        ("only to wait", PROCESS_SYNCHRONIZE),
        ("only to end it", PROCESS_TERMINATE),
        ("only to set its quota", PROCESS_SET_QUOTA),
        (
            "to end it and to set its quota",
            PROCESS_TERMINATE | PROCESS_SET_QUOTA,
        ),
    ] {
        // A new job each time, so that no answer comes from the one before.
        let (own, of) = (job(0), one_that_waits(shared));
        let mut handle = null_mut();
        let me = GetCurrentProcess();
        if DuplicateHandle(me, of, me, &mut handle, rights, 0, 0) == 0 {
            not_asked("a handle with few rights")
        }
        say!("  a handle {}: {}", what, joins(own, handle));
        for its in [handle, own] {
            CloseHandle(its);
        }
        ends(shared, of);
    }
    // Only now: whoever is told to end above is told with all others that wait.
    let one = one_that_waits(shared);
    say!("  is a program in it before: {}", is_in(one, its));
    say!("  a program that runs: {}", joins(its, one));
    say!("  is it in it then: {}", is_in(one, its));
    say!("  the same again: {}", joins(its, one));
    say!("  into a second job too: {}", joins(second, one));
    say!(
        "  in the first {}, in the second {}",
        is_in(one, its),
        is_in(one, second)
    );
    ends(shared, one);
    let gone = one_that_waits(shared);
    SetEvent(shared.stop);
    if !came(gone, TOO_LONG) {
        not_asked("a program doesn't end")
    }
    ResetEvent(shared.stop);
    say!("  one that has ended: {}", joins(its, gone));
    say!("  its code: {:#x}", code(gone));
    for its in [gone, its, second] {
        CloseHandle(its);
    }
}
/// Tells it to end, and waits until it has.
unsafe fn ends(shared: &Shared, one: HANDLE) {
    SetEvent(shared.stop);
    if !came(one, TOO_LONG) {
        not_asked("a program doesn't end")
    }
    ResetEvent(shared.stop);
    CloseHandle(one);
}

#[inline(never)]
unsafe fn last_handle(shared: &Shared) {
    say!("a program without a job:");
    fate("it", one_that_waits(shared), shared.stop, A_WHILE);
    ResetEvent(shared.stop);
    for (question, limits, within) in [
        (
            "the only handle of a job as libuv's is closed:",
            AS_LIBUV,
            TOO_LONG,
        ),
        ("of one that only ends all:", ENDS_ALL, TOO_LONG),
        ("of one without a limit:", 0, A_WHILE),
    ] {
        say!("{}", question);
        let its = job(limits);
        let one = one_that_waits(shared);
        if !joins(its, one).yes {
            not_asked("it doesn't join")
        }
        CloseHandle(its);
        fate("the program in it", one, shared.stop, within);
        ResetEvent(shared.stop);
    }
    say!("one that hasn't begun to run is in a job that is closed:");
    let its = job(AS_LIBUV);
    let one = starts(shared, Task::Waits, 0, NOTHING);
    if !joins(its, one.hProcess).yes {
        not_asked("it doesn't join")
    }
    CloseHandle(its);
    let ended = came(one.hProcess, TOO_LONG);
    say!(
        "  it has ended: {}, with {:#x}",
        yes(ended),
        code(one.hProcess)
    );
    ResumeThread(one.hThread);
    if !ended {
        ends(shared, one.hProcess)
    }

    say!("a job has two handles:");
    let its = job(AS_LIBUV);
    let mut copy = null_mut();
    let me = GetCurrentProcess();
    DuplicateHandle(me, its, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS);
    let one = one_that_waits(shared);
    if copy.is_null() || !joins(its, one).yes {
        not_asked("it doesn't join")
    }
    CloseHandle(its);
    say!(
        "  after the first has gone it has ended: {}",
        yes(came(one, A_WHILE))
    );
    CloseHandle(copy);
    fate("after the second it", one, shared.stop, TOO_LONG);
    ResetEvent(shared.stop);

    say!("a job has three programs, and one has ended before:");
    let its = job(AS_LIBUV);
    let first = one_that_waits(shared);
    if !joins(its, first).yes {
        not_asked("it doesn't join")
    }
    SetEvent(shared.stop);
    came(first, TOO_LONG);
    ResetEvent(shared.stop);
    let more = [one_that_waits(shared), one_that_waits(shared)];
    for one in more {
        if !joins(its, one).yes {
            not_asked("it doesn't join")
        }
    }
    CloseHandle(its);
    fate("the first", first, shared.stop, TOO_LONG);
    for one in more {
        fate("another", one, shared.stop, TOO_LONG)
    }
    ResetEvent(shared.stop);

    say!("a program in a job reads where nothing is:");
    let its = job(AS_LIBUV);
    let one = starts(shared, Task::Breaks, 0, NOTHING);
    if !joins(its, one.hProcess).yes {
        not_asked("it doesn't join")
    }
    let one = runs(&one, shared.here);
    SetEvent(shared.stop);
    if !came(one, TOO_LONG) {
        not_asked("a program doesn't end")
    }
    ResetEvent(shared.stop);
    say!("  it ends with {:#x}", code(one));
    CloseHandle(one);
    CloseHandle(its);
}

#[inline(never)]
unsafe fn children_of_members(shared: &Shared, from: HANDLE) {
    for (question, limits, within) in [
        (
            "a program in a job as libuv's starts one:",
            AS_LIBUV,
            A_WHILE,
        ),
        ("the job only ends all:", ENDS_ALL, TOO_LONG),
        (
            "its children may leave, but don't ask:",
            ENDS_ALL | MAY_LEAVE,
            TOO_LONG,
        ),
    ] {
        say!("{}", question);
        let its = job(limits);
        // Whoever has it when the child has ended knows that. The child takes it, and never gives it back.
        let held = CreateMutexW(null(), 0, null());
        if held.is_null() {
            not_asked("there is no mutex")
        }
        let given = Given {
            thing: goes_along(its),
            mutex: goes_along(held),
        };
        let one = starts(shared, Task::Starts, 0, given);
        for its in [given.thing, given.mutex] {
            CloseHandle(its);
        }
        if !joins(its, one.hProcess).yes {
            not_asked("it doesn't join")
        }
        let one = runs(&one, shared.told);
        let (mut is, mut read) = (0u8, 0);
        ReadFile(from, &mut is, 1, &mut read, null_mut());
        say!(
            "  in the job: itself {}, its child {}",
            is_in(one, its),
            match is {
                b'y' => "yes",
                b'n' => "no",
                _ => "it doesn't say",
            }
        );
        CloseHandle(its);
        fate("itself", one, shared.go, TOO_LONG);
        let ended = |within| WaitForSingleObject(held, within) != WAIT_TIMEOUT;
        if ended(within) {
            say!("  its child has ended")
        } else {
            SetEvent(shared.stop);
            if !ended(TOO_LONG) {
                not_asked("a program doesn't end")
            }
            say!("  its child goes on, and ends when it's told")
        }
        CloseHandle(held);
        ResetEvent(shared.go);
        ResetEvent(shared.stop);
    }
}

/// Starts one that waits, and one that makes a job for it.
unsafe fn a_maker(shared: &Shared, bits: usize) -> [HANDLE; 2] {
    let other = one_that_waits(shared);
    let given = Given {
        thing: goes_along(other),
        mutex: null_mut(),
    };
    let maker = starts(shared, Task::Makes, bits, given);
    CloseHandle(given.thing);
    [runs(&maker, shared.told), other]
}
#[inline(never)]
unsafe fn the_maker_ends(shared: &Shared) {
    for (question, bits, within) in [
        (
            "it's in its job, and another one too:",
            ITSELF | THE_OTHER,
            TOO_LONG,
        ),
        ("only the other one is in the job:", THE_OTHER, TOO_LONG),
        ("the other one isn't in the job:", ITSELF, A_WHILE),
    ] {
        for killed in [false, true] {
            let how = if killed { "is ended" } else { "ends" };
            say!("a program makes a job and {}; {}", how, question);
            let [maker, other] = a_maker(shared, bits);
            if killed {
                TerminateProcess(maker, 3);
            } else {
                SetEvent(shared.go);
            }
            if !came(maker, TOO_LONG) {
                not_asked("a program doesn't end")
            }
            say!("  its own code: {:#x}", code(maker));
            CloseHandle(maker);
            fate("the other one", other, shared.stop, within);
            ResetEvent(shared.go);
            ResetEvent(shared.stop);
        }
    }
    say!("a program closes the only handle of the job that it is in:");
    let [maker, other] = a_maker(shared, ITSELF | THE_OTHER | CLOSES);
    fate("it", maker, shared.go, TOO_LONG);
    fate("the other one", other, shared.stop, TOO_LONG);
    ResetEvent(shared.go);
    ResetEvent(shared.stop);

    say!("only two other programs have a handle of a job:");
    let its = job(AS_LIBUV);
    let one = one_that_waits(shared);
    if !joins(its, one).yes {
        not_asked("it doesn't join")
    }
    let copy = goes_along(its);
    let two = [one_that_waits(shared), one_that_waits(shared)];
    for its in [its, copy] {
        CloseHandle(its);
    }
    for (which, within) in [("one", A_WHILE), ("the other", TOO_LONG)] {
        let owner = two[usize::from(within == TOO_LONG)];
        TerminateProcess(owner, 3);
        if !came(owner, TOO_LONG) {
            not_asked("a program doesn't end")
        }
        CloseHandle(owner);
        say!(
            "  {} has ended; has the one in the job: {}",
            which,
            yes(came(one, within))
        )
    }
    fate("it", one, shared.stop, A_WHILE);
    ResetEvent(shared.stop);
}

// Waits that are registered.

/// One wait, and what its function has seen. Each question takes new ones, so a late call never counts for another question.
struct Call {
    wait: AtomicPtr<c_void>,
    /// Set by each call.
    came: AtomicPtr<c_void>,
    /// Set as the function ends.
    ended: AtomicPtr<c_void>,
    /// The function goes on when this is set. It may be null.
    gate: AtomicPtr<c_void>,
    calls: AtomicU32,
    over: AtomicU32,
    /// The second thing that it was given.
    given: AtomicU32,
    thread: AtomicU32,
    /// 1 if it takes its own wait back; then what that said: 2 for yes, or 100 and the error.
    own: AtomicU32,
}
impl Call {
    const fn new() -> Self {
        Self {
            wait: AtomicPtr::new(null_mut()),
            came: AtomicPtr::new(null_mut()),
            ended: AtomicPtr::new(null_mut()),
            gate: AtomicPtr::new(null_mut()),
            calls: AtomicU32::new(0),
            over: AtomicU32::new(0),
            given: AtomicU32::new(BEFORE),
            thread: AtomicU32::new(0),
            own: AtomicU32::new(0),
        }
    }
    unsafe fn is_called(&self) {
        if !came(self.came.load(SeqCst), TOO_LONG) {
            not_asked("nobody calls")
        }
    }
}
const ALL: usize = 200;
static CALLS: [Call; ALL] = [const { Call::new() }; ALL];
static NEXT: AtomicUsize = AtomicUsize::new(0);
unsafe fn call(gate: HANDLE) -> &'static Call {
    let its = CALLS
        .get(NEXT.fetch_add(1, SeqCst))
        .unwrap_or_else(|| not_asked("too many waits"));
    its.came.store(event(false), SeqCst);
    its.ended.store(event(true), SeqCst);
    its.gate.store(gate, SeqCst);
    its
}
unsafe extern "system" fn calls(its: *mut c_void, given: u8) {
    let its = &*its.cast::<Call>();
    its.given.store(given.into(), SeqCst);
    its.thread.store(GetCurrentThreadId(), SeqCst);
    its.calls.fetch_add(1, SeqCst);
    if its.own.load(SeqCst) == 1 {
        let said = asks!(UnregisterWait(its.wait.load(SeqCst)));
        its.own
            .store(if said.yes { 2 } else { 100 + said.error }, SeqCst)
    }
    SetEvent(its.came.load(SeqCst));
    let gate = its.gate.load(SeqCst);
    if !gate.is_null() {
        WaitForSingleObject(gate, TOO_LONG);
    }
    its.over.fetch_add(1, SeqCst);
    SetEvent(its.ended.load(SeqCst));
}
unsafe fn registers(its: &'static Call, object: HANDLE, time: u32, flags: u32) -> Said {
    let mut wait = null_mut();
    let said = asks!(RegisterWaitForSingleObject(
        &mut wait,
        object,
        Some(calls),
        (its as *const Call).cast(),
        time,
        flags
    ));
    its.wait.store(wait, SeqCst);
    said
}
/// A wait that has to be there for a question.
unsafe fn waits(gate: HANDLE, object: HANDLE, time: u32, flags: u32) -> &'static Call {
    let its = call(gate);
    if !registers(its, object, time, flags).yes {
        not_asked("a wait can't be registered")
    }
    its
}
unsafe fn tell_calls(its: &Call) {
    say!(
        "  calls {}, given {}, in another thread {}",
        its.calls.load(SeqCst),
        its.given.load(SeqCst),
        yes(its.thread.load(SeqCst) != GetCurrentThreadId())
    )
}
unsafe fn takes_back(its: &Call) -> Said {
    asks!(UnregisterWait(its.wait.load(SeqCst)))
}
unsafe fn takes_back_with(its: &Call, event: HANDLE) -> Said {
    asks!(UnregisterWaitEx(its.wait.load(SeqCst), event))
}
/// libuv's way first. The number is how long to wait for a second function while a first one is at work.
const WAYS: [(&str, u32, u32); 2] = [
    ("in the waiting thread", WT_EXECUTEINWAITTHREAD, A_WHILE),
    ("anywhere", WT_EXECUTEDEFAULT, TOO_LONG),
];

#[inline(never)]
unsafe fn calls_come(shared: &Shared) {
    for (way, flags, within) in WAYS {
        let once = flags | WT_EXECUTEONLYONCE;
        say!("called once, {}; the event is set already:", way);
        let set = event(true);
        SetEvent(set);
        let its = waits(null_mut(), set, INFINITE, once);
        its.is_called();
        Sleep(A_WHILE);
        tell_calls(its);
        say!("  taken back: {}", takes_back(its));

        say!("the event is set later:");
        let later = event(true);
        let its = waits(null_mut(), later, INFINITE, once);
        Sleep(A_WHILE);
        say!("  calls before: {}", its.calls.load(SeqCst));
        SetEvent(later);
        its.is_called();
        Sleep(A_WHILE);
        tell_calls(its);
        say!("  taken back: {}", takes_back(its));

        say!("a time of 100 ms, and nothing is set:");
        let never = event(true);
        let its = waits(null_mut(), never, 100, once);
        its.is_called();
        Sleep(A_WHILE);
        tell_calls(its);
        SetEvent(never);
        Sleep(A_WHILE);
        say!("  calls after the event is set: {}", its.calls.load(SeqCst));
        say!("  taken back: {}", takes_back(its));

        say!("without the word for once, and an event that is used up:");
        let each = event(false);
        let its = waits(null_mut(), each, INFINITE, flags);
        for _ in 0..3 {
            SetEvent(each);
            its.is_called()
        }
        Sleep(A_WHILE);
        tell_calls(its);
        say!(
            "  taken back: {}",
            takes_back_with(its, INVALID_HANDLE_VALUE)
        );

        say!("one function waits; the next one's event is set:");
        let gate = event(true);
        let (one, two) = (event(true), event(true));
        let first = waits(gate, one, INFINITE, once);
        let second = waits(null_mut(), two, INFINITE, once);
        SetEvent(one);
        first.is_called();
        SetEvent(two);
        let meanwhile = came(second.came.load(SeqCst), within);
        say!("  the next one is called meanwhile: {}", yes(meanwhile));
        SetEvent(gate);
        if !meanwhile {
            second.is_called()
        }
        Sleep(A_WHILE);
        say!(
            "  calls: {} and {}",
            first.calls.load(SeqCst),
            second.calls.load(SeqCst)
        );
        for its in [first, second] {
            takes_back(its);
        }
    }
    let once = WT_EXECUTEINWAITTHREAD | WT_EXECUTEONLYONCE;
    say!("a child, as libuv waits for it:");
    let child = one_that_waits(shared);
    let its = waits(null_mut(), child, INFINITE, once);
    Sleep(A_WHILE);
    say!("  calls before: {}", its.calls.load(SeqCst));
    SetEvent(shared.stop);
    its.is_called();
    say!("  its code then: {:#x}", code(child));
    Sleep(A_WHILE);
    tell_calls(its);
    say!("  taken back: {}", takes_back(its));
    ResetEvent(shared.stop);
    CloseHandle(child);

    say!("70 at once, and all are set from the last to the first:");
    let mut all = [(null_mut(), None::<&Call>); 70];
    for its in &mut all {
        let set = event(true);
        *its = (set, Some(waits(null_mut(), set, INFINITE, once)))
    }
    for (set, _) in all.iter().rev() {
        SetEvent(*set);
    }
    for its in all.iter().filter_map(|its| its.1) {
        its.is_called()
    }
    Sleep(A_WHILE);
    let calls = || all.iter().filter_map(|its| its.1);
    say!(
        "  called once {}, taken back {}",
        calls().filter(|its| its.calls.load(SeqCst) == 1).count(),
        calls().filter(|its| takes_back(its).yes).count()
    );

    say!("a program has a wait that never comes, and ends:");
    let one = runs(&starts(shared, Task::Registers, 0, NOTHING), shared.here);
    if !came(one, TOO_LONG) {
        not_asked("a program doesn't end")
    }
    say!("  its code: {:#x}", code(one));
    CloseHandle(one);
}

/// Opens the gate after a while, so that who waits for a function has begun to do so.
unsafe extern "system" fn opens(gate: *mut c_void) -> u32 {
    Sleep(A_WHILE);
    SetEvent(gate);
    0
}

/// How a wait is taken back.
#[derive(Clone, Copy, PartialEq)]
enum Back {
    Plain,
    WithNothing,
    WithAnEvent,
    AndWaits,
}
const BACK: [(&str, Back); 4] = [
    ("UnregisterWait", Back::Plain),
    ("UnregisterWaitEx with nothing", Back::WithNothing),
    ("UnregisterWaitEx with an event", Back::WithAnEvent),
    ("UnregisterWaitEx that waits", Back::AndWaits),
];
unsafe fn takes(its: &Call, how: Back, done: HANDLE) -> Said {
    match how {
        Back::Plain => takes_back(its),
        Back::WithNothing => takes_back_with(its, null_mut()),
        Back::WithAnEvent => takes_back_with(its, done),
        Back::AndWaits => takes_back_with(its, INVALID_HANDLE_VALUE),
    }
}
#[inline(never)]
unsafe fn taken_back() {
    for (way, flags, _) in WAYS {
        let once = flags | WT_EXECUTEONLYONCE;
        for (name, how) in BACK {
            say!("{}, {}:", name, way);
            let (set, done) = (event(true), event(true));
            let its = waits(null_mut(), set, INFINITE, once);
            say!("  before the event: {}", takes(its, how, done));
            if how == Back::WithAnEvent {
                say!("  that event is set: {}", yes(came(done, TOO_LONG)))
            }
            SetEvent(set);
            Sleep(A_WHILE);
            say!("  calls after it is set: {}", its.calls.load(SeqCst));

            let (set, done) = (event(true), event(true));
            let its = waits(null_mut(), set, INFINITE, once);
            SetEvent(set);
            its.is_called();
            Sleep(A_WHILE);
            say!("  after the function: {}", takes(its, how, done));
            if how == Back::WithAnEvent {
                say!("  that event is set: {}", yes(came(done, TOO_LONG)))
            }

            let (set, done, gate) = (event(true), event(true), event(true));
            let its = waits(gate, set, INFINITE, once);
            SetEvent(set);
            its.is_called();
            if how == Back::AndWaits {
                let thread = CreateThread(null(), 0, Some(opens), gate, 0, null_mut());
                if thread.is_null() {
                    not_asked("a second thread")
                }
                CloseHandle(thread);
            }
            let said = takes(its, how, done);
            let over = its.over.load(SeqCst);
            say!(
                "  during the function: {}; it is over then: {}",
                said,
                yes(over == 1)
            );
            if how == Back::WithAnEvent {
                say!("  that event is set: {}", yes(came(done, A_WHILE)));
                SetEvent(gate);
                say!("  and after the function: {}", yes(came(done, TOO_LONG)))
            }
            SetEvent(gate);
            if !came(its.ended.load(SeqCst), TOO_LONG) {
                not_asked("a function doesn't end")
            }
            Sleep(A_WHILE);
            say!("  the function ended {} times", its.over.load(SeqCst));
        }
        say!("UnregisterWait by the function itself, {}:", way);
        let set = event(true);
        let its = call(null_mut());
        its.own.store(1, SeqCst);
        if !registers(its, set, INFINITE, once).yes {
            not_asked("a wait can't be registered")
        }
        SetEvent(set);
        its.is_called();
        match its.own.load(SeqCst) {
            2 => say!("  yes"),
            error => say!("  no, error {}", error.wrapping_sub(100)),
        }
    }
}
// What a program shouldn't say: a handle of something else, and none at all.

/// Each question is one for a program of its own, because a call may end the program that makes it: `SetInformationJobObject` with a null record does. Then the
/// code is the answer. Those with a wrong handle come first, and those with nothing last.
const DARES: [&str; 13] = [
    "SetInformationJobObject for an event",
    "AssignProcessToJobObject with an event for the job",
    "AssignProcessToJobObject with an event for the program",
    "RegisterWaitForSingleObject for a handle without the right to wait",
    "RegisterWaitForSingleObject for a number that is no handle",
    "SetInformationJobObject for no job",
    "AssignProcessToJobObject without a job",
    "AssignProcessToJobObject without a program",
    "RegisterWaitForSingleObject for nothing",
    "UnregisterWait of nothing",
    "UnregisterWaitEx of nothing",
    "K32GetModuleBaseNameW for itself, no room",
    "K32GetModuleBaseNameW for nobody",
];
/// The new program asks one of them, and writes the answer to the first one.
unsafe fn dares(shared: &Shared, which: usize) -> u32 {
    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    let me = GetCurrentProcess();
    let class = JobObjectExtendedLimitInformation;
    let once = WT_EXECUTEINWAITTHREAD | WT_EXECUTEONLYONCE;
    // Far above every handle that this program has ever had.
    let nobodys = 0x7fff_fff0usize as HANDLE;
    let said = match which {
        0 => sets(event(true), class, 0, LIMITS),
        1 => joins(event(true), me),
        2 => joins(job(0), event(true)),
        3 => {
            let mut blind = null_mut();
            // Only the right to end it, none to wait.
            if DuplicateHandle(me, me, me, &mut blind, PROCESS_TERMINATE, 0, 0) == 0 {
                return 9;
            }
            registers(call(null_mut()), blind, INFINITE, once)
        }
        4 => registers(call(null_mut()), nobodys, INFINITE, once),
        5 => sets(null_mut(), class, 0, LIMITS),
        6 => joins(null_mut(), me),
        7 => joins(job(0), null_mut()),
        8 => registers(call(null_mut()), null_mut(), INFINITE, once),
        9 => asks!(UnregisterWait(null_mut())),
        10 => asks!(UnregisterWaitEx(null_mut(), INVALID_HANDLE_VALUE)),
        11 => asks!(name_of(me, 0, &mut line)),
        _ => asks!(name_of(null_mut(), 260, &mut line)),
    };
    if line.len == 0 {
        let _ = write!(line, "{}", said);
    }
    let mut written = 0;
    WriteFile(
        shared.to_first,
        line.bytes.as_ptr(),
        line.len as u32,
        &mut written,
        null_mut(),
    );
    TOLD
}
#[inline(never)]
unsafe fn what_may_end_it(shared: &Shared, from: HANDLE) {
    say!("each of these is asked by a program of its own:");
    for (which, what) in DARES.iter().enumerate() {
        let one = starts(shared, Task::Dares, which, NOTHING);
        ResumeThread(one.hThread);
        CloseHandle(one.hThread);
        if !came(one.hProcess, TOO_LONG) {
            not_asked("a program doesn't end")
        }
        match code(one.hProcess) {
            // It has written before it ended, so nobody waits here.
            TOLD => {
                let (mut text, mut read) = ([0u8; 256], 0);
                ReadFile(from, text.as_mut_ptr(), 256, &mut read, null_mut());
                let text = &text[..(read as usize).min(256)];
                // SAFETY: it's a line that another one like this has written.
                say!("  {}: {}", what, core::str::from_utf8_unchecked(text))
            }
            other => say!("  {}: it ends the program with {:#x}", what, other),
        }
        CloseHandle(one.hProcess);
    }
}

#[inline(never)]
unsafe fn names() {
    let variable: [u16; 40] = wide(b"NoDefaultCurrentDirectoryInExePath");
    let (word, empty): ([u16; 4], [u16; 4]) = (wide(b"1"), [0; 4]);
    for (question, value) in [
        ("the variable isn't there:", null()),
        ("it is 1:", word.as_ptr()),
        ("it is empty:", empty.as_ptr()),
    ] {
        SetEnvironmentVariableW(variable.as_ptr(), value);
        say!("NeedCurrentDirectoryForExePathW, {}", question);
        for name in ["", "a", "a.exe", "a\\b", "a/b", "\\", "C:a"] {
            let its: [u16; 8] = wide(name.as_bytes());
            say!(
                "  '{}': {}",
                name,
                yes(NeedCurrentDirectoryForExePathW(its.as_ptr()) != 0)
            )
        }
    }
}

/// Whether the last part of this program's path is that name.
unsafe fn my_file_is(name: &[u16]) -> bool {
    let mut path = [0u16; 320];
    let len = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319) as usize;
    let path = &path[..len.min(319)];
    let start = path
        .iter()
        .rposition(|its| *its == b'\\' as u16)
        .map_or(0, |at| at + 1);
    // `==` for two slices would need a function of C's.
    path[start..].iter().eq(name)
}
/// Asks for a program's name, and says all that it hears.
unsafe fn name_of(process: HANDLE, room: u32, to: &mut Line) -> u32 {
    let mut name = [0x7eu16; 520];
    SetLastError(BEFORE);
    let len = K32GetModuleBaseNameW(process, null_mut(), name.as_mut_ptr(), room);
    let error = GetLastError();
    let _ = write!(
        to,
        "{} letters, error {}, the file's name {}, a 0 behind it {}",
        len,
        error,
        yes(my_file_is(&name[..(len as usize).min(519)])),
        yes(name[(len as usize).min(519)] == 0)
    );
    len
}
#[inline(never)]
unsafe fn files(shared: &Shared) {
    say!("the name of a program's file, from its handle:");
    let one = one_that_waits(shared);
    let mut few = null_mut();
    let me = GetCurrentProcess();
    if DuplicateHandle(me, one, me, &mut few, PROCESS_TERMINATE, 0, 0) == 0 {
        not_asked("a handle with few rights")
    }
    for (who, process, room) in [
        ("itself", me, 260),
        ("a child", one, 260),
        // As libuv says it: bytes, where letters are meant.
        ("a child, and the room is said twice as large", one, 520),
        ("a child, room for 4 letters", one, 4),
        ("a child, only the right to end it", few, 260),
    ] {
        let mut line = Line {
            bytes: [0; 256],
            len: 0,
        };
        name_of(process, room, &mut line);
        // SAFETY: `name_of` has written it.
        let its = core::str::from_utf8_unchecked(&line.bytes[..line.len]);
        say!("  {}: {}", who, its)
    }
    CloseHandle(few);
    ends(shared, one);
}

/// What is behind the program's name.
enum Behind {
    Nothing,
    Letter(u8),
    Numbers([usize; NUMBERS]),
}
unsafe fn behind() -> Behind {
    let mut at = GetCommandLineW();
    // The name may be in quotation marks, with blanks inside.
    let mut quoted = false;
    while *at != 0 && (quoted || *at != b' ' as u16) {
        quoted ^= *at == b'"' as u16;
        at = at.add(1)
    }
    while *at == b' ' as u16 {
        at = at.add(1)
    }
    let first = *at as u8;
    if first == 0 {
        return Behind::Nothing;
    }
    if !first.is_ascii_digit() {
        return Behind::Letter(first);
    }
    let mut all = [0; NUMBERS];
    for its in &mut all {
        while let Some(digit) = (*at).checked_sub(b'0' as u16).filter(|its| *its < 10) {
            *its = *its * 10 + usize::from(digit);
            at = at.add(1)
        }
        if *at == b' ' as u16 {
            at = at.add(1)
        }
    }
    Behind::Numbers(all)
}

unsafe fn prepares() -> (Shared, HANDLE) {
    let (mut from, mut to_first) = (null_mut(), null_mut());
    if CreatePipe(&mut from, &mut to_first, null(), 0) == 0 {
        not_asked("there is no pipe")
    }
    let its = Shared {
        here: event(false),
        stop: event(true),
        told: event(false),
        go: event(true),
        to_first,
    };
    for handle in [its.here, its.stop, its.told, its.go, its.to_first] {
        if SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
            not_asked("a handle can't go along")
        }
    }
    (its, from)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let part = match behind() {
            Behind::Numbers(all) => ExitProcess(works(all)),
            Behind::Letter(its) => Some(its),
            Behind::Nothing => None,
        };
        let (shared, from) = prepares();
        let asked = |its: u8| part.is_none() || part == Some(its);
        if asked(b'j') {
            say!(
                "this program is in somebody's job at its start: {}",
                is_in(GetCurrentProcess(), null_mut())
            );
            jobs_themselves();
            who_joins(&shared);
            last_handle(&shared);
            children_of_members(&shared, from);
            the_maker_ends(&shared)
        }
        if asked(b'n') {
            names();
            files(&shared)
        }
        if asked(b'w') {
            calls_come(&shared);
            taken_back()
        }
        if asked(b'x') {
            what_may_end_it(&shared, from)
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

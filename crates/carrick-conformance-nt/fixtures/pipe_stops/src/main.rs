//! Clean-room x86_64 Windows console fixture asking what a read or a write of an anonymous pipe says if its thread is suspended, and meanwhile somebody
//! cancels it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: programs written in Go. Go's runtime suspends its own threads (`preemptM` in `runtime/os_windows.go`), and its `Close` cancels a read or a write that
//! waits (`internal/poll/fd_windows.go`), both in Go 1.27.5, BSD licence. `pipe_edges.exe readers` asks about bytes that come meanwhile, and `pipe_cancels.exe` about a
//! cancel without anybody suspended.
//!
//! A first version said that `CancelIoEx` doesn't come back while the reader is suspended, and ended there. So here each step has a thread of its own, and the
//! others go on. Each question decides something of ours:
//!
//! - Does a cancel end this read alone, or the next one too?
//! - Whose are the bytes that come after the cancel, and what does the read say if the last writer goes then?
//! - Does a cancel wait too if the bytes or the end have come before it?
//! - When do the bytes of a cancelled write leave the pipe: at the cancel, or once its thread goes on?
//!
//! **Nothing here is guessed from time.** A thread says that it's about to call. After that it sleeps in the call as soon as Windows says that it waits, and for a read
//! or a write that it waits for a device ("NtQuerySystemInformation function"; the numbers have names in .NET's `ThreadState` and `ThreadWaitReason`). It has to be so in three
//! looks, one after the other. If a call neither ends nor waits within ten seconds, the program says so with these two numbers, and ends with 9.
//!
//! **Windows doesn't say of a thread that it's suspended if it already sleeps in a read.** A second version waited for that, and in 20 of 20 runs the thread still waited
//! for its device. So here a thread counts as suspended if `SuspendThread` has said that nobody had suspended it before, and it sleeps in its call after that. "SuspendThread
//! function": from then on it runs nothing of the program's until `ResumeThread`.
#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcessId, ResumeThread, Sleep, SuspendThread,
    WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::{
    SYSTEM_PROCESS_INFORMATION, SYSTEM_THREAD_INFORMATION,
};
use windows_sys::Win32::System::IO::CancelIoEx;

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
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long anything may take, in milliseconds. Whoever needs more has a fault, and the program ends.
const TOO_LONG: u32 = 10_000;
const TOOK_TOO_LONG: u32 = 9;

/// How a thread is, as Windows says it: its state, and what it waits for.
type Is = (u32, u32);
/// `ThreadState.Wait`.
const WAITS: u32 = 5;
/// `ThreadWaitReason.Executive`: a read or write waits for its device like this.
const FOR_A_DEVICE: u32 = 0;
/// `FreePage`, `PageIn`, `SystemAllocation`, `VirtualMemory` and `PageOut`: it waits for memory, and may be anywhere.
const FOR_MEMORY: [u32; 5] = [1, 2, 3, 11, 12];
/// Room for what Windows says of all programs.
static mut ALL: [u64; 1 << 19] = [0; 1 << 19];
/// How that thread of this program is.
unsafe fn how_is(thread: u32) -> Is {
    let all = addr_of_mut!(ALL).cast::<u8>();
    let mut len = 0;
    let status = NtQuerySystemInformation(SystemProcessInformation, all.cast(), 1 << 22, &mut len);
    if status != 0 {
        say!("nobody says how the threads are: {:#x}", status as u32);
        ExitProcess(TOOK_TOO_LONG)
    }
    let mut at = all;
    loop {
        let its = &*(at as *const SYSTEM_PROCESS_INFORMATION);
        if its.UniqueProcessId as usize as u32 == GetCurrentProcessId() {
            let threads = at.add(size_of::<SYSTEM_PROCESS_INFORMATION>());
            let threads = threads as *const SYSTEM_THREAD_INFORMATION;
            for nth in 0..its.NumberOfThreads as usize {
                let one = &*threads.add(nth);
                if one.ClientId.UniqueThread as usize as u32 == thread {
                    return (one.ThreadState, one.WaitReason);
                }
            }
            return (BEFORE, BEFORE);
        }
        if its.NextEntryOffset == 0 {
            return (BEFORE, BEFORE);
        }
        at = at.add(its.NextEntryOffset as usize)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    /// Eight bytes at most.
    Reads,
    /// So many bytes.
    Writes(u32),
    /// `CancelIoEx` with the handle alone.
    Cancels,
    Closes,
}
/// One call, and what it said.
struct Call {
    of: HANDLE,
    what: What,
    /// 1 from just before the call, and 2 once it's back.
    is: AtomicU32,
    done: AtomicU32,
    error: AtomicU32,
    count: AtomicU32,
}
const BEGUN: u32 = 1;
const OVER: u32 = 2;
static BYTES: [u8; 1000] = [b'w'; 1000];
impl Call {
    const fn new(of: HANDLE, what: What) -> Call {
        Call {
            of,
            what,
            is: AtomicU32::new(0),
            done: AtomicU32::new(BEFORE),
            error: AtomicU32::new(BEFORE),
            count: AtomicU32::new(BEFORE),
        }
    }
    unsafe fn runs(&self) {
        let (mut to, mut count) = ([0u8; 8], BEFORE);
        SetLastError(BEFORE);
        self.is.store(BEGUN, SeqCst);
        let done = match self.what {
            What::Reads => ReadFile(self.of, to.as_mut_ptr(), 8, &mut count, null_mut()),
            What::Writes(len) => WriteFile(self.of, BYTES.as_ptr(), len, &mut count, null_mut()),
            What::Cancels => CancelIoEx(self.of, null()),
            What::Closes => CloseHandle(self.of),
        };
        self.error.store(GetLastError(), SeqCst);
        self.count.store(count, SeqCst);
        self.done.store(done as u32, SeqCst);
        self.is.store(OVER, SeqCst)
    }
    /// Once it's over, or its thread sleeps in it.
    unsafe fn says(&self, thread: u32, text: &str) {
        let (mut looks, mut waits) = (0, 0);
        let mut last = (BEFORE, BEFORE);
        while self.is.load(SeqCst) != OVER {
            if self.is.load(SeqCst) == BEGUN {
                last = how_is(thread);
                let is_a_wait = match self.what {
                    What::Reads | What::Writes(_) => last == (WAITS, FOR_A_DEVICE),
                    What::Cancels | What::Closes => {
                        last.0 == WAITS && !FOR_MEMORY.contains(&last.1)
                    }
                };
                looks = if is_a_wait { looks + 1 } else { 0 };
                // It may have come to its end between the first and the last look.
                if looks == 3 && self.is.load(SeqCst) == BEGUN {
                    return say!("  {}: it waits", text);
                }
            }
            if waits >= TOO_LONG {
                say!("  {}: it doesn't end, and is {:?}", text, last);
                ExitProcess(TOOK_TOO_LONG)
            }
            Sleep(10);
            waits += 10
        }
        let [done, error, count] =
            [&self.done, &self.error, &self.count].map(|its| its.load(SeqCst));
        match self.what {
            What::Reads | What::Writes(_) => {
                say!("  {}: {} error {} count {}", text, done, error, count)
            }
            What::Cancels | What::Closes => say!("  {}: {} error {}", text, done, error),
        }
    }
}
/// A thread that makes one call or two.
struct Caller {
    handle: HANDLE,
    number: u32,
}
unsafe extern "system" fn calls(all: *mut c_void) -> u32 {
    for call in &*(all as *const [Call; 2]) {
        call.runs()
    }
    0
}
unsafe extern "system" fn calls_once(one: *mut c_void) -> u32 {
    (*(one as *const Call)).runs();
    0
}
impl Caller {
    /// Whatever it's given stays until its end.
    unsafe fn new(
        does: unsafe extern "system" fn(*mut c_void) -> u32,
        with: *const c_void,
    ) -> Caller {
        let mut number = 0;
        let handle = CreateThread(null(), 0, Some(does), with, 0, &mut number);
        Caller { handle, number }
    }
    /// It's suspended while it sleeps in this call.
    unsafe fn is_suspended_in(&self, call: &Call) {
        let before = SuspendThread(self.handle);
        let is = how_is(self.number);
        if before != 0 || is.0 != WAITS || call.is.load(SeqCst) != BEGUN {
            say!("  it was suspended {} times before, and is {:?}", before, is);
            ExitProcess(TOOK_TOO_LONG)
        }
    }
    unsafe fn ends(self) {
        if WaitForSingleObject(self.handle, TOO_LONG) != 0 {
            say!("  a thread doesn't end");
            ExitProcess(TOOK_TOO_LONG)
        }
        CloseHandle(self.handle);
    }
}

/// What happens while the thread is suspended.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Cancel,
    /// Five bytes.
    Bytes,
    /// The only writing end is closed.
    TheEnd,
}
use Step::*;
unsafe fn pipe() -> [HANDLE; 2] {
    let (mut reads, mut writes) = (null_mut(), null_mut());
    if CreatePipe(&mut reads, &mut writes, null(), 100) == 0 {
        say!("no pipe: error {}", GetLastError());
        ExitProcess(1)
    }
    [reads, writes]
}
unsafe fn a_reader(question: &str, steps: [Step; 2], count: usize) {
    say!("{}", question);
    let [from, to] = pipe();
    let reads = [const { What::Reads }; 2].map(|what| Call::new(from, what));
    let reader = Caller::new(calls, (&raw const reads).cast());
    reads[0].says(reader.number, "the read");
    reader.is_suspended_in(&reads[0]);
    let jobs = steps.map(|step| match step {
        Cancel => Call::new(from, What::Cancels),
        Bytes => Call::new(to, What::Writes(5)),
        TheEnd => Call::new(to, What::Closes),
    });
    let text = steps.map(|step| match step {
        Cancel => "the cancel",
        Bytes => "5 bytes are written",
        TheEnd => "the writing end is closed",
    });
    let mut callers = [const { None }; 2];
    for nth in 0..count {
        let caller = Caller::new(calls_once, (&raw const jobs[nth]).cast());
        jobs[nth].says(caller.number, text[nth]);
        callers[nth] = Some(caller)
    }
    let mut waited = [false; 2];
    for nth in 0..count {
        waited[nth] = jobs[nth].is.load(SeqCst) != OVER
    }
    ResumeThread(reader.handle);
    say!("  the reader goes on");
    reads[0].says(reader.number, "the read");
    for nth in 0..count {
        if let Some(caller) = callers[nth].take() {
            if waited[nth] {
                jobs[nth].says(caller.number, text[nth])
            }
            caller.ends()
        }
    }
    reads[1].says(reader.number, "the next read");
    if !steps[..count].contains(&TheEnd) {
        // This ends whoever still waits.
        CloseHandle(to);
    }
    reader.ends();
    CloseHandle(from);
}
/// It says how many bytes are in the pipe. Nobody reads there, so nobody has to wait for that.
unsafe fn are_there(from: HANDLE) {
    let mut count = BEFORE;
    let done = PeekNamedPipe(from, null_mut(), 0, null_mut(), &mut count, null_mut());
    say!("  so many can be read: {} count {}", done, count)
}
unsafe fn a_writer() {
    say!("a write of 1,000 bytes with room for 100, and it's cancelled");
    let [from, to] = pipe();
    let writes = [1000, 1].map(|len| Call::new(to, What::Writes(len)));
    let writer = Caller::new(calls, (&raw const writes).cast());
    writes[0].says(writer.number, "the write");
    are_there(from);
    writer.is_suspended_in(&writes[0]);
    let cancel = Call::new(to, What::Cancels);
    let caller = Caller::new(calls_once, (&raw const cancel).cast());
    cancel.says(caller.number, "the cancel");
    are_there(from);
    let waited = cancel.is.load(SeqCst) != OVER;
    ResumeThread(writer.handle);
    say!("  the writer goes on");
    writes[0].says(writer.number, "the write");
    if waited {
        cancel.says(caller.number, "the cancel")
    }
    caller.ends();
    writes[1].says(writer.number, "it writes one more");
    writer.ends();
    are_there(from);
    CloseHandle(to);
    CloseHandle(from);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        a_reader("a read is cancelled", [Cancel; 2], 1);
        a_reader("it's cancelled, and then bytes come", [Cancel, Bytes], 2);
        a_reader("bytes come, and then it's cancelled", [Bytes, Cancel], 2);
        a_reader(
            "it's cancelled, and then the last writer goes",
            [Cancel, TheEnd],
            2,
        );
        a_reader(
            "the last writer goes, and then it's cancelled",
            [TheEnd, Cancel],
            2,
        );
        a_writer();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

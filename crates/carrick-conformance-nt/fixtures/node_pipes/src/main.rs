//! Clean-room x86_64 Windows console fixture asking the rest of what libuv needs for a child's pipes: functions that run in a thread of the pool, a read of 0
//! bytes that is cancelled, a flush, and what an end of a pipe says of itself.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1 (`deps/uv/src/win/pipe.c`, MIT licence): a child's side of a pipe has no `OVERLAPPED`. So libuv reads, writes and flushes there
//! in `QueueUserWorkItem`, always with `WT_EXECUTELONGFUNCTION`. It waits for bytes with a read of 0 bytes, and stops that with `CancelSynchronousIo`. It asks
//! `GetNamedPipeHandleStateA` only for the state. `uv_pipe_open` asks for the rights of whatever pipe it was given, and the end of a stream for the local
//! information.
//!
//! `named_pipes` has the W form, `pipe_edges cancelled` has reads and writes of some bytes, and `pipe_operations` has a flush at a server's side.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Whether something still waits is looked at after half
//! a second. What is likely to happen is waited for up to a minute, so a slow machine doesn't change an answer. It never prints a name, a path or a number of a
//! program or a thread. It writes no file, and starts only itself.
//!
//! With a letter behind its name it asks only one part: `q`, `c`, `f`, `s`, `b` or `x`. **`l` is never among the others:** it asks for 600 items at once, to see
//! the limit, and nobody knows whether Windows says the same twice.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Wdk::Storage::FileSystem::{
    FileAccessInformation, FileNameInformation, FilePipeLocalInformation, NtQueryInformationFile,
    FILE_PIPE_LOCAL_INFORMATION,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, GENERIC_READ,
    GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE,
    FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
    PIPE_ACCESS_OUTBOUND,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::{
    CreateNamedPipeW, CreatePipe, GetNamedPipeHandleStateA, GetNamedPipeHandleStateW,
    PeekNamedPipe, SetNamedPipeHandleState, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, ExitThread, GetCurrentProcess, GetCurrentProcessId,
    GetCurrentThread, GetCurrentThreadId, GetExitCodeProcess, QueueUserWorkItem, SetEvent, Sleep,
    TerminateProcess, WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW, WT_EXECUTEDEFAULT,
    WT_EXECUTELONGFUNCTION,
};
use windows_sys::Win32::System::IO::{CancelSynchronousIo, IO_STATUS_BLOCK};

/// One line of text, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Line {
    const EMPTY: Line = Line {
        bytes: [0; 256],
        len: 0,
    };
    fn wide(&self) -> [u16; 257] {
        let mut its = [0; 257];
        for (to, from) in its.iter_mut().zip(&self.bytes[..self.len]) {
            *to = u16::from(*from)
        }
        its
    }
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
        let mut line = Line::EMPTY;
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
const TOO_LONG: u32 = 60_000;
/// What a program ends with that ends as it should.
const TOLD: u32 = 5;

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
#[derive(Clone, Copy)]
struct Said {
    yes: bool,
    error: u32,
}
impl core::fmt::Display for Said {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Said { yes: true, .. } => to.write_str("yes"),
            // A status.
            Said { error, .. } if *error > 0xffff => write!(to, "no, {error:#x}"),
            Said { error, .. } => write!(to, "no, error {error}"),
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
/// It stays set.
unsafe fn event() -> HANDLE {
    let its = CreateEventW(null(), 1, 0, null());
    if its.is_null() {
        not_asked("there is no event")
    }
    its
}

// Functions for the pool.

#[derive(Clone, Copy, PartialEq)]
enum Does {
    Nothing,
    /// `ReadFile` of 0 bytes.
    ReadsNone,
    Flushes,
    Peeks,
    AsksLocal,
    AsksState,
    /// It queues the next one, and waits for its end.
    QueuesTheNext,
    EndsItsThread,
    Breaks,
    /// After a while.
    EndsTheProgram,
}
/// One item. Each question takes a new one, so a late one never counts for another question.
struct Item {
    does: AtomicU32,
    handle: AtomicPtr<c_void>,
    /// It waits for this before its call. It may be null.
    before: AtomicPtr<c_void>,
    /// And for this behind it.
    after: AtomicPtr<c_void>,
    /// Set as it begins.
    begun: AtomicPtr<c_void>,
    /// Set as its call is over.
    over: AtomicPtr<c_void>,
    /// A handle of its thread, as libuv makes one.
    thread: AtomicPtr<c_void>,
    number: AtomicU32,
    runs: AtomicU32,
    yes: AtomicU32,
    error: AtomicU32,
    count: AtomicU32,
}
impl Item {
    const fn new() -> Self {
        Self {
            does: AtomicU32::new(0),
            handle: AtomicPtr::new(null_mut()),
            before: AtomicPtr::new(null_mut()),
            after: AtomicPtr::new(null_mut()),
            begun: AtomicPtr::new(null_mut()),
            over: AtomicPtr::new(null_mut()),
            thread: AtomicPtr::new(null_mut()),
            number: AtomicU32::new(0),
            runs: AtomicU32::new(0),
            yes: AtomicU32::new(0),
            error: AtomicU32::new(0),
            count: AtomicU32::new(0),
        }
    }
    unsafe fn has_begun(&self) {
        if !came(self.begun.load(SeqCst), TOO_LONG) {
            not_asked("nobody runs an item")
        }
    }
    unsafe fn is_over(&self, within: u32) -> bool {
        came(self.over.load(SeqCst), within)
    }
    /// What its call has said, if it's over after a while.
    unsafe fn tells(&self, question: &str) {
        if !self.is_over(A_WHILE) {
            say!("{}: it still waits", question);
            return;
        }
        let said = Said {
            yes: self.yes.load(SeqCst) != 0,
            error: self.error.load(SeqCst),
        };
        match self.count.load(SeqCst) {
            BEFORE => say!("{}: {}", question, said),
            count => say!("{}: {}, count {}", question, said, count),
        }
    }
    /// The same of something that has to be over now.
    unsafe fn tells_its_end(&self, question: &str) {
        self.is_over(TOO_LONG);
        self.tells(question)
    }
}
const ALL: usize = 1_000;
static ITEMS: [Item; ALL] = [const { Item::new() }; ALL];
static NEXT: AtomicUsize = AtomicUsize::new(0);
unsafe fn item(does: Does, handle: HANDLE) -> &'static Item {
    let its = ITEMS
        .get(NEXT.fetch_add(1, SeqCst))
        .unwrap_or_else(|| not_asked("too many items"));
    its.does.store(does as u32, SeqCst);
    its.handle.store(handle, SeqCst);
    its.begun.store(event(), SeqCst);
    its.over.store(event(), SeqCst);
    its
}
unsafe fn queues(its: &'static Item, flags: u32) -> Said {
    asks!(QueueUserWorkItem(
        Some(runs),
        (its as *const Item).cast(),
        flags
    ))
}
/// One that has to run for a question, as libuv queues it.
unsafe fn begins(its: &'static Item) -> &'static Item {
    if !queues(its, WT_EXECUTELONGFUNCTION).yes {
        not_asked("an item can't be queued")
    }
    its.has_begun();
    its
}
unsafe fn waits_for(what: &AtomicPtr<c_void>) {
    let its = what.load(SeqCst);
    if !its.is_null() {
        WaitForSingleObject(its, TOO_LONG);
    }
}
unsafe extern "system" fn runs(its: *mut c_void) -> u32 {
    let its = &*its.cast::<Item>();
    let is = |what: Does| its.does.load(SeqCst) == what as u32;
    let handle = its.handle.load(SeqCst);
    let (me, mut thread) = (GetCurrentProcess(), null_mut());
    DuplicateHandle(
        me,
        GetCurrentThread(),
        me,
        &mut thread,
        0,
        0,
        DUPLICATE_SAME_ACCESS,
    );
    its.thread.store(thread, SeqCst);
    its.number.store(GetCurrentThreadId(), SeqCst);
    its.runs.fetch_add(1, SeqCst);
    SetEvent(its.begun.load(SeqCst));
    waits_for(&its.before);
    let mut count = BEFORE;
    let said = if is(Does::ReadsNone) {
        let mut nothing = 0u8;
        asks!(ReadFile(handle, &mut nothing, 0, &mut count, null_mut()))
    } else if is(Does::Flushes) {
        asks!(FlushFileBuffers(handle))
    } else if is(Does::Peeks) {
        asks!(PeekNamedPipe(
            handle,
            null_mut(),
            0,
            null_mut(),
            &mut count,
            null_mut()
        ))
    } else if is(Does::AsksLocal) {
        let (status, _) = local(handle);
        Said {
            yes: status == 0,
            error: status as u32,
        }
    } else if is(Does::AsksState) {
        asks!(GetNamedPipeHandleStateA(
            handle,
            &mut count,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0
        ))
    } else if is(Does::QueuesTheNext) {
        let next = &*handle.cast::<Item>();
        let said = queues(next, WT_EXECUTELONGFUNCTION);
        next.is_over(TOO_LONG);
        count = next.runs.load(SeqCst);
        said
    } else if is(Does::EndsItsThread) {
        SetEvent(its.over.load(SeqCst));
        ExitThread(3)
    } else if is(Does::Breaks) {
        // The first 64 KiB of a program are never there.
        asks!((4096 as *const u8).read_volatile())
    } else if is(Does::EndsTheProgram) {
        Sleep(A_WHILE);
        ExitProcess(TOLD)
    } else {
        asks!(1)
    };
    its.yes.store(said.yes.into(), SeqCst);
    its.error.store(said.error, SeqCst);
    its.count.store(count, SeqCst);
    SetEvent(its.over.load(SeqCst));
    waits_for(&its.after);
    // Nobody uses it, says the page.
    7
}

static COUNTED: AtomicU32 = AtomicU32::new(0);
const SHORT_ONES: u32 = 2_000;
unsafe extern "system" fn counts(all_have_run: *mut c_void) -> u32 {
    if COUNTED.fetch_add(1, SeqCst) + 1 == SHORT_ONES {
        SetEvent(all_have_run);
    }
    0
}
/// So many items that all wait for the same event, and how many of them have come so far that they do. An item is counted as soon as it runs.
unsafe fn beside_each_other(many: usize, flags: u32) {
    let gate = event();
    let first = NEXT.load(SeqCst);
    let mut queued = 0;
    for _ in 0..many {
        let its = item(Does::Nothing, null_mut());
        its.before.store(gate, SeqCst);
        let said = queues(its, flags);
        if !said.yes {
            say!("  the next one after {}: {}", queued, said);
            break;
        }
        queued += 1
    }
    let these = &ITEMS[first..first + queued];
    let run = || these.iter().filter(|its| its.runs.load(SeqCst) == 1).count();
    // As long as another one begins within ten seconds.
    let mut now = run();
    let mut quiet = 0;
    while now < queued && quiet < 20 {
        Sleep(A_WHILE);
        let next = run();
        quiet = if next == now { quiet + 1 } else { 0 };
        now = next
    }
    let its_own = |at: usize| {
        let number = |its: &Item| its.number.load(SeqCst);
        these[..at]
            .iter()
            .all(|other| number(other) != number(&these[at]))
    };
    let threads = (0..queued)
        .filter(|&at| these[at].runs.load(SeqCst) == 1 && its_own(at))
        .count();
    say!(
        "  queued {}, so many run at once {}, in so many threads {}",
        queued,
        now,
        threads
    );
    SetEvent(gate);
    let over = these.iter().filter(|its| its.is_over(TOO_LONG)).count();
    say!("  over {}, and each ran once {}", over, yes(run() == queued))
}
#[inline(never)]
unsafe fn items() {
    for (name, flags) in [
        ("no flag", WT_EXECUTEDEFAULT),
        ("for a long time", WT_EXECUTELONGFUNCTION),
    ] {
        let its = item(Does::Nothing, null_mut());
        say!("an item, {}: {}", name, queues(its, flags));
        its.has_begun();
        its.tells_its_end("  it");
        say!(
            "  in another thread: {}",
            yes(its.number.load(SeqCst) != GetCurrentThreadId())
        );
        say!("70 that wait, {}:", name);
        beside_each_other(70, flags)
    }
    let next = item(Does::Nothing, null_mut());
    let its = item(
        Does::QueuesTheNext,
        (next as *const Item).cast_mut().cast(),
    );
    begins(its).tells_its_end("an item queues another one, and waits for it");

    let all = event();
    let queued = (0..SHORT_ONES)
        .filter(|_| QueueUserWorkItem(Some(counts), all, WT_EXECUTELONGFUNCTION) != 0)
        .count();
    let have_run = came(all, TOO_LONG);
    say!(
        "short ones: queued {}, all have run {}, and so many did {}",
        queued,
        yes(have_run),
        COUNTED.load(SeqCst)
    )
}

// Pipes.

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// As libuv makes one for a child.
    Named,
    /// `CreatePipe`.
    Own,
}
const KINDS: [(&str, Kind); 2] = [("a child's side", Kind::Named), ("CreatePipe", Kind::Own)];
/// What the child does with its side.
#[derive(Clone, Copy, PartialEq)]
enum Child {
    Reads,
    Writes,
}
struct Pair {
    ours: HANDLE,
    /// Without an `OVERLAPPED`.
    childs: HANDLE,
}
unsafe fn a_name() -> [u16; 257] {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut name = Line::EMPTY;
    let _ = write!(
        name,
        r"\\.\pipe\carrick-node-{}-{}",
        GetCurrentProcessId(),
        COUNT.fetch_add(1, SeqCst)
    );
    name.wide()
}
/// Our side, to which nobody has come. It has no `OVERLAPPED` either: `pipe_operations` has asked about those, and it's the child's side that counts here.
unsafe fn server(name: &[u16; 257], child: Child) -> HANDLE {
    let way = match child {
        Child::Reads => PIPE_ACCESS_OUTBOUND,
        Child::Writes => PIPE_ACCESS_INBOUND,
    };
    let its = CreateNamedPipeW(
        name.as_ptr(),
        way | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
        1,
        65_536,
        65_536,
        0,
        null(),
    );
    if its == INVALID_HANDLE_VALUE {
        not_asked("there is no pipe")
    }
    its
}
unsafe fn pair(kind: Kind, child: Child) -> Pair {
    if kind == Kind::Own {
        let (mut reads, mut writes) = (null_mut(), null_mut());
        if CreatePipe(&mut reads, &mut writes, null(), 0) == 0 {
            not_asked("there is no pipe of CreatePipe")
        }
        let (childs, ours) = match child {
            Child::Reads => (reads, writes),
            Child::Writes => (writes, reads),
        };
        return Pair { ours, childs };
    }
    let name = a_name();
    let ours = server(&name, child);
    let rights = match child {
        Child::Reads => GENERIC_READ | FILE_WRITE_ATTRIBUTES,
        Child::Writes => GENERIC_WRITE | FILE_READ_ATTRIBUTES,
    };
    let childs = CreateFileW(
        name.as_ptr(),
        rights,
        0,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    if childs == INVALID_HANDLE_VALUE {
        not_asked("nobody can come to a pipe")
    }
    Pair { ours, childs }
}
impl Pair {
    unsafe fn closes(self) {
        CloseHandle(self.ours);
        CloseHandle(self.childs);
    }
}
unsafe fn puts(to: HANDLE, bytes: &[u8]) {
    let mut count = 0;
    let said = asks!(WriteFile(
        to,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut count,
        null_mut()
    ));
    say!("  {} come: {}, count {}", bytes.len(), said, count)
}
unsafe fn takes(from: HANDLE, len: u32) {
    let mut to = [0u8; 16];
    let mut count = 0;
    let said = asks!(ReadFile(from, to.as_mut_ptr(), len, &mut count, null_mut()));
    say!("  up to {} are read: {}, count {}", len, said, count)
}
unsafe fn cancels(question: &str, its: &Item) {
    say!(
        "{}: {}",
        question,
        asks!(CancelSynchronousIo(its.thread.load(SeqCst)))
    )
}
#[inline(never)]
unsafe fn cancelled() {
    for (name, kind) in KINDS {
        let its = pair(kind, Child::Reads);
        let read = begins(item(Does::ReadsNone, its.childs));
        say!("a read of 0 bytes, {}:", name);
        read.tells("  it");
        cancels("  it's cancelled", read);
        read.tells_its_end("  it");

        let gate = event();
        let read = item(Does::ReadsNone, its.childs);
        read.after.store(gate, SeqCst);
        begins(read).tells("  the next one");
        puts(its.ours, b"x");
        read.tells_its_end("  the next one");
        cancels("  it's cancelled when it's over", read);
        SetEvent(gate);
        let peek = begins(item(Does::Peeks, its.childs));
        peek.tells_its_end("  what is there");
        takes(its.childs, 16);

        // An item that waits for something else, and only then reads.
        let gate = event();
        let read = item(Does::ReadsNone, its.childs);
        read.before.store(gate, SeqCst);
        begins(read);
        cancels("  before a third one has begun", read);
        SetEvent(gate);
        read.tells("  the third one");
        CloseHandle(its.ours);
        read.tells_its_end("  the other side goes, and it");
        CloseHandle(its.childs);
    }
}
#[inline(never)]
unsafe fn flushed() {
    for (name, kind) in KINDS {
        for goes in [false, true] {
            let its = pair(kind, Child::Writes);
            say!("a flush, {}:", name);
            begins(item(Does::Flushes, its.childs)).tells_its_end("  nothing is there");
            puts(its.childs, b"hello");
            let flush = begins(item(Does::Flushes, its.childs));
            flush.tells("  it");
            takes(its.ours, 2);
            flush.tells("  it");
            if goes {
                CloseHandle(its.ours);
                flush.tells_its_end("  the other side goes, and it");
                CloseHandle(its.childs);
            } else {
                takes(its.ours, 16);
                flush.tells_its_end("  it");
                its.closes()
            }
        }
    }
}

unsafe fn local(handle: HANDLE) -> (i32, FILE_PIPE_LOCAL_INFORMATION) {
    let mut block: IO_STATUS_BLOCK = zeroed();
    let mut its: FILE_PIPE_LOCAL_INFORMATION = zeroed();
    let status = NtQueryInformationFile(
        handle,
        &mut block,
        (&raw mut its).cast(),
        size_of::<FILE_PIPE_LOCAL_INFORMATION>() as u32,
        FilePipeLocalInformation,
    );
    (status, its)
}
/// What libuv's two questions for the state and for the rights say, and the local information.
unsafe fn says(question: &str, handle: HANDLE) {
    let (mut mode, mut count) = (BEFORE, BEFORE);
    let none = null_mut;
    let only = asks!(GetNamedPipeHandleStateA(
        handle,
        &mut mode,
        none(),
        none(),
        null_mut(),
        null_mut(),
        0
    ));
    say!("  {}: the state: {}, mode {:#x}", question, only, mode);
    let (mut w_mode, mut w_count) = (BEFORE, BEFORE);
    let both = asks!(GetNamedPipeHandleStateA(
        handle,
        &mut mode,
        &mut count,
        none(),
        null_mut(),
        null_mut(),
        0
    ));
    let wide = asks!(GetNamedPipeHandleStateW(
        handle,
        &mut w_mode,
        &mut w_count,
        none(),
        null_mut(),
        null_mut(),
        0
    ));
    say!(
        "    with the count: {}, mode {:#x} count {}; W: {}, mode {:#x} count {}",
        both,
        mode,
        count,
        wide,
        w_mode,
        w_count
    );
    let nothing = asks!(GetNamedPipeHandleStateA(
        handle,
        none(),
        none(),
        none(),
        null_mut(),
        null_mut(),
        0
    ));
    let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
    let sets = asks!(SetNamedPipeHandleState(handle, &mode, null(), null()));
    say!("    with no place: {}; it's set: {}", nothing, sets);
    let mut block: IO_STATUS_BLOCK = zeroed();
    let mut rights = BEFORE;
    let status = NtQueryInformationFile(
        handle,
        &mut block,
        (&raw mut rights).cast(),
        4,
        FileAccessInformation,
    );
    let mut name = [0u32; 130];
    let named = NtQueryInformationFile(
        handle,
        &mut block,
        name.as_mut_ptr().cast(),
        size_of::<[u32; 130]>() as u32,
        FileNameInformation,
    );
    say!(
        "    rights: {:#x}, {:#x}; the name: {:#x}, it has letters: {}",
        status,
        rights,
        named,
        yes(name[0] != 0)
    );
    let (status, its) = local(handle);
    say!(
        "    local: {:#x}, type {} configuration {} most {} now {}",
        status,
        its.NamedPipeType,
        its.NamedPipeConfiguration,
        its.MaximumInstances,
        its.CurrentInstances
    );
    say!(
        "      in: room {} there {}, out: room {} left {}, state {} end {}",
        its.InboundQuota,
        its.ReadDataAvailable,
        its.OutboundQuota,
        its.WriteQuotaAvailable,
        its.NamedPipeState,
        its.NamedPipeEnd
    )
}
#[inline(never)]
unsafe fn states() {
    for child in [Child::Reads, Child::Writes] {
        let way = match child {
            Child::Reads => "the child reads",
            Child::Writes => "the child writes",
        };
        let alone = server(&a_name(), child);
        say!("{}, and nobody has come:", way);
        says("our side", alone);
        CloseHandle(alone);
        for (name, kind) in KINDS {
            let its = pair(kind, child);
            say!("{}, {}:", way, name);
            says("our side", its.ours);
            says("the child's", its.childs);
            if child == Child::Writes {
                puts(its.childs, b"hello");
                says("the child's", its.childs)
            }
            CloseHandle(its.ours);
            says("the child's, and ours has gone", its.childs);
            CloseHandle(its.childs);
        }
    }
}
/// A question about a side at which a read waits. Each has a pipe of its own, and ends in any case as something comes.
#[inline(never)]
unsafe fn beside_a_read() {
    for (name, kind) in KINDS {
        for (what, does) in [
            ("how much is there", Does::Peeks),
            ("the local information", Does::AsksLocal),
            ("the state", Does::AsksState),
        ] {
            let its = pair(kind, Child::Reads);
            let read = begins(item(Does::ReadsNone, its.childs));
            say!("beside a read of 0 bytes, {}, {}:", name, what);
            read.tells("  the read");
            let other = begins(item(does, its.childs));
            other.tells("  the question");
            puts(its.ours, b"x");
            read.tells_its_end("  the read");
            other.tells_its_end("  the question");
            its.closes()
        }
    }
}

// What may end a program. Each is asked by a program of its own.

const SAID_YES: u32 = 1;
const NEVER_RAN: u32 = 2;
/// Before the error.
const SAID_NO: u32 = 0x1_0000;
const DARES: [&str; 32] = [
    "the state of null",
    "the state of a closed handle",
    "the state of an event",
    "the state of -1",
    "null is cancelled",
    "a closed handle is cancelled",
    "an event is cancelled",
    "a thread cancels itself",
    "an item with the flags 0x1",
    "with 0x2",
    "with 0x4",
    "with 0x8",
    "with 0x20",
    "with 0x40",
    "with 0x80",
    "with 0x100",
    "with 0x200",
    "with 0x8000",
    "with 0x10000, which is a limit of 1",
    "with 0x10010",
    "with 0x2000010, which is a limit of 512",
    "an item that ends its thread, and then another one",
    "an item reads where nothing is",
    "the first thread ends itself, and an item ends the program",
    "an item ends the program, and the first thread waits",
    "the program ends, and an item waits for an event",
    "the program ends, and an item reads 0 bytes at a child's side",
    "the program ends, and an item reads 0 bytes at a pipe of CreatePipe",
    "the program ends, and an item flushes at a child's side",
    "the program ends, and 70 items wait",
    "an item without a function",
    "the same, with no flag",
];
const FLAGS: [u32; 13] = [
    0x1,
    0x2,
    0x4,
    0x8,
    0x20,
    0x40,
    0x80,
    0x100,
    0x200,
    0x8000,
    0x1_0000,
    0x1_0010,
    0x200_0010,
];
fn as_code(said: Said) -> u32 {
    if said.yes {
        SAID_YES
    } else {
        SAID_NO | said.error
    }
}
unsafe fn a_closed_one() -> HANDLE {
    let its = event();
    CloseHandle(its);
    its
}
unsafe fn runs_with(flags: u32) -> u32 {
    let its = item(Does::Nothing, null_mut());
    let said = queues(its, flags);
    if said.yes && !its.is_over(TOO_LONG / 6) {
        return NEVER_RAN;
    }
    as_code(said)
}
/// The new program. What it gives back is its exit code.
unsafe fn dares(which: usize) -> u32 {
    let state = |handle| {
        let mut mode = 0;
        as_code(asks!(GetNamedPipeHandleStateA(
            handle,
            &mut mode,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0
        )))
    };
    let cancel = |thread| as_code(asks!(CancelSynchronousIo(thread)));
    // It's in its call then, as far as anybody can tell.
    let waits = |its| {
        begins(its);
        Sleep(A_WHILE);
        TOLD
    };
    match which {
        0 => state(null_mut()),
        1 => state(a_closed_one()),
        2 => state(event()),
        3 => state(INVALID_HANDLE_VALUE),
        4 => cancel(null_mut()),
        5 => cancel(a_closed_one()),
        6 => cancel(event()),
        7 => cancel(GetCurrentThread()),
        8..=20 => runs_with(FLAGS[which - 8]),
        21 => {
            let its = begins(item(Does::EndsItsThread, null_mut()));
            its.is_over(TOO_LONG);
            WaitForSingleObject(its.thread.load(SeqCst), A_WHILE);
            runs_with(WT_EXECUTELONGFUNCTION)
        }
        22 => {
            begins(item(Does::Breaks, null_mut())).is_over(TOO_LONG);
            SAID_YES
        }
        23 => {
            begins(item(Does::EndsTheProgram, null_mut()));
            ExitThread(3)
        }
        24 => {
            begins(item(Does::EndsTheProgram, null_mut())).is_over(TOO_LONG);
            NEVER_RAN
        }
        25 => {
            let its = item(Does::Nothing, null_mut());
            its.before.store(event(), SeqCst);
            waits(its)
        }
        26 => waits(item(
            Does::ReadsNone,
            pair(Kind::Named, Child::Reads).childs,
        )),
        27 => waits(item(Does::ReadsNone, pair(Kind::Own, Child::Reads).childs)),
        28 => {
            let its = pair(Kind::Named, Child::Writes);
            let mut count = 0;
            WriteFile(its.childs, b"x".as_ptr(), 1, &mut count, null_mut());
            waits(item(Does::Flushes, its.childs))
        }
        29 => {
            let gate = event();
            for _ in 0..70 {
                let its = item(Does::Nothing, null_mut());
                its.before.store(gate, SeqCst);
                if !queues(its, WT_EXECUTELONGFUNCTION).yes {
                    return 9;
                }
            }
            TOLD
        }
        30 | 31 => {
            let flags = if which == 30 {
                WT_EXECUTELONGFUNCTION
            } else {
                WT_EXECUTEDEFAULT
            };
            let said = asks!(QueueUserWorkItem(None, null(), flags));
            // If a thread calls it, the program ends meanwhile.
            Sleep(4 * A_WHILE);
            as_code(said)
        }
        _ => 9,
    }
}
#[inline(never)]
unsafe fn dared() {
    say!("each by a program of its own, and its code is 1 for yes, 2 for an item that nobody runs, 0x10000 and the error for no, and 5 if it was told to end:");
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
    for (which, question) in DARES.iter().enumerate() {
        let mut line = Line::EMPTY;
        let _ = write!(line, "x d{which}");
        let mut line = line.wide();
        let mut how: STARTUPINFOW = zeroed();
        how.cb = size_of::<STARTUPINFOW>() as u32;
        let mut child: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(
            path.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            0,
            null(),
            null(),
            &how,
            &mut child,
        ) == 0
        {
            not_asked("a program doesn't start")
        }
        if came(child.hProcess, TOO_LONG) {
            let mut code = BEFORE;
            GetExitCodeProcess(child.hProcess, &mut code);
            say!("  {}: {:#x}", question, code)
        } else {
            say!("  {}: it still runs", question);
            TerminateProcess(child.hProcess, 3);
        }
        CloseHandle(child.hThread);
        CloseHandle(child.hProcess);
    }
}

/// The letter behind the program's name, or 0, and the number behind that.
unsafe fn behind() -> (u8, usize) {
    let mut at = GetCommandLineW();
    let mut last = null();
    while *at != 0 {
        if *at == u16::from(b' ') {
            last = at.add(1)
        }
        at = at.add(1)
    }
    if last.is_null() || *last == 0 {
        return (0, 0);
    }
    let (letter, mut number) = (*last as u8, 0);
    let mut at = last.add(1);
    while let digit @ 0..=9 = (*at).wrapping_sub(u16::from(b'0')) {
        number = number * 10 + usize::from(digit);
        at = at.add(1)
    }
    (letter, number)
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let (letter, number) = behind();
        match letter {
            b'q' => items(),
            b'c' => cancelled(),
            b'f' => flushed(),
            b's' => states(),
            b'b' => beside_a_read(),
            b'x' => dared(),
            b'd' => ExitProcess(dares(number)),
            b'l' => {
                say!("600 that wait, for a long time:");
                beside_each_other(600, WT_EXECUTELONGFUNCTION)
            }
            _ => {
                items();
                cancelled();
                flushed();
                states();
                beside_a_read();
                dared()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

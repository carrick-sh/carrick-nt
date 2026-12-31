//! Waits that are registered, on our own kernel: what `child_ends` asks behind its first question about a function that is called anywhere. We refuse that, so that program goes no further here.
//!
//! **Windows has never run this program, and it needn't.** It writes the same lines as `child_ends` does for functions in the waiting thread, and `child_ends.json` says what they have to be. With
//! the word `m` it asks what nobody has asked Windows.
//!
//! It never sleeps to see that nothing happens. Another wait that is registered later is called by the same thread, so everything before that is over.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetHandleInformation, SetLastError,
    DUPLICATE_SAME_ACCESS, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess, GetCurrentThreadId,
    GetExitCodeProcess, RegisterWaitForSingleObject, SetEvent, Sleep, UnregisterWait,
    UnregisterWaitEx, WaitForSingleObject, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
    WT_EXECUTEDEFAULT, WT_EXECUTEINWAITTHREAD, WT_EXECUTEONLYONCE,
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
/// How long somebody else has time to begin to wait. If that isn't enough, less is tested, and the answer is the same.
const A_WHILE: u32 = 100;
/// How long to wait for something that has to happen.
const TOO_LONG: u32 = 60_000;
/// What a child ends with.
const TOLD: u32 = 5;

/// This doesn't work, so nothing can be compared.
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
    /// [`TAKES_BACK`] or [`AND_WAITS`] if it takes its own wait back; then what that said: 2 for yes, or 100 and the error.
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
const TAKES_BACK: u32 = 1;
const AND_WAITS: u32 = 3;
const ALL: usize = 600;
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
    let wait = its.wait.load(SeqCst);
    let said = match its.own.load(SeqCst) {
        TAKES_BACK => Some(asks!(UnregisterWait(wait))),
        AND_WAITS => Some(asks!(UnregisterWaitEx(wait, INVALID_HANDLE_VALUE))),
        _ => None,
    };
    if let Some(said) = said {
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
const ONCE: u32 = WT_EXECUTEINWAITTHREAD | WT_EXECUTEONLYONCE;
/// The waiting thread is out of each function that was called before, and has looked at each event that was set before.
unsafe fn has_been_round() {
    for _ in 0..2 {
        let set = event(true);
        SetEvent(set);
        let its = waits(null_mut(), set, INFINITE, ONCE);
        its.is_called();
        takes_back_with(its, INVALID_HANDLE_VALUE);
        CloseHandle(set);
    }
}

/// This program once more, with a letter and a handle.
unsafe fn starts(letter: u8, handle: HANDLE) -> HANDLE {
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
    let mut text = Line {
        bytes: [0; 256],
        len: 0,
    };
    let _ = write!(text, "x {}{}", letter as char, handle as usize);
    let mut line = [0u16; 257];
    for (to, from) in line.iter_mut().zip(&text.bytes) {
        *to = u16::from(*from)
    }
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
    CloseHandle(child.hThread);
    child.hProcess
}
unsafe fn code(process: HANDLE) -> u32 {
    let mut its = BEFORE;
    GetExitCodeProcess(process, &mut its);
    its
}
#[inline(never)]
unsafe fn calls_come() {
    say!("a child, as libuv waits for it:");
    let stop = event(true);
    SetHandleInformation(stop, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    let child = starts(b'c', stop);
    let its = waits(null_mut(), child, INFINITE, ONCE);
    has_been_round();
    say!("  calls before: {}", its.calls.load(SeqCst));
    SetEvent(stop);
    its.is_called();
    say!("  its code then: {:#x}", code(child));
    has_been_round();
    tell_calls(its);
    say!("  taken back: {}", takes_back(its));

    say!("70 at once, and all are set from the last to the first:");
    let mut all = [(null_mut(), None::<&Call>); 70];
    for its in &mut all {
        let set = event(true);
        *its = (set, Some(waits(null_mut(), set, INFINITE, ONCE)))
    }
    for (set, _) in all.iter().rev() {
        SetEvent(*set);
    }
    let calls = || all.iter().filter_map(|its| its.1);
    calls().for_each(|its| its.is_called());
    // Each waits for its own function, because they are called by several threads here.
    let back = calls()
        .filter(|its| takes_back_with(its, INVALID_HANDLE_VALUE).yes)
        .count();
    say!(
        "  called once {}, taken back {}",
        calls().filter(|its| its.calls.load(SeqCst) == 1).count(),
        back
    );

    say!("a program has a wait that never comes, and ends:");
    let one = starts(b'e', null_mut());
    if !came(one, TOO_LONG) {
        not_asked("a program doesn't end")
    }
    say!("  its code: {:#x}", code(one));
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
    let way = "in the waiting thread";
    {
        for (name, how) in BACK {
            say!("{}, {}:", name, way);
            let (set, done) = (event(true), event(true));
            let its = waits(null_mut(), set, INFINITE, ONCE);
            say!("  before the event: {}", takes(its, how, done));
            if how == Back::WithAnEvent {
                say!("  that event is set: {}", yes(came(done, TOO_LONG)))
            }
            SetEvent(set);
            has_been_round();
            say!("  calls after it is set: {}", its.calls.load(SeqCst));

            let (set, done) = (event(true), event(true));
            let its = waits(null_mut(), set, INFINITE, ONCE);
            SetEvent(set);
            its.is_called();
            has_been_round();
            say!("  after the function: {}", takes(its, how, done));
            if how == Back::WithAnEvent {
                say!("  that event is set: {}", yes(came(done, TOO_LONG)))
            }

            let (set, done, gate) = (event(true), event(true), event(true));
            let its = waits(gate, set, INFINITE, ONCE);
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
                say!("  that event is set: {}", yes(came(done, 0)));
                SetEvent(gate);
                say!("  and after the function: {}", yes(came(done, TOO_LONG)))
            }
            SetEvent(gate);
            if !came(its.ended.load(SeqCst), TOO_LONG) {
                not_asked("a function doesn't end")
            }
            has_been_round();
            say!("  the function ended {} times", its.over.load(SeqCst));
        }
        say!("UnregisterWait by the function itself, {}:", way);
        let set = event(true);
        let its = call(null_mut());
        its.own.store(TAKES_BACK, SeqCst);
        if !registers(its, set, INFINITE, ONCE).yes {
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
/// What nobody has asked Windows.
#[inline(never)]
unsafe fn more() {
    say!("the program closes its handle, and something else gets the number:");
    let set = event(true);
    let (me, mut copy) = (GetCurrentProcess(), null_mut());
    if DuplicateHandle(me, set, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS) == 0 {
        not_asked("a second handle")
    }
    let its = waits(null_mut(), set, INFINITE, ONCE);
    CloseHandle(set);
    let other = event(true);
    SetEvent(other);
    has_been_round();
    say!(
        "  the same number: {}, calls {}",
        yes(set == other),
        its.calls.load(SeqCst)
    );
    SetEvent(copy);
    its.is_called();
    say!("  then the first one is set: calls {}", its.calls.load(SeqCst));
    let first = takes_back_with(its, INVALID_HANDLE_VALUE);
    say!("  taken back: {}, and once more: {}", first, takes_back(its));

    say!("a function takes its own wait back, and wants to wait for that:");
    let its = call(null_mut());
    its.own.store(AND_WAITS, SeqCst);
    // Set only afterwards: the function has to find the wait's number.
    let later = event(true);
    if !registers(its, later, INFINITE, ONCE).yes {
        not_asked("a wait can't be registered")
    }
    SetEvent(later);
    its.is_called();
    say!("  no, error {}", its.own.load(SeqCst).wrapping_sub(100));

    let never = event(true);
    let its = call(null_mut());
    say!("anywhere: {}", registers(its, never, INFINITE, WT_EXECUTEDEFAULT));
    // The function's own wait is gone then.
    has_been_round();
    for _ in 0..2 {
        say!("as many as there can be:");
        let first = NEXT.load(SeqCst);
        let mut count = 0;
        let last = loop {
            let said = registers(call(null_mut()), never, INFINITE, ONCE);
            if !said.yes {
                break said;
            }
            count += 1
        };
        let back = CALLS[first..]
            .iter()
            .take(count)
            .filter(|its| takes_back_with(its, INVALID_HANDLE_VALUE).yes)
            .count();
        say!("  {}, then {}; taken back {}", count, last, back);
        NEXT.store(first, SeqCst)
    }
}

/// The letter behind the program's name, or 0, and the number behind that.
unsafe fn behind() -> (u8, usize) {
    let mut at = GetCommandLineW();
    while *at != 0 && *at != u16::from(b' ') {
        at = at.add(1)
    }
    while *at == u16::from(b' ') {
        at = at.add(1)
    }
    let letter = *at as u8;
    let mut number = 0;
    while letter != 0 {
        at = at.add(1);
        let digit = (*at).wrapping_sub(u16::from(b'0'));
        if digit > 9 {
            break;
        }
        number = number * 10 + usize::from(digit)
    }
    (letter, number)
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        match behind() {
            (0, _) => {
                calls_come();
                taken_back()
            }
            (b'm', _) => more(),
            (b'c', stop) => {
                came(stop as HANDLE, TOO_LONG);
                ExitProcess(TOLD)
            }
            // It has a wait that never comes, and ends.
            _ => {
                waits(null_mut(), event(true), INFINITE, ONCE);
                ExitProcess(TOLD)
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

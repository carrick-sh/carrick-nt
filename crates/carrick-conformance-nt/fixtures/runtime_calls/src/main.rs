//! Clean-room x86_64 Windows console fixture asking what the start of a program built with Microsoft's C library calls, and Node's own start after it: more ways to make a critical
//! section, slots with a function that is told when a thread ends, the command line in the letters of the code page, small locks, a condition that nobody waits for,
//! work that is done once, and which library is where.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! Who needs it: Node's `node.exe --version` (v26.15.1) calls each of these functions. Nobody took the program apart: carrick told the name of each function that it called and that
//! wasn't there.
//!
//! What a lock's word says inside belongs to Windows alone. So only three things are told about one: whether it's zero, whether it has changed, and whether it is as before. No thread
//! hopes that another one waits by now: a lock's word changes when somebody lines up, and a condition lets the lock go only once its thread is in the line. If that never comes, the
//! program says so after ten seconds and ends.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE, HMODULE};
use windows_sys::Win32::Globalization::{IsValidCodePage, WideCharToMultiByte};
use windows_sys::Win32::Networking::WinSock::{htonl, htons, ntohl, ntohs, WSAGetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{DecodePointer, EncodePointer};
use windows_sys::Win32::System::Environment::{GetCommandLineA, GetCommandLineW};
use windows_sys::Win32::System::Kernel::SLIST_HEADER;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleExW, GetModuleHandleW};
use windows_sys::Win32::System::Threading::*;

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
/// How long somebody may take that has to come, in milliseconds.
const LIMIT: u32 = 10_000;
/// The program's end if something never comes.
const GIVEN_UP: u32 = 9;
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Until it is so.
unsafe fn comes(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..LIMIT {
        if is_so() {
            return;
        }
        Sleep(1)
    }
    say!("it never comes: {what}");
    ExitProcess(GIVEN_UP)
}
unsafe fn starts(runs: unsafe extern "system" fn(*mut c_void) -> u32) -> HANDLE {
    CreateThread(null(), 0, Some(runs), null(), 0, null_mut())
}
unsafe fn ends(thread: HANDLE) -> u32 {
    let mut said = BEFORE;
    if WaitForSingleObject(thread, LIMIT) != 0 {
        say!("a thread never ends");
        ExitProcess(GIVEN_UP)
    }
    GetExitCodeThread(thread, &mut said);
    CloseHandle(thread);
    said
}
/// What another thread says of it.
unsafe fn asks(runs: unsafe extern "system" fn(*mut c_void) -> u32) -> u32 {
    ends(starts(runs))
}

/// `CRITICAL_SECTION_NO_DEBUG_INFO`, and a flag that has no name.
const NO_DEBUG: u32 = 0x0100_0000;
const NO_FLAG: u32 = 0x0000_1000;
unsafe fn sections() {
    unsafe fn is(text: &str, spins: u32, its: &mut CRITICAL_SECTION, made: (i32, u32)) {
        say!(
            "section {text}, spins {spins:#x}: {} error {}, count {} times {} owner {} semaphore {} spins {:#x}, debug information: null {}, all bits {}",
            made.0,
            made.1,
            its.LockCount,
            its.RecursionCount,
            its.OwningThread as usize,
            its.LockSemaphore as usize,
            its.SpinCount,
            its.DebugInfo.is_null(),
            its.DebugInfo as usize == usize::MAX
        );
        if made.0 != 0 {
            EnterCriticalSection(its);
            say!(
                "  entered: count {} times {}",
                its.LockCount,
                its.RecursionCount
            );
            LeaveCriticalSection(its);
            DeleteCriticalSection(its)
        }
    }
    for spins in [0, 1, 4000, 0xff_ffff, NO_DEBUG, 0x8000_0000, u32::MAX] {
        let mut its: CRITICAL_SECTION = zeroed();
        let made = after!(InitializeCriticalSectionAndSpinCount(&mut its, spins));
        is("and spins", spins, &mut its, made)
    }
    for (text, spins, flags) in [
        ("with no flag", 0, 0),
        ("with no flag", 4000, 0),
        ("with no flag", u32::MAX, 0),
        ("without debug information", 0, NO_DEBUG),
        ("without debug information", 4000, NO_DEBUG),
        ("with a flag that has no name", 0, NO_FLAG),
    ] {
        let mut its: CRITICAL_SECTION = zeroed();
        let made = after!(InitializeCriticalSectionEx(&mut its, spins, flags));
        is(text, spins, &mut its, made)
    }
}

static SLOT: AtomicU32 = AtomicU32::new(0);
static MAIN: AtomicU32 = AtomicU32::new(0);
static HAS_SET: AtomicU32 = AtomicU32::new(0);
static MAY_END: AtomicU32 = AtomicU32::new(0);
/// Hears of a slot's value.
unsafe extern "system" fn hears(value: *const c_void) {
    let slot = SLOT.load(SeqCst);
    say!(
        "    the slot's function hears {}, on the first thread {}, the slot says {}",
        value as usize,
        GetCurrentThreadId() == MAIN.load(SeqCst),
        FlsGetValue(slot) as usize
    )
}
unsafe extern "system" fn sets_and_ends(_: *mut c_void) -> u32 {
    let slot = SLOT.load(SeqCst);
    let (its, error) = after!(FlsGetValue(slot));
    say!("  another thread's value: {} error {error}", its as usize);
    FlsSetValue(slot, 33 as *const c_void);
    0
}
unsafe extern "system" fn sets_null_and_ends(_: *mut c_void) -> u32 {
    let slot = SLOT.load(SeqCst);
    FlsSetValue(slot, 34 as *const c_void);
    FlsSetValue(slot, null());
    0
}
unsafe extern "system" fn sets_and_stays(_: *mut c_void) -> u32 {
    FlsSetValue(SLOT.load(SeqCst), 35 as *const c_void);
    HAS_SET.store(1, SeqCst);
    while MAY_END.load(SeqCst) == 0 {
        Sleep(1)
    }
    0
}
unsafe fn slots() {
    let (plain, error) = after!(FlsAlloc(None));
    say!("a slot: there {} error {error}", plain != u32::MAX);
    let (its, error) = after!(FlsGetValue(plain));
    say!("  its value: {} error {error}", its as usize);
    let (done, error) = after!(FlsSetValue(plain, 11 as *const c_void));
    say!("  set: {done} error {error}");
    let (its, error) = after!(FlsGetValue(plain));
    say!("  its value: {} error {error}", its as usize);
    let (done, error) = after!(FlsFree(plain));
    say!("  given back: {done} error {error}");
    for (text, slot) in [
        ("given back", plain),
        ("number 100000", 100_000),
        ("no slot", u32::MAX),
    ] {
        let (its, error) = after!(FlsGetValue(slot));
        say!("  {text}, its value: {} error {error}", its as usize);
        let (done, error) = after!(FlsSetValue(slot, 12 as *const c_void));
        say!("  {text}, set: {done} error {error}");
        let (done, error) = after!(FlsFree(slot));
        say!("  {text}, given back: {done} error {error}")
    }
    // Is a value gone when somebody else gets the slot?
    let again = FlsAlloc(None);
    say!(
        "  the next slot is the same: {}, its value {}",
        again == plain,
        FlsGetValue(again) as usize
    );
    // How many are there? All of them go back.
    static mut ALL: [u32; 8192] = [0; 8192];
    let all = &mut *addr_of_mut!(ALL);
    let mut count = 0;
    SetLastError(BEFORE);
    while count < all.len() {
        all[count] = FlsAlloc(None);
        if all[count] == u32::MAX {
            break;
        }
        count += 1
    }
    say!("  so many more: {count} error {}", GetLastError());
    for its in &all[..count] {
        FlsFree(*its);
    }
    FlsFree(again);

    MAIN.store(GetCurrentThreadId(), SeqCst);
    SLOT.store(FlsAlloc(Some(hears)), SeqCst);
    let slot = SLOT.load(SeqCst);
    say!("a slot with a function");
    FlsSetValue(slot, 21 as *const c_void);
    FlsSetValue(slot, 22 as *const c_void);
    say!("  one thread ends");
    asks(sets_and_ends);
    say!("  one thread ends, and its value is null");
    asks(sets_null_and_ends);
    let stays = starts(sets_and_stays);
    comes("another thread's value", || HAS_SET.load(SeqCst) != 0);
    say!("  it's given back, and two threads have a value");
    let (done, error) = after!(FlsFree(slot));
    say!("  given back: {done} error {error}");
    MAY_END.store(1, SeqCst);
    ends(stays);
    say!("  the other thread has ended")
}

unsafe fn command_line() {
    let (its, error) = after!(GetCommandLineA());
    say!(
        "command line: error {error}, the same place each time {}",
        its == GetCommandLineA()
    );
    let mut ours = [0u8; 1024];
    let wide = GetCommandLineW();
    let len = WideCharToMultiByte(0, 0, wide, -1, ours.as_mut_ptr(), 1024, null(), null_mut());
    let is_same = (0..len as usize).all(|at| *its.add(at) == ours[at]);
    say!("  the letters of the other one: {}", len > 0 && is_same)
}
unsafe fn code_pages() {
    for page in [0, 1, 437, 850, 932, 1200, 1252, 20127, 65000, 65001, 99999] {
        let (is, error) = after!(IsValidCodePage(page));
        say!("code page {page}: {is} error {error}")
    }
}
unsafe fn a_list() {
    let mut its = SLIST_HEADER {
        Anonymous: windows_sys::Win32::System::Kernel::SLIST_HEADER_0 {
            Alignment: u64::MAX,
            Region: u64::MAX,
        },
    };
    let (_, error) = after!(InitializeSListHead(&mut its));
    say!(
        "a list: {:#x} {:#x} error {error}",
        its.Anonymous.Alignment,
        its.Anonymous.Region
    )
}
unsafe fn pointers() {
    static HERE: u8 = 0;
    for (text, its) in [
        ("a place", addr_of!(HERE).cast::<c_void>()),
        ("null", null()),
        ("all bits", usize::MAX as *const c_void),
    ] {
        let (hidden, error) = after!(EncodePointer(its));
        let (back, error_back) = after!(DecodePointer(hidden));
        say!(
            "pointer to {text}: as it was {}, null {}, the same each time {}, error {error}; back: the same {}, error {error_back}",
            hidden.cast_const() == its,
            hidden.is_null(),
            hidden == EncodePointer(its),
            back.cast_const() == its
        )
    }
}

static mut LOCK: SRWLOCK = unsafe { zeroed() };
/// The lock's word.
unsafe fn word() -> usize {
    AtomicUsize::from_ptr(addr_of_mut!(LOCK).cast()).load(SeqCst)
}
unsafe extern "system" fn tries_alone(_: *mut c_void) -> u32 {
    let its = TryAcquireSRWLockExclusive(addr_of_mut!(LOCK));
    if its != 0 {
        ReleaseSRWLockExclusive(addr_of_mut!(LOCK))
    }
    its.into()
}
unsafe extern "system" fn tries_shared(_: *mut c_void) -> u32 {
    let its = TryAcquireSRWLockShared(addr_of_mut!(LOCK));
    if its != 0 {
        ReleaseSRWLockShared(addr_of_mut!(LOCK))
    }
    its.into()
}
unsafe extern "system" fn wants_alone(_: *mut c_void) -> u32 {
    let (_, error) = after!(AcquireSRWLockExclusive(addr_of_mut!(LOCK)));
    ReleaseSRWLockExclusive(addr_of_mut!(LOCK));
    error
}
unsafe extern "system" fn wants_shared(_: *mut c_void) -> u32 {
    let (_, error) = after!(AcquireSRWLockShared(addr_of_mut!(LOCK)));
    ReleaseSRWLockShared(addr_of_mut!(LOCK));
    error
}
unsafe fn others_try(text: &str) {
    let [alone, shared] = [asks(tries_alone), asks(tries_shared)];
    say!("  {text}: others get it alone {alone}, shared {shared}")
}
unsafe fn small_locks() {
    let its = addr_of_mut!(LOCK);
    (*its).Ptr = 77 as *mut c_void;
    let (_, error) = after!(InitializeSRWLock(its));
    say!("a small lock: zero {} error {error}", word() == 0);
    others_try("free");
    let (_, error) = after!(AcquireSRWLockExclusive(its));
    say!("  one has it alone: zero {} error {error}", word() == 0);
    others_try("one has it alone");
    let (_, error) = after!(ReleaseSRWLockExclusive(its));
    say!("  given back: zero {} error {error}", word() == 0);
    let (_, error) = after!(AcquireSRWLockShared(its));
    say!("  one has it shared: zero {} error {error}", word() == 0);
    others_try("one has it shared");
    AcquireSRWLockShared(its);
    others_try("one has it shared, twice");
    ReleaseSRWLockShared(its);
    others_try("given back once");
    // Somebody wants it alone and waits. Can others still share it?
    let before = word();
    let waits = starts(wants_alone);
    comes("somebody waits for a shared lock", || word() != before);
    others_try("one has it shared, and one waits to have it alone");
    let (_, error) = after!(ReleaseSRWLockShared(its));
    say!("  given back: error {error}");
    say!("  the one that waited: error {}", ends(waits));
    say!("  at the end: zero {}", word() == 0);
    // And two of each wait.
    AcquireSRWLockExclusive(its);
    let mut waits = [null_mut(); 4];
    for (nth, runs) in [wants_shared, wants_alone, wants_shared, wants_alone]
        .into_iter()
        .enumerate()
    {
        let before = word();
        waits[nth] = starts(runs);
        comes("one more waits", || word() != before)
    }
    others_try("one has it alone, and four wait");
    ReleaseSRWLockExclusive(its);
    for its in waits {
        say!("  one of four that waited: error {}", ends(its))
    }
    say!("  at the end: zero {}", word() == 0)
}

static mut CONDITION: CONDITION_VARIABLE = unsafe { zeroed() };
static WAITS: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn waits_for_it(_: *mut c_void) -> u32 {
    AcquireSRWLockExclusive(addr_of_mut!(LOCK));
    WAITS.fetch_add(1, SeqCst);
    let (done, error) = after!(SleepConditionVariableSRW(
        addr_of_mut!(CONDITION),
        addr_of_mut!(LOCK),
        LIMIT,
        0
    ));
    let has_it = word() != 0;
    ReleaseSRWLockExclusive(addr_of_mut!(LOCK));
    if done != 0 && has_it {
        error
    } else {
        0
    }
}
unsafe fn a_condition() {
    let its = addr_of_mut!(CONDITION);
    let word = || AtomicUsize::from_ptr(addr_of_mut!(CONDITION).cast()).load(SeqCst);
    (*its).Ptr = 77 as *mut c_void;
    let (_, error) = after!(InitializeConditionVariable(its));
    say!("a condition: zero {} error {error}", word() == 0);
    let (_, error) = after!(WakeAllConditionVariable(its));
    say!(
        "  all are woken, and nobody waits: zero {} error {error}",
        word() == 0
    );
    let (_, error) = after!(WakeConditionVariable(its));
    say!(
        "  one is woken, and nobody waits: zero {} error {error}",
        word() == 0
    );
    // Such a wake is for nobody, and not for the next one that waits.
    AcquireSRWLockExclusive(addr_of_mut!(LOCK));
    for time in [0, 20] {
        let (done, error) = after!(SleepConditionVariableSRW(its, addr_of_mut!(LOCK), time, 0));
        say!("  it waits {time} ms: {done} error {error}")
    }
    ReleaseSRWLockExclusive(addr_of_mut!(LOCK));
    let two = [starts(waits_for_it), starts(waits_for_it)];
    comes("two threads wait for it", || {
        // Whoever has the lock now has counted before, and has let go of it only as it began to wait.
        AcquireSRWLockExclusive(addr_of_mut!(LOCK));
        let count = WAITS.load(SeqCst);
        ReleaseSRWLockExclusive(addr_of_mut!(LOCK));
        count == 2
    });
    say!("  two wait: zero {}", word() == 0);
    let (_, error) = after!(WakeAllConditionVariable(its));
    say!("  all are woken: error {error}");
    for its in two {
        say!("  one of two that waited: error {}", ends(its))
    }
    say!("  at the end: zero {}", word() == 0)
}

static mut ONCE: INIT_ONCE = unsafe { zeroed() };
static RAN: AtomicU32 = AtomicU32::new(0);
/// Does the work, or says that it couldn't.
unsafe extern "system" fn does_it(
    once: *mut INIT_ONCE,
    wanted: *mut c_void,
    to: *mut *mut c_void,
) -> i32 {
    RAN.fetch_add(1, SeqCst);
    say!(
        "    the work: its own word {}, told {}, place for a result {}",
        once == addr_of_mut!(ONCE),
        wanted as usize,
        !to.is_null()
    );
    if wanted as usize == 1 {
        SetLastError(1234);
        return 0;
    }
    if !to.is_null() {
        *to = 0x1230 as *mut c_void;
    }
    1
}
unsafe extern "system" fn tries_to_begin(_: *mut c_void) -> u32 {
    let its = addr_of_mut!(ONCE);
    for (text, flags) in [("only looks", 1), ("may work beside others", 2)] {
        let mut pending = 7;
        let mut result = 0x77 as *mut c_void;
        let (done, error) = after!(InitOnceBeginInitialize(
            its,
            flags,
            &mut pending,
            &mut result
        ));
        say!(
            "  another thread {text}: {done} error {error}, pending {pending} result {:#x}",
            result as usize
        )
    }
    0
}
unsafe extern "system" fn begins(_: *mut c_void) -> u32 {
    let mut pending = 7;
    let mut result = null_mut();
    InitOnceBeginInitialize(addr_of_mut!(ONCE), 0, &mut pending, &mut result);
    (result as usize as u32) | pending as u32
}
unsafe fn done_once() {
    let its = addr_of_mut!(ONCE);
    let word = || AtomicUsize::from_ptr(addr_of_mut!(ONCE).cast()).load(SeqCst);
    for (text, told) in [("it fails", 1), ("it works", 2), ("once more", 3)] {
        let mut result = 0x77 as *mut c_void;
        let (done, error) = after!(InitOnceExecuteOnce(
            its,
            Some(does_it),
            told as *mut c_void,
            &mut result
        ));
        say!(
            "once, {text}: {done} error {error}, result {:#x}, it ran {} times, zero {}",
            result as usize,
            RAN.load(SeqCst),
            word() == 0
        )
    }
    let (done, error) = after!(InitOnceExecuteOnce(
        its,
        Some(does_it),
        null_mut(),
        null_mut()
    ));
    say!("  and nobody wants the result: {done} error {error}");
    (*its) = zeroed();
    let (done, error) = after!(InitOnceExecuteOnce(
        its,
        Some(does_it),
        null_mut(),
        null_mut()
    ));
    say!("  nobody wants the result of the first time: {done} error {error}");

    (*its) = zeroed();
    let begin = |text: &str, flags: u32| {
        let mut pending = 7;
        let mut result = 0x77 as *mut c_void;
        let (done, error) = after!(InitOnceBeginInitialize(
            its,
            flags,
            &mut pending,
            &mut result
        ));
        say!(
            "once, {text}: {done} error {error}, pending {pending} result {:#x}, zero {}",
            result as usize,
            word() == 0
        )
    };
    let complete = |text: &str, flags: u32, result: usize| {
        let (done, error) = after!(InitOnceComplete(its, flags, result as *const c_void));
        say!("  {text}: {done} error {error}, zero {}", word() == 0)
    };
    complete("done before anybody has begun", 0, 0);
    begin("nobody has begun, and somebody only looks", 1);
    begin("nobody has begun", 0);
    asks(tries_to_begin);
    complete("it failed, with a result", 4, 0x40);
    complete("it failed", 4, 0);
    begin("after it failed", 0);
    // Another thread waits until it's done. The word says so.
    let before = word();
    let waits = starts(begins);
    comes("another thread waits for the work", || word() != before);
    complete("done, with a result that has low bits", 0, 0x41);
    complete("done", 0, 0x40);
    say!("  the one that waited has the result: {:#x}", ends(waits));
    complete("done again", 0, 0x40);
    begin("it's done", 0);
    begin("it's done, and somebody only looks", 1);
    begin("it's done, with a flag that has no name", 0x100);
    begin("it's done, with both flags", 3);
}

unsafe fn numbers() {
    say!(
        "numbers: {:#x} {:#x} {:#x} {:#x}, error {}",
        htons(0x0102),
        ntohs(0x0102),
        htonl(0x0102_0304),
        ntohl(0x0102_0304),
        WSAGetLastError()
    )
}

/// `GET_MODULE_HANDLE_EX_FLAG_PIN` and the others.
const PIN: u32 = 1;
const UNCHANGED: u32 = 2;
const BY_ADDRESS: u32 = 4;
unsafe fn libraries() {
    let known = GetModuleHandleW(w!("kernel32.dll"));
    let program = GetModuleHandleW(null());
    let ask = |text: &str, flags: u32, name: *const u16| {
        let mut its = 0x77 as HMODULE;
        let (done, error) = after!(GetModuleHandleExW(flags, name, &mut its));
        let is = match its {
            _ if its.is_null() => "null",
            _ if its == known => "kernel32",
            _ if its == program => "the program",
            _ if its as usize == 0x77 => "as before",
            _ => "another one",
        };
        say!("library {text}, flags {flags}: {done} error {error}, {is}")
    };
    for flags in [0, PIN, UNCHANGED, PIN | UNCHANGED, 8] {
        ask("kernel32.dll", flags, w!("kernel32.dll"))
    }
    for flags in [0, UNCHANGED] {
        ask("KERNEL32", flags, w!("KERNEL32"));
        ask("nobody.dll", flags, w!("nobody.dll"));
        ask("mscoree.dll", flags, w!("mscoree.dll"));
        ask("an empty name", flags, w!(""));
        ask("no name", flags, null())
    }
    let here = addr_of!(SLOT).cast();
    let there = (known as usize + 0x1000) as *const u16;
    for flags in [BY_ADDRESS, BY_ADDRESS | UNCHANGED] {
        ask("an address in the program", flags, here);
        ask("an address in kernel32", flags, there);
        ask("an address where nothing is", flags, 0x1000 as *const u16);
        ask("no address", flags, null())
    }
    let (done, error) = after!(GetModuleHandleExW(0, w!("kernel32.dll"), null_mut()));
    say!("library kernel32.dll, and no place for it: {done} error {error}")
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        sections();
        slots();
        command_line();
        code_pages();
        a_list();
        pointers();
        small_locks();
        a_condition();
        done_once();
        numbers();
        libraries();
        // Does a slot's function hear of the program's end?
        SLOT.store(FlsAlloc(Some(hears)), SeqCst);
        FlsSetValue(SLOT.load(SeqCst), 41 as *const c_void);
        say!("the program ends, and a slot has a value");
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

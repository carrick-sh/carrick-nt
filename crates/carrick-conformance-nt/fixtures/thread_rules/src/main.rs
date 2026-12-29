//! Clean-room x86_64 Windows console fixture asking what a thread begins with, how it
//! ends, and what its slots for thread-local data do.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! With a word it ends in one way, and its exit code is the answer:
//! - `alone`: the only thread calls `ExitThread(3)`.
//! - `last`: the first thread calls `ExitThread(3)`, and later another one returns 5.
//! - `other-exits`: another thread calls `ExitProcess(4)` while the first one waits for it.
#![no_std]
#![no_main]

use core::arch::asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentThread, GetCurrentThreadId,
    GetCurrentThreadStackLimits, GetExitCodeThread, SetEvent, Sleep, SwitchToThread, TlsAlloc,
    TlsFree, TlsGetValue, TlsSetValue, WaitForSingleObject, INFINITE,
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
/// An error that no call here has. A call that leaves the last error alone leaves this one.
const OLD_ERROR: u32 = 0xd4;
/// What a call said, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(OLD_ERROR);
        let said = $call;
        (said, GetLastError())
    }};
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

type Thread = unsafe extern "system" fn(*mut c_void) -> u32;
/// `STACK_SIZE_PARAM_IS_A_RESERVATION`.
const RESERVES: u32 = 0x0001_0000;

unsafe fn start(run: Thread, with: *const c_void) -> HANDLE {
    CreateThread(null(), 0, Some(run), with, 0, null_mut())
}
/// Waits until it has ended, and says with what.
unsafe fn ends(thread: HANDLE) -> u32 {
    WaitForSingleObject(thread, INFINITE);
    let mut code = 0xdead_beef;
    GetExitCodeThread(thread, &mut code);
    CloseHandle(thread);
    code
}

static SEEN: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];
unsafe fn seen(place: usize) -> u64 {
    SEEN[place].load(SeqCst)
}
unsafe fn sees(place: usize, what: u64) {
    SEEN[place].store(what, SeqCst)
}
macro_rules! word_of_the_block {
    ($at:literal) => {{
        let its: u64;
        asm!(concat!("mov {}, gs:[", $at, "]"), out(reg) its, options(readonly, nostack, preserves_flags));
        its
    }};
}
unsafe fn control_words() -> (u32, u16) {
    let (mut mxcsr, mut x87) = (0u32, 0u16);
    asm!("stmxcsr [{}]", in(reg) &mut mxcsr, options(nostack, preserves_flags));
    asm!("fnstcw [{}]", in(reg) &mut x87, options(nostack, preserves_flags));
    (mxcsr, x87)
}

unsafe extern "system" fn looks_around(with: *mut c_void) -> u32 {
    let (mxcsr, x87) = control_words();
    sees(0, GetLastError().into());
    sees(1, with.addr() as u64);
    sees(2, GetCurrentThreadId().into());
    let (mut low, mut high) = (0, 0);
    GetCurrentThreadStackLimits(&mut low, &mut high);
    sees(3, (high - low) as u64);
    let here = (&raw const low).addr();
    sees(4, (low <= here && here < high).into());
    sees(5, (word_of_the_block!("0x08") == high as u64).into());
    sees(6, word_of_the_block!("0x28"));
    sees(7, word_of_the_block!("0x30"));
    sees(8, mxcsr.into());
    sees(9, x87.into());
    sees(10, low as u64);
    7
}
unsafe fn begins() {
    let mine = GetCurrentThreadId();
    say!(
        "my id is 0: {}, a multiple of 4: {}",
        mine == 0,
        mine % 4 == 0
    );
    say!(
        "the handle of this thread: {:#x}",
        GetCurrentThread().addr()
    );
    // The maker computes in another way. Does the new thread, too?
    let other: u32 = 0x9fc0;
    let before = control_words().0;
    asm!("ldmxcsr [{}]", in(reg) &other, options(nostack, preserves_flags));
    SetLastError(OLD_ERROR);
    let mut id = 0;
    let thread = CreateThread(
        null(),
        0,
        Some(looks_around),
        core::ptr::without_provenance(0x1234_5678_9abc),
        0,
        &mut id,
    );
    let error = GetLastError();
    asm!("ldmxcsr [{}]", in(reg) &before, options(nostack, preserves_flags));
    say!(
        "a new thread leaves the last error of its maker: {}",
        error == OLD_ERROR
    );
    say!("  it ends with {:#x}", ends(thread));
    say!("  it begins with the last error {:#x}", seen(0));
    say!("  its argument: {:#x}", seen(1));
    say!(
        "  it knows itself by the same id: {}",
        seen(2) == u64::from(id)
    );
    say!(
        "  its id is mine: {}, a multiple of 4: {}",
        id == mine,
        id % 4 == 0
    );
    say!("  the stack is where the limits say: {}", seen(4) == 1);
    say!("  the upper limit is in its block: {}", seen(5) == 1);
    say!("  the word at 0x28 of its block: {:#x}", seen(6));
    say!(
        "  its block is mine: {}",
        seen(7) == word_of_the_block!("0x30")
    );
    say!("  mxcsr {:#x}, x87 control word {:#x}", seen(8), seen(9));
}
unsafe fn stacks() {
    for (size, flags) in [
        (0, 0),
        (1, 0),
        (0x18_0000, 0),
        (1, RESERVES),
        (0x1_0000, RESERVES),
        (0x1_1000, RESERVES),
        (0x2_0000, RESERVES),
        (0x18_0000, RESERVES),
    ] {
        let thread = CreateThread(null(), size, Some(looks_around), null(), flags, null_mut());
        ends(thread);
        say!(
            "a stack of {:#x} with flags {:#x}: {:#x} bytes, at a multiple of 64 KiB: {}",
            size,
            flags,
            seen(3),
            seen(10) % 0x1_0000 == 0
        );
    }
    let (thread, error) = after!(CreateThread(
        null(),
        1 << 47,
        Some(looks_around),
        null(),
        RESERVES,
        null_mut()
    ));
    say!(
        "a stack that nobody has room for: is null: {}, error {}",
        thread.is_null(),
        error
    );
    let (thread, error) = after!(CreateThread(
        null(),
        0,
        Some(looks_around),
        null(),
        0x8,
        null_mut()
    ));
    say!(
        "a flag that isn't one: is null: {}, error {}",
        thread.is_null(),
        error
    );
    if !thread.is_null() {
        ends(thread);
    }
}

unsafe extern "system" fn waits(event: *mut c_void) -> u32 {
    WaitForSingleObject(event, INFINITE);
    0x1_0000 + 9
}
unsafe extern "system" fn leaves(_: *mut c_void) -> u32 {
    ExitThread(0xffff_fff0)
}
unsafe extern "system" fn ends_as_if_it_ran(_: *mut c_void) -> u32 {
    259
}
unsafe fn ends_() {
    let event = CreateEventW(null(), 1, 0, null());
    let thread = start(waits, event);
    let mut code = 0;
    let (yes, error) = after!(GetExitCodeThread(thread, &mut code));
    say!(
        "the code of one that runs: {} error {:#x} code {:#x}",
        yes,
        error,
        code
    );
    let (said, error) = after!(WaitForSingleObject(thread, 0));
    say!("a look at one that runs: {:#x} error {:#x}", said, error);
    let (said, error) = after!(WaitForSingleObject(thread, 20));
    say!("20 ms for one that runs: {:#x} error {:#x}", said, error);
    SetEvent(event);
    let (said, error) = after!(WaitForSingleObject(thread, INFINITE));
    say!("it has ended: {:#x} error {:#x}", said, error);
    say!("  and again: {:#x}", WaitForSingleObject(thread, 0));
    say!("  its code: {:#x}", ends(thread));
    say!("ExitThread: {:#x}", ends(start(leaves, null())));
    say!(
        "it returns 259: {:#x}",
        ends(start(ends_as_if_it_ran, null()))
    );
    let me = GetCurrentThread();
    say!("a wait for myself: {:#x}", WaitForSingleObject(me, 0));
    let (yes, error) = after!(GetExitCodeThread(me, &mut code));
    say!("my own code: {} error {:#x} code {:#x}", yes, error, code);
    let (yes, error) = after!(CloseHandle(me));
    say!(
        "closing the handle of this thread: {} error {:#x}",
        yes,
        error
    );
    for (name, wrong) in [
        ("null", null_mut()),
        ("-1", INVALID_HANDLE_VALUE),
        ("the output", GetStdHandle(STD_OUTPUT_HANDLE)),
        ("an event", event),
    ] {
        code = 0xa1;
        let (yes, error) = after!(GetExitCodeThread(wrong, &mut code));
        say!(
            "the code of {}: {} error {} code {:#x}",
            name,
            yes,
            error,
            code
        );
    }
    let (said, error) = after!(WaitForSingleObject(null_mut(), 0));
    say!("a wait for null: {:#x} error {}", said, error);
    CloseHandle(event);
    // A handle that is closed doesn't end the thread.
    let event = CreateEventW(null(), 1, 0, null());
    CAME.store(0, SeqCst);
    CloseHandle(start(comes_later, event));
    SetEvent(event);
    while CAME.load(SeqCst) == 0 {
        Sleep(1);
    }
    say!("a thread whose handle was closed goes on: true");
    CloseHandle(event);
    let (_, error) = after!(SwitchToThread());
    say!(
        "SwitchToThread leaves the last error: {}",
        error == OLD_ERROR
    );
    let (_, error) = after!(Sleep(0));
    say!("Sleep leaves the last error: {}", error == OLD_ERROR);
}
static CAME: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn comes_later(event: *mut c_void) -> u32 {
    WaitForSingleObject(event, INFINITE);
    CAME.store(1, SeqCst);
    0
}

static SLOT: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn looks_into_the_slot(_: *mut c_void) -> u32 {
    let slot = SLOT.load(SeqCst);
    let (value, error) = after!(TlsGetValue(slot));
    sees(0, value.addr() as u64);
    sees(1, error.into());
    TlsSetValue(slot, core::ptr::without_provenance(0xbbbb));
    sees(2, TlsGetValue(slot).addr() as u64);
    0
}
static GO: AtomicU32 = AtomicU32::new(0);
/// It has a value while the slot is freed and given out again.
unsafe extern "system" fn keeps_a_value(event: *mut c_void) -> u32 {
    let slot = SLOT.load(SeqCst);
    TlsSetValue(slot, core::ptr::without_provenance(0xcccc));
    GO.store(1, SeqCst);
    WaitForSingleObject(event, INFINITE);
    TlsGetValue(slot).addr() as u32
}
unsafe fn slots() {
    let (slot, error) = after!(TlsAlloc());
    say!(
        "a slot: one of the first 64: {}, error {:#x}",
        slot < 64,
        error
    );
    let (value, error) = after!(TlsGetValue(slot));
    say!(
        "  nobody has set it: {:#x} error {:#x}",
        value.addr(),
        error
    );
    let (yes, error) = after!(TlsSetValue(slot, core::ptr::without_provenance(0xaaaa)));
    say!("  setting it: {} error {:#x}", yes, error);
    let in_the_block: u64;
    asm!(
        "mov {}, gs:[0x1480 + {} * 8]",
        out(reg) in_the_block,
        in(reg) u64::from(slot),
        options(readonly, nostack, preserves_flags)
    );
    say!(
        "  what is at 0x1480 of the block, 8 bytes for each slot: {:#x}",
        in_the_block
    );
    SLOT.store(slot, SeqCst);
    ends(start(looks_into_the_slot, null()));
    say!(
        "  another thread sees {:#x} error {:#x}, and then its own {:#x}",
        seen(0),
        seen(1),
        seen(2)
    );
    say!("  and I still see {:#x}", TlsGetValue(slot).addr());

    let event = CreateEventW(null(), 1, 0, null());
    let thread = start(keeps_a_value, event);
    while GO.load(SeqCst) == 0 {
        Sleep(1);
    }
    let (yes, error) = after!(TlsFree(slot));
    say!("freeing it: {} error {:#x}", yes, error);
    let (value, error) = after!(TlsGetValue(slot));
    say!(
        "  what is in a freed one: {:#x} error {:#x}",
        value.addr(),
        error
    );
    let (yes, error) = after!(TlsFree(slot));
    say!("  freeing it again: {} error {}", yes, error);
    let again = TlsAlloc();
    say!("  the next one is the same: {}", again == slot);
    say!("  I find in it {:#x}", TlsGetValue(again).addr());
    SetEvent(event);
    say!("  the other thread finds in it {:#x}", ends(thread));
    CloseHandle(event);
    TlsFree(again);

    for index in [1087, 1088, 5000, u32::MAX] {
        let (value, error) = after!(TlsGetValue(index));
        say!("the slot {:#x}: {:#x} error {}", index, value.addr(), error);
        let (yes, error) = after!(TlsSetValue(index, null()));
        say!("  setting it: {} error {}", yes, error);
        let (yes, error) = after!(TlsFree(index));
        say!("  freeing it: {} error {}", yes, error);
    }
    let (mut count, mut highest) = (0, 0);
    let error = loop {
        let (slot, error) = after!(TlsAlloc());
        if slot == u32::MAX {
            break error;
        }
        count += 1;
        highest = slot;
        let is_lost = TlsSetValue(slot, core::ptr::without_provenance(slot as usize + 1)) == 0
            || TlsGetValue(slot).addr() != slot as usize + 1;
        if is_lost {
            say!("the slot {} doesn't keep its value", slot);
        }
    };
    say!(
        "more than 1,000 slots: {}, the last one: {}, then error {}",
        count > 1000,
        highest,
        error
    );
}

unsafe extern "system" fn returns_5_later(_: *mut c_void) -> u32 {
    Sleep(300);
    5
}
unsafe extern "system" fn exits_with_4(_: *mut c_void) -> u32 {
    ExitProcess(4)
}
/// The first letter of the first word behind the program's name, or 0. No name here has a space in it.
unsafe fn word() -> u16 {
    let mut at = GetCommandLineW();
    let mut quoted = false;
    while *at != 0 && (quoted || *at != u16::from(b' ')) {
        quoted ^= *at == u16::from(b'"');
        at = at.add(1);
    }
    while *at == u16::from(b' ') {
        at = at.add(1);
    }
    *at
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    const ALONE: u16 = b'a' as u16;
    const LAST: u16 = b'l' as u16;
    const OTHER_EXITS: u16 = b'o' as u16;
    unsafe {
        match word() {
            ALONE => ExitThread(3),
            LAST => {
                CloseHandle(start(returns_5_later, null()));
                ExitThread(3)
            }
            OTHER_EXITS => {
                WaitForSingleObject(start(exits_with_4, null()), INFINITE);
                Sleep(INFINITE);
            }
            _ => {}
        }
        begins();
        stacks();
        ends_();
        slots();
        ExitProcess(0);
    }
}

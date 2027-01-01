//! Clean-room x86_64 Windows console fixture asking about 1000 reads that wait in line at a pipe with a name, and one write that has a byte for each: how many of them are
//! over as soon as the last one is, and which byte each has.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! **Why it's asked again.** `pipe_operations` has the same 1000 reads, and counts those that are over as soon as the write is. Nobody promises that they are by then. On Windows they were, and
//! its recording stays as it is. Here the program waits for the end of a read before it counts.
//!
//! Who needs it, in Node v26.15.1 (`deps/uv/src/win/pipe.c`): libuv has one read at a pipe at a time. But whoever has several relies on their order.
//!
//! The case whose answer is known is the first one: a read that waits, and one byte that comes (`pipe_operations.json`).
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. It talks only to itself, over pipes with its own number in their names, which it never
//! prints. It writes no file and starts nothing. Each wait has an end after 30 seconds. If it can't ask something, it says what and ends with 9. Then it's no recording.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::{
    CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, ExitProcess, GetCurrentProcessId, WaitForSingleObject,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 320],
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
#[inline(never)]
unsafe fn writes_line(text: core::fmt::Arguments<'_>) {
    let mut line = Line {
        bytes: [0; 320],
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
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Nothing that this waits for takes so long, in milliseconds.
const TOO_LONG: u32 = 30_000;
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        ExitProcess(9)
    }
}

unsafe fn event(is_set: i32) -> HANDLE {
    let its = CreateEventW(null(), 1, is_set, null());
    needs("an event", !its.is_null());
    its
}

/// How much a pipe holds, as libuv asks for it.
const ROOM: u32 = 65_536;
/// Both sides of a new pipe, as `net` makes them: who writes, and who reads.
#[inline(never)]
unsafe fn pair(nth: u32) -> [HANDLE; 2] {
    let mut name = [0u16; 64];
    let mut len = 0;
    for its in br"\\.\pipe\carrick-" {
        name[len] = u16::from(*its);
        len += 1
    }
    for mut number in [GetCurrentProcessId(), nth] {
        while number > 0 {
            name[len] = u16::from(b'0') + (number % 10) as u16;
            len += 1;
            number /= 10
        }
        name[len] = u16::from(b'-');
        len += 1
    }
    let server = CreateNamedPipeW(
        name.as_ptr(),
        PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
        PIPE_UNLIMITED_INSTANCES,
        ROOM,
        ROOM,
        0,
        null(),
    );
    needs("a pipe", server != INVALID_HANDLE_VALUE);
    let client = CreateFileW(
        name.as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        0,
        null(),
        OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED,
        null_mut(),
    );
    needs("its other side", client != INVALID_HANDLE_VALUE);
    [server, client]
}

/// As many as `pipe_operations` has in line.
const MANY: usize = 1_000;
/// What no read leaves there: the bytes that come are all smaller.
const UNTOUCHED: u8 = 0xee;
/// How often that many are in line.
const ROUNDS: usize = 3;
static mut RECORDS: [[OVERLAPPED; MANY]; ROUNDS] =
    [const { [const { unsafe { zeroed() } }; MANY] }; ROUNDS];
static mut READ: [[u8; MANY]; ROUNDS] = [[UNTOUCHED; MANY]; ROUNDS];
static mut WRITTEN: [u8; MANY] = [0; MANY];
/// Each record and each byte stays where it is up to the program's end.
fn record(round: usize, nth: usize) -> *mut OVERLAPPED {
    (&raw mut RECORDS)
        .cast::<OVERLAPPED>()
        .wrapping_add(round * MANY + nth)
}
fn byte(round: usize, nth: usize) -> *mut u8 {
    (&raw mut READ)
        .cast::<u8>()
        .wrapping_add(round * MANY + nth)
}
/// The byte for the nth read.
fn of_its_place(nth: usize) -> u8 {
    (nth % 200) as u8
}

/// Who of them has an event of its own. The others are told by nobody, as in `pipe_operations`.
#[derive(Clone, Copy, PartialEq)]
enum Hears {
    TheLast,
    All,
}
/// So many reads of one byte wait in line, and then one write has a byte for each.
#[inline(never)]
unsafe fn in_line(round: usize, many: usize, hears: Hears) {
    let [server, client] = pair(round as u32 + 1);
    let mut waits = 0;
    for nth in 0..many {
        let of = record(round, nth);
        if hears == Hears::All || nth == many - 1 {
            (*of).hEvent = event(0)
        }
        let (said, error) = after!(ReadFile(client, byte(round, nth), 1, null_mut(), of));
        waits += usize::from(said == 0 && error == 997)
    }
    say!("  so many wait: {waits}");
    for nth in 0..many {
        (&raw mut WRITTEN)
            .cast::<u8>()
            .add(nth)
            .write_volatile(of_its_place(nth))
    }
    let mut its: OVERLAPPED = zeroed();
    its.hEvent = event(0);
    let mut count = BEFORE;
    let from = (&raw const WRITTEN).cast::<u8>();
    let (said, error) = after!(WriteFile(server, from, many as u32, &mut count, &mut its));
    say!("  a byte comes for each: {said} error {error} count {count}");
    let in_time = WaitForSingleObject(its.hEvent, TOO_LONG) == 0;
    needs("the end of the write", in_time);
    CloseHandle(its.hEvent);

    let last = many - 1;
    let in_time = WaitForSingleObject((*record(round, last)).hEvent, TOO_LONG) == 0;
    say!("  the last read is told: {in_time}");
    counts("    so many are over then", round, many);
    if hears == Hears::All {
        let mut told = 0;
        for nth in 0..many {
            let its = (*record(round, nth)).hEvent;
            // One that nobody tells is enough to know it, and the others needn't be waited for.
            if WaitForSingleObject(its, TOO_LONG) != 0 {
                break;
            }
            told += 1
        }
        say!("  so many are told, from the first on: {told}");
        counts("    so many are over then", round, many)
    }
    let (mut count, its) = (BEFORE, record(round, 0));
    let (said, error) = after!(GetOverlappedResult(client, its, &mut count, 0));
    say!("  the first read: {said} error {error} count {count}");
    for nth in 0..many {
        let its = (*record(round, nth)).hEvent;
        if !its.is_null() {
            CloseHandle(its);
        }
    }
    CloseHandle(server);
    CloseHandle(client);
}
/// Looks at all of them, and waits for none.
#[inline(never)]
unsafe fn counts(question: &str, round: usize, many: usize) {
    let (mut over, mut one, mut right) = (0, 0, 0);
    for nth in 0..many {
        let its = record(round, nth);
        if (&raw const (*its).Internal).read_volatile() == 0 {
            over += 1;
            one += usize::from((&raw const (*its).InternalHigh).read_volatile() == 1);
            right += usize::from(byte(round, nth).read_volatile() == of_its_place(nth))
        }
    }
    say!("{question}: {over}, with 1 byte {one}, and with that of their place {right}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        say!("one read, and it has an event");
        in_line(0, 1, Hears::All);
        say!("1000 reads in line, and only the last one has an event");
        in_line(1, MANY, Hears::TheLast);
        say!("1000 reads in line, and each has an event");
        in_line(2, MANY, Hears::All);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking about a completion port that has
//! no file: which packets come out, in which order, and what each mistake is called.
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
//! It has one thread. `completion_port_threads` asks about several.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null_mut, without_provenance_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetQueuedCompletionStatus, GetQueuedCompletionStatusEx,
    PostQueuedCompletionStatus, OVERLAPPED, OVERLAPPED_ENTRY,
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

/// What nobody writes: each question begins with these, and an answer that still has
/// them is a place that Windows has left alone.
const OLD: u32 = 0xa1a1_a1a1;
const OLD_KEY: usize = 0xb2b2_b2b2;
const OLD_PLACE: usize = 0xc3c3_c3c0;
/// An error that no call here has.
const OLD_ERROR: u32 = 0xd4;

/// Nobody ever looks there: a port gives back the address and nothing else.
fn place(number: usize) -> *mut OVERLAPPED {
    without_provenance_mut(number)
}

/// The answer of a call that says yes or no, and the error that it leaves behind.
struct Did {
    yes: bool,
    error: u32,
}
impl core::fmt::Display for Did {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}, ", self.yes)?;
        if self.error == OLD_ERROR {
            f.write_str("the error as before")
        } else {
            write!(f, "error {}", self.error)
        }
    }
}
unsafe fn did(call: impl FnOnce() -> i32) -> Did {
    SetLastError(OLD_ERROR);
    let yes = call() != 0;
    Did {
        yes,
        error: GetLastError(),
    }
}

unsafe fn post(question: &str, port: HANDLE, bytes: u32, key: usize, at: usize) {
    let did = did(|| PostQueuedCompletionStatus(port, bytes, key, place(at)));
    say!("{}: {}", question, did);
}
/// One packet, or what is there instead.
unsafe fn one(question: &str, port: HANDLE, milliseconds: u32) {
    let (mut bytes, mut key, mut at) = (OLD, OLD_KEY, place(OLD_PLACE));
    let did = did(|| GetQueuedCompletionStatus(port, &mut bytes, &mut key, &mut at, milliseconds));
    say!("{}: {}", question, did);
    say!("  bytes {:#x} key {:#x} at {:#x}", bytes, key, at.addr());
}
/// Several at once. It says how many are gone, and what each of them was.
unsafe fn several(question: &str, port: HANDLE, room: u32, milliseconds: u32) {
    let old = OVERLAPPED_ENTRY {
        lpCompletionKey: OLD_KEY,
        lpOverlapped: place(OLD_PLACE),
        Internal: OLD_PLACE,
        dwNumberOfBytesTransferred: OLD,
    };
    let (mut entries, mut count) = ([old; 4], OLD);
    let did = did(|| {
        GetQueuedCompletionStatusEx(
            port,
            entries.as_mut_ptr(),
            room,
            &mut count,
            milliseconds,
            0,
        )
    });
    say!("{}: {}, count {:#x}", question, did, count);
    for (index, its) in entries.iter().enumerate() {
        if its.lpCompletionKey == OLD_KEY && its.dwNumberOfBytesTransferred == OLD {
            continue;
        }
        say!(
            "  {}: bytes {:#x} key {:#x} at {:#x} internal {:#x}",
            index,
            its.dwNumberOfBytesTransferred,
            its.lpCompletionKey,
            its.lpOverlapped.addr(),
            its.Internal
        );
    }
}

unsafe fn new_port(limit: u32) -> HANDLE {
    CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, limit)
}

unsafe fn makes_ports() {
    let make = |question: &str, file: HANDLE, port: HANDLE, key: usize, limit: u32| {
        let mut made = null_mut();
        let did = did(|| {
            made = CreateIoCompletionPort(file, port, key, limit);
            i32::from(!made.is_null())
        });
        say!("{}: {}", question, did);
        if !made.is_null() && made != port {
            CloseHandle(made);
        }
    };
    let port = new_port(0);
    make("a port", INVALID_HANDLE_VALUE, null_mut(), 0, 0);
    make(
        "a port with a key, for four threads",
        INVALID_HANDLE_VALUE,
        null_mut(),
        5,
        4,
    );
    make(
        "no file, and a port that is there",
        INVALID_HANDLE_VALUE,
        port,
        0,
        0,
    );
    make(
        "a file that isn't one",
        without_provenance_mut(0x7ff0),
        port,
        0,
        0,
    );
    make("no file at all", null_mut(), null_mut(), 0, 0);
    say!("closed: {}", did(|| CloseHandle(port)));
    say!("closed once more: {}", did(|| CloseHandle(port)));
}

unsafe fn packets() {
    let port = new_port(1);
    one("nothing is there", port, 0);
    several("nothing is there, for several", port, 4, 0);
    one("nothing comes for 30 ms", port, 30);
    several("nothing comes for 30 ms, for several", port, 4, 30);

    post("the first", port, 1, 0x11, 0x100);
    post(
        "the second, all bits",
        port,
        u32::MAX,
        usize::MAX,
        usize::MAX,
    );
    post("the third, nothing", port, 0, 0, 0);
    one("one", port, 0);
    one("one", port, 0);
    one("one, and it's empty", port, 0);
    one("none is left", port, 0);

    for number in 1..=6 {
        PostQueuedCompletionStatus(
            port,
            number,
            number as usize * 16,
            place(number as usize * 256),
        );
    }
    several("six are there, room for four", port, 4, 0);
    several("room for one", port, 1, u32::MAX);
    several("room for four", port, 4, 0);
    several("no room", port, 0, 0);

    // More than a page has room for.
    let mut posted = 0u32;
    while posted < 1000 && PostQueuedCompletionStatus(port, posted, 0, null_mut()) != 0 {
        posted += 1;
    }
    let mut in_order = 0u32;
    loop {
        let (mut bytes, mut key, mut at) = (OLD, OLD_KEY, place(OLD_PLACE));
        if GetQueuedCompletionStatus(port, &mut bytes, &mut key, &mut at, 0) == 0 {
            break;
        }
        in_order += u32::from(bytes == in_order);
    }
    say!("{} posted, {} came in order", posted, in_order);

    post("one that nobody takes", port, 1, 1, 1);
    say!("closed with it: {}", did(|| CloseHandle(port)));
    post("to a closed port", port, 1, 1, 1);
    one("from a closed port", port, 0);
    several("from a closed port, for several", port, 4, 0);
}

unsafe fn other_handles() {
    let output = GetStdHandle(STD_OUTPUT_HANDLE);
    for (question, handle) in [
        ("null", null_mut()),
        ("the output", output),
        // This process.
        ("-1", INVALID_HANDLE_VALUE),
    ] {
        say!("a handle that is no port: {}", question);
        post("  post", handle, 1, 1, 1);
        one("  one", handle, 0);
        several("  several", handle, 4, 0);
    }
}

/// Whoever gives no place for an answer. The first three can be read before anything is taken.
unsafe fn no_places() {
    let port = new_port(0);
    PostQueuedCompletionStatus(port, 7, 7, place(0x700));
    let mut count = OLD;
    let nothing = did(|| GetQueuedCompletionStatusEx(port, null_mut(), 4, &mut count, 0, 0));
    say!(
        "several, and no place for them: {}, count {:#x}",
        nothing,
        count
    );
    one("is it still there", port, 0);
    CloseHandle(port);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        makes_ports();
        packets();
        other_handles();
        no_places();
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

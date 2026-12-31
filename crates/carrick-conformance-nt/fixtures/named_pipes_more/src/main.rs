//! Clean-room x86_64 Windows console fixture asking what `named_pipes` has left open about pipes with a name: what a server can do before anybody has come, what
//! it hears of somebody who has written and gone, how long `WaitNamedPipeW` waits if nobody says how long, what comes first if a pipe is taken and the direction
//! is wrong too, and what somebody hears who waits for a name that goes and comes again.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: our own kernel, before somebody writes these calls there. Node makes and opens its pipes with the same flags (`named_pipes`).
//!
//! Each question has a pipe of its own with a name of its own. **What it never prints:** its own number, which is in each name, and so no name, and no time. Of
//! a time it says only whether it's below or above a bound that is far from both answers that there can be.
//!
//! With a letter behind its name (`named_pipes_more b`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. Nothing hangs on who is faster: whatever has to
//! happen first has happened. Whether something waits is looked at after a second.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED,
    FILE_READ_ATTRIBUTES, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND, WRITE_DAC,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PeekNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcessId, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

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
/// Whatever can go on has done so by then, in milliseconds.
const A_WHILE: u32 = 1_000;
/// Nothing that this waits for takes so long.
const TOO_LONG: u32 = 30_000;
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        ExitProcess(9)
    }
}

/// A name of a pipe, with a zero behind it: the program's own number, so that no other run has the same one, and a number of its own.
struct Name([u16; 64]);
impl Name {
    #[inline(never)]
    unsafe fn new() -> Name {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let mut its = [0; 64];
        let mut len = 0;
        for one in br"\\.\pipe\carrick-more-" {
            its[len] = u16::from(*one);
            len += 1
        }
        for mut number in [GetCurrentProcessId(), COUNT.fetch_add(1, SeqCst) + 1] {
            while number > 0 {
                its[len] = u16::from(b'0') + (number % 10) as u16;
                len += 1;
                number /= 10
            }
            its[len] = u16::from(b'-');
            len += 1
        }
        Name(its)
    }
    fn w(&self) -> *const u16 {
        self.0.as_ptr()
    }
}
const SIZE: u32 = 65_536;
const ALL: u32 = PIPE_UNLIMITED_INSTANCES;
const FIRST: u32 = FILE_FLAG_FIRST_PIPE_INSTANCE;
/// How `net` makes its pipes, but for the time that somebody waits who doesn't say how long.
unsafe fn makes_with(name: &Name, how: u32, most: u32, time: u32) -> HANDLE {
    let bytes = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT;
    CreateNamedPipeW(
        name.w(),
        how | WRITE_DAC,
        bytes,
        most,
        SIZE,
        SIZE,
        time,
        null(),
    )
}
/// A new one. Nothing can be asked without it.
#[inline(never)]
unsafe fn new(name: &Name, how: u32, most: u32) -> HANDLE {
    let its = makes_with(name, how | FIRST, most, 0);
    needs("a pipe", is(its));
    its
}
const RECORDS: u32 = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;
const ONLY_READS: u32 = GENERIC_READ | FILE_WRITE_ATTRIBUTES;
const ONLY_WRITES: u32 = GENERIC_WRITE | FILE_READ_ATTRIBUTES;
unsafe fn opens(name: &Name, rights: u32) -> HANDLE {
    let flags = FILE_FLAG_OVERLAPPED;
    CreateFileW(
        name.w(),
        rights,
        0,
        null(),
        OPEN_EXISTING,
        flags,
        null_mut(),
    )
}
/// The other side. Nothing can be asked without it.
#[inline(never)]
unsafe fn comes(name: &Name, rights: u32) -> HANDLE {
    let its = opens(name, rights);
    needs("the other side", is(its));
    its
}
fn is(handle: HANDLE) -> bool {
    handle != INVALID_HANDLE_VALUE
}
/// Says whether there is a handle, and gives it back.
unsafe fn says(question: &str, (handle, error): (HANDLE, u32)) -> HANDLE {
    say!("{question}: {} error {error}", is(handle));
    handle
}
unsafe fn closes(all: &[HANDLE]) {
    for its in all {
        if is(*its) {
            CloseHandle(*its);
        }
    }
}
unsafe fn event() -> HANDLE {
    let its = CreateEventW(null(), 1, 0, null());
    needs("an event", !its.is_null());
    its
}
unsafe fn record(event: HANDLE) -> OVERLAPPED {
    let mut its: OVERLAPPED = zeroed();
    its.hEvent = event;
    its
}

/// What became of an operation that goes on after its call.
enum Became {
    Refused(u32),
    Over { at_once: bool, count: u32 },
    Failed(u32),
    Waits,
}
impl core::fmt::Display for Became {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Became::Refused(error) => write!(to, "0 error {error}"),
            Became::Over {
                at_once: true,
                count,
            } => write!(to, "1 count {count}"),
            Became::Over { count, .. } => write!(to, "0 error 997, later 1 count {count}"),
            Became::Failed(error) => write!(to, "0 error 997, later 0 error {error}"),
            Became::Waits => write!(to, "0 error 997, and it waits"),
        }
    }
}
/// Waits so long for an operation of a handle that was made for such ones, and then takes it back.
#[inline(never)]
unsafe fn does(handle: HANDLE, limit: u32, call: impl FnOnce(*mut OVERLAPPED) -> i32) -> Became {
    let done = event();
    let mut its = record(done);
    let (good, error) = after!(call(&mut its));
    let mut count = 0;
    let became = if good == 0 && error != 997 {
        Became::Refused(error)
    } else if WaitForSingleObject(done, limit) != 0 {
        CancelIoEx(handle, &its);
        GetOverlappedResult(handle, &its, &mut count, 1);
        Became::Waits
    } else if GetOverlappedResult(handle, &its, &mut count, 0) != 0 {
        Became::Over {
            at_once: good != 0,
            count,
        }
    } else {
        Became::Failed(GetLastError())
    };
    CloseHandle(done);
    became
}
#[inline(never)]
unsafe fn reads(handle: HANDLE, to: &mut [u8], limit: u32) -> Became {
    does(handle, limit, |its| {
        ReadFile(handle, to.as_mut_ptr(), to.len() as u32, null_mut(), its)
    })
}
#[inline(never)]
unsafe fn writes(handle: HANDLE, what: &[u8]) -> Became {
    does(handle, A_WHILE, |its| {
        WriteFile(handle, what.as_ptr(), what.len() as u32, null_mut(), its)
    })
}

#[inline(never)]
unsafe fn connects(handle: HANDLE, limit: u32) -> Became {
    does(handle, limit, |its| ConnectNamedPipe(handle, its))
}
#[inline(never)]
unsafe fn peeks(question: &str, handle: HANDLE) {
    let mut there = BEFORE;
    let none = null_mut();
    let (said, error) = after!(PeekNamedPipe(
        handle,
        none,
        0,
        none.cast(),
        &mut there,
        none.cast()
    ));
    say!("{question}: {said} error {error}, {there} bytes are there")
}

/// What a call of another thread does that has no record.
#[derive(Clone, Copy)]
enum Does {
    Reads,
    /// A read with no room for a byte.
    ReadsNothing,
    Writes,
    Connects,
    /// It waits for the name so long.
    Waits(u32),
}
struct Another<'a> {
    does: Does,
    handle: HANDLE,
    name: &'a Name,
    begins: HANDLE,
    said: i32,
    error: u32,
    count: u32,
}
unsafe extern "system" fn another(its: *mut c_void) -> u32 {
    let its = &mut *its.cast::<Another>();
    let mut bytes = *b"hello";
    let (at, count) = (bytes.as_mut_ptr(), &raw mut its.count);
    SetEvent(its.begins);
    let (said, error) = after!(match its.does {
        Does::Reads => ReadFile(its.handle, at, 5, count, null_mut()),
        Does::ReadsNothing => ReadFile(its.handle, at, 0, count, null_mut()),
        Does::Writes => WriteFile(its.handle, at, 5, count, null_mut()),
        Does::Connects => ConnectNamedPipe(its.handle, null_mut()),
        Does::Waits(limit) => WaitNamedPipeW(its.name.w(), limit),
    });
    its.said = said;
    its.error = error;
    0
}
/// Another thread makes this call. If it still waits after a second, `then` happens, and that ends it.
#[inline(never)]
unsafe fn by_another(question: &str, does: Does, handle: HANDLE, name: &Name, then: impl FnOnce()) {
    let begins = event();
    let mut its = Another {
        does,
        handle,
        name,
        begins,
        said: 0,
        error: 0,
        count: BEFORE,
    };
    let place = (&raw mut its).cast::<c_void>();
    let thread = CreateThread(null(), 0, Some(another), place, 0, null_mut());
    needs("a thread", !thread.is_null());
    needs("its beginning", WaitForSingleObject(begins, TOO_LONG) == 0);
    let waits = WaitForSingleObject(thread, A_WHILE) != 0;
    then();
    let is_over = WaitForSingleObject(thread, TOO_LONG) == 0;
    needs("its end", is_over);
    let its = &raw const its;
    let (said, error) = (
        (&raw const (*its).said).read_volatile(),
        (&raw const (*its).error).read_volatile(),
    );
    let count = (&raw const (*its).count).read_volatile();
    say!("{question}: it waits {waits}, and in the end {said} error {error} count {count}");
    closes(&[thread, begins])
}

/// Nobody has come yet, and the server reads, writes and looks.
unsafe fn alone() {
    let mut to = [0u8; 8];
    for (when, listens) in [
        ("nobody has come", false),
        ("nobody has come, and the server waits for somebody", true),
    ] {
        say!("{when}");
        for what in 0..5 {
            let own = Name::new();
            let server = new(&own, RECORDS, ALL);
            let done = event();
            let mut waits = record(done);
            if listens {
                let (said, error) = after!(ConnectNamedPipe(server, &mut waits));
                needs("a wait", said == 0 && error == 997);
            }
            match what {
                0 => peeks("  how much is there", server),
                1 => say!(
                    "  a read of 5 bytes: {}",
                    reads(server, &mut to[..5], A_WHILE)
                ),
                2 => say!("  a read of 0 bytes: {}", reads(server, &mut [], A_WHILE)),
                3 => say!("  a write of 0 bytes: {}", writes(server, b"")),
                _ => {
                    say!("  a write of 5 bytes: {}", writes(server, b"hello"));
                    peeks("  how much is there then", server);
                    let client = comes(&own, BOTH);
                    peeks("    somebody comes, and looks how much is there", client);
                    let read = reads(client, &mut to[..5], A_WHILE);
                    say!("    and reads: {read}");
                    say!("    the server writes again: {}", writes(server, b"hello"));
                    closes(&[client])
                }
            }
            closes(&[server]);
            // The record stays here until its wait is over.
            needs(
                "the end of a wait",
                !listens || WaitForSingleObject(done, TOO_LONG) == 0,
            );
            closes(&[done])
        }
    }
    say!("nobody has come, and the server has no records");
    for (what, does) in [
        ("  a read of 5 bytes", Does::Reads),
        ("  a read of 0 bytes", Does::ReadsNothing),
        ("  a write of 5 bytes", Does::Writes),
    ] {
        let own = Name::new();
        let server = new(&own, PIPE_ACCESS_DUPLEX, ALL);
        // Whatever waits ends with the other side.
        by_another(what, does, server, &own, || closes(&[comes(&own, BOTH)]));
        closes(&[server])
    }
}

/// Somebody has come and gone before the server asks.
unsafe fn gone() {
    let mut to = [0u8; 8];
    for (when, writes_first, goes) in [
        ("somebody has come and written 5 bytes", true, false),
        ("somebody has come and gone", false, true),
        ("somebody has come, written 5 bytes and gone", true, true),
    ] {
        let own = Name::new();
        let server = new(&own, RECORDS, ALL);
        let client = comes(&own, BOTH);
        if writes_first {
            let written = writes(client, b"hello");
            needs("a write", matches!(written, Became::Over { count: 5, .. }))
        }
        if goes {
            closes(&[client])
        }
        say!(
            "{when}, and then the server waits: {}",
            connects(server, A_WHILE)
        );
        peeks("  how much is there", server);
        let limit = A_WHILE;
        say!("  it reads: {}", reads(server, &mut to[..5], limit));
        say!("  it waits again: {}", connects(server, limit));
        say!("  it reads again: {}", reads(server, &mut to[..5], limit));
        say!("  it writes: {}", writes(server, b"hello"));
        let next = says("  somebody else comes", after!(opens(&own, BOTH)));
        closes(&[next, server]);
        if !goes {
            closes(&[client])
        }
    }
    for (when, how, rights) in [
        (
            "the server only writes, and somebody who only reads has come and gone",
            PIPE_ACCESS_OUTBOUND,
            ONLY_READS,
        ),
        (
            "the server only reads, and somebody who only writes has come and gone",
            PIPE_ACCESS_INBOUND,
            ONLY_WRITES,
        ),
    ] {
        let own = Name::new();
        let server = new(&own, how | FILE_FLAG_OVERLAPPED, ALL);
        closes(&[comes(&own, rights)]);
        say!(
            "{when}, and then the server waits: {}",
            connects(server, A_WHILE)
        );
        closes(&[server])
    }
    let own = Name::new();
    let server = new(&own, PIPE_ACCESS_DUPLEX, ALL);
    let client = comes(&own, BOTH);
    let written = writes(client, b"hello");
    needs("a write", matches!(written, Became::Over { count: 5, .. }));
    closes(&[client]);
    by_another(
        "somebody has come, written 5 bytes and gone, and then a server without records waits",
        Does::Connects,
        server,
        &own,
        // If it waits, somebody else ends that.
        || closes(&[opens(&own, BOTH)]),
    );
    closes(&[server])
}

/// This number means that the pipe says how long.
const AS_THE_PIPE_SAYS: u32 = 0;
/// This one, that the caller waits for ever.
const FOR_EVER: u32 = u32::MAX;
/// A wait of which the caller hasn't said how long it is.
#[inline(never)]
unsafe fn waits(question: &str, name: &Name) -> u64 {
    let began = GetTickCount64();
    let (said, error) = after!(WaitNamedPipeW(name.w(), AS_THE_PIPE_SAYS));
    let took = GetTickCount64() - began;
    say!(
        "{question}: {said} error {error}, it took 2,900 ms at least {}",
        took >= 2_900
    );
    took
}
/// The same for a pipe that is taken. The two times that can be meant are 50 ms, which the page has for a pipe without a time, and 3 seconds.
#[inline(never)]
unsafe fn waits_long(question: &str, name: &Name) {
    let took = waits(question, name);
    say!("    and 30 ms at least {}", took >= 30)
}
/// How long somebody waits for a name.
unsafe fn waiting() {
    const LONG: u32 = 3_000;
    for (which, time) in [("a time of 3 seconds", LONG), ("no time of its own", 0)] {
        let own = Name::new();
        let server = makes_with(&own, RECORDS | FIRST, ALL, time);
        needs("a pipe", is(server));
        say!("a pipe with {which}");
        waits("  it's free, and somebody waits as long as it says", &own);
        let client = comes(&own, BOTH);
        waits_long("  it's taken, and somebody waits as long as it says", &own);
        let (said, error) = after!(WaitNamedPipeW(own.w(), 1));
        say!("  somebody waits for 1 ms: {said} error {error}");
        let mut next = INVALID_HANDLE_VALUE;
        by_another(
            "  somebody waits for ever, and a new one comes",
            Does::Waits(FOR_EVER),
            server,
            &own,
            || {
                next = makes_with(&own, RECORDS, ALL, time);
                needs("a second pipe", is(next))
            },
        );
        let second = comes(&own, BOTH);
        by_another(
            "  somebody waits for ever, and all servers go",
            Does::Waits(FOR_EVER),
            server,
            &own,
            || closes(&[server, next]),
        );
        waits("  nobody has the name any more", &own);
        closes(&[client, second])
    }
    // The time of the first one, or of the last?
    for (which, first, second) in [
        ("the first has 3 seconds, and the second none", LONG, 0),
        ("the first has none, and the second 3 seconds", 0, LONG),
    ] {
        let own = Name::new();
        let one = makes_with(&own, RECORDS | FIRST, ALL, first);
        needs("a pipe", is(one));
        let two = says(which, after!(makes_with(&own, RECORDS, ALL, second)));
        needs("a second pipe", is(two));
        let clients = [comes(&own, BOTH), comes(&own, BOTH)];
        waits_long(
            "  both are taken, and somebody waits as long as they say",
            &own,
        );
        closes(&[one]);
        waits_long("  the first has gone, and somebody waits again", &own);
        closes(&[two, clients[0], clients[1]])
    }
}

/// All are taken, and somebody comes who couldn't have one anyway.
unsafe fn wrong_way() {
    for (server_does, how, right, wrong) in [
        (
            "a server that only reads",
            PIPE_ACCESS_INBOUND,
            ONLY_WRITES,
            ONLY_READS,
        ),
        (
            "a server that only writes",
            PIPE_ACCESS_OUTBOUND,
            ONLY_READS,
            ONLY_WRITES,
        ),
    ] {
        let own = Name::new();
        let server = new(&own, how | FILE_FLAG_OVERLAPPED, ALL);
        say!("{server_does}");
        let client = says(
            "  somebody comes in the right direction",
            after!(opens(&own, right)),
        );
        for (who, rights) in [
            ("in the right direction", right),
            ("in the wrong one", wrong),
            ("in both", BOTH),
        ] {
            let next = after!(opens(&own, rights));
            say!(
                "  it's taken, and somebody comes {who}: {} error {}",
                is(next.0),
                next.1
            );
            closes(&[next.0])
        }
        closes(&[client, server])
    }
}

/// The name goes and comes again while somebody waits for it.
unsafe fn comes_again() {
    for (when, client_goes) in [
        ("the other side has gone too", true),
        ("the other side is still there", false),
    ] {
        let own = Name::new();
        let server = new(&own, RECORDS, ALL);
        let client = comes(&own, BOTH);
        let mut next = INVALID_HANDLE_VALUE;
        let question = "somebody waits for ever, the server goes, and a new one of that name comes";
        by_another(question, Does::Waits(FOR_EVER), server, &own, || {
            if client_goes {
                closes(&[client])
            }
            closes(&[server]);
            next = new(&own, RECORDS, ALL)
        });
        say!("  {when}");
        let (said, error) = after!(WaitNamedPipeW(own.w(), 1));
        say!("  a new wait: {said} error {error}");
        closes(&[says("  somebody comes", after!(opens(&own, BOTH))), next]);
        if !client_goes {
            closes(&[client])
        }
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'a', alone as unsafe fn()),
            (b'g', gone),
            (b't', waiting),
            (b'd', wrong_way),
            (b'n', comes_again),
        ] {
            if only.is_none_or(|its| its == letter) {
                part()
            }
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

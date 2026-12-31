//! Clean-room x86_64 Windows console fixture asking four small things that Node needs: a text of a code page with a place for "was a letter replaced", the
//! words for an error in bytes, a program by its number that isn't one's own child, and shared memory that nobody has made.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Node (`src/api/exceptions.cc` and `src/node_process_methods.cc`, MIT licence) and libuv (`src/win/error.c`, `src/win/dl.c` and
//! `src/win/process.c`, MIT licence). `uv_kill` opens any program by its number, to end it or to see whether it's there. `process._debugProcess` opens
//! shared memory with a name. Both take the words for an error from `FormatMessageA`, into a block that the function gives.
//!
//! The words of Windows are never printed, only how many there are and what they end with. No number of a program is printed either.
//!
//! It starts itself, and nothing else. A child says nothing on the output. It sends the first program what it saw through a pipe, and then waits until it's
//! told to end. It gives up after a minute, so none stays behind.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. With a letter behind its name it asks only one
//! part: `c`, `w`, `p` or `m`.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, SetHandleInformation, SetLastError, HANDLE,
    HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Globalization::WideCharToMultiByte;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    FormatMessageA, FormatMessageW, FORMAT_MESSAGE_ALLOCATE_BUFFER as ALLOCATES,
    FORMAT_MESSAGE_ARGUMENT_ARRAY as FROM_A_LIST, FORMAT_MESSAGE_FROM_STRING as FROM_TEXT,
    FORMAT_MESSAGE_FROM_SYSTEM as FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS as PUTS_NOTHING_IN,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Memory::OpenFileMappingW;
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, CreateProcessW, ExitProcess, GetCurrentProcess,
    GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, GetExitCodeProcess, OpenProcess,
    SetEvent, TerminateProcess, WaitForSingleObject, PROCESS_BASIC_INFORMATION,
    PROCESS_CREATE_THREAD, PROCESS_INFORMATION, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE, STARTUPINFOW,
};

/// One line of text, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Line {
    const fn empty() -> Line {
        Line {
            bytes: [0; 256],
            len: 0,
        }
    }
    fn text(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("?")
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
/// Only the first program writes.
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line::empty();
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line.bytes.as_ptr(), line.len as u32, &mut written, null_mut());
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// How long to wait for something that is likely to happen. It comes much sooner.
const TOO_LONG: u32 = 20_000;
/// When a child gives up by itself.
const A_MINUTE: u32 = 60_000;
/// What a child ends with that has been told to, one that gave up, and one that was ended.
const TOLD: u32 = 5;
const GAVE_UP: u32 = 99;
const ENDED: u32 = 7;

/// This can't be asked here, so there is no recording.
unsafe fn not_asked(what: &str) -> ! {
    say!("can't be asked: {}", what);
    ExitProcess(9)
}
fn wide<const N: usize>(text: &[u8]) -> [u16; N] {
    let mut its = [0; N];
    for (to, from) in its[..N - 1].iter_mut().zip(text) {
        *to = u16::from(*from)
    }
    its
}

// A text becomes narrow, and somebody asks whether a letter was replaced.

/// `CP_ACP`, `CP_OEMCP`, `CP_THREAD_ACP` and UTF-8.
const PAGES: [u32; 4] = [0, 1, 3, 65001];
/// None, `WC_NO_BEST_FIT_CHARS`, `WC_ERR_INVALID_CHARS`, and one that nobody has.
const HOW: [u32; 4] = [0, 0x400, 0x80, 1];

unsafe fn narrows(what: &str, page: u32, how: u32, text: &[u16], room: usize, instead: bool) {
    const MARK: &[u8] = b"?\0";
    let mut to = [0x2du8; 6];
    let mut was = 7;
    let mark = if instead { MARK.as_ptr() } else { null() };
    SetLastError(BEFORE);
    let count = WideCharToMultiByte(
        page,
        how,
        text.as_ptr(),
        text.len() as i32,
        if room == 0 {
            null_mut()
        } else {
            to.as_mut_ptr()
        },
        room as i32,
        mark,
        &mut was,
    );
    say!(
        "  {}, flags {:#x}: {} error {}, replaced {}, {:x?}",
        what,
        how,
        count,
        GetLastError(),
        was,
        to
    )
}
unsafe fn texts() {
    const GOOD: &[u16] = &[0x61, 0xe9, 0x62];
    const HALF: &[u16] = &[0x61, 0xd800, 0x62];
    for page in PAGES {
        say!("code page {}, and whether a letter was replaced", page);
        for how in HOW {
            narrows("a good text", page, how, GOOD, 6, false);
            narrows("half of a pair", page, how, HALF, 6, false);
        }
        narrows("how much room for a good text", page, 0x400, GOOD, 0, false);
        narrows(
            "how much room for half of a pair",
            page,
            0x400,
            HALF,
            0,
            false,
        );
        narrows("too little room", page, 0x400, GOOD, 2, false);
        narrows("half of a pair, and a mark for it", page, 0, HALF, 6, true);
        narrows("nothing", page, 0x400, &[], 6, false);
    }
}

// The words for an error, in bytes.

const ROOM: usize = 512;
const ENGLISH: u32 = 0x409;
/// `MAKELANGID(LANG_NEUTRAL, SUBLANG_DEFAULT)`, as libuv and Node pass it.
const ANY: u32 = 0x400;
const QUIET: u32 = FROM_SYSTEM | PUTS_NOTHING_IN;

/// How a text ends: its last three letters.
fn end(its: &[u8]) -> [u8; 3] {
    let last = |back: usize| its.len().checked_sub(back).map_or(0, |at| its[at]);
    [last(3), last(2), last(1)]
}
unsafe fn words(question: &str, how: u32, code: u32, language: u32, room: usize) {
    let mut to = [0x2du8; ROOM];
    SetLastError(BEFORE);
    let got = FormatMessageA(
        how,
        null(),
        code,
        language,
        to.as_mut_ptr(),
        room as u32,
        null(),
    ) as usize;
    let error = GetLastError();
    let mut same = [0x2du16; ROOM];
    let wide = FormatMessageW(
        how,
        null(),
        code,
        language,
        same.as_mut_ptr(),
        room as u32,
        null(),
    ) as usize;
    if got == 0 {
        say!(
            "{} {}: none, error {}, there is {:#x}, and W has {}",
            question,
            code,
            error,
            to[0],
            wide
        );
        return;
    }
    let is_same = to.iter().zip(same).all(|(a, b)| u16::from(*a) == b);
    say!(
        "{} {}: {} bytes, error {}, the last three are {:x?}, behind them {:#x}, the same as W's {}",
        question,
        code,
        got,
        error,
        end(&to[..got]),
        to[got],
        is_same
    );
}
unsafe fn letters(its: *const u8) -> usize {
    (0..ROOM).take_while(|&at| *its.add(at) != 0).count()
}
/// Into a block that the function gives.
unsafe fn in_a_block(question: &str, code: u32, language: u32, least: u32) {
    let mut made = 0x10 as *mut u8;
    SetLastError(BEFORE);
    let got = FormatMessageA(
        QUIET | ALLOCATES,
        null(),
        code,
        language,
        (&raw mut made).cast(),
        least,
        null(),
    );
    let error = GetLastError();
    let mut same = 0x10 as *mut u16;
    SetLastError(BEFORE);
    let wide = FormatMessageW(
        QUIET | ALLOCATES,
        null(),
        code,
        language,
        (&raw mut same).cast(),
        least,
        null(),
    );
    let its = GetLastError();
    if got == 0 {
        let place = |at: usize| {
            if at == 0x10 {
                "as before"
            } else {
                "null or another"
            }
        };
        say!(
            "{} {}: none, error {}, the place is {}. W: {} error {}, the place is {}",
            question,
            code,
            error,
            place(made.addr()),
            wide,
            its,
            place(same.addr())
        );
        return;
    }
    let text = core::slice::from_raw_parts(made, letters(made));
    say!(
        "{} {}: {} bytes, error {}, up to the zero {}, they end with {:x?}, W: {} error {}, given back {} {}",
        question,
        code,
        got,
        error,
        text.len(),
        end(text),
        wide,
        its,
        LocalFree(made.cast()).is_null(),
        LocalFree(same.cast()).is_null()
    );
}
/// These words are our own.
unsafe fn from_us(question: &str, how: u32, text: &[u8], list: &[usize]) {
    let mut made: *mut u8 = null_mut();
    SetLastError(BEFORE);
    let got = FormatMessageA(
        how | FROM_TEXT | FROM_A_LIST | ALLOCATES,
        text.as_ptr().cast(),
        0,
        0,
        (&raw mut made).cast(),
        0,
        list.as_ptr().cast(),
    );
    let error = GetLastError();
    let its = if made.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(made, letters(made))
    };
    say!(
        "{}: {} bytes, error {}, there {}, `{}`",
        question,
        got,
        error,
        !made.is_null(),
        core::str::from_utf8(its)
            .unwrap_or("not UTF-8")
            .escape_debug()
    );
    LocalFree(made.cast());
}
unsafe fn errors() {
    for code in [
        0,
        1,
        2,
        5,
        6,
        87,
        126,
        193,
        487,
        1813,
        9999,
        0xc000_0005,
        0x8007_0002,
    ] {
        words("in English, error", QUIET, code, ENGLISH, ROOM);
    }
    for code in [2, 9999] {
        words("in the user's language, error", QUIET, code, ANY, ROOM);
        words("in any language, error", QUIET, code, 0, ROOM);
        words("in German, error", QUIET, code, 0x407, ROOM);
        words(
            "in a language that nobody has, error",
            QUIET,
            code,
            0x3ff,
            ROOM,
        );
    }
    words("with little room, error", QUIET, 2, ENGLISH, 5);
    words(
        "with room for all but the zero, error",
        QUIET,
        2,
        ENGLISH,
        44,
    );
    words("with room for the zero too, error", QUIET, 2, ENGLISH, 45);
    words("with no room, error", QUIET, 2, ENGLISH, 0);
    words("on one line, error", QUIET | 0xff, 2, ENGLISH, ROOM);
    words("from nowhere, error", PUTS_NOTHING_IN, 2, ENGLISH, ROOM);
    let mut to = [0u8; ROOM];
    let got = FormatMessageA(
        QUIET,
        null(),
        193,
        ENGLISH,
        to.as_mut_ptr(),
        ROOM as u32,
        null(),
    );
    let has = to[..got as usize].windows(2).any(|its| its == b"%1");
    say!("the words for error 193 have a place for a name: {}", has);

    in_a_block("in a block, as Node asks, error", 2, ANY, 0);
    in_a_block("in a block, as libuv asks, error", 126, ENGLISH, 0);
    in_a_block("in a block of 300 at least, error", 2, ENGLISH, 300);
    in_a_block("in a block, error", 9999, ANY, 0);
    in_a_block("in a block, in German, error", 2, 0x407, 0);

    let name = c"a.node".as_ptr() as usize;
    from_us("a number put in", 0, b"error: %1!d!\0", &[-5isize as usize]);
    from_us("a name put in", 0, b"%1 is bad\0", &[name]);
    from_us("  said to be bytes", 0, b"%1!s! is bad\0", &[name]);
    from_us("  twice, with a number", 0, b"%1 %2!u! %1\0", &[name, 12]);
    from_us("nothing put in", PUTS_NOTHING_IN, b"%1 is bad\0", &[name]);
    from_us(
        "a letter of two bytes",
        0,
        b"\xc3\xa9 %1\0",
        &[c"\u{e9}".as_ptr() as usize],
    );
    from_us("a line's end", 0, b"one\r\ntwo%nthree%%\0", &[0]);
    from_us("no words", 0, b"\0", &[0]);
}

// Programs by their numbers.

/// What libuv asks for in `uv_kill`.
const AS_LIBUV: u32 = PROCESS_TERMINATE | PROCESS_QUERY_INFORMATION | PROCESS_SYNCHRONIZE;
/// What Node asks for in `process._debugProcess`.
const AS_NODE: u32 = PROCESS_CREATE_THREAD
    | PROCESS_QUERY_INFORMATION
    | PROCESS_VM_OPERATION
    | PROCESS_VM_WRITE
    | PROCESS_VM_READ;

/// What a program sees of another one by its number.
#[repr(C)]
#[derive(Clone, Copy)]
struct Seen {
    opened: u32,
    error: u32,
    /// Its exit code so far, and what a wait for no time says.
    code: u32,
    waited: u32,
    /// `process._debugProcess` could open it.
    for_node: u32,
}
impl core::fmt::Display for Seen {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.opened == 0 {
            return write!(to, "no, error {}, for Node {}", self.error, self.for_node);
        }
        write!(
            to,
            "yes, error {}, its code is {}, a wait says {}, for Node {}",
            self.error, self.code, self.waited, self.for_node
        )
    }
}
unsafe fn sees(number: u32) -> Seen {
    SetLastError(BEFORE);
    let its = OpenProcess(AS_LIBUV, 0, number);
    let mut seen = Seen {
        opened: (!its.is_null()).into(),
        error: GetLastError(),
        code: BEFORE,
        waited: BEFORE,
        for_node: 0,
    };
    if !its.is_null() {
        GetExitCodeProcess(its, &mut seen.code);
        seen.waited = WaitForSingleObject(its, 0);
        CloseHandle(its);
    }
    let its = OpenProcess(AS_NODE, 0, number);
    if !its.is_null() {
        seen.for_node = 1;
        CloseHandle(its);
    }
    seen
}

/// What a program says of itself: how it stands, its number and the number of the one that has started it.
#[derive(Clone, Copy)]
struct Basics {
    status: i32,
    told: u32,
    code: i32,
    number: usize,
    maker: usize,
}
const BASICS: u32 = size_of::<PROCESS_BASIC_INFORMATION>() as u32;
unsafe fn basics(of: HANDLE, class: i32, len: u32) -> Basics {
    // Longer than the record, for a length that is wrong.
    let mut its: [PROCESS_BASIC_INFORMATION; 2] = zeroed();
    let mut told = BEFORE;
    let to = its.as_mut_ptr().cast();
    let status = NtQueryInformationProcess(of, class, to, len, &mut told);
    Basics {
        status,
        told,
        code: its[0].ExitStatus,
        number: its[0].UniqueProcessId,
        maker: its[0].InheritedFromUniqueProcessId,
    }
}
unsafe fn says_basics(question: &str, of: HANDLE, class: i32, len: u32) {
    let its = basics(of, class, len);
    say!(
        "{}: {:#x}, so many bytes {}, it stands at {:#x}, a number {}, a maker {}",
        question,
        its.status,
        its.told,
        its.code,
        its.number != 0,
        its.maker != 0
    );
}

/// What a child is told. The handles have the same numbers in each program.
#[derive(Clone, Copy)]
struct Told {
    /// It starts another one, which starts none.
    starts: usize,
    /// It looks at the program with this number.
    looks_at: usize,
    /// Where the first program reads.
    to_first: HANDLE,
    /// It ends when this is set.
    go: HANDLE,
    /// The one that it starts ends when this is set.
    next_go: HANDLE,
}
const NUMBERS: usize = 5;
/// What a child sends.
#[repr(C)]
#[derive(Clone, Copy)]
struct Sent {
    number: u32,
    /// The number of the one that has started it, as it hears that itself.
    maker: u32,
    /// The program that it was told about, and itself.
    other: Seen,
    itself: Seen,
}

unsafe fn starts(told: Told) -> PROCESS_INFORMATION {
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
    let mut text = Line::empty();
    let _ = write!(
        text,
        "x {} {} {} {} {}",
        told.starts, told.looks_at, told.to_first as usize, told.go as usize, told.next_go as usize
    );
    let mut line: [u16; 256] = wide(text.text().as_bytes());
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
    child
}
/// The new program. It gives back its exit code.
unsafe fn works([starts_one, looks_at, to_first, go, next_go]: [usize; NUMBERS]) -> u32 {
    let me = Told {
        starts: starts_one,
        looks_at,
        to_first: to_first as HANDLE,
        go: go as HANDLE,
        next_go: next_go as HANDLE,
    };
    let sent = Sent {
        number: GetCurrentProcessId(),
        maker: basics(GetCurrentProcess(), ProcessBasicInformation, BASICS).maker as u32,
        other: sees(me.looks_at as u32),
        itself: sees(GetCurrentProcessId()),
    };
    let (mut written, len) = (0, size_of::<Sent>() as u32);
    WriteFile(
        me.to_first,
        (&raw const sent).cast(),
        len,
        &mut written,
        null_mut(),
    );
    if me.starts != 0 {
        // It looks at the same program: the one that started its own maker.
        let child = starts(Told {
            starts: 0,
            go: me.next_go,
            ..me
        });
        CloseHandle(child.hProcess);
    }
    if WaitForSingleObject(me.go, A_MINUTE) == 0 {
        TOLD
    } else {
        GAVE_UP
    }
}
unsafe fn event() -> HANDLE {
    let its = CreateEventW(null(), 1, 0, null());
    if its.is_null() {
        not_asked("there is no event")
    }
    goes_along(its);
    its
}
unsafe fn goes_along(its: HANDLE) {
    if SetHandleInformation(its, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
        not_asked("a handle can't go along")
    }
}
unsafe fn hears(from: HANDLE) -> Sent {
    let mut sent: Sent = zeroed();
    let (mut read, len) = (0, size_of::<Sent>() as u32);
    if ReadFile(from, (&raw mut sent).cast(), len, &mut read, null_mut()) == 0 || read != len {
        not_asked("a program sends nothing")
    }
    sent
}
unsafe fn ends(its: HANDLE) -> u32 {
    if WaitForSingleObject(its, TOO_LONG) != 0 {
        not_asked("a program doesn't end")
    }
    let mut code = BEFORE;
    GetExitCodeProcess(its, &mut code);
    code
}
/// Another handle of a program that is over, and whether that one ends it.
unsafe fn after_its_end(who: &str, number: u32) {
    say!("{}, by its number after its end: {}", who, sees(number));
    SetLastError(BEFORE);
    let its = OpenProcess(PROCESS_TERMINATE, 0, number);
    if !its.is_null() {
        SetLastError(BEFORE);
        let done = TerminateProcess(its, 8);
        say!("  end it by its number: {} error {}", done, GetLastError());
        CloseHandle(its);
    }
}
unsafe fn numbers() {
    let (mut from, mut to_first) = (null_mut(), null_mut());
    if CreatePipe(&mut from, &mut to_first, null(), 0) == 0 {
        not_asked("there is no pipe")
    }
    goes_along(to_first);
    let (go, next_go, third_go) = (event(), event(), event());
    let me = GetCurrentProcessId();
    say!("itself by its number: {}", sees(me));
    let mine = GetCurrentProcess();
    says_basics("itself", mine, ProcessBasicInformation, BASICS);
    let number = basics(mine, ProcessBasicInformation, BASICS).number;
    say!("  its number is its own: {}", number == me as usize);
    for len in [0, BASICS - 1, BASICS + 1] {
        says_basics("  another length", mine, ProcessBasicInformation, len);
    }
    says_basics("  a question that nobody knows", mine, 9999, BASICS);
    says_basics("no program", null_mut(), ProcessBasicInformation, BASICS);
    let thread = GetCurrentThread();
    says_basics("a thread", thread, ProcessBasicInformation, BASICS);
    let told = Told {
        starts: 1,
        looks_at: me as usize,
        to_first,
        go,
        next_go,
    };
    let child = starts(told);
    let its = hears(from);
    say!("a child finds the one that started it: {}", its.other);
    say!("  and itself: {}", its.itself);
    say!("  it knows who has started it: {}", its.maker == me);
    let grandchild = hears(from);
    say!("a grandchild finds the first one: {}", grandchild.other);
    say!(
        "  its number is another one: {}",
        grandchild.number != its.number
    );
    say!(
        "  it knows who has started it: {}",
        grandchild.maker == its.number
    );
    let number = grandchild.number;
    for (what, access) in [
        ("that may ask", PROCESS_QUERY_INFORMATION),
        ("that may ask a little", PROCESS_QUERY_LIMITED_INFORMATION),
        ("that may only wait", PROCESS_SYNCHRONIZE),
    ] {
        let handle = OpenProcess(access, 0, number);
        let one = basics(handle, ProcessBasicInformation, BASICS);
        say!(
            "the grandchild through a handle {}: {:#x}, its number {}, its maker {}",
            what,
            one.status,
            one.number == number as usize,
            one.maker == its.number as usize
        );
        CloseHandle(handle);
    }
    say!("the first one finds its child: {}", sees(its.number));
    say!("  and its grandchild: {}", sees(number));
    for more in 1..4 {
        say!(
            "  the grandchild's number and {}: {}",
            more,
            sees(number + more)
        );
    }
    say!("a thread's number: {}", sees(GetCurrentThreadId()));
    say!("the number 0: {}", sees(0));
    say!("the number -1: {}", sees(u32::MAX));
    let last = starts(Told {
        starts: 0,
        looks_at: number as usize,
        go: third_go,
        ..told
    });
    say!(
        "a second child finds the first one's: {}",
        hears(from).other
    );
    SetEvent(third_go);
    say!("  it ends with {}", ends(last.hProcess));

    SetEvent(go);
    say!("the child ends with {}", ends(child.hProcess));
    after_its_end("the child", its.number);
    CloseHandle(child.hProcess);
    say!("the grandchild goes on without its maker: {}", sees(number));
    let weak = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, number);
    SetLastError(BEFORE);
    let done = TerminateProcess(weak, ENDED);
    say!(
        "  end it with a handle that only asks: {} error {}",
        done,
        GetLastError()
    );
    let strong = OpenProcess(AS_LIBUV, 0, number);
    let one = basics(strong, ProcessBasicInformation, BASICS);
    say!(
        "  its maker is the same as before: {}",
        one.maker == its.number as usize
    );
    SetLastError(BEFORE);
    let done = TerminateProcess(strong, ENDED);
    say!("  end it as libuv does: {} error {}", done, GetLastError());
    say!("  it ends with {}", ends(strong));
    after_its_end("the grandchild", number);
    let one = basics(strong, ProcessBasicInformation, BASICS);
    say!(
        "  it says of itself {:#x}, and stands at {}",
        one.status,
        one.code
    );
    CloseHandle(strong);
    CloseHandle(weak);
}

// Shared memory that nobody has made.

const READS: u32 = 4;
const NOBODYS: &[u8] = b"carrick-nobody-has-made-this";

unsafe fn opens(question: &str, access: u32, name: *const u16) {
    SetLastError(BEFORE);
    let its = OpenFileMappingW(access, 0, name);
    let error = GetLastError();
    say!("{}: there {}, error {}", question, !its.is_null(), error);
    if !its.is_null() {
        CloseHandle(its);
    }
}
unsafe fn memory() {
    let name: [u16; 64] = wide(NOBODYS);
    opens("a name that nobody has", READS, name.as_ptr());
    opens("  to write", 2, name.as_ptr());
    opens("  for nothing", 0, name.as_ptr());
    let local: [u16; 64] = wide(b"Local\\carrick-nobody-has-made-this");
    opens("  of this session", READS, local.as_ptr());
    opens("a name without letters", READS, wide::<2>(b"").as_ptr());
    opens("no name", READS, null());
    let slash: [u16; 64] = wide(b"nobody\\has\\this");
    opens("a name with a backslash", READS, slash.as_ptr());
    let long = [0x61u16; 300];
    let mut long_name = [0u16; 301];
    long_name[..300].copy_from_slice(&long);
    opens("a name of 300 letters", READS, long_name.as_ptr());
    let mutexs: [u16; 64] = wide(b"carrick-node-again-mutex");
    let mutex = CreateMutexW(null(), 0, mutexs.as_ptr());
    opens("a mutex has the name", READS, mutexs.as_ptr());
    CloseHandle(mutex);
}

/// What stands behind the program's name.
enum Behind {
    Nothing,
    Letter(u8),
    Numbers([usize; NUMBERS]),
}
unsafe fn behind() -> Behind {
    let line: *const u16 = GetCommandLineW();
    let (mut at, mut quoted) = (0, false);
    while *line.add(at) != 0 && (quoted || *line.add(at) != 0x20) {
        quoted ^= *line.add(at) == 0x22;
        at += 1
    }
    while *line.add(at) == 0x20 {
        at += 1
    }
    let first = *line.add(at);
    if first == 0 {
        return Behind::Nothing;
    }
    if !(0x30..0x3a).contains(&first) {
        return Behind::Letter(first as u8);
    }
    let mut all = [0usize; NUMBERS];
    for its in &mut all {
        while (0x30..0x3a).contains(&*line.add(at)) {
            *its = *its * 10 + usize::from(*line.add(at) - 0x30);
            at += 1
        }
        if *line.add(at) == 0x20 {
            at += 1
        }
    }
    Behind::Numbers(all)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let part = match behind() {
            Behind::Numbers(all) => ExitProcess(works(all)),
            Behind::Letter(its) => Some(its),
            Behind::Nothing => None,
        };
        let asked = |its: u8| part.is_none() || part == Some(its);
        if asked(b'c') {
            texts()
        }
        if asked(b'w') {
            errors()
        }
        if asked(b'p') {
            numbers()
        }
        if asked(b'm') {
            memory()
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

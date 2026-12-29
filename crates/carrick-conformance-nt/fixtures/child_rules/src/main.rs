//! Clean-room x86_64 Windows console fixture asking what a program hears of another one that it has started: its exit code, which handles it has, when a
//! pipe that only it had is over, and whether it goes on when whoever started it has gone.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Go's `os/exec`, and with it the tests of Go's own `flag`, `sync`, `testing` and `os`. The functions are those that `syscall` and `os`
//! call there (Go 1.27.5, BSD licence: `src/syscall/exec_windows.go`, `src/os/exec_windows.go`).
//!
//! It starts itself again, and only the first one writes lines. The others say what they saw with their exit code, or through a pipe. A handle's number
//! goes along in the command line. The first one makes many handles before all others, so no number that it hands out is one that a new program has for
//! something of its own.
//!
//! Nothing depends on who is faster: whoever has to wait gets an event or a byte. Where Windows may do a thing sooner or later, it's asked in many
//! rounds, and the line says whether it was the same in all of them.
//!
//! An earlier one also asked whether a program's first thread is over as soon as a wait for the program is. Windows doesn't promise that: in 20 runs of 200
//! programs each it was so for some and not for others, and once the thread's code was still 259 then. So this one waits for the thread too before it asks.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, size_of_val, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, GetLastError, SetHandleInformation,
    SetLastError, DUPLICATE_CLOSE_SOURCE, DUPLICATE_SAME_ACCESS, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, DeleteProcThreadAttributeList, ExitProcess,
    GetCurrentProcess, GetExitCodeProcess, GetExitCodeThread, GetProcessId,
    InitializeProcThreadAttributeList, OpenProcess, SetEvent, Sleep, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject, EXTENDED_STARTUPINFO_PRESENT, INFINITE,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW,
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
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;

unsafe fn gives_up(what: &str) -> ! {
    say!("{}: error {}", what, GetLastError());
    ExitProcess(1)
}
unsafe fn event() -> HANDLE {
    CreateEventW(null(), 1, 0, null())
}
unsafe fn is_set(event: HANDLE) -> bool {
    WaitForSingleObject(event, 0) == 0
}
/// Whoever is started inherits it, if anything is inherited at all.
unsafe fn marked(its: HANDLE) -> HANDLE {
    SetHandleInformation(its, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    its
}
struct Pipe {
    reads: HANDLE,
    writes: HANDLE,
}
unsafe fn pipe() -> Pipe {
    let (mut reads, mut writes) = (null_mut(), null_mut());
    if CreatePipe(&mut reads, &mut writes, null(), 0) == 0 {
        gives_up("no pipe")
    }
    Pipe { reads, writes }
}
/// How many bytes are there, or which error it is.
unsafe fn looks_into(pipe: HANDLE) -> Result<u32, u32> {
    let mut there = 0;
    if PeekNamedPipe(pipe, null_mut(), 0, null_mut(), &mut there, null_mut()) == 0 {
        Err(GetLastError())
    } else {
        Ok(there)
    }
}
unsafe fn reads(pipe: HANDLE, len: u32) -> Result<u32, u32> {
    let (mut to, mut count) = ([0u8; 8], 0);
    if ReadFile(pipe, to.as_mut_ptr(), len, &mut count, null_mut()) == 0 {
        Err(GetLastError())
    } else {
        Ok(count)
    }
}

/// What a new program does. Its line has the letter.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Does {
    Waits = b'w',
    Looks = b'l',
    Speaks = b's',
    Writes = b'p',
    /// It writes, and then somebody has to end it.
    Stays = b'q',
    /// It starts another one and ends.
    Middle = b'm',
    MiddleStays = b'n',
    Later = b'z',
}
/// What a new program is told, and what it gets.
struct Starts<'a> {
    word: Does,
    numbers: [usize; 4],
    inherits: bool,
    /// Only these go along.
    only: Option<&'a [HANDLE]>,
    output: Option<HANDLE>,
}
impl<'a> Starts<'a> {
    fn with(word: Does, numbers: [usize; 4]) -> Starts<'a> {
        Starts {
            word,
            numbers,
            inherits: true,
            only: None,
            output: None,
        }
    }
    unsafe fn starts(&self) -> Result<PROCESS_INFORMATION, u32> {
        let mut path = [0u16; 512];
        GetModuleFileNameW(null_mut(), path.as_mut_ptr(), path.len() as u32);
        let mut line = Line {
            bytes: [0; 256],
            len: 0,
        };
        let _ = write!(line, "c {}", char::from(self.word as u8));
        for number in self.numbers {
            let _ = write!(line, " {:x}", number);
        }
        let mut wide = [0u16; 257];
        for (to, byte) in wide.iter_mut().zip(line.bytes) {
            *to = byte.into()
        }
        let mut how: STARTUPINFOEXW = zeroed();
        how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        if let Some(output) = self.output {
            how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            how.StartupInfo.hStdOutput = output;
        }
        let mut room = [0u64; 32];
        let list = room.as_mut_ptr().cast::<c_void>();
        let mut len = size_of_val(&room);
        if let Some(only) = self.only {
            if InitializeProcThreadAttributeList(list, 1, 0, &mut len) == 0 {
                gives_up("no list")
            }
            let what = PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize;
            let (from, len) = (only.as_ptr().cast(), size_of_val(only));
            if UpdateProcThreadAttribute(list, 0, what, from, len, null_mut(), null()) == 0 {
                gives_up("a list without handles")
            }
            how.lpAttributeList = list;
        }
        let mut child: PROCESS_INFORMATION = zeroed();
        SetLastError(BEFORE);
        let started = CreateProcessW(
            path.as_ptr(),
            wide.as_mut_ptr(),
            null(),
            null(),
            self.inherits.into(),
            EXTENDED_STARTUPINFO_PRESENT,
            null(),
            null(),
            (&raw const how).cast(),
            &mut child,
        );
        let error = GetLastError();
        if self.only.is_some() {
            DeleteProcThreadAttributeList(list)
        }
        if started == 0 {
            Err(error)
        } else {
            Ok(child)
        }
    }
    unsafe fn starts_well(&self) -> PROCESS_INFORMATION {
        match self.starts() {
            Ok(child) => child,
            Err(error) => {
                SetLastError(error);
                gives_up("it can't start another one")
            }
        }
    }
}
unsafe fn code_of(child: &PROCESS_INFORMATION) -> u32 {
    let mut code = BEFORE;
    GetExitCodeProcess(child.hProcess, &mut code);
    code
}
/// Waits for its end, and says what it ended with.
unsafe fn ends(child: &PROCESS_INFORMATION) -> u32 {
    if WaitForSingleObject(child.hProcess, TOO_LONG) != 0 {
        gives_up("it doesn't end")
    }
    code_of(child)
}
unsafe fn closes(child: PROCESS_INFORMATION) {
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
}

/// What everybody hears of the code, while it runs and afterwards.
unsafe fn codes() {
    for (question, code) in [
        ("it ends with 0", 0),
        ("with 5", 5),
        ("with 259, which means that it runs", 259),
        ("with 0xffffffff", u32::MAX),
    ] {
        let go = marked(event());
        let child = Starts::with(Does::Waits, [go as usize, code as usize, 0, 0]).starts_well();
        say!("{}", question);
        SetLastError(BEFORE);
        let mut now = BEFORE;
        let said = GetExitCodeProcess(child.hProcess, &mut now);
        say!(
            "  while it runs: {} error {} code {}, a wait {}",
            said,
            GetLastError(),
            now,
            WaitForSingleObject(child.hProcess, 0)
        );
        SetEvent(go);
        let code = ends(&child);
        let thread = WaitForSingleObject(child.hThread, TOO_LONG);
        let mut threads = BEFORE;
        GetExitCodeThread(child.hThread, &mut threads);
        say!(
            "  after its end: code {:#x}, a wait {}. A longer wait for its thread {}, and then that one's code {:#x}",
            code,
            WaitForSingleObject(child.hProcess, 0),
            thread,
            threads
        );
        SetLastError(BEFORE);
        let ended = TerminateProcess(child.hProcess, 9);
        let error = GetLastError();
        say!(
            "  end it again: {} error {}, and then its code is {:#x}",
            ended,
            error,
            code_of(&child)
        );
        CloseHandle(go);
        closes(child);
    }
    let never = marked(event());
    let child = Starts::with(Does::Waits, [never as usize, 0, 0, 0]).starts_well();
    let number = GetProcessId(child.hProcess);
    say!("it has a number: {}", number == child.dwProcessId);
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let other = OpenProcess(rights, 0, number);
    say!("  another handle by its number: {}", !other.is_null());
    SetLastError(BEFORE);
    let ended = TerminateProcess(other, 6);
    say!(
        "  end it through that one: {} error {}",
        ended,
        GetLastError()
    );
    SetLastError(BEFORE);
    let ended = TerminateProcess(child.hProcess, 6);
    say!(
        "  through the first one: {} error {}",
        ended,
        GetLastError()
    );
    say!("  its code: {}", ends(&child));
    let mut code = BEFORE;
    GetExitCodeProcess(other, &mut code);
    say!(
        "  through the other handle: {}, a wait {}",
        code,
        WaitForSingleObject(other, 0)
    );
    closes(child);
    code = BEFORE;
    let said = GetExitCodeProcess(other, &mut code);
    say!("  the first one is closed: {} code {}", said, code);
    CloseHandle(other);
    CloseHandle(never);
}

/// Three events: one that is marked and in the list, one that is only marked, and one that is only in the list.
unsafe fn handles() {
    for (question, inherits, in_list) in [
        ("everything that is marked", true, 0),
        ("nothing", false, 0),
        ("a list with the marked one", true, 1),
        ("a list with both", true, 2),
        ("a list, and nothing goes along", false, 1),
    ] {
        let three = [marked(event()), marked(event()), event()];
        let some = [three[0], three[2]];
        let starts = Starts {
            inherits,
            only: (in_list > 0).then(|| &some[..in_list]),
            ..Starts::with(
                Does::Looks,
                [three[0] as usize, three[1] as usize, three[2] as usize, 0],
            )
        };
        match starts.starts() {
            Err(error) => say!("{}: it doesn't start, error {}", question, error),
            Ok(child) => {
                let saw = ends(&child);
                let has = |nth: u32| saw >> nth & 1 != 0;
                say!(
                    "{}: marked and first {}, marked {}, not marked {}",
                    question,
                    has(0),
                    has(1),
                    has(2)
                );
                say!(
                    "  they are the same events: {} {} {}",
                    is_set(three[0]),
                    is_set(three[1]),
                    is_set(three[2])
                );
                say!("  marked there too: {} {} {}", has(3), has(4), has(5));
                closes(child)
            }
        }
        for its in three {
            CloseHandle(its);
        }
    }
    for (question, inherits, is_marked, in_list) in [
        ("an output that goes along", true, true, false),
        ("in a list", true, true, true),
        ("nothing goes along", false, true, false),
        ("it isn't marked", true, false, false),
    ] {
        let its = pipe();
        if is_marked {
            marked(its.writes);
        }
        let list = [its.writes];
        let starts = Starts {
            inherits,
            only: in_list.then_some(&list[..]),
            output: Some(its.writes),
            ..Starts::with(Does::Speaks, [its.writes as usize, 0, 0, 0])
        };
        match starts.starts() {
            Err(error) => say!("{}: it doesn't start, error {}", question, error),
            Ok(child) => {
                let saw = ends(&child);
                say!(
                    "{}: its number there is the same {}, a write works {}, and {:?} bytes are there",
                    question,
                    saw & 1 != 0,
                    saw & 2 != 0,
                    looks_into(its.reads)
                );
                closes(child)
            }
        }
        CloseHandle(its.reads);
        CloseHandle(its.writes);
    }
    // As Go makes the handles that go along, and takes them back.
    let (its, us) = (event(), GetCurrentProcess());
    let mut copy = null_mut();
    SetLastError(BEFORE);
    let said = DuplicateHandle(us, its, us, &mut copy, 0, 1, DUPLICATE_SAME_ACCESS);
    let mut flags = BEFORE;
    GetHandleInformation(copy, &mut flags);
    let mut first = BEFORE;
    GetHandleInformation(its, &mut first);
    say!(
        "a copy that goes along: {} error {}, its mark {}, the first one's {}",
        said,
        GetLastError(),
        flags,
        first
    );
    SetLastError(BEFORE);
    let said = DuplicateHandle(
        us,
        copy,
        null_mut(),
        null_mut(),
        0,
        0,
        DUPLICATE_CLOSE_SOURCE,
    );
    say!("  nobody wants another: {} error {}", said, GetLastError());
    SetLastError(BEFORE);
    let there = SetEvent(copy);
    say!(
        "  the copy is still there: {} error {}",
        there,
        GetLastError()
    );
    say!("  and the first one: {}", SetEvent(its));
    CloseHandle(its);
}

const ROUNDS: u32 = 50;
/// The new program alone has the end of a pipe for writing. Is the pipe over as soon as somebody hears that the program has ended?
unsafe fn pipes() {
    for (question, word, threads) in [
        ("it writes and ends", Does::Writes, 0),
        ("with three threads that sleep", Does::Writes, 3),
        ("it's ended from outside", Does::Stays, 0),
        ("the same with three threads", Does::Stays, 3),
    ] {
        let (mut over, mut bytes) = (0, 0);
        for _ in 0..ROUNDS {
            let its = pipe();
            let there = event();
            let list = [marked(its.writes), marked(there)];
            let starts = Starts {
                only: Some(&list),
                ..Starts::with(word, [its.writes as usize, threads, there as usize, 0])
            };
            let child = starts.starts_well();
            CloseHandle(its.writes);
            if word == Does::Stays {
                // It has written, and its threads are there.
                if WaitForSingleObject(there, TOO_LONG) != 0 {
                    gives_up("nothing comes")
                }
                TerminateProcess(child.hProcess, 6);
            }
            if WaitForSingleObject(child.hProcess, TOO_LONG) != 0 {
                gives_up("it doesn't end")
            }
            // What it has written stays until somebody reads it. The pipe is over behind that.
            while let Ok(1..) = looks_into(its.reads) {
                bytes += reads(its.reads, 8).unwrap_or(0)
            }
            over += u32::from(looks_into(its.reads) == Err(109));
            closes(child);
            CloseHandle(its.reads);
            CloseHandle(there);
        }
        say!(
            "{}: the pipe is over in all rounds {}, in none {}",
            question,
            over == ROUNDS,
            over == 0
        );
        say!("  nothing that it wrote is lost: {}", bytes == 3 * ROUNDS);
    }
}

/// The second program starts a third one and ends. Only when it has gone, the first one lets the third one go on.
unsafe fn outlives() {
    for (question, word) in [
        ("whoever started it has ended", Does::Middle),
        ("and was ended from outside", Does::MiddleStays),
    ] {
        let (its, go) = (pipe(), marked(event()));
        let child = Starts::with(word, [marked(its.writes) as usize, go as usize, 0, 0]);
        let child = child.starts_well();
        CloseHandle(its.writes);
        // The third one says that it's there.
        let there = reads(its.reads, 1);
        if word == Does::MiddleStays {
            TerminateProcess(child.hProcess, 6);
        }
        let code = ends(&child);
        say!(
            "{}: code {}, the third one was there {:?}",
            question,
            code,
            there
        );
        say!("  its pipe isn't over: {:?}", looks_into(its.reads));
        SetEvent(go);
        say!("  it goes on and writes: {:?}", reads(its.reads, 8));
        say!("  and then it's over: {:?}", reads(its.reads, 8));
        closes(child);
        CloseHandle(its.reads);
        CloseHandle(go);
    }
}

unsafe extern "system" fn sleeps(_: *mut c_void) -> u32 {
    Sleep(INFINITE);
    0
}
unsafe fn writes(to: HANDLE, len: u32) -> bool {
    let mut count = 0;
    WriteFile(to, b"abc".as_ptr(), len, &mut count, null_mut()) != 0
}
/// The others. None of them writes a line.
unsafe fn does(word: Does, [first, second, third, _]: [usize; 4]) -> ! {
    let handle = |number: usize| number as HANDLE;
    match word {
        Does::Waits => {
            WaitForSingleObject(handle(first), INFINITE);
            ExitProcess(second as u32)
        }
        Does::Looks => {
            let mut saw = 0;
            for (nth, number) in [first, second, third].into_iter().enumerate() {
                let mut flags = 0;
                saw |= u32::from(SetEvent(handle(number)) != 0) << nth;
                GetHandleInformation(handle(number), &mut flags);
                saw |= (flags & HANDLE_FLAG_INHERIT) << (nth + 3);
            }
            ExitProcess(saw)
        }
        Does::Speaks => {
            let its = GetStdHandle(STD_OUTPUT_HANDLE);
            let same = its == handle(first);
            ExitProcess(u32::from(same) | u32::from(writes(its, 1)) << 1)
        }
        Does::Writes | Does::Stays => {
            for _ in 0..second {
                CreateThread(null(), 0, Some(sleeps), null(), 0, null_mut());
            }
            writes(handle(first), 3);
            if word == Does::Stays {
                SetEvent(handle(third));
                Sleep(INFINITE)
            }
            ExitProcess(5)
        }
        Does::Middle | Does::MiddleStays => {
            if Starts::with(Does::Later, [first, second, 0, 0])
                .starts()
                .is_err()
            {
                ExitProcess(100)
            }
            if word == Does::MiddleStays {
                Sleep(INFINITE)
            }
            ExitProcess(7)
        }
        Does::Later => {
            writes(handle(first), 1);
            WaitForSingleObject(handle(second), INFINITE);
            writes(handle(first), 2);
            ExitProcess(8)
        }
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let from = GetCommandLineW();
        let len = (0..).take_while(|at| *from.add(*at) != 0).count();
        let mut line = [0u8; 256];
        for (nth, to) in line.iter_mut().enumerate().take(len) {
            *to = *from.add(nth) as u8
        }
        // The first one gets its whole path there, and nothing behind it.
        if let [b'c', b' ', word, rest @ ..] = &line[..len.min(256)] {
            let all = [
                Does::Waits,
                Does::Looks,
                Does::Speaks,
                Does::Writes,
                Does::Stays,
                Does::Middle,
                Does::MiddleStays,
                Does::Later,
            ];
            let Some(word) = all.into_iter().find(|one| *one as u8 == *word) else {
                ExitProcess(102)
            };
            // The first part is empty: a space comes behind the letter.
            let parts = rest.split(|byte| *byte == b' ').skip(1);
            let mut numbers = [0usize; 4];
            for (to, part) in numbers.iter_mut().zip(parts) {
                for digit in part {
                    let its = char::from(*digit).to_digit(16).unwrap_or(0);
                    *to = *to << 4 | its as usize
                }
            }
            does(word, numbers)
        }
        for _ in 0..2_000 {
            event();
        }
        codes();
        handles();
        pipes();
        outlives();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

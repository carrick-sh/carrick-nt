//! Clean-room x86_64 Windows console fixture asking how a program starts another one: which files start and with which error the others don't, which
//! command line, environment and folder the new one finds, how long each of them may be, and what times it has.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Go's `os/exec`, and with it `go test`. The functions, and the way in which they are called, are those of Go's `syscall` and `os` (Go
//! 1.27.5, BSD licence: `src/syscall/exec_windows.go`, `src/os/exec_windows.go`). Go always names the program's file by itself, so nobody asks here how
//! Windows finds it in a command line. The flags at the end are Go's and libuv's (MIT licence, `src/win/process.c`).
//!
//! It makes a folder of its own below the one for temporary files, with a copy of itself, and takes both away again. Then it starts itself or the copy.
//! What the new program finds, it writes into the same output. Whoever has started it waits until it has ended, so the lines have one order. No line
//! has a path of the machine: only what comes behind the folder.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, size_of_val, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetHandleInformation, SetLastError, FILETIME, GENERIC_READ,
    GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    GetCommandLineW, GetCurrentDirectoryW, GetEnvironmentStringsW, GetEnvironmentVariableW,
    SetCurrentDirectoryW, SetEnvironmentVariableW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
    GetCurrentThreadId, GetExitCodeProcess, GetProcessTimes, InitializeProcThreadAttributeList,
    OpenProcess, ResumeThread, SetEvent, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    DETACHED_PROCESS, EXTENDED_STARTUPINFO_PRESENT, INFINITE, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 512],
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
        let mut line = Line { bytes: [0; 512], len: 0 };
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
/// Small letters and numbers as they are, and a point for everything else that isn't ASCII.
struct Wide<'a>(&'a [u16]);
impl core::fmt::Display for Wide<'_> {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for unit in self.0 {
            to.write_char(match unit {
                0x20..=0x7e => *unit as u8 as char,
                _ => '.',
            })?
        }
        Ok(())
    }
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;
/// The longest line that anybody tries, and room for a 0.
const LONG: usize = 32_800;
static mut ROOM: [u16; LONG] = [0; LONG];

/// Up to the 0 at its end.
unsafe fn text<'a>(from: *const u16) -> &'a [u16] {
    let len = (0..).take_while(|at| *from.add(*at) != 0).count();
    core::slice::from_raw_parts(from, len)
}
/// A path of at most so many units, and a 0.
struct Path([u16; 320], usize);
impl Path {
    const NONE: Path = Path([0; 320], 0);
    fn add(mut self, more: &[u8]) -> Path {
        for byte in more {
            self.0[self.1] = u16::from(*byte);
            self.1 += 1;
        }
        self
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
    unsafe fn of_mine() -> Path {
        let mut its = Path::NONE;
        its.1 = GetModuleFileNameW(null_mut(), its.0.as_mut_ptr(), 280) as usize;
        its
    }
    unsafe fn folder() -> Path {
        let mut its = Path::NONE;
        its.1 = GetTempPathW(261, its.0.as_mut_ptr()) as usize;
        its.add(FOLDER)
    }
}
const FOLDER: &[u8] = b"carrick_start_rules";
/// What comes behind the folder, or all of it if it isn't there.
fn behind(path: &[u16]) -> &[u16] {
    let is_folder = |at: usize| {
        let its = path.get(at..at + FOLDER.len());
        its.is_some_and(|its| its.iter().zip(FOLDER).all(|(a, b)| *a == u16::from(*b)))
    };
    match (0..path.len()).find(|at| is_folder(*at)) {
        Some(at) => &path[at + FOLDER.len()..],
        None => path,
    }
}

/// What a new program is given.
struct Starts {
    path: *const u16,
    line: *mut u16,
    environment: *const u16,
    folder: *const u16,
    flags: u32,
    attributes: *mut c_void,
}
impl Starts {
    fn file(path: *const u16) -> Starts {
        Starts {
            path,
            line: null_mut(),
            environment: null(),
            folder: null(),
            flags: 0,
            attributes: null_mut(),
        }
    }
    unsafe fn starts(&self) -> Result<PROCESS_INFORMATION, u32> {
        let mut how: STARTUPINFOEXW = zeroed();
        how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        how.StartupInfo.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
        how.lpAttributeList = self.attributes;
        let mut child: PROCESS_INFORMATION = zeroed();
        SetLastError(BEFORE);
        let started = CreateProcessW(
            self.path,
            self.line,
            null(),
            null(),
            1,
            CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT | self.flags,
            self.environment.cast(),
            self.folder,
            (&raw const how).cast(),
            &mut child,
        );
        if started == 0 {
            Err(GetLastError())
        } else {
            Ok(child)
        }
    }
    /// Its own lines come first, and then what it has ended with.
    #[inline(never)]
    unsafe fn runs(&self, question: &str) {
        say!("{}", question);
        match self.starts() {
            Ok(child) => say!("  it ends with {}", ends(child)),
            Err(error) => say!("  it doesn't start, error {}", error),
        }
    }
}
unsafe fn ends(child: PROCESS_INFORMATION) -> u32 {
    let mut code = BEFORE;
    WaitForSingleObject(child.hProcess, TOO_LONG);
    GetExitCodeProcess(child.hProcess, &mut code);
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    code
}
/// What new programs do from now on. They find it in the environment that they inherit.
unsafe fn from_now_on(does: *const u16) {
    SetEnvironmentVariableW(w!("DOES"), does);
}

/// Which files start.
#[inline(never)]
unsafe fn files(mine: &Path) {
    from_now_on(w!("p"));
    for (question, path) in [
        ("a file that isn't there", w!("nothing.exe")),
        ("in a folder that isn't there", w!("nowhere\\other.exe")),
        ("a folder", w!("folder")),
        ("an empty file", w!("empty.exe")),
        ("a file with a text", w!("text.exe")),
        ("a name without its end", w!("other")),
        ("an empty name", w!("")),
        ("its name alone", w!("other.exe")),
        ("in large letters", w!("OTHER.EXE")),
        ("behind a point and a slash", w!("./other.exe")),
        ("with a point behind it", w!("other.exe.")),
    ] {
        Starts::file(path).runs(question)
    }
    let full = Path::folder().add(b"\\other.exe");
    Starts::file(full.at()).runs("its whole path");
    let mut slashes = Path::folder().add(b"\\other.exe");
    for unit in &mut slashes.0 {
        if *unit == u16::from(b'\\') {
            *unit = u16::from(b'/')
        }
    }
    Starts::file(slashes.at()).runs("its whole path with slashes");
    let mut in_folder = Starts::file(w!("other.exe"));
    in_folder.folder = w!("folder");
    in_folder.runs("its name alone, and it begins in another folder");
    from_now_on(w!("m"));
    Starts::file(mine.at()).runs("my own path");
}
/// Which command line it finds.
#[inline(never)]
unsafe fn lines() {
    from_now_on(w!("l"));
    let its = |line| Starts {
        line,
        ..Starts::file(w!("other.exe"))
    };
    its(null_mut()).runs("no line");
    let mut empty = [0u16; 1];
    its(empty.as_mut_ptr()).runs("an empty line");
    let mut other = [0u16; 32];
    for (to, from) in other.iter_mut().zip(b" else  \"a b\" \\ c ") {
        *to = u16::from(*from)
    }
    its(other.as_mut_ptr()).runs("a line that doesn't name the program");
    from_now_on(w!("n"));
    let room = (&raw mut ROOM).cast::<u16>();
    for len in [32_765, 32_766, 32_767, 32_768] {
        for at in 0..len {
            *room.add(at) = u16::from(b'x')
        }
        *room.add(len) = 0;
        say!("{} letters", len);
        its(room).runs("  as a line");
    }
}
/// Which environment it finds.
#[inline(never)]
unsafe fn environments() {
    let mut line = [0u16; 8];
    for (to, from) in line.iter_mut().zip(b"c e") {
        *to = u16::from(*from)
    }
    // The line is written anew for each, because Windows may change it.
    let its = |line: &mut [u16; 8], environment| Starts {
        line: line.as_mut_ptr(),
        environment,
        ..Starts::file(w!("other.exe"))
    };
    for (question, environment) in [
        (
            "an environment out of order",
            w!("b=1\0A=2\0a1=3\0_=4\0C=5\0"),
        ),
        ("a name twice", w!("a=1\0A=2\0b=3\0a=4\0")),
        (
            "a word without a value, and one without a name",
            w!("alone\0a=1\0=b\0"),
        ),
        ("a folder of a drive", w!("a=1\0=C:=C:\\somewhere\0")),
        ("an empty value, and two signs", w!("a=\0b==c=\0")),
        ("an empty one", w!("\0")),
    ] {
        its(&mut line, environment).runs(question)
    }
}
/// In which folder it begins.
#[inline(never)]
unsafe fn folders() {
    from_now_on(w!("f"));
    let its = |folder| Starts {
        folder,
        ..Starts::file(w!("other.exe"))
    };
    its(null()).runs("no folder");
    SetCurrentDirectoryW(w!("folder"));
    let mut above = Starts::file(w!("..\\other.exe"));
    above.runs("no folder, and I have gone into another one");
    above.folder = w!("..");
    above.runs("two points");
    SetCurrentDirectoryW(w!(".."));
    let whole = Path::folder().add(b"\\folder");
    its(whole.at()).runs("a whole path");
    let ends = Path::folder().add(b"\\folder\\");
    its(ends.at()).runs("with a backslash at its end");
    let slash = Path::folder().add(b"/folder/");
    its(slash.at()).runs("with slashes");
    let large = Path::folder().add(b"\\FOLDER");
    its(large.at()).runs("in large letters");
    for (question, folder) in [
        ("a folder that isn't there", w!("nowhere")),
        ("a file", w!("text.exe")),
        ("an empty folder name", w!("")),
    ] {
        its(folder).runs(question)
    }
}

const NEVER: FILETIME = FILETIME {
    dwLowDateTime: 7,
    dwHighDateTime: 7,
};
fn number(of: FILETIME) -> u64 {
    u64::from(of.dwHighDateTime) << 32 | u64::from(of.dwLowDateTime)
}
/// When it began and ended, and how long it ran in the kernel and by itself.
unsafe fn times(question: &str, process: HANDLE) -> [u64; 4] {
    let mut its = [NEVER; 4];
    let [began, ended, kernel, user] = &mut its;
    SetLastError(BEFORE);
    let done = GetProcessTimes(process, began, ended, kernel, user);
    let error = GetLastError();
    let its = its.map(number);
    say!("{}: {} error {}", question, done, error);
    if done != 0 {
        say!(
            "  a time for its beginning {}, one for its end {}",
            its[0] != 0,
            its[1] != 0
        )
    }
    its
}
#[inline(never)]
unsafe fn when() {
    from_now_on(w!("w"));
    let go = CreateEventW(null(), 1, 0, null());
    SetHandleInformation(go, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    let mut line = [0u16; 32];
    let mut digits = Line {
        bytes: [0; 512],
        len: 0,
    };
    let _ = write!(digits, "{}", go as usize);
    for (to, from) in line.iter_mut().zip(digits.bytes) {
        *to = u16::from(from)
    }
    let mine = times("my own times", GetCurrentProcess());
    let mut its = Starts::file(w!("other.exe"));
    its.line = line.as_mut_ptr();
    let child = match its.starts() {
        Ok(child) => child,
        Err(error) => return say!("it doesn't start, error {}", error),
    };
    let id = child.dwProcessId;
    let first = times("while it runs", child.hProcess);
    say!("  it began after me: {}", first[0] >= mine[0]);
    let asks = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
    times("through a handle that may ask", asks);
    let waits = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
    times("through one that may only wait", waits);
    SetEvent(go);
    WaitForSingleObject(child.hProcess, TOO_LONG);
    let last = times("after its end", child.hProcess);
    say!("  it began at the same time: {}", first[0] == last[0]);
    say!("  it ended after it began: {}", last[1] >= last[0]);
    let ran = last[2] + last[3];
    say!(
        "  it ran longer than it was there: {}",
        ran > last[1] - last[0] + 1_000_000
    );
    times("no handle", null_mut());
    for handle in [asks, waits, go, child.hThread, child.hProcess] {
        CloseHandle(handle);
    }
}
/// What the one that starts it is told.
#[inline(never)]
unsafe fn numbers() {
    for (question, word) in [
        ("its number is what it says itself", w!("i")),
        ("and that of its thread", w!("t")),
    ] {
        from_now_on(word);
        let Ok(child) = Starts::file(w!("other.exe")).starts() else {
            return say!("it doesn't start");
        };
        let error = GetLastError();
        let (id, thread) = (child.dwProcessId, child.dwThreadId);
        let says = ends(child);
        let is = if word == w!("i") { id } else { thread };
        say!("{}: {}", question, says == is);
        say!("  the last error {}", error);
    }
}
/// The list of attributes, and each flag of Go's or libuv's.
#[inline(never)]
unsafe fn attributes() {
    from_now_on(w!("m"));
    let which = PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize;
    let mut room = [0u64; 64];
    let list = room.as_mut_ptr().cast::<c_void>();
    for count in [0, 1, 2, 3] {
        let mut len = 0;
        SetLastError(BEFORE);
        let done = InitializeProcThreadAttributeList(null_mut(), count, 0, &mut len);
        say!(
            "room for {} attributes: {} error {}, {} bytes",
            count,
            done,
            GetLastError(),
            len
        );
        let mut less = len.saturating_sub(1);
        SetLastError(BEFORE);
        let done = InitializeProcThreadAttributeList(list, count, 0, &mut less);
        say!(
            "  a byte less: {} error {}, and it wants as many again {}",
            done,
            GetLastError(),
            less == len
        );
    }
    let begins = || {
        let mut len = size_of::<[u64; 64]>();
        InitializeProcThreadAttributeList(list, 1, 0, &mut len)
    };
    let update = |question: &str, which: usize, from: &[HANDLE], len: usize| {
        SetLastError(BEFORE);
        let done = UpdateProcThreadAttribute(
            list,
            0,
            which,
            from.as_ptr().cast(),
            len,
            null_mut(),
            null(),
        );
        say!("{}: {} error {}", question, done, GetLastError());
    };
    let its = Starts {
        attributes: list,
        ..Starts::file(w!("other.exe"))
    };
    let output = GetStdHandle(STD_OUTPUT_HANDLE);
    let one = [output];
    let len = size_of_val(&one);
    say!("a list: {}", begins());
    its.runs("  nothing is in it");
    begins();
    update("a list with no handles", which, &one, 0);
    begins();
    update("half a handle", which, &one, len / 2);
    begins();
    update("an attribute that nobody knows", 0x0002_7777, &one, len);
    begins();
    update("a handle", which, &one, len);
    update("  the same once more", which, &one, len);
    its.runs("  a program with that");
    let two = [output, output];
    begins();
    update("a handle twice", which, &two, len * 2);
    its.runs("  a program with that");
    let nothing = [null_mut(), output];
    begins();
    update("null and a handle", which, &nothing, len * 2);
    its.runs("  a program with that");
    let nobody = [output, 0x7770 as HANDLE];
    begins();
    update("a handle that nobody has", which, &nobody, len * 2);
    its.runs("  a program with that");
    for (question, flags) in [
        ("CREATE_NO_WINDOW", CREATE_NO_WINDOW),
        ("DETACHED_PROCESS", DETACHED_PROCESS),
        ("CREATE_NEW_PROCESS_GROUP", CREATE_NEW_PROCESS_GROUP),
    ] {
        let mut its = Starts::file(w!("other.exe"));
        its.flags = flags;
        its.runs(question)
    }
    let mut its = Starts::file(w!("other.exe"));
    its.flags = CREATE_SUSPENDED;
    match its.starts() {
        Ok(child) => {
            let waits = WaitForSingleObject(child.hProcess, 50);
            let before = ResumeThread(child.hThread);
            say!(
                "CREATE_SUSPENDED: a wait {}, and it was suspended {} times",
                waits,
                before
            );
            say!("  it ends with {}", ends(child));
        }
        Err(error) => say!("CREATE_SUSPENDED: error {}", error),
    }
}

/// What a new program does.
#[inline(never)]
unsafe fn does(word: u8) -> ! {
    let line = text(GetCommandLineW());
    match word {
        // Which file it is.
        b'p' => {
            let path = Path::of_mine();
            let its = &path.0[..path.1];
            let slashes = its.contains(&u16::from(b'/'));
            say!("  it is {}, and has slashes {}", Wide(behind(its)), slashes)
        }
        b'l' => say!("  its line is [{}]", Wide(line)),
        b'n' => {
            let same = line.iter().all(|unit| *unit == u16::from(b'x'));
            say!("  its line has {}, and all are right {}", line.len(), same)
        }
        b'e' => {
            let mut from = GetEnvironmentStringsW().cast_const();
            loop {
                let one = text(from);
                if one.is_empty() {
                    break;
                }
                say!("  [{}]", Wide(one));
                from = from.add(one.len() + 1)
            }
        }
        b'f' => {
            let mut its = Path::NONE;
            its.1 = GetCurrentDirectoryW(280, its.0.as_mut_ptr()) as usize;
            say!("  its folder is [{}]", Wide(behind(&its.0[..its.1])))
        }
        b'w' => {
            let event = line.iter().fold(0usize, |all, digit| {
                all * 10 + usize::from(*digit).wrapping_sub(usize::from(b'0'))
            });
            WaitForSingleObject(event as HANDLE, INFINITE);
        }
        b'i' => ExitProcess(GetCurrentProcessId()),
        b't' => ExitProcess(GetCurrentThreadId()),
        _ => {}
    }
    ExitProcess(5)
}
unsafe fn makes(name: *const u16, with: &[u8]) {
    let file = CreateFileW(name, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
    if file == INVALID_HANDLE_VALUE {
        return;
    }
    let mut written = 0;
    WriteFile(
        file,
        with.as_ptr(),
        with.len() as u32,
        &mut written,
        null_mut(),
    );
    CloseHandle(file);
}

/// With calls that any program has.
#[inline(never)]
unsafe fn copies(from: *const u16, to: *const u16) {
    let reads = CreateFileW(
        from,
        GENERIC_READ,
        FILE_SHARE_READ,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    let writes = CreateFileW(to, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
    let room = (&raw mut ROOM).cast::<u8>();
    let mut len = 0;
    while writes != INVALID_HANDLE_VALUE
        && ReadFile(reads, room, 65_536, &mut len, null_mut()) != 0
        && len != 0
    {
        let mut written = 0;
        WriteFile(writes, room, len, &mut written, null_mut());
    }
    CloseHandle(reads);
    CloseHandle(writes);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut word = [0u16; 4];
        if GetEnvironmentVariableW(w!("DOES"), word.as_mut_ptr(), 4) == 1 {
            does(word[0] as u8)
        }
        if text(GetCommandLineW()) == [b'c', b' ', b'e'].map(u16::from) {
            does(b'e')
        }
        // Whoever is started writes there too.
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        SetHandleInformation(output, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        let mine = Path::of_mine();
        let folder = Path::folder();
        // On Windows it makes all of this. Somewhere else it can be there already.
        CreateDirectoryW(folder.at(), null());
        if SetCurrentDirectoryW(folder.at()) == 0 {
            ExitProcess(2)
        }
        CreateDirectoryW(w!("folder"), null());
        makes(w!("empty.exe"), b"");
        makes(
            w!("text.exe"),
            b"this is no program, but it is long enough for its first heads.....",
        );
        copies(mine.at(), w!("other.exe"));
        files(&mine);
        lines();
        environments();
        folders();
        when();
        numbers();
        attributes();
        for name in [w!("empty.exe"), w!("text.exe"), w!("other.exe")] {
            DeleteFileW(name);
        }
        RemoveDirectoryW(w!("folder"));
        SetCurrentDirectoryW(w!("C:\\"));
        RemoveDirectoryW(folder.at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

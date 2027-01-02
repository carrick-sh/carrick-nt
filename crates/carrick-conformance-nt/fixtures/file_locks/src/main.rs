//! Clean-room x86_64 Windows console fixture asking what a lock on a part of a file does: `LockFileEx`, `UnlockFileEx`, and the older `LockFile` and `UnlockFile`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: SQLite, and with it Node's `node:sqlite`. It takes one byte or a few far behind the end of its file, shared or alone, and wants to hear at once if it can't have them.
//! What is documented: Microsoft Learn, LockFileEx, UnlockFileEx, LockFile and UnlockFile.
//!
//! **Nothing here is a matter of luck.** What is refused is asked with "fail at once". Whoever waits has an event or a port, and hears within ten seconds or never. "Still waits" is said only while somebody
//! has the part, so nothing can end that wait. "No news at the port" means that a packet of its own, sent after the question, was the first to come. Who holds a part once the one who had it has gone is asked by
//! a lock that waits, because Microsoft's page says that this may take a while.
//!
//! With a letter behind its name (`file_locks r`) it asks only the questions of one part: `p`, `r`, `u`, `i`, `a`, `w`, `e` or `m`. The recording is of all of them. Two letters are for its own children.
//!
//! Each line of output is `question: answer`. An error of Windows is a decimal number, and 0 means that it went well. A status is a hexadecimal one. It says what it saw and never whether that is right.
//! "Alone" is a lock with `LOCKFILE_EXCLUSIVE_LOCK`, and "shared" is one without. A part is written as its first byte and its length.
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if something goes wrong. No line has a path of the machine
//! or a time.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::{Display, Formatter, Write};
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetHandleInformation, SetLastError,
    DUPLICATE_SAME_ACCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileW, CreateDirectoryW, CreateFileW, DeleteFileW, FlushFileBuffers, GetFileAttributesW,
    GetFileSizeEx, GetTempPathW, LockFile, LockFileEx, MoveFileExW, ReadFile, RemoveDirectoryW,
    SetEndOfFile, SetFilePointerEx, UnlockFile, UnlockFileEx, WriteFile, CREATE_ALWAYS, DELETE,
    FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_WRITE_DATA, INVALID_FILE_ATTRIBUTES, LOCKFILE_EXCLUSIVE_LOCK,
    LOCKFILE_FAIL_IMMEDIATELY, OPEN_EXISTING, TRUNCATE_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_WRITE, PAGE_READWRITE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessW, CreateThread, ExitProcess, GetCurrentProcess,
    GetCurrentProcessId, GetExitCodeProcess, GetExitCodeThread, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetOverlappedResult, GetQueuedCompletionStatus,
    PostQueuedCompletionStatus, OVERLAPPED,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 640],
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
        bytes: [0; 640],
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

/// The folder below which the program makes its own.
static mut ABOVE: [u16; 512] = [0; 512];
static mut OURS: [u16; 512] = [0; 512];
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
/// The file that is asked about, a folder, and two names for a copy and a move.
const FILE: *const u16 = w!("file");
const FOLDER: *const u16 = w!("folder");
const COPY: *const u16 = w!("copy");
const MOVED: *const u16 = w!("moved");

/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-file_locks-" {
        ours.add(len).write(u16::from(*its));
        len += 1
    }
    let mut number = GetCurrentProcessId();
    while number > 0 {
        ours.add(len).write(u16::from(b'0') + (number % 10) as u16);
        len += 1;
        number /= 10
    }
    needs("a folder", CreateDirectoryW(ours, null()) != 0);
    IS_THERE.store(1, SeqCst);
    needs("the way into it", SetCurrentDirectoryW(ours) != 0);
}
/// Takes away what is there, by its names and nothing else.
unsafe fn clears() {
    for name in [FILE, COPY, MOVED] {
        if GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES {
            DeleteFileW(name);
        }
    }
    RemoveDirectoryW(FOLDER);
}
unsafe fn cleans() -> bool {
    if IS_THERE.swap(0, SeqCst) == 0 {
        return true;
    }
    // The names have no path, so they are only deleted inside this folder.
    let ours = (&raw const OURS).cast::<u16>();
    if SetCurrentDirectoryW(ours) != 0 {
        clears()
    }
    SetCurrentDirectoryW((&raw const ABOVE).cast());
    RemoveDirectoryW(ours) != 0
}
/// Something without which nothing can be asked. Then it's no recording.
unsafe fn needs(what: &str, is_there: bool) {
    if !is_there {
        say!("{what} is missing: error {}", GetLastError());
        cleans();
        ExitProcess(9)
    }
}

const ANY: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// A wait that is longer than this means that nothing comes.
const LONG: u32 = 10_000;
/// So long the program waits to say that a thread still sleeps, which nobody could have woken.
const A_WHILE: u32 = 200;
/// A handle, closed when it goes.
struct File(HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: nobody else closes it.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
unsafe fn tries(name: *const u16, rights: u32, how: u32, flags: u32) -> Result<File, u32> {
    let its = CreateFileW(name, rights, ANY, null(), how, flags, null_mut());
    if its == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(File(its))
    }
}
unsafe fn sure(its: Result<File, u32>) -> File {
    match its {
        Ok(its) => its,
        Err(error) => {
            SetLastError(error);
            needs("a handle", false);
            ExitProcess(9)
        }
    }
}
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;
/// The file once more, by a handle whose calls wait.
unsafe fn opens() -> File {
    sure(tries(FILE, BOTH, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL))
}
/// By one whose calls may go on.
unsafe fn opens_to_go_on() -> File {
    sure(tries(FILE, BOTH, OPEN_EXISTING, FILE_FLAG_OVERLAPPED))
}
unsafe fn event() -> File {
    let its = CreateEventW(null(), 1, 0, null());
    needs("an event", !its.is_null());
    File(its)
}
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}
/// A new file with 100 bytes, each of them its own place.
unsafe fn begins_anew() {
    clears();
    let its = sure(tries(FILE, BOTH, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL));
    let mut bytes = [0; 100];
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = at as u8
    }
    let mut count = 0;
    let said = WriteFile(its.0, bytes.as_ptr(), 100, &mut count, null_mut());
    needs("a file with its bytes", said != 0 && count == 100);
}

/// A part of a file: its first byte and its length.
#[derive(Clone, Copy)]
struct Part(u64, u64);
impl Display for Part {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}+{}", self.0, self.1)
    }
}
/// The part that most questions are about.
const HERE: Part = Part(10, 10);
const SHARED: u32 = 0;
const ALONE: u32 = LOCKFILE_EXCLUSIVE_LOCK;
const AT_ONCE: u32 = LOCKFILE_FAIL_IMMEDIATELY;
fn kind(flags: u32) -> &'static str {
    if flags & ALONE == 0 {
        "shared"
    } else {
        "alone"
    }
}
unsafe fn record(from: u64, event: HANDLE) -> OVERLAPPED {
    let mut its: OVERLAPPED = zeroed();
    its.Anonymous.Anonymous.Offset = from as u32;
    its.Anonymous.Anonymous.OffsetHigh = (from >> 32) as u32;
    its.hEvent = event;
    its
}
/// Asks at once and hears at once, whatever the handle is.
unsafe fn locks(its: HANDLE, Part(from, len): Part, kind: u32) -> u32 {
    let told = event();
    let mut how = record(from, told.0);
    let flags = kind | AT_ONCE;
    let error = why(LockFileEx(
        its,
        flags,
        0,
        len as u32,
        (len >> 32) as u32,
        &mut how,
    ));
    comes_at_once(its, error, &how)
}
unsafe fn unlocks(its: HANDLE, Part(from, len): Part) -> u32 {
    let told = event();
    let mut how = record(from, told.0);
    let error = why(UnlockFileEx(
        its,
        0,
        len as u32,
        (len >> 32) as u32,
        &mut how,
    ));
    comes_at_once(its, error, &how)
}
const PENDING: u32 = 997;
const INCOMPLETE: u32 = 996;
/// If the call says that it goes on, this waits for its end.
unsafe fn comes_at_once(its: HANDLE, error: u32, how: &OVERLAPPED) -> u32 {
    if error != PENDING {
        return error;
    }
    let mut count = 0;
    why(GetOverlappedResult(its, how, &mut count, 1))
}
/// What another handle finds there. It leaves nothing behind.
unsafe fn what_is_there(other: HANDLE, part: Part) -> &'static str {
    for (kind, says) in [(ALONE, "nobody has it"), (SHARED, "somebody shares it")] {
        if locks(other, part, kind) == 0 {
            needs("an unlock of my own", unlocks(other, part) == 0);
            return says;
        }
    }
    "somebody has it alone"
}
unsafe fn a_second_handle(its: &File) -> File {
    let me = GetCurrentProcess();
    let mut new = null_mut();
    let said = DuplicateHandle(me, its.0, me, &mut new, 0, 0, DUPLICATE_SAME_ACCESS);
    needs("a second handle", said != 0);
    File(new)
}

/// What a child does: it has the letter, and a handle that it has from its parent or 0.
unsafe fn child(letter: u8, handle: usize) -> u32 {
    let mut path = [0u16; 512];
    let len = GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 500);
    needs("the program's own name", len > 0 && len < 500);
    let mut line = [0u16; 40];
    let mut to = line.iter_mut();
    for byte in b"file_locks ".iter().chain(&[letter]) {
        if let Some(to) = to.next() {
            *to = u16::from(*byte)
        }
    }
    for nth in (0..16).rev() {
        let digit = (handle >> (nth * 4) & 15) as u16;
        if let Some(to) = to.next() {
            *to = u16::from(b'a') + digit
        }
    }
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut its: PROCESS_INFORMATION = zeroed();
    let said = CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        1,
        0,
        null(),
        null(),
        &how,
        &mut its,
    );
    needs("a child", said != 0);
    let (process, _thread) = (File(its.hProcess), File(its.hThread));
    needs("its end", WaitForSingleObject(process.0, 60_000) == 0);
    let mut code = 0;
    needs("its code", GetExitCodeProcess(process.0, &mut code) != 0);
    code
}
/// The child's side. Its code is the error that it has heard.
unsafe fn is_child(letter: u8, handle: HANDLE) -> ! {
    let code = match letter {
        // By a handle of its own, which goes again before the end.
        b'S' => locks(opens().0, HERE, SHARED),
        b'A' => locks(opens().0, HERE, ALONE),
        // By the one that it has from its parent.
        b'H' => locks(handle, HERE, SHARED),
        b'U' => unlocks(handle, HERE),
        b'R' => reads(handle, HERE).error,
        // It ends with the lock.
        _ => {
            let its = opens();
            let code = locks(its.0, HERE, ALONE);
            core::mem::forget(its);
            code
        }
    };
    ExitProcess(code)
}
unsafe fn can_be_inherited(its: &File) {
    let said = SetHandleInformation(its.0, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
    needs("a handle for a child", said != 0);
}

/// How a read or a write ended.
struct Moved {
    error: u32,
    bytes: u32,
    status: usize,
}
impl Display for Moved {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "error {}, {} bytes, status {:#x}",
            self.error, self.bytes, self.status
        )
    }
}
unsafe fn reads(its: HANDLE, Part(from, len): Part) -> Moved {
    let mut to = [0u8; 128];
    let mut how = record(from, null_mut());
    let mut bytes = 0;
    let len = (len as u32).min(128);
    let error = why(ReadFile(its, to.as_mut_ptr(), len, &mut bytes, &mut how));
    Moved {
        error,
        bytes,
        status: how.Internal,
    }
}
unsafe fn writes(its: HANDLE, Part(from, len): Part) -> Moved {
    let what = [b'x'; 128];
    let mut how = record(from, null_mut());
    let mut bytes = 0;
    let len = (len as u32).min(128);
    let error = why(WriteFile(its, what.as_ptr(), len, &mut bytes, &mut how));
    Moved {
        error,
        bytes,
        status: how.Internal,
    }
}
unsafe fn has_length(its: HANDLE, len: i64) -> u32 {
    let moved = SetFilePointerEx(its, len, null_mut(), FILE_BEGIN);
    needs("another place", moved != 0);
    why(SetEndOfFile(its))
}
unsafe fn length(its: HANDLE) -> i64 {
    let mut len = -1;
    GetFileSizeEx(its, &mut len);
    len
}

/// Two locks on the same part.
unsafe fn pairs() {
    for first in [SHARED, ALONE] {
        for second in [SHARED, ALONE] {
            begins_anew();
            let (one, two) = (opens(), opens());
            needs("a lock", locks(one.0, HERE, first) == 0);
            let same = locks(one.0, HERE, second);
            say!(
                "{}, then {} by the same handle: {same}",
                kind(first),
                kind(second)
            );
            if same == 0 {
                say!(
                    "  the first unlock: {}, and then {}",
                    unlocks(one.0, HERE),
                    what_is_there(two.0, HERE)
                );
            }
            say!(
                "  one more unlock: {}, and then {}",
                unlocks(one.0, HERE),
                what_is_there(two.0, HERE)
            );
            say!("  and one more: {}", unlocks(one.0, HERE));

            needs("a lock", locks(one.0, HERE, first) == 0);
            let copy = a_second_handle(&one);
            let again = locks(copy.0, HERE, second);
            say!("  {} by a copy of the handle: {again}", kind(second));
            if again == 0 {
                unlocks(copy.0, HERE);
            }
            say!(
                "  {} by another handle: {}",
                kind(second),
                locks(two.0, HERE, second)
            );
            let letter = if second == SHARED { b'S' } else { b'A' };
            say!(
                "  {} by another program: {}",
                kind(second),
                child(letter, 0)
            );
        }
    }
    // A handle that another program has from this one.
    begins_anew();
    let one = opens();
    can_be_inherited(&one);
    let handle = one.0 as usize;
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    say!(
        "a child reads there, by the handle that has it alone: {}",
        child(b'R', handle)
    );
    say!("it wants a shared one: {}", child(b'H', handle));
    say!("it unlocks: {}", child(b'U', handle));
    let two = opens();
    say!("after all of them {}", what_is_there(two.0, HERE));
    say!("its parent unlocks: {}", unlocks(one.0, HERE));
}

/// Of an odd part, such as one without a byte, nobody knows before whether it can be unlocked.
unsafe fn lets_go(its: &File, part: Part) {
    let said = unlocks(its.0, part);
    if said != 0 {
        say!("  and it can't be unlocked: {said}")
    }
}
/// Which parts get in each other's way.
unsafe fn ranges() {
    const LAST: u64 = u64::MAX;
    const HALF: u64 = 1 << 63;
    begins_anew();
    let (one, two) = (opens(), opens());
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    for part in [
        Part(0, 10),
        Part(0, 11),
        Part(9, 1),
        Part(10, 1),
        Part(12, 3),
        Part(19, 1),
        Part(19, 20),
        Part(20, 1),
        Part(0, 100),
        Part(0, LAST),
        Part(9, 0),
        Part(10, 0),
        Part(11, 0),
        Part(19, 0),
        Part(20, 0),
    ] {
        let said = locks(two.0, part, ALONE);
        say!("beside {HERE} another handle wants {part}: {said}");
        if said == 0 {
            lets_go(&two, part)
        }
    }
    unlocks(one.0, HERE);
    // Parts that are odd by themselves, and what they keep out.
    for part in [
        Part(15, 0),
        Part(0, 0),
        Part(1_000, 10),
        Part(0x4000_0000, 1),
        Part(0xffff_ffff, 2),
        Part(HALF - 1, 1),
        Part(HALF - 1, 2),
        Part(HALF, 1),
        Part(HALF, HALF),
        Part(HALF, HALF - 1),
        Part(LAST - 1, 1),
        Part(LAST - 1, 2),
        Part(LAST, 0),
        Part(LAST, 1),
        Part(LAST, 2),
        Part(1, LAST),
        Part(2, LAST),
        Part(0, LAST),
    ] {
        let said = locks(one.0, part, ALONE);
        say!("{part} alone: {said}");
        if said != 0 {
            continue;
        }
        for other in [part, HERE, Part(part.0, 1)] {
            let found = locks(two.0, other, ALONE);
            say!("  then another handle wants {other}: {found}");
            if found == 0 {
                lets_go(&two, other)
            }
        }
        say!("  unlocked: {}", unlocks(one.0, part));
    }
    say!("the file is {} bytes long after that", length(one.0));
}

/// What an unlock has to name.
unsafe fn unlocking() {
    begins_anew();
    let (one, two) = (opens(), opens());
    say!(
        "an unlock where nobody has anything: {}",
        unlocks(one.0, HERE)
    );
    for kind_of in [SHARED, ALONE] {
        needs("a lock", locks(one.0, HERE, kind_of) == 0);
        for part in [
            Part(10, 5),
            Part(10, 9),
            Part(10, 11),
            Part(11, 9),
            Part(9, 11),
            Part(0, 100),
            Part(10, 0),
        ] {
            say!(
                "{HERE} is {}, and {part} is unlocked: {}",
                kind(kind_of),
                unlocks(one.0, part)
            );
        }
        say!("  another handle unlocks it: {}", unlocks(two.0, HERE));
        let copy = a_second_handle(&one);
        say!(
            "  a copy of the handle unlocks it: {}",
            unlocks(copy.0, HERE)
        );
        say!("  after that {}", what_is_there(two.0, HERE));
        unlocks(one.0, HERE);
    }
    needs("a lock", locks(one.0, Part(10, 5), ALONE) == 0);
    needs("a lock", locks(one.0, Part(15, 5), ALONE) == 0);
    say!("two that touch, unlocked as one: {}", unlocks(one.0, HERE));
    say!(
        "  the second of them: {}, and then of the first {}",
        unlocks(one.0, Part(15, 5)),
        what_is_there(two.0, Part(10, 5))
    );
    unlocks(one.0, Part(10, 5));
    // Two kinds on one part: which one goes first?
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    say!(
        "alone, then shared by the same handle: {}",
        locks(one.0, HERE, SHARED)
    );
    for nth in ["first", "second", "third"] {
        say!(
            "  the {nth} unlock: {}, and then {}",
            unlocks(one.0, HERE),
            what_is_there(two.0, HERE)
        );
    }
    // The two older calls, which have no record.
    say!("LockFile: {}", why(LockFile(one.0, 10, 0, 10, 0)));
    say!("  and then {}", what_is_there(two.0, HERE));
    say!(
        "  LockFile by another handle: {}",
        why(LockFile(two.0, 10, 0, 10, 0))
    );
    say!(
        "  UnlockFile by another handle: {}",
        why(UnlockFile(two.0, 10, 0, 10, 0))
    );
    say!("  UnlockFile: {}", why(UnlockFile(one.0, 10, 0, 10, 0)));
    say!(
        "  UnlockFile once more: {}",
        why(UnlockFile(one.0, 10, 0, 10, 0))
    );
}

/// 0 if the byte could be written by a view of the whole file, or why there is no view.
unsafe fn a_view_writes(its: HANDLE) -> u32 {
    let map = CreateFileMappingW(its, null(), PAGE_READWRITE, 0, 0, null());
    if map.is_null() {
        return GetLastError();
    }
    let map = File(map);
    let view = MapViewOfFile(map.0, FILE_MAP_WRITE, 0, 0, 0);
    if view.Value.is_null() {
        return GetLastError();
    }
    view.Value.cast::<u8>().add(12).write_volatile(b'v');
    UnmapViewOfFile(view);
    drop(map);
    let seen = reads(its, Part(0, 1));
    seen.error
}
/// Who may read and write there, and change the file.
unsafe fn uses() {
    const TOUCHES: [(&str, Part); 6] = [
        ("inside", Part(12, 3)),
        ("up to it", Part(0, 10)),
        ("into it", Part(5, 10)),
        ("behind it", Part(20, 5)),
        ("over it and past the end", Part(0, 128)),
        ("no byte, inside", Part(12, 0)),
    ];
    for kind_of in [SHARED, ALONE] {
        begins_anew();
        let (one, two) = (opens(), opens());
        needs("a lock", locks(one.0, HERE, kind_of) == 0);
        let copy = a_second_handle(&one);
        for (who, its) in [
            ("its handle", one.0),
            ("a copy of it", copy.0),
            ("another one", two.0),
        ] {
            for (how, part) in TOUCHES {
                say!(
                    "{} at {HERE}: {who} reads {how}: {}",
                    kind(kind_of),
                    reads(its, part)
                );
                say!("  and writes: {}", writes(its, part));
            }
        }
        // Files as memory take no notice, says the page.
        say!(
            "  another handle's view writes there: {}",
            a_view_writes(two.0)
        );
        say!("  another handle flushes: {}", why(FlushFileBuffers(two.0)));
        for (how, len) in [
            ("longer", 300),
            ("shorter, behind it", 50),
            ("shorter, in it", 15),
            ("empty", 0),
        ] {
            say!(
                "  another handle makes the file {how}: {}, and it has {}",
                has_length(two.0, len),
                length(two.0)
            );
        }
        say!("  its handle makes it empty: {}", has_length(one.0, 0));
        say!("  and then {}", what_is_there(two.0, HERE));
    }
    for kind_of in [SHARED, ALONE] {
        begins_anew();
        let (one, two) = (opens(), opens());
        needs("a lock", locks(one.0, HERE, kind_of) == 0);
        say!(
            "{}: the file is copied: {}",
            kind(kind_of),
            why(CopyFileW(FILE, COPY, 0))
        );
        say!(
            "  the copy is there: {}",
            GetFileAttributesW(COPY) != INVALID_FILE_ATTRIBUTES
        );
        say!("  something is copied onto it: {}", {
            let its = sure(tries(MOVED, BOTH, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL));
            drop(its);
            why(CopyFileW(MOVED, FILE, 0))
        });
        for (how, by) in [
            ("to empty it", TRUNCATE_EXISTING),
            ("to make it anew", CREATE_ALWAYS),
        ] {
            let said = tries(FILE, BOTH, by, FILE_ATTRIBUTE_NORMAL)
                .err()
                .unwrap_or(0);
            say!("  it's opened {how}: {said}, and it has {}", length(two.0));
        }
        DeleteFileW(MOVED);
        say!(
            "  it gets another name: {}",
            why(MoveFileExW(FILE, MOVED, 0))
        );
        say!("  and the old one: {}", why(MoveFileExW(MOVED, FILE, 0)));
        say!("  it's deleted: {}", why(DeleteFileW(FILE)));
        say!(
            "  a handle from before finds: {}",
            what_is_there(two.0, HERE)
        );
    }
    // A handle whose writes all go to the end.
    begins_anew();
    let one = opens();
    let two = sure(tries(
        FILE,
        FILE_APPEND_DATA,
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
    ));
    needs("a lock", locks(one.0, Part(100, 10), ALONE) == 0);
    say!(
        "behind the end is alone, and another handle appends 5: {}",
        writes(two.0, Part(0, 5))
    );
    unlocks(one.0, Part(100, 10));
    needs("a lock", locks(one.0, Part(0, 10), ALONE) == 0);
    say!(
        "the beginning is alone, and it appends 5: {}",
        writes(two.0, Part(0, 5))
    );
}

/// Which handles and arguments a lock takes.
unsafe fn arguments() {
    begins_anew();
    for (rights, by) in [
        ("to read", GENERIC_READ),
        ("to write", GENERIC_WRITE),
        ("for its bytes to read", FILE_READ_DATA),
        ("for its bytes to write", FILE_WRITE_DATA),
        ("to append", FILE_APPEND_DATA),
        ("for its marks", FILE_READ_ATTRIBUTES),
        ("to delete", DELETE),
    ] {
        let its = sure(tries(FILE, by, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL));
        let shared = locks(its.0, HERE, SHARED);
        let gone = unlocks(its.0, HERE);
        let alone = locks(its.0, HERE, ALONE);
        say!(
            "a handle {rights}: shared {shared}, unlocked {gone}, alone {alone}, unlocked {}",
            unlocks(its.0, HERE)
        );
    }
    needs("a folder in it", CreateDirectoryW(FOLDER, null()) != 0);
    let folder = sure(tries(
        FOLDER,
        GENERIC_READ,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
    ));
    let nul = sure(tries(w!("NUL"), BOTH, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL));
    let (mut from, mut to) = (null_mut(), null_mut());
    needs("a pipe", CreatePipe(&mut from, &mut to, null(), 0) != 0);
    let (from, to) = (File(from), File(to));
    let it_rings = event();
    for (what, its) in [
        ("a folder", folder.0),
        ("NUL", nul.0),
        ("a pipe's end to read", from.0),
        ("its end to write", to.0),
        ("an event", it_rings.0),
        ("a number that is no handle", 0x7_fffc as HANDLE),
        ("no handle", null_mut()),
    ] {
        say!(
            "{what}: a lock {}, an unlock {}",
            locks(its, HERE, ALONE),
            unlocks(its, HERE)
        );
    }
    drop(folder);
    let (one, two) = (opens(), opens());
    for flags in [4, 8, 0x10, 0x8000_0000] {
        let said = locks(one.0, HERE, flags);
        say!(
            "flag {flags:#x}: {said}, and then {}",
            what_is_there(two.0, HERE)
        );
        unlocks(one.0, HERE);
    }
    let mut how = record(10, null_mut());
    say!(
        "1 in the place that has to be 0: {}",
        why(LockFileEx(one.0, AT_ONCE, 1, 10, 0, &mut how))
    );
    say!("  and then {}", what_is_there(two.0, HERE));
    say!(
        "  and at the unlock: {}",
        why(UnlockFileEx(one.0, 1, 10, 0, &mut how))
    );
    unlocks(one.0, HERE);
}

/// One who waits for a lock, with an event.
struct Waits {
    its: File,
    told: File,
    how: *mut OVERLAPPED,
}
/// Windows writes there as long as somebody waits, so they stay in one place.
static mut RECORDS: [OVERLAPPED; 8] = unsafe { zeroed() };
impl Waits {
    /// It asks and doesn't say "at once". Beside it is what the call has said.
    unsafe fn begins(nth: usize, kind: u32) -> (Waits, u32) {
        let (its, told) = (opens_to_go_on(), event());
        let how = (&raw mut RECORDS).cast::<OVERLAPPED>().add(nth);
        how.write(record(HERE.0, told.0));
        let error = why(LockFileEx(its.0, kind, 0, HERE.1 as u32, 0, how));
        (Waits { its, told, how }, error)
    }
    /// What it has heard by now: 996 is that it still waits.
    unsafe fn now(&self) -> u32 {
        let mut count = 0;
        why(GetOverlappedResult(self.its.0, self.how, &mut count, 0))
    }
    unsafe fn comes(&self) -> u32 {
        needs(
            "the end of a wait",
            WaitForSingleObject(self.told.0, LONG) == 0,
        );
        self.now()
    }
}
/// It waits in its call, by a handle that can't go on. Its code is the error.
unsafe extern "system" fn waits_in_its_call(its: *mut c_void) -> u32 {
    let mut how = record(HERE.0, null_mut());
    SetEvent(BEGINS.load(SeqCst) as HANDLE);
    why(LockFileEx(its, ALONE, 0, HERE.1 as u32, 0, &mut how))
}
static BEGINS: AtomicUsize = AtomicUsize::new(0);

/// Locks that wait.
unsafe fn waiting() {
    begins_anew();
    let one = opens();
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    for kind_of in [SHARED, ALONE] {
        let (waits, said) = Waits::begins(0, kind_of);
        say!(
            "{} without \"at once\", and somebody has it: {said}, and then {}",
            kind(kind_of),
            waits.now()
        );
        say!("  the other one unlocks: {}", unlocks(one.0, HERE));
        say!(
            "  the wait ends: {}, and somebody else finds: {}",
            waits.comes(),
            what_is_there(one.0, HERE)
        );
        say!(
            "  status {:#x}, count {}",
            (*waits.how).Internal,
            (*waits.how).InternalHigh
        );
        needs("an unlock", unlocks(waits.its.0, HERE) == 0);
        drop(waits);
        let (waits, said) = Waits::begins(0, kind_of);
        say!(
            "  the same where nobody has it: {said}, and then {}",
            waits.comes()
        );
        needs("an unlock", unlocks(waits.its.0, HERE) == 0);
        drop(waits);
        needs("a lock", comes_to_have(&one, ALONE) == 0);
    }
    for (how, flags) in [("at once", AT_ONCE), ("at once and alone", AT_ONCE | ALONE)] {
        let (waits, said) = Waits::begins(0, flags);
        let heard = WaitForSingleObject(waits.told.0, 0);
        say!(
            "{how}, by a handle that can go on: {said}, its event {heard}, status {:#x}",
            (*waits.how).Internal
        );
    }
    // Taken back, and closed.
    let (waits, _) = Waits::begins(0, ALONE);
    say!(
        "a wait is taken back: {}",
        why(CancelIoEx(waits.its.0, waits.how))
    );
    say!(
        "  it ends: {}, status {:#x}",
        waits.comes(),
        (*waits.how).Internal
    );
    drop(waits);
    let (waits, _) = Waits::begins(0, ALONE);
    let Waits { its, told, how } = waits;
    drop(its);
    let heard = WaitForSingleObject(told.0, LONG);
    say!(
        "its handle is closed: its event {heard}, status {:#x}",
        (*how).Internal
    );
    let (waits, _) = Waits::begins(0, ALONE);
    drop(one);
    say!(
        "the handle that had it is closed: the wait ends {}",
        waits.comes()
    );
    drop(waits);

    // In its call.
    let (one, two) = (opens(), opens());
    needs("a lock", comes_to_have(&one, ALONE) == 0);
    let begins = event();
    BEGINS.store(begins.0 as usize, SeqCst);
    let thread = CreateThread(null(), 0, Some(waits_in_its_call), two.0, 0, null_mut());
    needs("a thread", !thread.is_null());
    let thread = File(thread);
    needs("its begin", WaitForSingleObject(begins.0, LONG) == 0);
    say!(
        "a thread waits in its call: after a while {}",
        WaitForSingleObject(thread.0, A_WHILE)
    );
    say!("  the other one unlocks: {}", unlocks(one.0, HERE));
    needs(
        "the end of its call",
        WaitForSingleObject(thread.0, LONG) == 0,
    );
    let mut code = 0;
    GetExitCodeThread(thread.0, &mut code);
    say!(
        "  its call ends: {code}, and then {}",
        what_is_there(one.0, HERE)
    );
    drop(two);

    lines(&one);
    drop(one);
    at_a_port();
}
/// Its own handle may still wait until somebody's close has done its work.
unsafe fn comes_to_have(one: &File, kind: u32) -> u32 {
    let mut how = record(HERE.0, null_mut());
    why(LockFileEx(one.0, kind, 0, HERE.1 as u32, 0, &mut how))
}
/// Which of them has it: a letter for each, or a dot.
struct Who([bool; 4]);
impl Display for Who {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        for has in self.0 {
            f.write_str(if has { "x" } else { "." })?
        }
        Ok(())
    }
}
/// Four wait, one after the other. Who is next?
unsafe fn lines(one: &File) {
    for (names, kinds) in [
        ("four alone", [ALONE, ALONE, ALONE, ALONE]),
        (
            "shared, alone, shared, alone",
            [SHARED, ALONE, SHARED, ALONE],
        ),
        (
            "alone, shared, shared, alone",
            [ALONE, SHARED, SHARED, ALONE],
        ),
    ] {
        needs("a lock", comes_to_have(one, ALONE) == 0);
        let all = [0, 1, 2, 3].map(|nth| Waits::begins(nth, kinds[nth]).0);
        needs("an unlock", unlocks(one.0, HERE) == 0);
        say!("{names} wait, and the one who has it unlocks");
        let mut was = [false; 4];
        for _ in 0..4 {
            if was.iter().all(|its| *its) {
                break;
            }
            // The next one, and whoever comes in with it in the same moment.
            let mut events = [null_mut(); 4];
            let mut many = 0;
            for (its, was) in all.iter().zip(was) {
                if !was {
                    events[many] = its.told.0;
                    many += 1;
                }
            }
            let heard = WaitForMultipleObjects(many as u32, events.as_ptr(), 0, LONG);
            needs("somebody who is next", (heard as usize) < many);
            // A process that runs is a wait that nobody ends.
            WaitForSingleObject(GetCurrentProcess(), A_WHILE);
            let mut has = [false; 4];
            for (nth, its) in all.iter().enumerate() {
                has[nth] = !was[nth] && its.now() == 0
            }
            say!("  it goes to {}", Who(has));
            for (nth, its) in all.iter().enumerate() {
                if has[nth] {
                    was[nth] = true;
                    needs("an unlock", unlocks(its.its.0, HERE) == 0);
                }
            }
        }
    }
    // Somebody shares it, and somebody waits to be alone.
    needs("a lock", comes_to_have(one, SHARED) == 0);
    let (waits, _) = Waits::begins(0, ALONE);
    let two = opens();
    say!(
        "one shares it and one waits to be alone: a third one shares it at once: {}",
        locks(two.0, HERE, SHARED)
    );
    say!("  it unlocks: {}", unlocks(two.0, HERE));
    say!(
        "  the first one unlocks: {}, and the wait ends: {}",
        unlocks(one.0, HERE),
        waits.comes()
    );
}

const KEY: usize = 0x4b;
const MARK: usize = 0x4d;
/// What the port says next. Nothing comes before the mark that the program has sent itself.
unsafe fn port_says(port: &File) {
    needs(
        "a packet of my own",
        PostQueuedCompletionStatus(port.0, 0, MARK, null()) != 0,
    );
    loop {
        let (mut count, mut key, mut how) = (0, 0, null_mut());
        let error = why(GetQueuedCompletionStatus(
            port.0, &mut count, &mut key, &mut how, LONG,
        ));
        if key == MARK {
            say!("  no more news at the port");
            return;
        }
        needs("a packet", !how.is_null());
        say!(
            "  the port: error {error}, {count} bytes, status {:#x}, its key {}",
            (*how).Internal,
            key == KEY
        );
    }
}
unsafe fn at_a_port() {
    begins_anew();
    let (one, two) = (opens(), opens_to_go_on());
    let port = File(CreateIoCompletionPort(two.0, null_mut(), KEY, 1));
    needs("a port", !port.0.is_null());
    let how = (&raw mut RECORDS).cast::<OVERLAPPED>();
    let asks = |flags: u32| {
        // SAFETY: nobody uses the record any more.
        unsafe {
            how.write(record(HERE.0, null_mut()));
            why(LockFileEx(two.0, flags, 0, HERE.1 as u32, 0, how))
        }
    };
    say!("at a port, alone and at once: {}", asks(ALONE | AT_ONCE));
    port_says(&port);
    how.write(record(HERE.0, null_mut()));
    say!(
        "an unlock there: {}",
        why(UnlockFileEx(two.0, 0, HERE.1 as u32, 0, how))
    );
    port_says(&port);
    say!(
        "an unlock of nothing: {}",
        why(UnlockFileEx(two.0, 0, HERE.1 as u32, 0, how))
    );
    port_says(&port);
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    say!("at once, and somebody has it: {}", asks(ALONE | AT_ONCE));
    port_says(&port);
    say!("it waits: {}", asks(ALONE));
    port_says(&port);
    say!("  the other one unlocks: {}", unlocks(one.0, HERE));
    next_packet(&port);
    say!(
        "  an unlock of it: {}",
        why(UnlockFileEx(two.0, 0, HERE.1 as u32, 0, how))
    );
    port_says(&port);
    needs("a lock", comes_to_have(&one, ALONE) == 0);
    say!("it waits once more: {}", asks(ALONE));
    say!("  it's taken back: {}", why(CancelIoEx(two.0, how)));
    next_packet(&port);
    say!("and once more: {}", asks(ALONE));
    drop(two);
    say!("  its handle is closed");
    next_packet(&port);
}
/// One that has to come, however long that takes.
unsafe fn next_packet(port: &File) {
    let (mut count, mut key, mut how) = (0, 0, null_mut());
    let error = why(GetQueuedCompletionStatus(
        port.0, &mut count, &mut key, &mut how, LONG,
    ));
    if how.is_null() {
        say!("  the port says nothing within ten seconds: {error}");
        return;
    }
    say!(
        "  the port: error {error}, {count} bytes, status {:#x}",
        (*how).Internal
    );
}

/// How long a lock lasts.
unsafe fn ends() {
    begins_anew();
    let (one, two) = (opens(), opens());
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    let copy = a_second_handle(&one);
    drop(one);
    say!(
        "the handle is closed, and a copy of it is there: {}",
        what_is_there(two.0, HERE)
    );
    say!("  the copy unlocks: {}", unlocks(copy.0, HERE));
    needs("a lock", locks(copy.0, HERE, ALONE) == 0);
    drop(copy);
    say!(
        "the last copy is closed: a wait for it ends {}",
        comes_to_have(&two, ALONE)
    );
    unlocks(two.0, HERE);
    say!("a child takes it alone: {}", child(b'E', 0));
    say!(
        "  it has ended: a wait for it ends {}",
        comes_to_have(&two, ALONE)
    );
    say!("  that handle unlocks: {}", unlocks(two.0, HERE));
    // A child has a copy, and ends. Is the lock still there?
    let one = opens();
    can_be_inherited(&one);
    needs("a lock", locks(one.0, HERE, ALONE) == 0);
    say!(
        "a child reads by a copy of the handle, and ends: {}",
        child(b'R', one.0 as usize)
    );
    say!("  after that {}", what_is_there(two.0, HERE));
    drop(one);
    // The same name for another file.
    needs("a lock", comes_to_have(&two, ALONE) == 0);
    let said = why(MoveFileExW(FILE, MOVED, 0));
    if said != 0 {
        say!("a file with a lock gets no other name: {said}");
        return;
    }
    begins_new_beside();
    let three = opens();
    say!(
        "another file has the old name now: {}",
        what_is_there(three.0, HERE)
    );
    let old = sure(tries(MOVED, BOTH, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL));
    say!(
        "  the locked one by its new name: {}",
        what_is_there(old.0, HERE)
    );
}
unsafe fn begins_new_beside() {
    let its = sure(tries(FILE, BOTH, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL));
    drop(its)
}

/// How many one handle can have.
unsafe fn many() {
    const MANY: u64 = 5_000;
    begins_anew();
    let (one, two) = (opens(), opens());
    for kind_of in [SHARED, ALONE] {
        let mut error = 0;
        let mut count = 0;
        while count < MANY && error == 0 {
            error = locks(one.0, Part(count * 2, 1), kind_of);
            if error == 0 {
                count += 1
            }
        }
        say!(
            "{} at {MANY} places that don't touch: {count} went well, and then {error}",
            kind(kind_of)
        );
        say!(
            "  the last of them: {}",
            what_is_there(two.0, Part(count.saturating_sub(1) * 2, 1))
        );
        let mut gone = 0;
        for nth in 0..count {
            if unlocks(one.0, Part(nth * 2, 1)) == 0 {
                gone += 1
            }
        }
        say!("  {gone} unlocks went well");
    }
    let mut count = 0;
    while count < MANY && locks(one.0, HERE, SHARED) == 0 {
        count += 1
    }
    say!("shared {MANY} times at one place: {count} went well");
    let mut gone = 0;
    while gone < MANY && unlocks(one.0, HERE) == 0 {
        gone += 1
    }
    say!(
        "  {gone} unlocks went well, and then {}",
        what_is_there(two.0, HERE)
    );
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    // SAFETY: the program has one thread here, and what it calls is documented.
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        // A child: a space, a large letter, and sixteen others that are a handle.
        if len > 18 && *line.add(len - 18) == u16::from(b' ') {
            let letter = *line.add(len - 17) as u8;
            if letter.is_ascii_uppercase() {
                let handle = (len - 16..len).fold(0, |sum, at| {
                    sum << 4 | (*line.add(at) as usize).wrapping_sub(97) & 15
                });
                is_child(letter, handle as HANDLE)
            }
        }
        begins();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'p', pairs as unsafe fn()),
            (b'r', ranges),
            (b'u', unlocking),
            (b'i', uses),
            (b'a', arguments),
            (b'w', waiting),
            (b'e', ends),
            (b'm', many),
        ] {
            if only.is_none_or(|its| its == letter) {
                part()
            }
        }
        say!("the folder goes: {}", cleans());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    // SAFETY: as above.
    unsafe {
        cleans();
        ExitProcess(101)
    }
}

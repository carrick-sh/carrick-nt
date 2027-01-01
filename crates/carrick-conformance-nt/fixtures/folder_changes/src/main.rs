//! Clean-room x86_64 Windows console fixture asking who hears of what in a folder: `ReadDirectoryChangesW`, as libuv calls it for `fs.watch`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1, `deps/uv/src/win/fs-event.c`.
//! - It opens the folder with `FILE_LIST_DIRECTORY`, shares everything, and says `FILE_FLAG_BACKUP_SEMANTICS` and `FILE_FLAG_OVERLAPPED`. For a file it watches the folder that the file is in.
//! - The handle is at the loop's port. One read at a time has room for 4,096 bytes and asks for all kinds of changes but none that Microsoft's page doesn't name. The next read comes once the news of the
//!   last one have been told.
//! - If a read is over without a byte, the program hears "change" without a name. New, gone and both halves of another name are "rename", and all else is "change".
//! - Error 5 means that the folder itself has gone, if `FileStandardInfo` says that it goes.
//! - It looks each name up with `GetLongPathNameW`, but for those that are no longer there.
//! - To stop it closes the handle.
//!
//! **Nothing here is a matter of luck.** After each change the program makes a folder whose name is a mark, and listens until the news of that mark come. So "no news" means that a later change has been heard
//! and nothing before it. Windows promises neither an order nor how often it says the same, so the news of a change are a set: each once, by their names. Only what is made while nobody reads is told as it
//! stands in the buffer. Nobody asks what comes of a write while the file stays open and isn't flushed: that is up to Windows' own clock.
//!
//! With a letter behind its name (`folder_changes r`) it asks only the questions of one part: `c`, `r`, `s`, `w`, `e`, `f` or `n`. The recording is of all of them.
//!
//! Each line of output is `question: answer`. A status is a hexadecimal number, and an error of Windows a decimal one. 0 means that it went well. It says what it saw and never whether that is right.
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
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, FILETIME,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileW, CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileDispositionInfo,
    FileStandardInfo, FlushFileBuffers, GetFileAttributesW, GetFileInformationByHandleEx,
    GetLongPathNameW, GetTempPathW, MoveFileExW, ReadDirectoryChangesW, ReadFile, RemoveDirectoryW,
    SetEndOfFile, SetFileAttributesW, SetFileInformationByHandle, SetFileTime, WriteFile,
    CREATE_ALWAYS, CREATE_NEW, DELETE, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_NORMAL, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO,
    FILE_WRITE_ATTRIBUTES, INVALID_FILE_ATTRIBUTES, MOVEFILE_REPLACE_EXISTING, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
};
use windows_sys::Win32::System::IO::{
    CancelIo, CancelIoEx, CreateIoCompletionPort, GetOverlappedResult, GetQueuedCompletionStatus,
    OVERLAPPED,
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
/// The folder that somebody watches, its other name, and one beside it that nobody watches.
const WATCHED: *const u16 = w!("w");
const TOPS: [&str; 3] = ["w", "v", "out"];
/// The names of folders that can have a file in them.
const FOLDERS: [&str; 3] = ["place", "kit", "new"];
/// All names that it ever makes in a folder.
const NAMES: [&str; 23] = [
    "one",
    "two",
    "new",
    "in",
    "sub",
    "other",
    "link",
    "place",
    "kit",
    "a longer name.txt",
    "a",
    "bb",
    "ccc",
    "dddd",
    "eeeee",
    "abc",
    "b",
    "x",
    "m0",
    "m1",
    "m2",
    "m3",
    "m4",
];

/// A path below our folder.
struct Path([u16; 64]);
impl Path {
    fn of(names: &[&str]) -> Path {
        let mut its = [0; 64];
        let mut to = its.iter_mut();
        for (nth, name) in names.iter().enumerate() {
            let before = if nth == 0 { "" } else { "\\" };
            for byte in before.bytes().chain(name.bytes()) {
                if let Some(to) = to.next() {
                    *to = u16::from(byte)
                }
            }
        }
        // The last one stays a zero, because no path here is that long.
        Path(its)
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
}

/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-folder_changes-" {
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
unsafe fn is_there(name: *const u16) -> bool {
    GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES
}
unsafe fn takes_away(name: *const u16) {
    if is_there(name) {
        SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
        DeleteFileW(name);
        RemoveDirectoryW(name);
    }
}
/// Takes away what a question has left, by its names and nothing else.
unsafe fn clears() {
    for top in TOPS {
        for folder in FOLDERS {
            for name in NAMES {
                takes_away(Path::of(&[top, folder, name]).at())
            }
        }
        for name in NAMES {
            takes_away(Path::of(&[top, name]).at())
        }
        takes_away(Path::of(&[top]).at())
    }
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

const ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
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
    let its = CreateFileW(name, rights, ALL, null(), how, flags, null_mut());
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
unsafe fn holds(name: *const u16, rights: u32) -> File {
    sure(tries(
        name,
        rights,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
    ))
}
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}
const LONG_AGO: FILETIME = FILETIME {
    dwLowDateTime: 0,
    dwHighDateTime: 0x01c0_0000,
};
const LATER: FILETIME = FILETIME {
    dwLowDateTime: 0,
    dwHighDateTime: 0x01c1_0000,
};
/// So many bytes at the beginning, and it's closed.
unsafe fn writes(name: *const u16, how: u32, len: u32) -> u32 {
    match tries(name, GENERIC_WRITE, how, FILE_ATTRIBUTE_NORMAL) {
        Ok(its) => writes_by(its.0, len),
        Err(error) => error,
    }
}
unsafe fn writes_by(its: HANDLE, len: u32) -> u32 {
    let mut count = 0;
    if len == 0 {
        return 0;
    }
    why(WriteFile(
        its,
        b"hello, world".as_ptr(),
        len,
        &mut count,
        null_mut(),
    ))
}
unsafe fn has_time(name: *const u16, time: FILETIME) -> u32 {
    match tries(
        name,
        FILE_WRITE_ATTRIBUTES,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
    ) {
        Ok(its) => why(SetFileTime(its.0, null(), null(), &time)),
        Err(error) => error,
    }
}
unsafe fn makes_folder(name: *const u16) -> u32 {
    why(CreateDirectoryW(name, null()))
}
unsafe fn moves(from: *const u16, to: *const u16) -> u32 {
    why(MoveFileExW(from, to, MOVEFILE_REPLACE_EXISTING))
}
unsafe fn links(new: *const u16, of: *const u16) -> u32 {
    why(CreateHardLinkW(new, of, null()))
}
unsafe fn marks(name: *const u16, marks: u32) -> u32 {
    why(SetFileAttributesW(name, marks))
}
/// Nothing of the last question is left. In `w` are `one`, `two` and `place` with `in`, and in `out` are `other` and `kit` with `in`. All files have 5 bytes and an old time.
unsafe fn begins_anew() {
    clears();
    for top in TOPS {
        needs("an empty folder", !is_there(Path::of(&[top]).at()))
    }
    for folder in [w!("w"), w!("w\\place"), w!("out"), w!("out\\kit")] {
        needs("a folder in it", makes_folder(folder) == 0)
    }
    for file in [
        w!("w\\one"),
        w!("w\\two"),
        w!("w\\place\\in"),
        w!("out\\other"),
        w!("out\\kit\\in"),
    ] {
        needs("a file with its bytes", writes(file, CREATE_NEW, 5) == 0);
        needs("a file with its time", has_time(file, LONG_AGO) == 0)
    }
}

/// How much room libuv has for news.
const ROOM: u32 = 4096;
/// Every kind of change that libuv asks for.
const EVERYTHING: u32 = 0x17f;
/// A wait that is longer than this means that nothing comes.
const LONG: u32 = 10_000;
const KEY: usize = 0x4b;
/// Where the news of two who watch come. Windows writes there as long as a read waits, so they stay in one place. Each begins at a multiple of 4.
static mut BUFFERS: [[u32; 1024]; 2] = [[0; 1024]; 2];
static mut RECORDS: [OVERLAPPED; 2] = unsafe { zeroed() };

/// The end of a read, as the port tells it.
#[derive(Clone, Copy)]
struct Packet {
    /// The error, or 0.
    error: u32,
    bytes: u32,
    status: u32,
    is_its: bool,
}
impl Display for Packet {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let Packet {
            error,
            bytes,
            status,
            ..
        } = self;
        write!(f, "error {error}, {bytes} bytes, status {status:#x}")?;
        if !self.is_its {
            f.write_str(", with another key or record")?
        }
        Ok(())
    }
}
/// What the port has told, or that it has told nothing.
struct Told(Option<Packet>);
impl Display for Told {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Some(its) => its.fmt(f),
            None => f.write_str("nothing"),
        }
    }
}
/// Somebody who watches a folder as libuv does.
struct Watch {
    /// `None` once it's closed.
    folder: Option<File>,
    port: File,
    nth: usize,
    whole: i32,
    /// A read waits.
    waits: bool,
}
impl Watch {
    unsafe fn of(name: *const u16, whole: i32, nth: usize) -> Watch {
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
        let folder = sure(tries(name, FILE_LIST_DIRECTORY, OPEN_EXISTING, flags));
        let port = CreateIoCompletionPort(folder.0, null_mut(), KEY, 1);
        needs("a port", !port.is_null());
        Watch {
            folder: Some(folder),
            port: File(port),
            nth,
            whole,
            waits: false,
        }
    }
    fn handle(&self) -> HANDLE {
        self.folder.as_ref().map_or(null_mut(), |its| its.0)
    }
    unsafe fn record(&self) -> *mut OVERLAPPED {
        (&raw mut RECORDS).cast::<OVERLAPPED>().add(self.nth)
    }
    unsafe fn buffer(&self) -> *mut u8 {
        (&raw mut BUFFERS)
            .cast::<[u32; 1024]>()
            .add(self.nth)
            .cast()
    }
    /// Asks for the next news: what the call says, and the last error, which was 77.
    unsafe fn asks(&mut self, room: u32) -> (i32, u32) {
        needs("one read at a time", !self.waits);
        self.record().write(zeroed());
        SetLastError(77);
        let said = ReadDirectoryChangesW(
            self.handle(),
            self.buffer().cast(),
            room,
            self.whole,
            EVERYTHING,
            null_mut(),
            self.record(),
            None,
        );
        self.waits = said != 0;
        (said, GetLastError())
    }
    /// The end of the read, if it comes.
    unsafe fn is_told(&mut self) -> Told {
        let (mut bytes, mut key, mut record) = (0, 0, null_mut());
        let said = GetQueuedCompletionStatus(self.port.0, &mut bytes, &mut key, &mut record, LONG);
        let error = why(said);
        if record.is_null() {
            return Told(None);
        }
        self.waits = false;
        Told(Some(Packet {
            error,
            bytes,
            status: (*self.record()).Internal as u32,
            is_its: key == KEY && record == self.record(),
        }))
    }
    /// The news that are in the buffer, one after the other: where each is, where the next one is, what has happened, and the name.
    unsafe fn news(&self, bytes: u32, mut tells: impl FnMut(u32, u32, &News)) {
        if bytes == 0 {
            return;
        }
        let mut at = 0;
        loop {
            let its = self.buffer().add(at as usize);
            let number = |nth: usize| its.add(nth * 4).cast::<u32>().read_unaligned();
            let (next, what, len) = (number(0), number(1), number(2));
            let mut news = News {
                what,
                name: [0; 40],
                len: (len / 2) as usize,
            };
            for (nth, to) in news.name.iter_mut().take(news.len).enumerate() {
                *to = its.add(12 + nth * 2).cast::<u16>().read_unaligned()
            }
            tells(at, next, &news);
            if next == 0 {
                break;
            }
            at += next
        }
    }
    /// Listens until this mark is new, and says what has come before it.
    unsafe fn until(&mut self, mark: &str) -> Set {
        let mut all = Set::default();
        loop {
            if !self.waits {
                let (said, _) = self.asks(ROOM);
                needs("a read", said != 0)
            }
            let Told(Some(its)) = self.is_told() else {
                needs("the news of a mark", false);
                ExitProcess(9)
            };
            SetLastError(its.error);
            needs("news without a mistake", its.error == 0 && its.is_its);
            if its.bytes == 0 {
                all.are_lost = true
            }
            let mut is_here = false;
            self.news(its.bytes, |_, _, news| {
                is_here |= news.what == 1 && news.is(mark);
                if !news.is_a_mark() {
                    all.has(news)
                }
            });
            // If they are lost, the mark may be among them.
            if is_here || all.are_lost {
                return all;
            }
        }
    }
    /// The read is taken back, if there is one, and its end comes.
    unsafe fn rests(&mut self) {
        if self.waits {
            CancelIoEx(self.handle(), self.record());
            if self.is_told().0.is_none() {
                say!("  not even a cancel ends this read")
            }
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: nobody writes to the buffer after this.
        unsafe { self.rests() }
    }
}

/// One entry of a buffer.
#[derive(Clone, Copy)]
struct News {
    what: u32,
    name: [u16; 40],
    len: usize,
}
impl News {
    fn letters(&self) -> &[u16] {
        self.name.get(..self.len).unwrap_or(&self.name)
    }
    fn is(&self, name: &str) -> bool {
        self.letters()
            .iter()
            .copied()
            .eq(name.bytes().map(u16::from))
    }
    fn is_a_mark(&self) -> bool {
        ["m0", "m1", "m2", "m3", "m4"]
            .iter()
            .any(|its| self.is(its))
    }
}
impl Display for News {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        match self.what {
            1 => f.write_str("new ")?,
            2 => f.write_str("gone ")?,
            3 => f.write_str("changed ")?,
            4 => f.write_str("was ")?,
            5 => f.write_str("is ")?,
            other => write!(f, "action {other} ")?,
        }
        f.write_str("`")?;
        for unit in self.letters() {
            let letter = char::from_u32(u32::from(*unit)).filter(char::is_ascii);
            f.write_char(letter.unwrap_or('?'))?
        }
        f.write_str("`")
    }
}
/// Each news once, by their names and then by what has happened.
struct Set {
    all: [News; 12],
    count: usize,
    are_lost: bool,
}
impl Default for Set {
    fn default() -> Set {
        let none = News {
            what: 0,
            name: [0; 40],
            len: 0,
        };
        Set {
            all: [none; 12],
            count: 0,
            are_lost: false,
        }
    }
}
impl Set {
    fn has(&mut self, news: &News) {
        let order = |its: &News| {
            let names = its.letters().iter().cmp(news.letters().iter());
            names.then(its.what.cmp(&news.what))
        };
        let all = &self.all[..self.count];
        if all.iter().any(|its| order(its).is_eq()) {
            return;
        }
        let at = all.iter().take_while(|its| order(its).is_lt()).count();
        // SAFETY: as everywhere here.
        unsafe { needs("room for the news", self.count < self.all.len()) }
        // There is no C library here that could move them all at once.
        for to in (at..self.count).rev() {
            self.all.swap(to, to + 1)
        }
        self.all[at] = *news;
        self.count += 1
    }
}
impl Display for Set {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        if self.are_lost {
            f.write_str("some are lost; ")?
        }
        if self.count == 0 {
            return f.write_str("no news");
        }
        for (nth, news) in self.all[..self.count].iter().enumerate() {
            if nth > 0 {
                f.write_str(", ")?
            }
            news.fmt(f)?
        }
        Ok(())
    }
}
/// Makes the mark in the folder that is watched, whatever that is called now.
unsafe fn has_mark(mark: &str) {
    let top = if is_there(WATCHED) { "w" } else { "v" };
    let its = makes_folder(Path::of(&[top, mark]).at());
    needs("a mark", its == 0)
}
/// Somebody who watches `w` and has heard of everything before.
unsafe fn watches(whole: i32) -> Watch {
    let mut its = Watch::of(WATCHED, whole, 0);
    let (said, _) = its.asks(ROOM);
    needs("the first read", said != 0);
    has_mark("m0");
    its.until("m0");
    its
}

/// What a question keeps open from one step to the next.
static HELD: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
unsafe fn keeps(its: File) -> u32 {
    HELD.store(its.0, SeqCst);
    core::mem::forget(its);
    0
}
unsafe fn lets_go() -> u32 {
    let its = HELD.swap(null_mut(), SeqCst);
    if its.is_null() {
        0
    } else {
        why(CloseHandle(its))
    }
}
/// What is done, and its error. The news of each step are told by themselves.
type Step = (&'static str, fn() -> u32);
const MARKS: [&str; 4] = ["m1", "m2", "m3", "m4"];
unsafe fn asks(steps: &[Step], whole: i32) {
    begins_anew();
    let mut watch = watches(whole);
    for ((what, does), mark) in steps.iter().zip(MARKS) {
        let error = does();
        has_mark(mark);
        let news = watch.until(mark);
        say!("  {what}: {error}; {news}")
    }
    lets_go();
}
unsafe fn holds_one() -> u32 {
    keeps(holds(w!("w\\one"), GENERIC_READ))
}
unsafe fn goes_with_the_last_handle() -> u32 {
    let its = holds(w!("w\\one"), DELETE);
    let goes = 1u8;
    let what = (&raw const goes).cast();
    why(SetFileInformationByHandle(
        its.0,
        FileDispositionInfo,
        what,
        1,
    ))
}
/// What is done to files and folders, and who hears of it.
const QUESTIONS: &[&[Step]] = &[
    &[("a new file without bytes", || unsafe {
        writes(w!("w\\new"), CREATE_NEW, 0)
    })],
    &[("a new file with 5 bytes", || unsafe {
        writes(w!("w\\new"), CREATE_NEW, 5)
    })],
    &[("a new folder", || unsafe { makes_folder(w!("w\\new")) })],
    &[("5 other bytes in `one`", || unsafe {
        writes(w!("w\\one"), OPEN_EXISTING, 5)
    })],
    &[("7 bytes in `one`, which had 5", || unsafe {
        writes(w!("w\\one"), OPEN_EXISTING, 7)
    })],
    &[("`one` is emptied", || unsafe {
        writes(w!("w\\one"), CREATE_ALWAYS, 0)
    })],
    &[("`one` is emptied and has 5 bytes again", || unsafe {
        writes(w!("w\\one"), CREATE_ALWAYS, 5)
    })],
    &[
        ("`one` is opened to write", || unsafe {
            keeps(holds(w!("w\\one"), GENERIC_WRITE))
        }),
        ("it has 7 bytes, and they are flushed", || unsafe {
            let its = HELD.load(SeqCst);
            match writes_by(its, 7) {
                0 => why(FlushFileBuffers(its)),
                error => error,
            }
        }),
        ("it's closed", || unsafe { lets_go() }),
    ],
    &[
        ("`one` is opened to write", || unsafe {
            keeps(holds(w!("w\\one"), GENERIC_WRITE))
        }),
        ("it's cut to nothing", || unsafe {
            why(SetEndOfFile(HELD.load(SeqCst)))
        }),
        ("it's closed", || unsafe { lets_go() }),
    ],
    &[("`one` is opened, read and closed", || unsafe {
        let its = holds(w!("w\\one"), GENERIC_READ);
        let (mut byte, mut count) = (0u8, 0);
        why(ReadFile(its.0, &raw mut byte, 1, &mut count, null_mut()))
    })],
    &[
        ("`one` becomes hidden", || unsafe {
            marks(w!("w\\one"), FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_HIDDEN)
        }),
        ("it gets the same marks once more", || unsafe {
            marks(w!("w\\one"), FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_HIDDEN)
        }),
    ],
    &[
        ("`one` gets another time", || unsafe {
            has_time(w!("w\\one"), LATER)
        }),
        ("it gets the same time once more", || unsafe {
            has_time(w!("w\\one"), LATER)
        }),
    ],
    &[("`one` is called `new`", || unsafe {
        moves(w!("w\\one"), w!("w\\new"))
    })],
    &[("`one` is called `ONE`", || unsafe {
        moves(w!("w\\one"), w!("w\\ONE"))
    })],
    &[("`one` takes the place of `two`", || unsafe {
        moves(w!("w\\one"), w!("w\\two"))
    })],
    &[("`one` goes out", || unsafe {
        moves(w!("w\\one"), w!("out\\one"))
    })],
    &[("`other` comes in", || unsafe {
        moves(w!("out\\other"), w!("w\\other"))
    })],
    &[
        ("`other` comes in and takes the place of `one`", || unsafe {
            moves(w!("out\\other"), w!("w\\one"))
        }),
    ],
    &[("`one` is copied to `new`", || unsafe {
        why(CopyFileW(w!("w\\one"), w!("w\\new"), 1))
    })],
    &[("`one` is deleted", || unsafe {
        why(DeleteFileW(w!("w\\one")))
    })],
    &[
        ("somebody opens `one`", || unsafe { holds_one() }),
        ("another one deletes it", || unsafe {
            why(DeleteFileW(w!("w\\one")))
        }),
        ("the last handle is closed", || unsafe { lets_go() }),
    ],
    &[
        ("somebody opens `one`", || unsafe { holds_one() }),
        (
            "another one says that it goes with the last handle",
            || unsafe { goes_with_the_last_handle() },
        ),
        ("the last handle is closed", || unsafe { lets_go() }),
    ],
    &[
        ("`one` is called `new` too", || unsafe {
            links(w!("w\\new"), w!("w\\one"))
        }),
        ("7 bytes by the name `new`", || unsafe {
            writes(w!("w\\new"), OPEN_EXISTING, 7)
        }),
        ("the name `new` is deleted", || unsafe {
            why(DeleteFileW(w!("w\\new")))
        }),
    ],
    &[
        ("`one` has a name outside too", || unsafe {
            links(w!("out\\link"), w!("w\\one"))
        }),
        ("7 bytes by the name outside", || unsafe {
            writes(w!("out\\link"), OPEN_EXISTING, 7)
        }),
        ("the name outside is deleted", || unsafe {
            why(DeleteFileW(w!("out\\link")))
        }),
    ],
    &[("`other` is called `w\\link` too", || unsafe {
        links(w!("w\\link"), w!("out\\other"))
    })],
    &[
        ("a new folder", || unsafe { makes_folder(w!("w\\new")) }),
        ("it's deleted", || unsafe {
            why(RemoveDirectoryW(w!("w\\new")))
        }),
    ],
    &[("`place` is called `new`", || unsafe {
        moves_folder(w!("w\\place"), w!("w\\new"))
    })],
    &[("`place` goes out, with its file", || unsafe {
        moves_folder(w!("w\\place"), w!("out\\place"))
    })],
    &[("`kit` comes in, with its file", || unsafe {
        moves_folder(w!("out\\kit"), w!("w\\kit"))
    })],
    &[("`place` becomes hidden", || unsafe {
        marks(w!("w\\place"), FILE_ATTRIBUTE_HIDDEN)
    })],
    &[("`place` gets another time", || unsafe {
        has_time(w!("w\\place"), LATER)
    })],
    &[("a new file in `place`", || unsafe {
        writes(w!("w\\place\\new"), CREATE_NEW, 5)
    })],
    &[("a new folder in `place`", || unsafe {
        makes_folder(w!("w\\place\\sub"))
    })],
    &[("7 bytes in `place\\in`", || unsafe {
        writes(w!("w\\place\\in"), OPEN_EXISTING, 7)
    })],
    &[("`place\\in` becomes hidden", || unsafe {
        marks(w!("w\\place\\in"), FILE_ATTRIBUTE_HIDDEN)
    })],
    &[("`place\\in` is called `place\\new`", || unsafe {
        moves(w!("w\\place\\in"), w!("w\\place\\new"))
    })],
    &[("`place\\in` comes up", || unsafe {
        moves(w!("w\\place\\in"), w!("w\\in"))
    })],
    &[("`one` goes down into `place`", || unsafe {
        moves(w!("w\\one"), w!("w\\place\\one"))
    })],
    &[("`place\\in` goes out", || unsafe {
        moves(w!("w\\place\\in"), w!("out\\in"))
    })],
    &[("`other` comes into `place`", || unsafe {
        moves(w!("out\\other"), w!("w\\place\\other"))
    })],
    &[("`place\\in` is deleted", || unsafe {
        why(DeleteFileW(w!("w\\place\\in")))
    })],
    &[("the folder itself becomes hidden", || unsafe {
        marks(WATCHED, FILE_ATTRIBUTE_HIDDEN)
    })],
    &[("the folder itself gets another time", || unsafe {
        has_time(WATCHED, LATER)
    })],
    &[
        ("the folder itself is called `v`", || unsafe {
            moves_folder(WATCHED, w!("v"))
        }),
        ("a new file in it", || unsafe {
            let name = if is_there(WATCHED) {
                w!("w\\new")
            } else {
                w!("v\\new")
            };
            writes(name, CREATE_NEW, 5)
        }),
    ],
];
/// Nothing can take the place of a folder in this way.
unsafe fn moves_folder(from: *const u16, to: *const u16) -> u32 {
    why(MoveFileExW(from, to, 0))
}
unsafe fn changes() {
    for (whole, what) in [(0, "the folder alone"), (1, "the folder and all below")] {
        say!("{what}: a change, its error, and the news");
        for steps in QUESTIONS {
            asks(steps, whole)
        }
    }
    say!("two watch the same folder, and a file is new");
    begins_anew();
    let mut first = watches(0);
    let mut second = Watch::of(WATCHED, 1, 1);
    let (said, _) = second.asks(ROOM);
    needs("the second one's read", said != 0);
    let error = writes(w!("w\\new"), CREATE_NEW, 0);
    has_mark("m1");
    let (one, other) = (first.until("m1"), second.until("m1"));
    say!("  {error}; the first one: {one}; the other: {other}")
}

/// What a read has brought, entry by entry.
unsafe fn tells(watch: &Watch, its: &Told) {
    let bytes = its.0.map_or(0, |its| its.bytes);
    watch.news(bytes, |at, next, news| {
        let len = news.len * 2;
        say!("  at {at}: {news}, its name has {len} bytes, and the next one is {next} further")
    })
}
/// Six changes one after the other, each of a name alone.
unsafe fn six_changes() {
    for name in [w!("w\\a"), w!("w\\bb"), w!("w\\ccc"), w!("w\\dddd")] {
        needs("a folder", makes_folder(name) == 0)
    }
    needs(
        "another name",
        moves_folder(w!("w\\a"), w!("w\\eeeee")) == 0,
    );
    needs("one less", RemoveDirectoryW(w!("w\\bb")) != 0)
}
unsafe fn records() {
    begins_anew();
    let mut watch = Watch::of(WATCHED, 0, 0);
    let (said, error) = watch.asks(ROOM);
    say!("a read before anything has happened: {said}, last error {error}");
    needs("a folder", makes_folder(w!("w\\abc")) == 0);
    let its = watch.is_told();
    say!("then a folder is new: {its}");
    tells(&watch, &its);
    six_changes();
    let (said, error) = watch.asks(ROOM);
    say!("a read after six changes: {said}, last error {error}");
    let its = watch.is_told();
    say!("its end: {its}");
    tells(&watch, &its);
    drop(watch);
    begins_anew();
    let mut watch = Watch::of(WATCHED, 1, 0);
    needs("a folder", makes_folder(w!("w\\a")) == 0);
    watch.asks(ROOM);
    needs("a folder", makes_folder(w!("w\\bb")) == 0);
    let its = watch.is_told();
    say!("one change between the open and the first read, and one after that: {its}");
    tells(&watch, &its);
}

/// A read with so much room, a change, and its end. A call that says no has none.
unsafe fn a_read_with(watch: &mut Watch, room: u32, name: *const u16) {
    let (said, error) = watch.asks(room);
    if said == 0 {
        say!("  room for {room} bytes: no read, error {error}");
        return;
    }
    needs("a folder", makes_folder(name) == 0);
    let its = watch.is_told();
    say!("  room for {room} bytes: {its}");
    tells(watch, &its);
    watch.rests()
}
unsafe fn little_room() {
    for room in [0, 4, 12, 16, 17, 18, 20, 24] {
        begins_anew();
        say!("first a read with room for {room} bytes, and then `abc` is new, which needs 18");
        let mut watch = Watch::of(WATCHED, 0, 0);
        a_read_with(&mut watch, room, w!("w\\abc"));
        say!("then once more, and `b` is new, which needs 14");
        a_read_with(&mut watch, room, w!("w\\b"));
        say!("then with much room, and `dddd` is new");
        a_read_with(&mut watch, ROOM, w!("w\\dddd"))
    }
    for (first, second) in [(64, 64), (64, ROOM), (ROOM, 64)] {
        begins_anew();
        let mut watch = Watch::of(WATCHED, 0, 0);
        say!("a read with room for {first} bytes, then six changes, and then room for {second}");
        a_read_with(&mut watch, first, w!("w\\abc"));
        six_changes();
        watch.asks(second);
        let its = watch.is_told();
        say!("  after them: {its}");
        tells(&watch, &its);
        watch.rests();
        say!("  and then `x` is new");
        a_read_with(&mut watch, second, w!("w\\x"))
    }
    begins_anew();
    let mut watch = watches(0);
    for _ in 0..200 {
        needs(
            "another name",
            moves_folder(w!("w\\one"), w!("w\\new")) == 0,
        );
        needs(
            "the old name",
            moves_folder(w!("w\\new"), w!("w\\one")) == 0,
        )
    }
    watch.asks(ROOM);
    let its = watch.is_told();
    say!("400 other names while nobody reads, with room as libuv has: {its}");
    say!("  and then `x` is new");
    a_read_with(&mut watch, ROOM, w!("w\\x"))
}

/// The error of a read that somebody asks for in a wrong way, or 0. What waits is taken back.
unsafe fn is_wrong(its: HANDLE, buffer: *mut c_void, room: u32, filter: u32) -> u32 {
    let record = (&raw mut RECORDS).cast::<OVERLAPPED>();
    record.write(zeroed());
    let said = ReadDirectoryChangesW(its, buffer, room, 0, filter, null_mut(), record, None);
    let error = why(said);
    if said != 0 {
        let mut bytes = 0;
        CancelIoEx(its, record);
        // No port has this handle, so the handle itself says when it's over.
        GetOverlappedResult(its, record, &mut bytes, 1);
    }
    error
}
unsafe fn wrong_calls() {
    begins_anew();
    let buffer = (&raw mut BUFFERS).cast::<c_void>();
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
    let opens = |name, rights| unsafe { sure(tries(name, rights, OPEN_EXISTING, flags)) };
    let folder = opens(WATCHED, FILE_LIST_DIRECTORY);
    say!(
        "a read that is right: {}",
        is_wrong(folder.0, buffer, ROOM, EVERYTHING)
    );
    say!("by which handle");
    for (rights, what) in [
        (GENERIC_READ, "it reads"),
        (FILE_READ_ATTRIBUTES, "it reads marks"),
        (DELETE, "it deletes"),
    ] {
        let its = opens(WATCHED, rights);
        say!("  {what}: {}", is_wrong(its.0, buffer, ROOM, EVERYTHING))
    }
    let file = opens(w!("w\\one"), FILE_LIST_DIRECTORY);
    say!("  a file: {}", is_wrong(file.0, buffer, ROOM, EVERYTHING));
    let event = CreateEventW(null(), 1, 0, null());
    needs("an event", !event.is_null());
    let event = File(event);
    say!(
        "  an event: {}",
        is_wrong(event.0, buffer, ROOM, EVERYTHING)
    );
    say!("  none: {}", is_wrong(null_mut(), buffer, ROOM, EVERYTHING));
    say!("for which changes");
    for filter in [0, 1, 0x80, 0x100, 0x200, 0xfff, 0x1000, 0x8000_0000] {
        say!(
            "  {filter:#x}: {}",
            is_wrong(folder.0, buffer, ROOM, filter)
        )
    }
    say!(
        "into an odd place: {}, two bytes off: {}, into none: {}",
        is_wrong(folder.0, buffer.wrapping_byte_add(1), 1000, EVERYTHING),
        is_wrong(folder.0, buffer.wrapping_byte_add(2), 1000, EVERYTHING),
        is_wrong(folder.0, null_mut(), ROOM, EVERYTHING)
    )
}

/// What `FileStandardInfo` says of a folder that may have gone, as libuv asks it.
unsafe fn facts(its: HANDLE) -> (u32, u32, bool, bool) {
    let mut told: FILE_STANDARD_INFO = zeroed();
    let to = (&raw mut told).cast();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    let error = why(GetFileInformationByHandleEx(its, FileStandardInfo, to, len));
    (
        error,
        told.NumberOfLinks,
        told.DeletePending != 0,
        told.Directory != 0,
    )
}
/// The watched folder is empty, and a read waits.
unsafe fn watches_an_empty_one() -> Watch {
    begins_anew();
    for name in ["one", "two"] {
        takes_away(Path::of(&["w", name]).at())
    }
    takes_away(w!("w\\place\\in"));
    takes_away(w!("w\\place"));
    Watch::of(WATCHED, 0, 0)
}
unsafe fn ends() {
    begins_anew();
    let mut watch = watches(0);
    say!(
        "nothing is taken back: {}",
        why(CancelIoEx(watch.handle(), null()))
    );
    watch.asks(ROOM);
    let error = why(CancelIoEx(watch.handle(), watch.record()));
    say!("CancelIoEx: {error}; {}", watch.is_told());
    needs("a folder", makes_folder(w!("w\\a")) == 0);
    has_mark("m1");
    say!(
        "  and a folder is new before the next read: {}",
        watch.until("m1")
    );
    watch.asks(ROOM);
    let error = why(CancelIo(watch.handle()));
    say!("CancelIo: {error}; {}", watch.is_told());

    drop(watch);
    begins_anew();
    let mut watch = watches(0);
    watch.asks(ROOM);
    drop(watch.folder.take());
    say!("CloseHandle while a read waits: {}", watch.is_told());

    drop(watch);
    begins_anew();
    let mut watch = watches(0);
    let (mut copy, ours) = (null_mut(), GetCurrentProcess());
    let (from, same) = (watch.handle(), DUPLICATE_SAME_ACCESS);
    let made = DuplicateHandle(ours, from, ours, &mut copy, 0, 0, same);
    needs("a copy of the handle", made != 0);
    watch.asks(ROOM);
    watch.folder = Some(File(copy));
    needs("a folder", makes_folder(w!("w\\a")) == 0);
    let its = watch.is_told();
    say!("the first of two handles is closed while a read waits, and then a folder is new: {its}");
    tells(&watch, &its);
    watch.asks(ROOM);
    drop(watch.folder.take());
    say!("the other one too: {}", watch.is_told());
    drop(watch);

    for (by_class, what) in [
        (false, "RemoveDirectoryW"),
        (true, "FileDispositionInfo by a handle"),
    ] {
        for waits in [true, false] {
            let mut watch = watches_an_empty_one();
            watch.asks(ROOM);
            if !waits {
                watch.rests()
            }
            let error = if by_class {
                let its = holds(WATCHED, DELETE);
                let goes = 1u8;
                let goes = (&raw const goes).cast();
                why(SetFileInformationByHandle(
                    its.0,
                    FileDispositionInfo,
                    goes,
                    1,
                ))
            } else {
                why(RemoveDirectoryW(WATCHED))
            };
            let how = if waits {
                "a read waits"
            } else {
                "nobody reads"
            };
            say!("the folder itself goes by {what} while {how}: {error}");
            if waits {
                let its = watch.is_told();
                say!("  the read: {its}");
                tells(&watch, &its);
                // If nothing has come, this ends it.
                watch.rests()
            }
            let (error, names, goes, is_a_folder) = facts(watch.handle());
            say!("  FileStandardInfo: {error}; {names} names, it goes: {goes}, a folder: {is_a_folder}");
            let (said, error) = watch.asks(ROOM);
            say!("  the next read: {said}, last error {error}");
            if said != 0 {
                let its = watch.is_told();
                say!("  its end: {its}");
                watch.rests()
            }
            drop(watch);
            say!(
                "  the handle is closed, and the name is there: {}",
                is_there(WATCHED)
            )
        }
    }
}

/// The folder in which a program is.
unsafe fn own_folder() {
    let goes_back = || unsafe {
        let ours = (&raw const OURS).cast::<u16>();
        needs("the way back", SetCurrentDirectoryW(ours) != 0)
    };
    drop(watches_an_empty_one());
    needs("the way in", SetCurrentDirectoryW(WATCHED) != 0);
    let gone = why(RemoveDirectoryW(w!("..\\w")));
    let called = why(MoveFileExW(w!("..\\w"), w!("..\\v"), 0));
    goes_back();
    let after = why(RemoveDirectoryW(WATCHED));
    say!("the folder in which the program is goes: {gone}, is called something else {called}; and once it's in another one it goes: {after}")
}

/// What `GetLongPathNameW` makes of a name.
unsafe fn long_names() {
    begins_anew();
    say!("names as GetLongPathNameW gives them back");
    for (name, what) in [
        (w!("w\\one"), "w\\one"),
        (w!("W\\ONE"), "W\\ONE"),
        (w!("W\\PLACE\\In"), "W\\PLACE\\In"),
        (w!("w/one"), "w/one"),
        (w!("w\\PLACE\\"), "w\\PLACE\\"),
        (w!("w\\.\\ONE"), "w\\.\\ONE"),
        (w!("w\\..\\w\\ONE"), "w\\..\\w\\ONE"),
        (w!("w\\nobody"), "w\\nobody"),
        (w!("w\\one\\in"), "w\\one\\in"),
        (w!("nowhere\\one"), "nowhere\\one"),
        (w!("w\\a?b"), "w\\a?b"),
        (w!("w\\*"), "w\\*"),
        (w!(""), "no name"),
        (w!("NUL"), "NUL"),
    ] {
        let mut long = [0u16; 80];
        SetLastError(77);
        let len = GetLongPathNameW(name, long.as_mut_ptr(), 80);
        let error = GetLastError();
        let news = News {
            what: 5,
            name: core::array::from_fn(|at| long[at]),
            len: if len < 40 { len as usize } else { 0 },
        };
        say!("  {what}: {len} letters, last error {error}; {news}")
    }
    say!("`W\\ONE`, which needs 5 letters and a zero, with room for");
    for room in [0, 1, 5, 6] {
        let mut long = [u16::from(b'#'); 8];
        SetLastError(77);
        let len = GetLongPathNameW(w!("W\\ONE"), long.as_mut_ptr(), room);
        let error = GetLastError();
        let is_written = long[0] != u16::from(b'#');
        say!("  {room}: {len}, last error {error}, something is written: {is_written}")
    }
    say!(
        "without a place, as libuv asks: {}",
        GetLongPathNameW(w!("W\\ONE"), null_mut(), 0)
    );
    // The machine's own part of the path is never told.
    let mut whole = [0u16; 600];
    let ours = (&raw const OURS).cast::<u16>();
    let len = (0..512).take_while(|at| *ours.add(*at) != 0).count();
    for (at, to) in whole.iter_mut().enumerate().take(len) {
        *to = *ours.add(at)
    }
    for (to, from) in whole[len..].iter_mut().zip(b"\\W\\ONE") {
        *to = u16::from(*from)
    }
    let mut long = [0u16; 600];
    let count = GetLongPathNameW(whole.as_ptr(), long.as_mut_ptr(), 600) as usize;
    let end = long.get(count.saturating_sub(6)..count).unwrap_or(&[]);
    let is_found = end
        .iter()
        .copied()
        .eq(b"\\w\\one".iter().copied().map(u16::from));
    say!("a whole path ends with the names as they are: {is_found}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        begins();
        for (letter, part) in [
            (b'c', changes as unsafe fn()),
            (b'r', records),
            (b's', little_room),
            (b'w', wrong_calls),
            (b'e', ends),
            (b'f', own_folder),
            (b'n', long_names),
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
    unsafe {
        cleans();
        ExitProcess(101)
    }
}

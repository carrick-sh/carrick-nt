//! Clean-room x86_64 Windows console fixture asking what a link by name is: `CreateSymbolicLinkW`, and junctions beside it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: Node's `fs.symlink`, `fs.readlink`, `fs.lstat` and `fs.realpath`, by libuv.
//! What is documented: Microsoft Learn, CreateSymbolicLinkW, "Symbolic Link Effects on File Systems Functions", REPARSE_DATA_BUFFER, and FSCTL_GET_, FSCTL_SET_ and FSCTL_DELETE_REPARSE_POINT.
//!
//! **Nothing here is a matter of luck.** One thread does one thing after the other. Whoever watches a folder listens until the news of a last mark come, so "no news" means that a later change has been heard and
//! nothing before it.
//!
//! With a letter behind its name (`file_links t`) it asks only the questions of one part: `t`, `l`, `o`, `w`, `c`, `b`, `j` or `n`. The recording is of all of them.
//!
//! Each line of output is `question: answer`. An error of Windows is a decimal number, and 0 means that it went well. Marks and tags are hexadecimal. It says what it saw and never whether that is right.
//! "Itself" means that a handle is opened with `FILE_FLAG_OPEN_REPARSE_POINT`.
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if something goes wrong. No line has a path of the machine
//! or a time: the program's own folder is written as `~`.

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
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileExW, CopyFileW, CreateDirectoryW, CreateFileW, CreateHardLinkW, CreateSymbolicLinkW,
    DeleteFileW, FileAttributeTagInfo, FileDispositionInfo, FileStandardInfo, FindClose,
    FindFirstFileW, FindNextFileW, GetFileAttributesExW, GetFileAttributesW, GetFileExInfoStandard,
    GetFileInformationByHandleEx, GetFinalPathNameByHandleW, GetTempPathW, MoveFileExW,
    ReadDirectoryChangesW, ReadFile, RemoveDirectoryW, SetFileAttributesW,
    SetFileInformationByHandle, WriteFile, CREATE_ALWAYS, CREATE_NEW, DELETE,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_TAG_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAG_OVERLAPPED,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_STANDARD_INFO, INVALID_FILE_ATTRIBUTES, MOVEFILE_REPLACE_EXISTING,
    OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING, WIN32_FILE_ATTRIBUTE_DATA, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    GetCommandLineW, GetCurrentDirectoryW, SetCurrentDirectoryW,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ExitProcess, GetCurrentProcessId};
use windows_sys::Win32::System::IO::{DeviceIoControl, GetOverlappedResult, OVERLAPPED};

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
/// How long `OURS` is, and where the folder's own name begins in it.
static LEN: AtomicUsize = AtomicUsize::new(0);
static NAME: AtomicUsize = AtomicUsize::new(0);
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
/// All names that it ever makes, and the folders in which it makes them.
const NAMES: [&str; 11] = [
    "link", "other", "new", "moved", "in", "one", "two", "up", "m0", "m1", "m2",
];
const FOLDERS: [&str; 2] = ["empty", "place"];
/// So many links it puts in a row at most.
const ROW: usize = 70;

/// A path, as letters for Windows.
struct Path([u16; 400]);
impl Path {
    fn nothing() -> Path {
        Path([0; 400])
    }
    fn of(names: &[&str]) -> Path {
        let mut its = Path::nothing();
        for name in names {
            its.goes_on(name)
        }
        its
    }
    fn len(&self) -> usize {
        self.0.iter().take_while(|its| **its != 0).count()
    }
    /// The last place stays a zero, because no path here is that long.
    fn goes_on(&mut self, text: &str) {
        let len = self.len();
        for (to, byte) in self.0[len..399].iter_mut().zip(text.bytes()) {
            *to = u16::from(byte)
        }
    }
    /// With the whole way to our folder in front.
    unsafe fn whole(before: &str, behind: &str) -> Path {
        let mut its = Path::of(&[before]);
        let from = its.len();
        for at in 0..LEN.load(SeqCst) {
            its.0[from + at] = (&raw const OURS).cast::<u16>().add(at).read()
        }
        its.goes_on(behind);
        its
    }
    fn nth(nth: usize) -> Path {
        let digits = [b'c', b'0' + (nth / 10) as u8, b'0' + (nth % 10) as u8];
        Path::of(&[core::str::from_utf8(&digits).unwrap_or("c")])
    }
    fn at(&self) -> *const u16 {
        self.0.as_ptr()
    }
}
/// What Windows has given, without the way to our folder.
struct Shown<'a>(&'a [u16]);
impl Display for Shown<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        // SAFETY: nobody writes there once the folder is there.
        let name = unsafe {
            let (from, to) = (NAME.load(SeqCst), LEN.load(SeqCst));
            core::slice::from_raw_parts((&raw const OURS).cast::<u16>().add(from), to - from)
        };
        let found = self
            .0
            .windows(name.len())
            .position(|its| its.iter().eq(name));
        if let Some(at) = found {
            // Whoever gives a whole way gives it in one of these forms.
            let device: [u16; 4] = [92, 63, 63, 92];
            let long: [u16; 4] = [92, 92, 63, 92];
            f.write_str(if self.0.iter().take(4).eq(&device) {
                "\\??\\~"
            } else if self.0.iter().take(4).eq(&long) {
                "\\\\?\\~"
            } else {
                "~"
            })?;
            return Shown(&self.0[at + name.len()..]).fmt(f);
        }
        for its in self.0 {
            match u8::try_from(*its) {
                Ok(its @ 0x20..0x7f) => f.write_char(char::from(its))?,
                _ => write!(f, "<{its:x}>")?,
            }
        }
        Ok(())
    }
}

/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 300);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    NAME.store(len, SeqCst);
    for its in b"carrick-file_links-" {
        ours.add(len).write(u16::from(*its));
        len += 1
    }
    let mut number = GetCurrentProcessId();
    while number > 0 {
        ours.add(len).write(u16::from(b'0') + (number % 10) as u16);
        len += 1;
        number /= 10
    }
    LEN.store(len, SeqCst);
    needs("a folder", CreateDirectoryW(ours, null()) != 0);
    IS_THERE.store(1, SeqCst);
    needs("the way into it", SetCurrentDirectoryW(ours) != 0);
}
/// It never goes behind a link: a link to a folder goes by `RemoveDirectoryW`, which takes the link alone.
#[inline(never)]
unsafe fn takes_away(name: &Path) {
    let marks = GetFileAttributesW(name.at());
    if marks == INVALID_FILE_ATTRIBUTES {
        return;
    }
    if marks & FILE_ATTRIBUTE_READONLY != 0 {
        SetFileAttributesW(name.at(), FILE_ATTRIBUTE_NORMAL);
    }
    if DeleteFileW(name.at()) == 0 {
        RemoveDirectoryW(name.at());
    }
}
/// Takes away what a question has left, by its names and nothing else. Links go first, so that no path leads through one.
unsafe fn clears() {
    for name in NAMES {
        takes_away(&Path::of(&[name]))
    }
    for folder in FOLDERS {
        for name in NAMES {
            takes_away(&Path::of(&[folder, "\\", name]))
        }
        takes_away(&Path::of(&[folder]))
    }
}
unsafe fn cleans() -> bool {
    if IS_THERE.swap(0, SeqCst) == 0 {
        return true;
    }
    // The names have no path, so they are only deleted inside this folder.
    let ours = (&raw const OURS).cast::<u16>();
    if SetCurrentDirectoryW(ours) != 0 {
        clears();
        for nth in 0..=ROW {
            takes_away(&Path::nth(nth))
        }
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
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;
/// Every folder can be opened with it, and a file takes no notice.
const PLAIN: u32 = FILE_FLAG_BACKUP_SEMANTICS;
const ITSELF: u32 = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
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
/// The error of a call that says whether it went well, or 0.
unsafe fn why(said: i32) -> u32 {
    if said == 0 {
        GetLastError()
    } else {
        0
    }
}
unsafe fn makes_file(name: *const u16, text: &[u8]) {
    let its = sure(tries(
        name,
        GENERIC_WRITE,
        CREATE_NEW,
        FILE_ATTRIBUTE_NORMAL,
    ));
    let mut count = 0;
    let said = WriteFile(
        its.0,
        text.as_ptr(),
        text.len() as u32,
        &mut count,
        null_mut(),
    );
    needs("a file with its bytes", said != 0);
}
/// `one` has 3 bytes, `two` has 4, `place\in` has 5, and `empty` has nothing.
#[inline(never)]
unsafe fn begins_anew() {
    clears();
    makes_file(w!("one"), b"ONE");
    makes_file(w!("two"), b"TWO!");
    for folder in [w!("place"), w!("empty")] {
        needs("a folder in it", CreateDirectoryW(folder, null()) != 0)
    }
    makes_file(w!("place\\in"), b"INSIDE"[..5].as_ref());
}

const TO_A_FILE: u32 = 0;
const TO_A_FOLDER: u32 = 1;
/// Who may make links without the right for it, if the machine allows that. Node always says so.
const ALSO_WITHOUT: u32 = 2;
unsafe fn links(name: *const u16, target: *const u16, flags: u32) -> u32 {
    SetLastError(0);
    if CreateSymbolicLinkW(name, target, flags) == 0 {
        GetLastError()
    } else {
        0
    }
}
/// A link that has to be there.
unsafe fn has_link(name: *const u16, target: *const u16, flags: u32) {
    let said = links(name, target, flags | ALSO_WITHOUT);
    SetLastError(said);
    needs("a link", said == 0)
}

/// What a file has in it, read by a name, or why not.
struct Inside {
    error: u32,
    len: usize,
    bytes: [u8; 16],
}
impl Display for Inside {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        if self.error != 0 {
            return write!(f, "error {}", self.error);
        }
        f.write_char('"')?;
        for byte in &self.bytes[..self.len] {
            f.write_char(char::from(*byte))?
        }
        f.write_char('"')
    }
}
#[inline(never)]
unsafe fn inside(name: *const u16) -> Inside {
    let mut its = Inside {
        error: 0,
        len: 0,
        bytes: [0; 16],
    };
    match tries(name, GENERIC_READ, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(file) => {
            let mut count = 0;
            its.error = why(ReadFile(
                file.0,
                its.bytes.as_mut_ptr(),
                16,
                &mut count,
                null_mut(),
            ));
            its.len = count as usize
        }
        Err(error) => its.error = error,
    }
    its
}
/// The whole way of a handle's file, without what belongs to the machine.
struct Way {
    error: u32,
    len: usize,
    path: Path,
}
impl Display for Way {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        if self.error != 0 {
            write!(f, "error {}", self.error)
        } else {
            Shown(&self.path.0[..self.len]).fmt(f)
        }
    }
}
#[inline(never)]
unsafe fn way(its: HANDLE) -> Way {
    let mut path = Path::nothing();
    let len = GetFinalPathNameByHandleW(its, path.0.as_mut_ptr(), 399, 0) as usize;
    let error = if len == 0 || len > 399 {
        GetLastError()
    } else {
        0
    };
    Way { error, len, path }
}
/// What a name is, by each way to ask.
#[inline(never)]
unsafe fn looks(name: &str) {
    let path = Path::of(&[name]);
    say!(
        "  {name}: marks by its name {:#x}",
        GetFileAttributesW(path.at())
    );
    let mut all: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
    let said = why(GetFileAttributesExW(
        path.at(),
        GetFileExInfoStandard,
        (&raw mut all).cast(),
    ));
    say!(
        "    with more: {said}, marks {:#x}, {} bytes",
        all.dwFileAttributes,
        all.nFileSizeLow
    );
    let mut found: WIN32_FIND_DATAW = zeroed();
    let list = FindFirstFileW(path.at(), &mut found);
    if list == INVALID_HANDLE_VALUE {
        say!("    in a list: error {}", GetLastError());
    } else {
        FindClose(list);
        let is_link = found.dwFileAttributes & 0x400 != 0;
        let tag = if is_link { found.dwReserved0 } else { 0 };
        say!(
            "    in a list: marks {:#x}, tag {tag:#x}, {} bytes",
            found.dwFileAttributes,
            found.nFileSizeLow
        );
    }
    for (how, flags) in [("itself", ITSELF), ("what it leads to", PLAIN)] {
        match tries(path.at(), FILE_READ_ATTRIBUTES, OPEN_EXISTING, flags) {
            Ok(its) => by_handle(how, its.0),
            Err(error) => say!("    {how}: error {error}"),
        }
    }
}
#[inline(never)]
unsafe fn by_handle(how: &str, its: HANDLE) {
    let mut tag: FILE_ATTRIBUTE_TAG_INFO = zeroed();
    let len = size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32;
    let first = why(GetFileInformationByHandleEx(
        its,
        FileAttributeTagInfo,
        (&raw mut tag).cast(),
        len,
    ));
    let mut more: FILE_STANDARD_INFO = zeroed();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    let second = why(GetFileInformationByHandleEx(
        its,
        FileStandardInfo,
        (&raw mut more).cast(),
        len,
    ));
    say!(
        "    {how}: {first}, marks {:#x}, tag {:#x}; {second}, {} bytes, {} names, a folder {}; its way {}",
        tag.FileAttributes,
        tag.ReparseTag,
        more.EndOfFile,
        more.NumberOfLinks,
        more.Directory,
        way(its)
    );
}

const GETS: u32 = 0x0009_00a8;
const SETS: u32 = 0x0009_00a4;
const REMOVES: u32 = 0x0009_00ac;
const IS_A_LINK: u32 = 0xa000_000c;
const IS_A_JUNCTION: u32 = 0xa000_0003;
/// What is stored in a link, as `REPARSE_DATA_BUFFER` names it.
#[repr(C, align(8))]
struct Stored([u8; 2048]);
impl Stored {
    fn two(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    fn has_two(&mut self, at: usize, its: u16) {
        self.0[at..at + 2].copy_from_slice(&its.to_le_bytes())
    }
    fn tag(&self) -> u32 {
        u32::from(self.two(0)) | u32::from(self.two(2)) << 16
    }
    /// The letters of one of its two names.
    fn name(&self, base: usize, from: u16, len: u16) -> Path {
        let mut its = Path::nothing();
        let many = usize::from(len / 2).min(399);
        for (nth, to) in its.0[..many].iter_mut().enumerate() {
            let at = base + usize::from(from) + nth * 2;
            if at + 1 < self.0.len() {
                *to = self.two(at)
            }
        }
        its
    }
}
/// The program has no stack for more than one of these.
static mut GOT: Stored = Stored([0; 2048]);
/// Empty again.
unsafe fn got() -> &'static mut Stored {
    let its = &raw mut GOT;
    its.write(Stored([0; 2048]));
    &mut *its
}
/// What `readlink` reads.
#[inline(never)]
unsafe fn stored(name: *const u16) {
    let its = match tries(name, FILE_READ_ATTRIBUTES, OPEN_EXISTING, ITSELF) {
        Ok(its) => its,
        Err(error) => {
            say!("    stored: no handle, error {error}");
            return;
        }
    };
    let all = got();
    let mut count = 0;
    let to = (&raw mut all.0).cast::<c_void>();
    let said = why(DeviceIoControl(
        its.0,
        GETS,
        null(),
        0,
        to,
        2048,
        &mut count,
        null_mut(),
    ));
    if said != 0 {
        say!("    stored: error {said}, {count} bytes");
        return;
    }
    let is_link = all.tag() == IS_A_LINK;
    let base = if is_link { 20 } else { 16 };
    let (from, len) = (all.two(8), all.two(10));
    let (shown_from, shown_len) = (all.two(12), all.two(14));
    let (one, other) = (
        all.name(base, from, len),
        all.name(base, shown_from, shown_len),
    );
    let flags = if is_link { u32::from(all.two(16)) } else { 0 };
    say!(
        "    stored: tag {:#x}, flags {flags:#x}, leads to \"{}\", shown as \"{}\"",
        all.tag(),
        Shown(&one.0[..usize::from(len / 2).min(399)]),
        Shown(&other.0[..usize::from(shown_len / 2).min(399)])
    );
    // All numbers would tell how long the machine's own path is, if that is in it.
    if flags == 1 && is_link {
        say!(
            "    {count} bytes, length {}, rest {}, names at {from}+{len} and {shown_from}+{shown_len}",
            all.two(4),
            all.two(6)
        );
    }
}

#[inline(never)]
unsafe fn a_target(what: &str, target: &Path) {
    let said = links(w!("link"), target.at(), TO_A_FILE | ALSO_WITHOUT);
    say!("to \"{what}\": {said}");
    if said == 0 {
        say!("    it reads {}", inside(w!("link")));
        stored(w!("link"));
    }
    takes_away(&Path::of(&["link"]));
}
/// Which targets a link takes, and where they lead.
unsafe fn targets() {
    begins_anew();
    for (what, flags) in [("plain", 0), ("also without the right", ALSO_WITHOUT)] {
        say!(
            "a link to a file, {what}: {}",
            links(w!("link"), w!("one"), flags)
        );
        takes_away(&Path::of(&["link"]));
    }
    for target in [
        "one",
        "ONE",
        ".\\one",
        "place\\in",
        "place/in",
        "place\\..\\one",
        "nowhere\\..\\one",
        "one.",
        "one ",
        "nothing",
        "nowhere\\nothing",
        "a|b",
        "*",
        "one:",
        "",
        ".",
        "\\carrick-nothing",
        "NUL",
    ] {
        a_target(target, &Path::of(&[target]))
    }
    for (what, before) in [
        ("the whole way", ""),
        ("the whole way with \\\\?\\", "\\\\?\\"),
        ("the whole way with \\??\\", "\\??\\"),
    ] {
        a_target(what, &Path::whole(before, "\\one"))
    }
    // From inside another folder, a target begins there.
    for target in ["in", "..\\one", "one", "..\\place\\in", "..\\..\\one"] {
        let said = links(w!("place\\up"), Path::of(&[target]).at(), ALSO_WITHOUT);
        say!(
            "in place, to \"{target}\": {said}, it reads {}",
            inside(w!("place\\up"))
        );
        takes_away(&Path::of(&["place\\up"]));
    }
    let mut far = Path::nothing();
    for _ in 0..30 {
        far.goes_on("0123456789")
    }
    say!(
        "to a name of 300 letters: {}",
        links(w!("link"), far.at(), ALSO_WITHOUT)
    );
    stored(w!("link"));
    takes_away(&Path::of(&["link"]));
    say!(
        "onto a file that is there: {}",
        links(w!("two"), w!("one"), ALSO_WITHOUT)
    );
    say!(
        "onto a folder that is there: {}",
        links(w!("empty"), w!("place"), TO_A_FOLDER | ALSO_WITHOUT)
    );
    has_link(w!("link"), w!("one"), TO_A_FILE);
    say!(
        "onto a link that is there: {}",
        links(w!("link"), w!("two"), ALSO_WITHOUT)
    );
    say!(
        "in a folder that isn't there: {}",
        links(w!("nowhere\\link"), w!("one"), ALSO_WITHOUT)
    );
    say!(
        "with a name that can't be: {}",
        links(w!("a|b"), w!("one"), ALSO_WITHOUT)
    );
    say!("with no name: {}", links(w!(""), w!("one"), ALSO_WITHOUT));
    for flags in [4, 8, 0x10, 0x8000_0000] {
        say!(
            "with flag {flags:#x}: {}",
            links(w!("other"), w!("one"), flags)
        );
        takes_away(&Path::of(&["other"]));
    }
}

/// What a link looks like.
unsafe fn faces() {
    for (what, target, flags) in [
        ("a file", "one", TO_A_FILE),
        ("a folder", "place", TO_A_FOLDER),
        ("nothing, as to a file", "nothing", TO_A_FILE),
        ("nothing, as to a folder", "nothing", TO_A_FOLDER),
        ("a folder, as to a file", "place", TO_A_FILE),
        ("a file, as to a folder", "one", TO_A_FOLDER),
    ] {
        begins_anew();
        has_link(w!("link"), Path::of(&[target]).at(), flags);
        say!("a link to {what}");
        looks("link");
        stored(w!("link"));
        say!("    it reads {}", inside(w!("link")));
        say!("    below it: {}", inside(w!("link\\in")));
        say!("    a list below it: {}", list_of(w!("link\\*")));
        say!("    into it: {}", why(SetCurrentDirectoryW(w!("link"))));
        let mut path = Path::nothing();
        let len = GetCurrentDirectoryW(399, path.0.as_mut_ptr()) as usize;
        say!("    where it is then: {}", Shown(&path.0[..len.min(399)]));
        needs(
            "the way back",
            SetCurrentDirectoryW((&raw const OURS).cast()) != 0,
        );
    }
    begins_anew();
    say!("the plain ones beside them");
    looks("one");
    stored(w!("one"));
    looks("place");
}
/// How many names a list has, or why there is none.
struct Many(u32, u32);
impl Display for Many {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        if self.0 != 0 {
            write!(f, "error {}", self.0)
        } else {
            write!(f, "{} names", self.1)
        }
    }
}
#[inline(never)]
unsafe fn list_of(name: *const u16) -> Many {
    let mut found: WIN32_FIND_DATAW = zeroed();
    let list = FindFirstFileW(name, &mut found);
    if list == INVALID_HANDLE_VALUE {
        return Many(GetLastError(), 0);
    }
    let mut count = 1;
    while FindNextFileW(list, &mut found) != 0 {
        count += 1
    }
    FindClose(list);
    Many(0, count)
}

/// Opening with each way to begin.
unsafe fn opening() {
    for (what, target) in [("a file", "one"), ("nothing", "new")] {
        for (how, by) in [
            ("make new", CREATE_NEW),
            ("make always", CREATE_ALWAYS),
            ("open", OPEN_EXISTING),
            ("open always", OPEN_ALWAYS),
            ("empty", TRUNCATE_EXISTING),
        ] {
            for (which, flags) in [
                ("through it", FILE_ATTRIBUTE_NORMAL),
                ("itself", FILE_FLAG_OPEN_REPARSE_POINT),
            ] {
                begins_anew();
                has_link(w!("link"), Path::of(&[target]).at(), TO_A_FILE);
                SetLastError(0);
                let its = tries(w!("link"), BOTH, by, flags);
                let last = GetLastError();
                let said = its.as_ref().err().copied().unwrap_or(0);
                let mut count = 0;
                let wrote = match &its {
                    Ok(its) => why(WriteFile(its.0, b"W".as_ptr(), 1, &mut count, null_mut())),
                    Err(_) => 0,
                };
                drop(its);
                say!(
                    "a link to {what}, {how}, {which}: {said}, last error {last}, a write {wrote}; the link has marks {:#x}, \"one\" has {}, \"new\" has {}",
                    GetFileAttributesW(w!("link")),
                    inside(w!("one")),
                    inside(w!("new"))
                );
            }
        }
    }
    begins_anew();
    has_link(w!("link"), w!("place"), TO_A_FOLDER);
    makes_file(w!("link\\new"), b"BELOW");
    say!(
        "a file made below a link to a folder is in the folder: {}",
        inside(w!("place\\new"))
    );
    say!("link\\..\\one reads {}", inside(w!("link\\..\\one")));
    let its = sure(tries(
        w!("link\\new"),
        FILE_READ_ATTRIBUTES,
        OPEN_EXISTING,
        PLAIN,
    ));
    say!("  its way: {}", way(its.0));
    drop(its);
    let its = sure(tries(
        w!("link\\in"),
        FILE_READ_ATTRIBUTES,
        OPEN_EXISTING,
        ITSELF,
    ));
    say!("  \"itself\", for a file below the link: {}", way(its.0));
}

/// Links that lead to links.
unsafe fn rows() {
    begins_anew();
    has_link(w!("link"), w!("link"), TO_A_FILE);
    say!("a link to itself reads {}", inside(w!("link")));
    looks("link");
    takes_away(&Path::of(&["link"]));
    has_link(w!("link"), w!("other"), TO_A_FILE);
    has_link(w!("other"), w!("link"), TO_A_FILE);
    say!("two that lead to each other: {}", inside(w!("link")));
    begins_anew();
    has_link(Path::nth(0).at(), w!("one"), TO_A_FILE);
    let mut went = 1;
    let mut end = inside(Path::nth(0).at());
    while went < ROW && end.error == 0 {
        has_link(Path::nth(went).at(), Path::nth(went - 1).at(), TO_A_FILE);
        end = inside(Path::nth(went).at());
        if end.error == 0 {
            went += 1
        }
    }
    say!("{went} links in a row lead to the file, and one more: {end}");
    for nth in 0..=ROW {
        takes_away(&Path::nth(nth))
    }
}

/// What happens to a link, and what to that behind it.
unsafe fn changes() {
    for (what, target, flags) in [
        ("a file", "one", TO_A_FILE),
        ("a folder", "place", TO_A_FOLDER),
    ] {
        for (nth, how) in [
            "DeleteFileW",
            "RemoveDirectoryW",
            "deleted by a handle to itself",
            "deleted by a handle to what it leads to",
            "another name",
            "another name onto a file",
            "a file gets its name",
            "a second name",
            "copied",
            "copied as a link",
            "copied onto",
            "marked read-only",
        ]
        .into_iter()
        .enumerate()
        {
            begins_anew();
            has_link(w!("link"), Path::of(&[target]).at(), flags);
            let said = match nth {
                0 => why(DeleteFileW(w!("link"))),
                1 => why(RemoveDirectoryW(w!("link"))),
                2 => deletes_by_handle(ITSELF),
                3 => deletes_by_handle(PLAIN),
                4 => why(MoveFileExW(w!("link"), w!("moved"), 0)),
                5 => why(MoveFileExW(
                    w!("link"),
                    w!("two"),
                    MOVEFILE_REPLACE_EXISTING,
                )),
                6 => why(MoveFileExW(
                    w!("two"),
                    w!("link"),
                    MOVEFILE_REPLACE_EXISTING,
                )),
                7 => why(CreateHardLinkW(w!("other"), w!("link"), null())),
                8 => why(CopyFileW(w!("link"), w!("other"), 1)),
                9 => why(CopyFileExW(
                    w!("link"),
                    w!("other"),
                    None,
                    null(),
                    null_mut(),
                    0x800,
                )),
                10 => why(CopyFileW(w!("two"), w!("link"), 0)),
                _ => why(SetFileAttributesW(w!("link"), FILE_ATTRIBUTE_READONLY)),
            };
            say!("a link to {what}, {how}: {said}");
            for name in ["link", "one", "two", "place", "moved", "other"] {
                let path = Path::of(&[name]);
                let marks = GetFileAttributesW(path.at());
                if marks != INVALID_FILE_ATTRIBUTES {
                    say!("  {name}: marks {marks:#x}, it reads {}", inside(path.at()));
                }
            }
            for name in [w!("one"), w!("place"), w!("link")] {
                SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
            }
        }
    }
}
unsafe fn deletes_by_handle(flags: u32) -> u32 {
    match tries(w!("link"), DELETE, OPEN_EXISTING, flags) {
        Ok(its) => {
            let yes: u8 = 1;
            why(SetFileInformationByHandle(
                its.0,
                FileDispositionInfo,
                (&raw const yes).cast(),
                1,
            ))
        }
        Err(error) => error,
    }
}

/// The three calls below all of it.
unsafe fn calls() {
    begins_anew();
    has_link(w!("link"), w!("one"), TO_A_FILE);
    let its = sure(tries(
        w!("link"),
        FILE_READ_ATTRIBUTES,
        OPEN_EXISTING,
        ITSELF,
    ));
    for room in [0, 1, 7, 8, 12, 20, 27, 28, 31, 32, 64] {
        let all = got();
        let mut count = 0;
        let to = (&raw mut all.0).cast::<c_void>();
        let said = why(DeviceIoControl(
            its.0,
            GETS,
            null(),
            0,
            to,
            room,
            &mut count,
            null_mut(),
        ));
        say!(
            "what is stored, with room for {room}: {said}, {count} bytes, tag {:#x}",
            all.tag()
        );
    }
    drop(its);
    for (what, name) in [("a plain file", w!("one")), ("a plain folder", w!("place"))] {
        say!("{what}");
        stored(name);
    }
    // The link becomes a plain file again.
    let its = sure(tries(w!("link"), GENERIC_WRITE, OPEN_EXISTING, ITSELF));
    let head = got();
    for tag in [IS_A_JUNCTION, IS_A_LINK, IS_A_LINK] {
        head.has_two(0, tag as u16);
        head.has_two(2, (tag >> 16) as u16);
        let mut count = 0;
        let said = why(DeviceIoControl(
            its.0,
            REMOVES,
            (&raw const head.0).cast(),
            8,
            null_mut(),
            0,
            &mut count,
            null_mut(),
        ));
        say!(
            "a link loses what is stored, by tag {tag:#x}: {said}, and its marks are {:#x}",
            GetFileAttributesW(w!("link"))
        );
    }
    drop(its);
    say!("  it reads {}", inside(w!("link")));
}

/// Junctions, as libuv makes them: an empty folder, and then what is stored in it.
unsafe fn junctions() {
    for (what, name, behind) in [
        ("an empty folder", "empty", "\\place"),
        ("with a last stroke", "empty", "\\place\\"),
        ("to nothing", "empty", "\\nothing"),
        ("to a file", "empty", "\\one"),
        ("a folder with a file in it", "place", "\\empty"),
        ("a file", "one", "\\place"),
    ] {
        a_junction(what, name, &Path::whole("\\??\\", behind))
    }
    a_junction("to a name without its way", "empty", &Path::of(&["place"]));
}
#[inline(never)]
unsafe fn a_junction(what: &str, name: &str, target: &Path) {
    begins_anew();
    let path = Path::of(&[name]);
    let its = sure(tries(path.at(), GENERIC_WRITE, OPEN_EXISTING, ITSELF));
    let all = got();
    let len = target.len();
    let bytes = (len * 2) as u16;
    all.has_two(0, IS_A_JUNCTION as u16);
    all.has_two(2, (IS_A_JUNCTION >> 16) as u16);
    // Two names, each with a zero behind it. Nothing is shown.
    all.has_two(4, 8 + bytes + 4);
    all.has_two(10, bytes);
    all.has_two(12, bytes + 2);
    for (nth, letter) in target.0[..len].iter().enumerate() {
        all.has_two(16 + nth * 2, *letter)
    }
    let mut count = 0;
    let from = (&raw const all.0).cast::<c_void>();
    let whole = 8 + 8 + u32::from(bytes) + 4;
    let said = why(DeviceIoControl(
        its.0,
        SETS,
        from,
        whole,
        null_mut(),
        0,
        &mut count,
        null_mut(),
    ));
    drop(its);
    say!("a junction, {what}: {said}");
    if said != 0 {
        return;
    }
    looks(name);
    stored(path.at());
    below(name);
    say!("    DeleteFileW: {}", why(DeleteFileW(path.at())));
    say!(
        "    RemoveDirectoryW: {}, and place\\in reads {}",
        why(RemoveDirectoryW(path.at())),
        inside(w!("place\\in"))
    );
}
#[inline(never)]
unsafe fn below(name: &str) {
    say!("    below it: {}", inside(Path::of(&[name, "\\in"]).at()));
    say!(
        "    a list below it: {}",
        list_of(Path::of(&[name, "\\*"]).at())
    );
}

/// Windows writes there as long as a read waits, so they stay in one place.
static mut NEWS: [u32; 1024] = [0; 1024];
static mut RECORD: OVERLAPPED = unsafe { zeroed() };
const HEARD: [&str; 8] = [
    "link",
    "one",
    "two",
    "place",
    "place\\in",
    "link\\in",
    "moved",
    "m0",
];
/// Who hears of what in our folder.
struct Watch {
    folder: File,
    told: File,
}
impl Watch {
    unsafe fn reads(&self) {
        let how = &raw mut RECORD;
        how.write(zeroed());
        (*how).hEvent = self.told.0;
        let to = (&raw mut NEWS).cast::<c_void>();
        let said = ReadDirectoryChangesW(self.folder.0, to, 4096, 1, 0x17f, null_mut(), how, None);
        needs("a read of news", said != 0);
    }
    /// Once the mark has come: a bit for each kind of news, for each name.
    unsafe fn hears(&self) -> [u32; 8] {
        let mut all = [0; 8];
        needs("a mark", CreateDirectoryW(w!("m0"), null()) != 0);
        while all[7] == 0 {
            let mut count = 0;
            let said = GetOverlappedResult(self.folder.0, &raw const RECORD, &mut count, 1);
            needs("news", said != 0 && count > 0);
            let from = (&raw const NEWS).cast::<u8>();
            let mut at = 0;
            loop {
                let number = |behind: usize| from.add(at + behind).cast::<u32>().read_unaligned();
                let (next, what, len) = (number(0) as usize, number(4), number(8) as usize / 2);
                let letters = core::slice::from_raw_parts(from.add(at + 12).cast::<u16>(), len);
                for (name, heard) in HEARD.iter().zip(&mut all) {
                    if name.bytes().map(u16::from).eq(letters.iter().copied()) {
                        *heard |= 1 << what.min(31)
                    }
                }
                if next == 0 {
                    break;
                }
                at += next
            }
            self.reads();
        }
        all
    }
}
struct Kinds(u32);
impl Display for Kinds {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        for (nth, name) in ["?", "new", "gone", "changed", "old name", "new name"]
            .iter()
            .enumerate()
        {
            if self.0 >> nth & 1 != 0 {
                write!(f, " {name}")?
            }
        }
        Ok(())
    }
}
/// What somebody hears who watches our folder with all below it.
unsafe fn news() {
    for (nth, how) in [
        "a link to a file is made",
        "a link to a folder is made",
        "a byte goes into a file through a link",
        "a byte goes into a file below a link to a folder",
        "a link gets another name",
        "a link to a file goes",
        "a link to a folder goes",
    ]
    .into_iter()
    .enumerate()
    {
        begins_anew();
        match nth {
            2 | 4 | 5 => has_link(w!("link"), w!("one"), TO_A_FILE),
            3 | 6 => has_link(w!("link"), w!("place"), TO_A_FOLDER),
            _ => {}
        }
        let event = CreateEventW(null(), 1, 0, null());
        needs("an event", !event.is_null());
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
        let watch = Watch {
            folder: sure(tries(w!("."), FILE_LIST_DIRECTORY, OPEN_EXISTING, flags)),
            told: File(event),
        };
        watch.reads();
        match nth {
            0 => has_link(w!("link"), w!("one"), TO_A_FILE),
            1 => has_link(w!("link"), w!("place"), TO_A_FOLDER),
            2 | 3 => {
                let name = if nth == 2 { w!("link") } else { w!("link\\in") };
                let its = sure(tries(
                    name,
                    GENERIC_WRITE,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                ));
                let mut count = 0;
                WriteFile(its.0, b"W".as_ptr(), 1, &mut count, null_mut());
            }
            4 => needs("another name", MoveFileExW(w!("link"), w!("moved"), 0) != 0),
            5 => needs("its end", DeleteFileW(w!("link")) != 0),
            _ => needs("its end", RemoveDirectoryW(w!("link")) != 0),
        }
        let all = watch.hears();
        say!("{how}");
        for (name, heard) in HEARD.iter().zip(all) {
            if *name != "m0" && heard != 0 {
                say!("  {name}:{}", Kinds(heard));
            }
        }
        // A read still waits. Its end comes with the handle's, and the record stays where it is.
        let Watch { folder, told } = watch;
        drop(folder);
        windows_sys::Win32::System::Threading::WaitForSingleObject(told.0, 10_000);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    // SAFETY: the program has one thread, and what it calls is documented.
    unsafe {
        begins();
        begins_anew();
        let may = links(w!("link"), w!("one"), ALSO_WITHOUT);
        say!("this user makes a link: {may}");
        if may == 0 {
            let line = GetCommandLineW();
            let len = (0..).take_while(|at| *line.add(*at) != 0).count();
            let only = (len > 2 && *line.add(len - 2) == u16::from(b' '))
                .then(|| *line.add(len - 1) as u8);
            for (letter, part) in [
                (b't', targets as unsafe fn()),
                (b'l', faces),
                (b'o', opening),
                (b'w', rows),
                (b'c', changes),
                (b'b', calls),
                (b'j', junctions),
                (b'n', news),
            ] {
                if only.is_none_or(|its| its == letter) {
                    part()
                }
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

//! Clean-room x86_64 Windows console fixture asking how files and folders are opened and made: what each disposition does, what the status block says, a name below
//! a folder's handle, a file where a folder is wanted, which rights and shares meet, and which mistake is named if there are two.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls: libuv in Node v26.15.1 and Go 1.27.5.
//! - `CreateFileW` with all five dispositions, always with `FILE_FLAG_BACKUP_SEMANTICS`: libuv in `fs__open` (`deps/uv/src/win/fs.c`), for `fs.open` and all
//!   that writes a file. Go: `Open` in `syscall/syscall_windows.go`, without `CREATE_ALWAYS`.
//! - `NtCreateFile` below a folder's handle: Go's `Openat` and `Mkdirat` in `internal/syscall/windows/at_windows.go`, for `os.Root` and `os.RemoveAll`. The folder was
//!   opened with no rights at all in the second case.
//! - `NtOpenFile` below a folder's handle: `Deleteat` there.
//! - Nobody of them says `FILE_SUPERSEDE`, or a wrong number. They are asked all the same, because a kernel has to say something.
//!
//! With a letter behind its name (`open_rules d`) it asks only the questions of one part: `d`, `w`, `k`, `r`, `g`, `s` or `m`. The recording is of all of them. It starts no other
//! program.
//!
//! Each line of output is `question: answer`. A status is a hexadecimal number, and an error of Windows a decimal one. 0 means that it went well. The program says what it saw and never
//! whether that is right. Known already are a folder that isn't opened without `FILE_FLAG_BACKUP_SEMANTICS` (5, `file_opens.json`) and the table of read, write
//! and delete (`file_rules.json`).
//!
//! It works in a new folder of its own below the one for temporary files, and takes all that it made and the folder away again by their names, also if
//! something goes wrong. No line has a path.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtCreateFile, NtOpenFile, NtQueryInformationFile, FILE_CREATE, FILE_DELETE_ON_CLOSE,
    FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_FOR_BACKUP_INTENT,
    FILE_OPEN_IF, FILE_OVERWRITE, FILE_OVERWRITE_IF, FILE_SUPERSEDE, FILE_SYNCHRONOUS_IO_NONALERT,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetHandleInformation, GetLastError, SetLastError,
    DUPLICATE_SAME_ACCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetFileAttributesExW, GetFileAttributesW,
    GetFileExInfoStandard, GetTempPathW, ReadFile, RemoveDirectoryW, SetFileAttributesW, WriteFile,
    CREATE_ALWAYS, CREATE_NEW, DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
    FILE_EXECUTE, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_READ_EA,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA,
    FILE_WRITE_EA, INVALID_FILE_ATTRIBUTES, OPEN_ALWAYS, OPEN_EXISTING, READ_CONTROL, SYNCHRONIZE,
    TRUNCATE_EXISTING, WIN32_FILE_ATTRIBUTE_DATA, WRITE_DAC,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Threading::{
    CreateEventW, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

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

/// The folder below which the program makes its own.
static mut ABOVE: [u16; 512] = [0; 512];
static mut OURS: [u16; 512] = [0; 512];
/// 1 from when the folder is there until it has gone.
static IS_THERE: AtomicU32 = AtomicU32::new(0);
/// All names that it ever makes in there. Each may become a file or a folder.
const FILE: *const u16 = w!("file.txt");
const NEW: *const u16 = w!("new.txt");
const FOLDER: *const u16 = w!("folder");
const INSIDE: *const u16 = w!("folder\\file.txt");
const NEW_INSIDE: *const u16 = w!("folder\\new.txt");
/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-open_rules-" {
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
/// Takes away what a question has left, by its names and nothing else. The marks go first.
unsafe fn clears() {
    for name in [NEW_INSIDE, INSIDE, NEW, FILE, FOLDER] {
        SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
        DeleteFileW(name);
        RemoveDirectoryW(name);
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
const BACKUP: u32 = FILE_FLAG_BACKUP_SEMANTICS;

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
unsafe fn tries(
    name: *const u16,
    rights: u32,
    shares: u32,
    how: u32,
    flags: u32,
) -> Result<File, u32> {
    let its = CreateFileW(name, rights, shares, null(), how, flags, null_mut());
    if its == INVALID_HANDLE_VALUE {
        Err(GetLastError())
    } else {
        Ok(File(its))
    }
}
/// The error of an open that isn't used for anything, or 0.
unsafe fn error_of(its: Result<File, u32>) -> u32 {
    its.err().unwrap_or(0)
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

/// What is under a name before a question.
#[derive(Clone, Copy)]
enum There {
    Nothing,
    /// A file with five letters and such marks.
    File(u32),
    Folder,
}
const BEFORE: [(There, &str); 6] = [
    (There::Nothing, "nothing"),
    (There::File(FILE_ATTRIBUTE_NORMAL), "a file"),
    (There::File(FILE_ATTRIBUTE_READONLY), "a read-only file"),
    (There::File(FILE_ATTRIBUTE_HIDDEN), "a hidden file"),
    (There::File(FILE_ATTRIBUTE_SYSTEM), "a file of the system"),
    (There::Folder, "a folder"),
];
/// Nothing of the last question is left, and this is under [`FILE`] now.
unsafe fn begins_with(what: There) {
    clears();
    let gone = |name| GetFileAttributesW(name) == INVALID_FILE_ATTRIBUTES;
    needs("an empty folder", [FILE, NEW, FOLDER].into_iter().all(gone));
    match what {
        There::Nothing => {}
        There::File(marks) => makes_file(FILE, marks),
        There::Folder => needs("a folder in it", CreateDirectoryW(FILE, null()) != 0),
    }
}
unsafe fn makes_file(name: *const u16, marks: u32) {
    let its = sure(tries(name, GENERIC_WRITE, ALL, CREATE_NEW, marks));
    let mut count = 0;
    WriteFile(its.0, b"hello".as_ptr(), 5, &mut count, null_mut());
    needs("a file with 5 bytes", count == 5)
}
/// What is under a name after it: its marks and its length.
struct Now {
    error: u32,
    marks: u32,
    len: u32,
}
impl core::fmt::Display for Now {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.error != 0 {
            write!(f, "nothing, {}", self.error)
        } else if self.marks & FILE_ATTRIBUTE_DIRECTORY != 0 {
            write!(f, "a folder, marks {:#x}", self.marks)
        } else {
            write!(f, "{} bytes, marks {:#x}", self.len, self.marks)
        }
    }
}
unsafe fn now(name: *const u16) -> Now {
    let mut its: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
    let said = GetFileAttributesExW(name, GetFileExInfoStandard, (&raw mut its).cast());
    Now {
        error: why(said),
        marks: its.dwFileAttributes,
        len: its.nFileSizeLow,
    }
}

/// What `NtCreateFile` is told. Each question changes some of it.
#[derive(Clone, Copy)]
struct Asks {
    root: HANDLE,
    name: *const u16,
    /// In bytes, or as long as it is.
    len: Option<u16>,
    /// `OBJ_CASE_INSENSITIVE`, and others.
    how_named: u32,
    rights: u32,
    marks: u32,
    shares: u32,
    how: u32,
    options: u32,
}
const ANY_CASE: u32 = 0x40;
/// `OBJ_INHERIT`, and `OBJ_DONT_REPARSE`, which Go says.
const GOES_ALONG: u32 = 2;
const NO_LINKS: u32 = 0x1000;
/// Reads and writes may be waited for.
const WAITS: u32 = FILE_SYNCHRONOUS_IO_NONALERT;
/// What came of it: the status, `Information` of the block, and the handle if there is one.
struct Came {
    status: i32,
    told: usize,
    file: Option<File>,
}
/// Nobody has written there.
const UNTOUCHED: usize = 77;
impl core::fmt::Display for Came {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:#x}, the block says {}", self.status, self.told)
    }
}
impl Asks {
    fn below(root: &File, name: *const u16) -> Asks {
        Asks {
            root: root.0,
            name,
            len: None,
            how_named: ANY_CASE,
            rights: GENERIC_READ | SYNCHRONIZE,
            marks: FILE_ATTRIBUTE_NORMAL,
            shares: ALL,
            how: FILE_OPEN,
            options: WAITS,
        }
    }
    /// With the calls that `NtOpenFile` has too, it's that one.
    unsafe fn asked(&self, by_open: bool) -> Came {
        let len = (0..).take_while(|at| *self.name.add(*at) != 0).count() as u16 * 2;
        let len = self.len.unwrap_or(len);
        let text = UNICODE_STRING {
            Length: len,
            MaximumLength: len,
            Buffer: self.name.cast_mut(),
        };
        let what = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: self.root,
            ObjectName: &text,
            Attributes: self.how_named,
            SecurityDescriptor: null(),
            SecurityQualityOfService: null(),
        };
        let mut its = null_mut();
        let mut block: IO_STATUS_BLOCK = zeroed();
        block.Information = UNTOUCHED;
        let status = if by_open {
            NtOpenFile(
                &mut its,
                self.rights,
                &what,
                &mut block,
                self.shares,
                self.options,
            )
        } else {
            NtCreateFile(
                &mut its,
                self.rights,
                &what,
                &mut block,
                null(),
                self.marks,
                self.shares,
                self.how,
                self.options,
                null(),
                0,
            )
        };
        Came {
            status,
            told: block.Information,
            file: (status >= 0).then_some(File(its)),
        }
    }
    unsafe fn comes(&self) -> Came {
        self.asked(false)
    }
}
/// Our own folder, as Go has it for `os.Root`.
unsafe fn root() -> File {
    sure(tries(w!("."), GENERIC_READ, ALL, OPEN_EXISTING, BACKUP))
}

/// Every disposition of the kernel, on whatever is there before.
unsafe fn dispositions() {
    let root = root();
    let all = [
        (FILE_SUPERSEDE, "supersede"),
        (FILE_OPEN, "open"),
        (FILE_CREATE, "create"),
        (FILE_OPEN_IF, "open or create"),
        (FILE_OVERWRITE, "overwrite"),
        (FILE_OVERWRITE_IF, "overwrite or create"),
        (6, "a sixth one"),
    ];
    for (there, shown) in BEFORE {
        say!("`NtCreateFile`, and before it was {shown}");
        for (how, called) in all {
            for (rights, wants) in [(GENERIC_READ, "read"), (GENERIC_WRITE, "write")] {
                begins_with(there);
                let came = Asks {
                    how,
                    rights: rights | SYNCHRONIZE,
                    ..Asks::below(&root, FILE)
                }
                .comes();
                say!("  {called}, to {wants}: {came}; now {}", now(FILE))
            }
        }
    }
    say!("the marks that a program says count for a new file, and for one that it writes over");
    for (there, shown) in BEFORE {
        for (marks, called) in [
            (FILE_ATTRIBUTE_READONLY, "read-only"),
            (FILE_ATTRIBUTE_HIDDEN, "hidden"),
            (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM, "both others"),
        ] {
            begins_with(there);
            let came = Asks {
                how: FILE_OVERWRITE_IF,
                rights: GENERIC_WRITE | SYNCHRONIZE,
                marks,
                ..Asks::below(&root, FILE)
            }
            .comes();
            let mut count = 0;
            let wrote = came.file.as_ref().map_or(NOT_ASKED, |its| {
                why(WriteFile(its.0, b"abc".as_ptr(), 3, &mut count, null_mut()))
            });
            drop(came.file);
            say!(
                "  {shown}, {called}: {:#x}, it writes: {wrote} count {count}; now {}",
                came.status,
                now(FILE)
            )
        }
    }
}
/// There was no handle to write with.
const NOT_ASKED: u32 = 999;

/// The same through `CreateFileW`, with the last error, also if it went well.
unsafe fn by_kernel32() {
    let all = [
        (CREATE_NEW, "CREATE_NEW"),
        (CREATE_ALWAYS, "CREATE_ALWAYS"),
        (OPEN_EXISTING, "OPEN_EXISTING"),
        (OPEN_ALWAYS, "OPEN_ALWAYS"),
        (TRUNCATE_EXISTING, "TRUNCATE_EXISTING"),
        (0, "0"),
        (6, "6"),
    ];
    for (there, shown) in BEFORE {
        say!("`CreateFileW`, and before it was {shown}");
        for (how, called) in all {
            for (rights, wants) in [(GENERIC_READ, "read"), (GENERIC_WRITE, "write")] {
                for (flags, with) in [(0, "without"), (BACKUP, "with")] {
                    begins_with(there);
                    SetLastError(777);
                    let its = tries(FILE, rights, ALL, how, flags);
                    let error = GetLastError();
                    let is_there = its.is_ok();
                    drop(its);
                    say!(
                        "  {called}, to {wants}, {with} backup: a handle {is_there}, error {error}; now {}",
                        now(FILE)
                    )
                }
            }
        }
    }
    say!("the marks that a program says, with CREATE_ALWAYS");
    for (there, shown) in BEFORE {
        for (marks, called) in [
            (FILE_ATTRIBUTE_READONLY, "read-only"),
            (FILE_ATTRIBUTE_HIDDEN, "hidden"),
            (FILE_ATTRIBUTE_SYSTEM, "of the system"),
            (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM, "both"),
        ] {
            begins_with(there);
            let error = error_of(tries(FILE, GENERIC_WRITE, ALL, CREATE_ALWAYS, marks));
            say!("  {shown}, {called}: {error}; now {}", now(FILE))
        }
    }
}

/// A file or a folder: what is wanted, and what is there.
unsafe fn kinds() {
    let root = root();
    let options = [
        (0, "either"),
        (FILE_DIRECTORY_FILE, "a folder"),
        (FILE_NON_DIRECTORY_FILE, "a file"),
        (FILE_DIRECTORY_FILE | FILE_NON_DIRECTORY_FILE, "both"),
        (FILE_OPEN_FOR_BACKUP_INTENT, "either, for a backup"),
    ];
    for (there, shown) in [
        (There::Nothing, "nothing"),
        (There::File(FILE_ATTRIBUTE_NORMAL), "a file"),
        (There::Folder, "a folder"),
    ] {
        for (how, called) in [
            (FILE_OPEN, "open"),
            (FILE_CREATE, "create"),
            (FILE_OPEN_IF, "open or create"),
            (FILE_OVERWRITE_IF, "overwrite or create"),
            (FILE_SUPERSEDE, "supersede"),
        ] {
            for (option, wants) in options {
                begins_with(there);
                let came = Asks {
                    how,
                    options: option | WAITS,
                    ..Asks::below(&root, FILE)
                }
                .comes();
                say!(
                    "there is {shown}, {called}, and it wants {wants}: {came}; now {}",
                    now(FILE)
                )
            }
        }
    }
    say!("what may be done with a folder");
    begins_with(There::Folder);
    for (rights, called) in [
        (0, "nothing"),
        (GENERIC_READ, "read"),
        (GENERIC_WRITE, "write"),
        (DELETE, "delete"),
        (FILE_READ_ATTRIBUTES, "ask for its marks"),
    ] {
        say!(
            "  {called}: without backup {}, with it {}",
            error_of(tries(FILE, rights, ALL, OPEN_EXISTING, 0)),
            error_of(tries(FILE, rights, ALL, OPEN_EXISTING, BACKUP))
        )
    }
    begins_with(There::Nothing);
    let marks = FILE_ATTRIBUTE_DIRECTORY;
    let error = error_of(tries(FILE, GENERIC_READ, ALL, CREATE_NEW, marks | BACKUP));
    say!("`CreateFileW` makes a folder: {error}; now {}", now(FILE));
    for (how, called) in [(FILE_CREATE, "create"), (FILE_OPEN_IF, "open or create")] {
        begins_with(There::Nothing);
        let came = Asks {
            how,
            marks,
            ..Asks::below(&root, FILE)
        }
        .comes();
        say!(
            "the mark for a folder, and not the option, {called}: {came}; now {}",
            now(FILE)
        )
    }
}

/// A name below the handle of a folder.
unsafe fn roots() {
    let ours = root();
    begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
    needs("a folder in it", CreateDirectoryW(FOLDER, null()) != 0);
    makes_file(INSIDE, FILE_ATTRIBUTE_NORMAL);
    for (rights, called) in [
        (GENERIC_READ, "read"),
        (0, "nothing"),
        (SYNCHRONIZE, "wait"),
        (FILE_READ_ATTRIBUTES, "ask for its marks"),
        (DELETE, "delete"),
    ] {
        let its = sure(tries(FOLDER, rights, ALL, OPEN_EXISTING, BACKUP));
        let opened = Asks::below(&its, w!("file.txt")).comes();
        let made = Asks {
            how: FILE_CREATE,
            rights: GENERIC_WRITE | SYNCHRONIZE,
            ..Asks::below(&its, w!("new.txt"))
        }
        .comes();
        say!(
            "the folder was opened to {called}: a file in it {:#x}, a new one {:#x}; now {}",
            opened.status,
            made.status,
            now(NEW_INSIDE)
        );
        drop(made.file);
        DeleteFileW(NEW_INSIDE);
    }
    for (name, called) in [
        (w!("file.txt"), "a file"),
        (w!("FILE.TXT"), "a file in large letters"),
        (w!("folder\\file.txt"), "a file in a folder"),
        (w!("folder/file.txt"), "the same with a `/`"),
        (w!("\\file.txt"), "a `\\` first"),
        (w!("folder\\\\file.txt"), "two of them in the middle"),
        (w!("folder\\"), "a folder and a `\\`"),
        (w!("file.txt\\"), "a file and a `\\`"),
        (w!("."), "a point"),
        (w!(".."), "two points"),
        (w!("folder\\..\\file.txt"), "two points in the middle"),
        (w!("folder\\.\\file.txt"), "one in the middle"),
        (w!("file.txt."), "a point at the end"),
        (w!("file.txt "), "a space at the end"),
        (w!("nothing"), "no such name"),
        (w!("nothing\\file.txt"), "no such folder"),
        (w!("file.txt\\file.txt"), "a file before it"),
        (w!("file*"), "a star"),
        (w!("file?txt"), "a question mark"),
        (w!("a|b"), "a bar"),
        (w!("a<b"), "a smaller sign"),
        (w!("nul"), "nul"),
        (w!(""), "no letters"),
    ] {
        let asks = Asks::below(&ours, name);
        let exact = Asks {
            how_named: 0,
            ..asks
        };
        let go = Asks {
            how_named: ANY_CASE | NO_LINKS,
            ..asks
        };
        say!(
            "{called}: {}; the letters' case counts {:#x}; no links {:#x}; `NtOpenFile` {:#x}",
            asks.comes(),
            exact.comes().status,
            go.comes().status,
            asks.asked(true).status
        )
    }
    let odd = Asks {
        len: Some(15),
        ..Asks::below(&ours, FILE)
    };
    say!("a length of 15 bytes: {}", odd.comes());
    let part = Asks {
        len: Some(8),
        ..Asks::below(&ours, w!("filenames"))
    };
    say!(
        "only the first 4 letters count, and nobody has that name: {}",
        part.comes()
    );
    let with_a_zero = [0x66u16, 0x69, 0, 0x6c];
    let zero = Asks {
        len: Some(8),
        ..Asks::below(&ours, with_a_zero.as_ptr())
    };
    say!("a zero in the name: {}", zero.comes());

    for (how_named, called) in [
        (GOES_ALONG | ANY_CASE, "with the mark"),
        (ANY_CASE, "without it"),
    ] {
        let came = Asks {
            how_named,
            ..Asks::below(&ours, FILE)
        }
        .comes();
        let mut marks = 99;
        if let Some(file) = &came.file {
            GetHandleInformation(file.0, &mut marks);
        }
        say!("a handle that goes along to a child, {called}: {marks}")
    }
    let file = sure(tries(FILE, GENERIC_READ, ALL, OPEN_EXISTING, 0));
    say!(
        "a file's handle as the root, a name {}, no letters {}",
        Asks::below(&file, FILE).comes(),
        Asks::below(&file, w!("")).comes()
    );
    let event = CreateEventW(null(), 1, 0, null());
    needs("an event", !event.is_null());
    let event = File(event);
    say!("an event's: {}", Asks::below(&event, FILE).comes());
    let nobodys = Asks {
        root: 0x7ff0 as HANDLE,
        ..Asks::below(&ours, FILE)
    };
    say!("a handle that nobody has: {}", nobodys.comes());
    let alone = Asks {
        root: null_mut(),
        ..Asks::below(&ours, FILE)
    };
    say!("no root, and a name without a folder: {}", alone.comes());
}

/// `FileAccessInformation`.
const RIGHTS: i32 = 8;
unsafe fn rights_of(its: &File) -> u32 {
    let (mut block, mut rights): (IO_STATUS_BLOCK, u32) = (zeroed(), 0);
    let to = (&raw mut rights).cast();
    NtQueryInformationFile(its.0, &mut block, to, 4, RIGHTS);
    rights
}
const EACH_RIGHT: [(u32, &str); 15] = [
    (0, "nothing"),
    (FILE_READ_DATA, "read"),
    (FILE_WRITE_DATA, "write"),
    (FILE_APPEND_DATA, "append"),
    (FILE_EXECUTE, "execute"),
    (DELETE, "delete"),
    (FILE_READ_ATTRIBUTES, "read marks"),
    (FILE_WRITE_ATTRIBUTES, "write marks"),
    (FILE_READ_EA, "read more marks"),
    (FILE_WRITE_EA, "write more marks"),
    (READ_CONTROL, "see who may"),
    (WRITE_DAC, "say who may"),
    (GENERIC_READ, "all reading"),
    (GENERIC_WRITE, "all writing"),
    // `MAXIMUM_ALLOWED`.
    (0x0200_0000, "all that it may"),
];
/// What each right becomes, what it's good for, and what a read-only file allows.
unsafe fn rights() {
    for (right, called) in EACH_RIGHT {
        begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
        let its = sure(tries(FILE, right, ALL, OPEN_EXISTING, 0));
        let mut byte = [0u8; 1];
        let mut count = 0;
        let has = rights_of(&its);
        let read = why(ReadFile(
            its.0,
            byte.as_mut_ptr(),
            1,
            &mut count,
            null_mut(),
        ));
        let wrote = why(WriteFile(its.0, b"X".as_ptr(), 1, &mut count, null_mut()));
        drop(its);
        let after = now(FILE).len;
        SetFileAttributesW(FILE, FILE_ATTRIBUTE_READONLY);
        say!(
            "{called}: it has {has:#x}, it reads {read}, it writes {wrote}, then there are {after} bytes; a read-only file {}",
            error_of(tries(FILE, right, ALL, OPEN_EXISTING, 0))
        )
    }
    begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
    let ours = root();
    for (right, called) in [
        (FILE_READ_DATA, "read"),
        (FILE_READ_DATA | SYNCHRONIZE, "read and wait"),
        (0, "nothing"),
        (SYNCHRONIZE, "wait"),
    ] {
        let asks = Asks {
            rights: right,
            ..Asks::below(&ours, FILE)
        };
        let later = Asks { options: 0, ..asks };
        let (came, came_later) = (asks.comes(), later.comes());
        let has = |its: &Came| its.file.as_ref().map_or(0, |its| rights_of(its));
        say!(
            "`NtCreateFile` to {called}: its calls wait {:#x} with {:#x}, they don't {:#x} with {:#x}",
            came.status,
            has(&came),
            came_later.status,
            has(&came_later)
        )
    }
}

/// Two who have the same file open.
unsafe fn shares() {
    begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
    say!("somebody reads and shares nothing, and then one comes with this right; the other way round, one is there with this right and shares nothing, and somebody comes to read, to write and to delete");
    for (right, called) in EACH_RIGHT {
        let first = sure(tries(FILE, GENERIC_READ, 0, OPEN_EXISTING, 0));
        let comes = error_of(tries(FILE, right, ALL, OPEN_EXISTING, 0));
        drop(first);
        let first = sure(tries(FILE, right, 0, OPEN_EXISTING, 0));
        let [reads, writes, deletes] = [GENERIC_READ, GENERIC_WRITE, DELETE]
            .map(|its| error_of(tries(FILE, its, ALL, OPEN_EXISTING, 0)));
        drop(first);
        say!("  {called}: it comes {comes}; it was there {reads} {writes} {deletes}")
    }
    say!("somebody reads and shares only one thing, and another one comes who shares all");
    for (share, called) in [
        (FILE_SHARE_READ, "reading"),
        (FILE_SHARE_WRITE, "writing"),
        (FILE_SHARE_DELETE, "deleting"),
    ] {
        let first = sure(tries(FILE, FILE_READ_DATA, share, OPEN_EXISTING, 0));
        let [appends, executes, all] = [FILE_APPEND_DATA, FILE_EXECUTE, 0x0200_0000]
            .map(|its| error_of(tries(FILE, its, ALL, OPEN_EXISTING, 0)));
        drop(first);
        say!("  {called}: it appends {appends}, it executes {executes}, all that it may {all}")
    }
    say!("somebody has it open, and another one wants it empty");
    for (share, called) in [
        (ALL, "all"),
        (FILE_SHARE_READ, "reading"),
        (FILE_SHARE_WRITE, "writing"),
        (FILE_SHARE_READ | FILE_SHARE_WRITE, "both of these"),
    ] {
        for (how, name) in [
            (CREATE_ALWAYS, "CREATE_ALWAYS"),
            (TRUNCATE_EXISTING, "TRUNCATE_EXISTING"),
        ] {
            begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
            let first = sure(tries(FILE, GENERIC_READ, share, OPEN_EXISTING, 0));
            let error = error_of(tries(FILE, GENERIC_WRITE, ALL, how, 0));
            let mut bytes = [0u8; 8];
            let mut count = 99;
            let read = why(ReadFile(
                first.0,
                bytes.as_mut_ptr(),
                8,
                &mut count,
                null_mut(),
            ));
            say!("  it shares {called}, {name}: {error}; the first one reads {read} count {count}")
        }
    }
    begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
    let first = sure(tries(FILE, GENERIC_READ, 0, OPEN_EXISTING, 0));
    let mut copy = null_mut();
    let own = GetCurrentProcess();
    let said = DuplicateHandle(own, first.0, own, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS);
    needs("a copy", said != 0);
    let copy = File(copy);
    let comes = || error_of(tries(FILE, GENERIC_READ, ALL, OPEN_EXISTING, 0));
    let both = comes();
    drop(first);
    let one = comes();
    drop(copy);
    say!(
        "a handle that shares nothing, and its copy: {both}, the first closed {one}, both {}",
        comes()
    );
    begins_with(There::Folder);
    let first = sure(tries(FILE, GENERIC_READ, 0, OPEN_EXISTING, BACKUP));
    let again = error_of(tries(FILE, GENERIC_READ, ALL, OPEN_EXISTING, BACKUP));
    let marks = GetFileAttributesW(FILE);
    let inside = w!("file.txt\\new.txt");
    let made = error_of(tries(inside, GENERIC_WRITE, ALL, CREATE_NEW, 0));
    let gone = why(DeleteFileW(inside));
    drop(first);
    say!(
        "a folder that somebody has open and shares with nobody: again {again}, its marks {marks:#x}, a new file in it {made}, which goes {gone}"
    )
}

/// Two mistakes at once: whichever is named was looked at first.
unsafe fn mistakes() {
    let ours = root();
    let closed = 0x7ff0 as HANDLE;
    let good = Asks::below(&ours, FILE);
    let nothing = w!("nothing");
    let no_folder = w!("nothing\\file.txt");
    let both_kinds = FILE_DIRECTORY_FILE | FILE_NON_DIRECTORY_FILE;
    // One alone, on a file that is there.
    for (called, asks) in [
        ("nothing wrong", good),
        ("a sixth disposition", Asks { how: 6, ..good }),
        (
            "an option that nobody has",
            Asks {
                options: WAITS | 0x8000_0000,
                ..good
            },
        ),
        (
            "both kinds",
            Asks {
                options: WAITS | both_kinds,
                ..good
            },
        ),
        ("a share that nobody has", Asks { shares: 8, ..good }),
        (
            "a mark that nobody has",
            Asks {
                marks: 0x8000_0000,
                ..good
            },
        ),
        (
            "a right that nobody has",
            Asks {
                rights: 0x0c00_0000 | SYNCHRONIZE,
                ..good
            },
        ),
        (
            "it waits without the right to",
            Asks {
                rights: FILE_READ_DATA,
                ..good
            },
        ),
        (
            "both ways to wait",
            Asks {
                options: WAITS | 0x10,
                ..good
            },
        ),
        (
            "it goes with its handle, without the right to",
            Asks {
                options: WAITS | FILE_DELETE_ON_CLOSE,
                ..good
            },
        ),
        (
            "a folder that is overwritten",
            Asks {
                options: WAITS | FILE_DIRECTORY_FILE,
                how: FILE_OVERWRITE,
                ..good
            },
        ),
        (
            "a folder that is superseded",
            Asks {
                options: WAITS | FILE_DIRECTORY_FILE,
                how: FILE_SUPERSEDE,
                ..good
            },
        ),
        // And two.
        (
            "a sixth disposition, no such name",
            Asks {
                how: 6,
                name: nothing,
                ..good
            },
        ),
        (
            "a sixth disposition, a handle that nobody has",
            Asks {
                how: 6,
                root: closed,
                ..good
            },
        ),
        (
            "a sixth disposition, a share that nobody has",
            Asks {
                how: 6,
                shares: 8,
                ..good
            },
        ),
        (
            "both kinds, no such folder",
            Asks {
                options: WAITS | both_kinds,
                name: no_folder,
                ..good
            },
        ),
        (
            "both kinds, a handle that nobody has",
            Asks {
                options: WAITS | both_kinds,
                root: closed,
                ..good
            },
        ),
        (
            "a share that nobody has, no such name",
            Asks {
                shares: 8,
                name: nothing,
                ..good
            },
        ),
        (
            "it waits without the right to, no such name",
            Asks {
                rights: FILE_READ_DATA,
                name: nothing,
                ..good
            },
        ),
        (
            "a star in the name, a handle that nobody has",
            Asks {
                name: w!("a*"),
                root: closed,
                ..good
            },
        ),
        (
            "a star in the name, no such folder",
            Asks {
                name: w!("nothing\\a*"),
                ..good
            },
        ),
        (
            "an odd length, a handle that nobody has",
            Asks {
                len: Some(15),
                root: closed,
                ..good
            },
        ),
        (
            "an odd length, a sixth disposition",
            Asks {
                len: Some(15),
                how: 6,
                ..good
            },
        ),
        (
            "a new file with a star",
            Asks {
                name: w!("a*"),
                how: FILE_CREATE,
                ..good
            },
        ),
    ] {
        begins_with(There::File(FILE_ATTRIBUTE_NORMAL));
        say!("{called}: {}", asks.comes())
    }
    say!("the file is open, and shared with nobody");
    for (marks, shown) in [
        (FILE_ATTRIBUTE_NORMAL, ""),
        (FILE_ATTRIBUTE_READONLY, "read-only, "),
    ] {
        begins_with(There::File(marks));
        let held = sure(tries(FILE, GENERIC_READ, 0, OPEN_EXISTING, 0));
        for (called, asks) in [
            ("read it", good),
            (
                "write it",
                Asks {
                    rights: GENERIC_WRITE | SYNCHRONIZE,
                    ..good
                },
            ),
            (
                "make it",
                Asks {
                    how: FILE_CREATE,
                    ..good
                },
            ),
            (
                "open it as a folder",
                Asks {
                    options: WAITS | FILE_DIRECTORY_FILE,
                    ..good
                },
            ),
            (
                "overwrite it",
                Asks {
                    how: FILE_OVERWRITE,
                    ..good
                },
            ),
            (
                "overwrite it with another mark",
                Asks {
                    how: FILE_OVERWRITE,
                    marks: FILE_ATTRIBUTE_HIDDEN,
                    ..good
                },
            ),
            (
                "supersede it",
                Asks {
                    how: FILE_SUPERSEDE,
                    ..good
                },
            ),
        ] {
            say!("  {shown}{called}: {}", asks.comes())
        }
        drop(held)
    }
    for (marks, called) in [
        (FILE_ATTRIBUTE_READONLY, "read-only"),
        (FILE_ATTRIBUTE_HIDDEN, "hidden"),
    ] {
        begins_with(There::File(marks));
        say!(
            "{called}: as a folder, to write {}",
            Asks {
                options: WAITS | FILE_DIRECTORY_FILE,
                rights: GENERIC_WRITE | SYNCHRONIZE,
                ..good
            }
            .comes()
        );
        say!(
            "  overwritten by one who shares with nobody {}",
            Asks {
                how: FILE_OVERWRITE,
                shares: 0,
                ..good
            }
            .comes()
        )
    }
    begins_with(There::Folder);
    let held = sure(tries(FILE, GENERIC_READ, 0, OPEN_EXISTING, BACKUP));
    say!(
        "a folder that is shared with nobody, as a file: {}, to make it: {}",
        Asks {
            options: WAITS | FILE_NON_DIRECTORY_FILE,
            ..good
        }
        .comes(),
        Asks {
            how: FILE_CREATE,
            ..good
        }
        .comes()
    );
    drop(held)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        begins();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'd', dispositions as unsafe fn()),
            (b'w', by_kernel32),
            (b'k', kinds),
            (b'r', roots),
            (b'g', rights),
            (b's', shares),
            (b'm', mistakes),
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

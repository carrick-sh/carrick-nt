//! Clean-room x86_64 Windows console fixture asking which call changes which time of a file and of its folder, what a handle can say about times, what a new file has, and
//! what becomes of a file that is mapped when somebody cuts, deletes or replaces it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who makes these calls:
//! - `SetFileTime`: libuv in Node v26.15.1 in `fs__utime_handle` (`deps/uv/src/win/fs.c`), and Go 1.27.5 in `syscall/syscall_windows.go`, for `os.Chtimes`.
//! - Marks by a handle, with 0 for all four times: Go's `File.Chmod` with `FileBasicInfo`. libuv's `fs__fchmod` gives back the times that it has read.
//! - Cuts: Go's `Ftruncate` with `FileEndOfFileInfo`, libuv's `fs__ftruncate` with the same class of `NtSetInformationFile`.
//! - Maps: libuv in `fs__read_filemap` and `fs__write_filemap`, for a file that was opened with `UV_FS_O_FILEMAP`. It sets the time of a write itself.
//!
//! With a letter behind its name (`time_rules c`) it asks only the questions of one part: `t`, `h`, `n`, `v`, `m` or `c`. The recording is of all of them. It starts no other
//! program.
//!
//! Each line of output is `question: answer`. A status is a hexadecimal number, and an error of Windows a decimal one. 0 means that it went well. It never prints a time. Before
//! each question all four times are set to one in 2001, and afterwards each is `old` (that one), `set` (the one that a question sets, in 2002), `new` (later than both)
//! or `odd`. Whether a read changes the time of reading is a setting of the volume. The program says what it saw and never whether that is right. Known already is that a
//! new file has the mark 0x20 (`file_opens.json`).
//!
//! It never looks at a page of a view before it has asked how long the file is, and only at pages that begin before its end.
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
use windows_sys::Wdk::Storage::FileSystem::NtSetInformationFile;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileAllocationInfo, FileBasicInfo,
    FileEndOfFileInfo, FileStandardInfo, FindClose, FindFirstFileW, FindNextFileW,
    FlushFileBuffers, GetFileAttributesW, GetFileInformationByHandleEx, GetTempPathW, MoveFileExW,
    ReadFile, RemoveDirectoryW, SetEndOfFile, SetFileAttributesW, SetFileInformationByHandle,
    SetFilePointerEx, SetFileTime, WriteFile, CREATE_ALWAYS, CREATE_NEW, DELETE,
    FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_TEMPORARY, FILE_BASIC_INFO, FILE_BEGIN,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_WRITE_ATTRIBUTES, INVALID_FILE_ATTRIBUTES,
    MOVEFILE_REPLACE_EXISTING, OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_COPY, FILE_MAP_READ,
    FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcessId};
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
const TOP: *const u16 = w!("top");
const PLACE: *const u16 = w!("top\\place");
const OTHER: *const u16 = w!("top\\other");
const SIDE: *const u16 = w!("top\\side");
const ONE: *const u16 = w!("top\\place\\one");
const TWO: *const u16 = w!("top\\place\\two");
const SUB: *const u16 = w!("top\\place\\sub");
const DEEP: *const u16 = w!("top\\place\\sub\\deep");
const MOVED: *const u16 = w!("top\\other\\one");
const BESIDE: *const u16 = w!("top\\side\\one");
const FRESH: *const u16 = w!("fresh");
const NEXT: *const u16 = w!("next");
const THIRD: *const u16 = w!("third");
/// All names that it ever makes in there, and what is inside of a folder comes first. Each may become a file or a folder.
const NAMES: [*const u16; 14] = [
    DEEP,
    SUB,
    ONE,
    TWO,
    MOVED,
    BESIDE,
    w!("top\\side\\two"),
    PLACE,
    OTHER,
    SIDE,
    TOP,
    FRESH,
    NEXT,
    THIRD,
];
/// A folder that nobody has made before. If there is one, it's somebody else's and stays as it is.
unsafe fn begins() {
    let above = (&raw mut ABOVE).cast::<u16>();
    let ours = (&raw mut OURS).cast::<u16>();
    let mut len = GetTempPathW(400, above) as usize;
    needs("the folder for temporary files", len > 0 && len < 400);
    for at in 0..len {
        ours.add(at).write(above.add(at).read())
    }
    for its in b"carrick-time_rules-" {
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
    let mut now: FILETIME = zeroed();
    GetSystemTimeAsFileTime(&mut now);
    needs("a clock that is right", as_number(now) > SET);
}
/// Takes away what a question has left, by its names and nothing else. The marks go first.
unsafe fn clears() {
    for name in NAMES {
        if GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES {
            SetFileAttributesW(name, FILE_ATTRIBUTE_NORMAL);
            DeleteFileW(name);
            RemoveDirectoryW(name);
        }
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
const BOTH: u32 = GENERIC_READ | GENERIC_WRITE;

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

/// Nothing of the last question is left.
unsafe fn begins_empty() {
    clears();
    let gone = |name| GetFileAttributesW(name) == INVALID_FILE_ATTRIBUTES;
    needs("an empty folder", NAMES.into_iter().all(gone))
}
/// Makes a file with 5 bytes, or says why not.
unsafe fn makes(name: *const u16) -> u32 {
    match tries(name, GENERIC_WRITE, ALL, CREATE_NEW, 0) {
        Ok(its) => writes(&its, b"hello"),
        Err(error) => error,
    }
}
unsafe fn makes_folder(name: *const u16) -> u32 {
    why(CreateDirectoryW(name, null()))
}
/// `top`, in it `place` and `other`, and the file `one` in `place`.
unsafe fn begins_with_a_file() {
    begins_empty();
    for name in [TOP, PLACE, OTHER] {
        needs("a folder in it", makes_folder(name) == 0)
    }
    needs("a file with 5 bytes", makes(ONE) == 0)
}
unsafe fn writes(its: &File, what: &[u8]) -> u32 {
    let mut count = 0;
    why(WriteFile(
        its.0,
        what.as_ptr(),
        what.len() as u32,
        &mut count,
        null_mut(),
    ))
}
/// An error, or 0, of a read of so many bytes.
unsafe fn reads(its: &File, len: u32) -> u32 {
    let (mut bytes, mut count) = ([0u8; 8], 0);
    why(ReadFile(
        its.0,
        bytes.as_mut_ptr(),
        len.min(8),
        &mut count,
        null_mut(),
    ))
}

/// 2001-09-09 and 2002-07-01 or so, in steps of 100 ns since 1601. Both have a fraction of a second.
const OLD: i64 = 126_444_736_001_234_567;
const SET: i64 = 126_700_000_007_654_321;
fn as_number(its: FILETIME) -> i64 {
    (u64::from(its.dwHighDateTime) << 32 | u64::from(its.dwLowDateTime)) as i64
}
fn as_time(its: i64) -> FILETIME {
    FILETIME {
        dwLowDateTime: its as u32,
        dwHighDateTime: (its >> 32) as u32,
    }
}
/// The four times and the marks of a file or a folder.
struct Times(Result<FILE_BASIC_INFO, u32>);
impl Times {
    fn all_are(&self, what: i64) -> bool {
        self.0.is_ok_and(|its| {
            [
                its.CreationTime,
                its.LastAccessTime,
                its.LastWriteTime,
                its.ChangeTime,
            ]
            .iter()
            .all(|its| *its == what)
        })
    }
}
impl core::fmt::Display for Times {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let its = match &self.0 {
            Ok(its) => its,
            Err(error) => return write!(f, "nothing ({error})"),
        };
        let word = |its| match its {
            OLD => "old",
            SET => "set",
            its if its > SET => "new",
            _ => "odd",
        };
        write!(
            f,
            "made {}, read {}, written {}, changed {}, marks {:#x}",
            word(its.CreationTime),
            word(its.LastAccessTime),
            word(its.LastWriteTime),
            word(its.ChangeTime),
            its.FileAttributes
        )
    }
}
unsafe fn times_by(its: &File) -> Times {
    let mut told: FILE_BASIC_INFO = zeroed();
    let len = size_of::<FILE_BASIC_INFO>() as u32;
    let said = GetFileInformationByHandleEx(its.0, FileBasicInfo, (&raw mut told).cast(), len);
    Times(if said == 0 {
        Err(GetLastError())
    } else {
        Ok(told)
    })
}
unsafe fn times(name: *const u16) -> Times {
    match tries(name, FILE_READ_ATTRIBUTES, ALL, OPEN_EXISTING, BACKUP) {
        Ok(its) => times_by(&its),
        Err(error) => Times(Err(error)),
    }
}
/// What `FileBasicInfo` is told: made, read, written, changed, and the marks.
fn told(times: [i64; 4], marks: u32) -> FILE_BASIC_INFO {
    FILE_BASIC_INFO {
        CreationTime: times[0],
        LastAccessTime: times[1],
        LastWriteTime: times[2],
        ChangeTime: times[3],
        FileAttributes: marks,
    }
}
unsafe fn tells(its: &File, what: &FILE_BASIC_INFO) -> u32 {
    let len = size_of::<FILE_BASIC_INFO>() as u32;
    let what = (&raw const *what).cast();
    why(SetFileInformationByHandle(its.0, FileBasicInfo, what, len))
}
/// Sets all four times of these to the old one, and a file has no mark any more. Says whether that is so, because everything behind it depends on it.
unsafe fn makes_old(names: &[*const u16]) -> bool {
    let mut are_old = true;
    for name in names {
        let marks = GetFileAttributesW(*name);
        // 0 leaves a folder's marks as they are.
        let marks = if marks & FILE_ATTRIBUTE_DIRECTORY != 0 {
            0
        } else {
            FILE_ATTRIBUTE_NORMAL
        };
        if let Ok(its) = tries(*name, FILE_WRITE_ATTRIBUTES, ALL, OPEN_EXISTING, BACKUP) {
            tells(&its, &told([OLD; 4], marks));
        }
        are_old &= times(*name).all_are(OLD)
    }
    are_old
}

/// Opens the file, does something with it and closes it.
unsafe fn with(rights: u32, what: impl Fn(&File) -> u32) -> u32 {
    match tries(ONE, rights, ALL, OPEN_EXISTING, 0) {
        Ok(its) => what(&its),
        Err(error) => error,
    }
}
unsafe fn goes_to(its: &File, at: i64) {
    SetFilePointerEx(its.0, at, null_mut(), FILE_BEGIN);
}
unsafe fn cuts(its: &File, len: i64) -> u32 {
    goes_to(its, len);
    why(SetEndOfFile(its.0))
}
/// `FileEndOfFileInfo` or `FileAllocationInfo`. Both have only one number.
unsafe fn sets_len(its: &File, class: i32, len: i64) -> u32 {
    why(SetFileInformationByHandle(
        its.0,
        class,
        (&raw const len).cast(),
        8,
    ))
}
unsafe fn opens(how: u32) -> u32 {
    error_of(tries(ONE, GENERIC_WRITE, ALL, how, 0))
}
unsafe fn lists() -> u32 {
    let mut found = zeroed();
    let its = FindFirstFileW(w!("top\\place\\*"), &mut found);
    if its == INVALID_HANDLE_VALUE {
        return GetLastError();
    }
    while FindNextFileW(its, &mut found) != 0 {}
    FindClose(its);
    0
}
/// Something that is done, with what has to be there before it, and where the file and its folder are afterwards.
struct Does {
    called: &'static str,
    before: unsafe fn() -> u32,
    does: unsafe fn() -> u32,
    file: *const u16,
    folder: *const u16,
}
const fn does(called: &'static str, does: unsafe fn() -> u32) -> Does {
    Does {
        called,
        before: nothing,
        does,
        file: ONE,
        folder: PLACE,
    }
}
unsafe fn nothing() -> u32 {
    0
}
unsafe fn has_two() -> u32 {
    makes(TWO)
}
unsafe fn has_sub() -> u32 {
    makes_folder(SUB)
}
unsafe fn has_deep() -> u32 {
    makes_folder(SUB) + makes(DEEP)
}
unsafe fn has_a_second_name() -> u32 {
    why(CreateHardLinkW(TWO, ONE, null()))
}
unsafe fn moves(from: *const u16, to: *const u16) -> u32 {
    why(MoveFileExW(from, to, MOVEFILE_REPLACE_EXISTING))
}

/// Which call changes which time.
unsafe fn who_changes() {
    let all = [
        does("nothing", || 0),
        does("open to read, and close", || with(GENERIC_READ, |_| 0)),
        does("open to write, and close", || with(GENERIC_WRITE, |_| 0)),
        does("ask for the marks by its name", || {
            u32::from(GetFileAttributesW(ONE) == INVALID_FILE_ATTRIBUTES)
        }),
        does("read 5 bytes", || with(GENERIC_READ, |its| reads(its, 5))),
        does("read 0 bytes", || with(GENERIC_READ, |its| reads(its, 0))),
        does("read behind the end", || {
            with(GENERIC_READ, |its| {
                goes_to(its, 100);
                reads(its, 5)
            })
        }),
        does("write 5 other bytes", || {
            with(GENERIC_WRITE, |its| writes(its, b"HELLO"))
        }),
        does("write the same bytes", || {
            with(GENERIC_WRITE, |its| writes(its, b"hello"))
        }),
        does("write 0 bytes", || {
            with(GENERIC_WRITE, |its| writes(its, b""))
        }),
        does("write 5 more at the end", || {
            with(GENERIC_WRITE, |its| {
                goes_to(its, 5);
                writes(its, b"hello")
            })
        }),
        does("`SetEndOfFile`, shorter", || {
            with(GENERIC_WRITE, |its| cuts(its, 2))
        }),
        does("`SetEndOfFile`, longer", || {
            with(GENERIC_WRITE, |its| cuts(its, 9000))
        }),
        does("`SetEndOfFile`, as long as it is", || {
            with(GENERIC_WRITE, |its| cuts(its, 5))
        }),
        does("`FileEndOfFileInfo`, shorter", || {
            with(GENERIC_WRITE, |its| sets_len(its, FileEndOfFileInfo, 2))
        }),
        does("`FileEndOfFileInfo`, as long as it is", || {
            with(GENERIC_WRITE, |its| sets_len(its, FileEndOfFileInfo, 5))
        }),
        does("`FileAllocationInfo`, more room", || {
            with(GENERIC_WRITE, |its| {
                sets_len(its, FileAllocationInfo, 65536)
            })
        }),
        does("`FileAllocationInfo`, no room", || {
            with(GENERIC_WRITE, |its| sets_len(its, FileAllocationInfo, 0))
        }),
        does("`FlushFileBuffers`", || {
            with(GENERIC_WRITE, |its| why(FlushFileBuffers(its.0)))
        }),
        does("another mark", || {
            why(SetFileAttributesW(ONE, FILE_ATTRIBUTE_HIDDEN))
        }),
        does("the marks that it has", || {
            why(SetFileAttributesW(ONE, FILE_ATTRIBUTE_NORMAL))
        }),
        does("marks by a handle, and 0 for each time", || {
            with(FILE_WRITE_ATTRIBUTES, |its| {
                tells(its, &told([0; 4], FILE_ATTRIBUTE_HIDDEN))
            })
        }),
        does("all 0 by a handle", || {
            with(FILE_WRITE_ATTRIBUTES, |its| tells(its, &told([0; 4], 0)))
        }),
        does("the time of writing, by `SetFileTime`", || {
            with(FILE_WRITE_ATTRIBUTES, |its| sets(its, 2, SET))
        }),
        does("the time of reading, by `SetFileTime`", || {
            with(FILE_WRITE_ATTRIBUTES, |its| sets(its, 1, SET))
        }),
        does("`OPEN_ALWAYS`", || opens(OPEN_ALWAYS)),
        does("`TRUNCATE_EXISTING`", || opens(TRUNCATE_EXISTING)),
        does("`CREATE_ALWAYS`", || opens(CREATE_ALWAYS)),
        does("a second name", || why(CreateHardLinkW(TWO, ONE, null()))),
        Does {
            before: has_a_second_name,
            ..does("its second name is deleted", || why(DeleteFileW(TWO)))
        },
        Does {
            file: TWO,
            ..does("another name in the same folder", || moves(ONE, TWO))
        },
        does("its own name in large letters", || {
            moves(ONE, w!("top\\place\\ONE"))
        }),
        Does {
            before: has_two,
            file: TWO,
            ..does("another name, which replaces a file", || moves(ONE, TWO))
        },
        Does {
            file: MOVED,
            ..does("a name in the other folder", || moves(ONE, MOVED))
        },
        Does {
            file: MOVED,
            folder: OTHER,
            ..does("the same, and now the other folder", || moves(ONE, MOVED))
        },
        does("it is deleted", || why(DeleteFileW(ONE))),
        does("a new file beside it", has_two),
        Does {
            before: has_two,
            ..does("a file beside it is written", || {
                match tries(TWO, GENERIC_WRITE, ALL, OPEN_EXISTING, 0) {
                    Ok(its) => writes(&its, b"HELLO"),
                    Err(error) => error,
                }
            })
        },
        Does {
            before: has_two,
            ..does("a file beside it gets a mark", || {
                why(SetFileAttributesW(TWO, FILE_ATTRIBUTE_HIDDEN))
            })
        },
        does("a new folder beside it", has_sub),
        Does {
            before: has_sub,
            ..does("a folder beside it is deleted", || {
                why(RemoveDirectoryW(SUB))
            })
        },
        Does {
            before: has_sub,
            ..does("a new file in a folder beside it", || makes(DEEP))
        },
        Does {
            before: has_deep,
            ..does("a file is deleted in a folder beside it", || {
                why(DeleteFileW(DEEP))
            })
        },
        does("a list of its folder", || lists()),
        does("its folder gets a mark", || {
            why(SetFileAttributesW(PLACE, FILE_ATTRIBUTE_HIDDEN))
        }),
        Does {
            file: BESIDE,
            folder: SIDE,
            ..does("its folder gets another name", || moves(PLACE, SIDE))
        },
    ];
    for its in all {
        begins_with_a_file();
        let prepared = (its.before)();
        let are_old = makes_old(&[ONE, PLACE, OTHER, TOP]);
        let error = (its.does)();
        say!(
            "{}: {error} (before it {prepared}, all old {are_old}); the file: {}",
            its.called,
            times(its.file)
        );
        say!("  its folder: {}", times(its.folder));
        say!("  the one above: {}", times(TOP))
    }
}

/// One of the first three times by `SetFileTime`, and the others aren't named.
unsafe fn sets(its: &File, which: usize, time: i64) -> u32 {
    let time = as_time(time);
    let at = |nr| if nr == which { &raw const time } else { null() };
    why(SetFileTime(its.0, at(0), at(1), at(2)))
}
/// What a handle says about times, and what becomes of them with the writes that come after it.
unsafe fn handles() {
    let fields = ["made", "read", "written", "changed"];
    for by_info in [false, true] {
        for (which, field) in fields.into_iter().enumerate() {
            if which == 3 && !by_info {
                continue;
            }
            for (value, shown) in [(-1, "-1"), (-2, "-2"), (0, "0"), (SET, "a time")] {
                begins_with_a_file();
                let are_old = makes_old(&[ONE]);
                let its = sure(tries(ONE, BOTH, ALL, OPEN_EXISTING, 0));
                let error = if by_info {
                    let mut all = [0; 4];
                    all[which] = value;
                    tells(&its, &told(all, 0))
                } else {
                    sets(&its, which, value)
                };
                let said = times_by(&its);
                let read = reads(&its, 2);
                let wrote = writes(&its, b"XY");
                let how = if by_info {
                    "FileBasicInfo"
                } else {
                    "SetFileTime"
                };
                say!("{how} says {shown} for {field}: {error} (all old {are_old}); {said}");
                say!("  it reads {read} and writes {wrote}: {}", times_by(&its));
                drop(its);
                say!("  closed: {}", times(ONE))
            }
        }
    }
    say!("a handle says -1 for all four, and then");
    for (nr, what) in [
        "it cuts the file",
        "it sets the marks",
        "it says -2 for all four and writes",
        "it sets a time and writes",
        "another handle writes",
        "another handle was there before, and writes",
        "it writes, closes, and a new handle writes",
        "the file gets another name",
    ]
    .into_iter()
    .enumerate()
    {
        begins_with_a_file();
        let are_old = makes_old(&[ONE]);
        let early = sure(tries(ONE, BOTH, ALL, OPEN_EXISTING, 0));
        let its = sure(tries(ONE, BOTH, ALL, OPEN_EXISTING, 0));
        let said = tells(&its, &told([-1; 4], 0));
        let mut file = ONE;
        let error = match nr {
            0 => cuts(&its, 2),
            1 => tells(&its, &told([0; 4], FILE_ATTRIBUTE_HIDDEN)),
            2 => tells(&its, &told([-2; 4], 0)) + writes(&its, b"XY"),
            3 => sets(&its, 2, SET) + writes(&its, b"XY"),
            4 => with(GENERIC_WRITE, |its| writes(its, b"XY")),
            5 => writes(&early, b"XY"),
            6 => writes(&its, b"XY"),
            _ => {
                file = TWO;
                moves(ONE, TWO)
            }
        };
        drop(its);
        let error = if nr == 6 {
            error + with(GENERIC_WRITE, |its| writes(its, b"XY"))
        } else {
            error
        };
        drop(early);
        say!(
            "  {what}: {said}, {error} (all old {are_old}); {}",
            times(file)
        )
    }
    say!("writes, and a time that is set");
    for (nr, what) in [
        "it writes, sets the time of writing, closes",
        "it writes, sets it, writes again, closes",
        "it writes, another handle sets it, it closes",
        "it has the file open, another handle sets it, it writes and closes",
        "it reads, sets the time of writing, reads, closes",
    ]
    .into_iter()
    .enumerate()
    {
        begins_with_a_file();
        let are_old = makes_old(&[ONE]);
        let its = sure(tries(ONE, BOTH, ALL, OPEN_EXISTING, 0));
        let other = |time| with(FILE_WRITE_ATTRIBUTES, move |its| sets(its, 2, time));
        let error = match nr {
            0 => writes(&its, b"XY") + sets(&its, 2, SET),
            1 => writes(&its, b"XY") + sets(&its, 2, SET) + writes(&its, b"XY"),
            2 => writes(&its, b"XY") + other(SET),
            3 => other(SET) + writes(&its, b"XY"),
            _ => reads(&its, 2) + sets(&its, 2, SET) + reads(&its, 2),
        };
        let open = times_by(&its);
        drop(its);
        say!("  {what}: {error} (all old {are_old}); {open}");
        say!("    closed: {}", times(ONE))
    }
}

/// What a new file and a new folder have, and one with a name that somebody had just now.
unsafe fn new_ones() {
    // Each has a name that nobody had before. Windows may remember one that has just gone, and that is asked below.
    begins_empty();
    let error = makes(FRESH);
    let its = times(FRESH);
    say!("a new file: {error}; {its}");
    if let Ok(its) = its.0 {
        say!(
            "  read when it was made or later {}, written or later {}, changed not before it was written {}",
            its.LastAccessTime >= its.CreationTime,
            its.LastWriteTime >= its.CreationTime,
            its.ChangeTime >= its.LastWriteTime
        )
    }
    begins_empty();
    let error = error_of(tries(NEXT, GENERIC_WRITE, ALL, CREATE_NEW, 0));
    let its = times(NEXT);
    say!("a new file that nobody writes to: {error}; {its}");
    if let Ok(its) = its.0 {
        say!(
            "  all four times are the same: {}",
            Times(Ok(its)).all_are(its.CreationTime)
        )
    }
    begins_empty();
    let error = makes_folder(THIRD);
    let its = times(THIRD);
    say!("a new folder: {error}; {its}");
    if let Ok(its) = its.0 {
        say!(
            "  all four times are the same: {}",
            Times(Ok(its)).all_are(its.CreationTime)
        )
    }
    for (marks, called) in [
        (FILE_ATTRIBUTE_NORMAL, "normal"),
        (FILE_ATTRIBUTE_READONLY, "read-only"),
        (FILE_ATTRIBUTE_HIDDEN, "hidden"),
        (FILE_ATTRIBUTE_TEMPORARY, "only for a while"),
        (FILE_ATTRIBUTE_ARCHIVE, "0x20"),
    ] {
        begins_empty();
        let error = error_of(tries(FRESH, GENERIC_WRITE, ALL, CREATE_NEW, marks));
        say!(
            "a new file with the mark {called}: {error}; {}",
            times(FRESH)
        )
    }
    say!("a name that an old file had just now");
    for (nr, what) in [
        "it is deleted, and a new one is made",
        "it gets another name, and a new one is made",
        "it is deleted, and another file gets its name",
        "it gets another name, and another file gets its name",
        "a file with another name is made, nothing else",
    ]
    .into_iter()
    .enumerate()
    {
        begins_with_a_file();
        let error = makes(NEXT);
        let are_old = makes_old(&[ONE]);
        let error = error
            + match nr {
                0 | 2 => why(DeleteFileW(ONE)),
                1 | 3 => moves(ONE, MOVED),
                _ => 0,
            };
        let (error, name) = match nr {
            0 | 1 => (error + makes(ONE), ONE),
            2 | 3 => (error + moves(NEXT, ONE), ONE),
            _ => (error + makes(TWO), TWO),
        };
        say!("  {what}: {error} (it was old {are_old}); {}", times(name))
    }
}

/// Which numbers are a time, and who may set one.
unsafe fn values() {
    for (value, shown) in [
        (1, "1"),
        (OLD + 1, "one step more than an old one"),
        (i64::MAX, "the largest"),
        (i64::MIN, "the smallest"),
        (-3, "-3"),
    ] {
        for by_info in [false, true] {
            begins_with_a_file();
            let are_old = makes_old(&[ONE]);
            let error = with(FILE_WRITE_ATTRIBUTES, |its| {
                if by_info {
                    tells(its, &told([0, 0, value, 0], 0))
                } else {
                    sets(its, 2, value)
                }
            });
            let comes_back = times(ONE).0.is_ok_and(|its| its.LastWriteTime == value);
            say!(
                "{shown} as the time of writing, by {}: {error} (it was old {are_old}), comes back the same {comes_back}",
                if by_info { "FileBasicInfo" } else { "SetFileTime" }
            )
        }
    }
    for (rights, may) in [
        (GENERIC_READ, "read"),
        (GENERIC_WRITE, "write"),
        (FILE_READ_ATTRIBUTES, "read marks"),
        (FILE_WRITE_ATTRIBUTES, "write marks"),
        (DELETE, "delete"),
    ] {
        begins_with_a_file();
        let time = with(rights, |its| sets(its, 2, SET));
        let info = with(rights, |its| tells(its, &told([0, 0, SET, 0], 0)));
        let asks = with(rights, |its| times_by(its).0.err().unwrap_or(0));
        say!("a handle that may {may}: SetFileTime {time}, FileBasicInfo {info}, asks {asks}")
    }
    begins_with_a_file();
    let folder = tries(PLACE, FILE_WRITE_ATTRIBUTES, ALL, OPEN_EXISTING, BACKUP);
    let error = folder.map_or_else(|error| error, |its| sets(&its, 2, SET));
    say!("the time of a folder: {error}; {}", times(PLACE));
    let marked = why(SetFileAttributesW(ONE, FILE_ATTRIBUTE_READONLY));
    let error = with(FILE_WRITE_ATTRIBUTES, |its| sets(its, 2, SET));
    say!(
        "the time of a read-only file: {marked}, {error}; {}",
        times(ONE)
    )
}

/// Which marks a file and a folder take.
unsafe fn marks() {
    for (name, what) in [(ONE, "a file"), (PLACE, "a folder")] {
        for marks in [
            0,
            FILE_ATTRIBUTE_NORMAL,
            FILE_ATTRIBUTE_READONLY,
            FILE_ATTRIBUTE_HIDDEN,
            FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_NORMAL,
            FILE_ATTRIBUTE_ARCHIVE,
            FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_TEMPORARY,
            // Sparse, a link, compressed and encrypted: these have calls of their own.
            0x200,
            0x400,
            0x800,
            0x4000,
            0x8000_0000,
            u32::MAX,
        ] {
            begins_with_a_file();
            let by_name = why(SetFileAttributesW(name, marks));
            let first = GetFileAttributesW(name);
            begins_with_a_file();
            let its = tries(name, FILE_WRITE_ATTRIBUTES, ALL, OPEN_EXISTING, BACKUP);
            let by_info = its.map_or_else(|error| error, |its| tells(&its, &told([0; 4], marks)));
            say!(
                "{what} and {marks:#x}: by its name {by_name}, then {first:#x}; by a handle {by_info}, then {:#x}",
                GetFileAttributesW(name)
            )
        }
    }
}

const PAGE: usize = 4096;
/// Three pages, and each has a letter of its own.
const LETTERS: [u8; 3] = *b"abc";
/// How somebody has mapped the file.
#[derive(Clone, Copy, PartialEq)]
enum Holds {
    Nothing,
    /// Only the section.
    Section,
    /// The section and a view of all.
    Both,
    /// The view, and the section is closed.
    View,
}
struct Mapped {
    section: Option<File>,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    /// The letter that it has written to its first byte, or the one of the file.
    first: u8,
}
impl Drop for Mapped {
    fn drop(&mut self) {
        if !self.view.Value.is_null() {
            // SAFETY: nobody else takes it away, and nobody looks at it afterwards.
            unsafe {
                UnmapViewOfFile(self.view);
            }
        }
    }
}
/// The file has three full pages now, and nobody has it open.
unsafe fn makes_pages() {
    static mut BYTES: [u8; PAGE] = [0; PAGE];
    let bytes = (&raw mut BYTES).cast::<u8>();
    let its = sure(tries(FRESH, GENERIC_WRITE, ALL, CREATE_NEW, 0));
    for letter in LETTERS {
        for at in 0..PAGE {
            bytes.add(at).write_volatile(letter)
        }
        let mut count = 0;
        WriteFile(its.0, bytes, PAGE as u32, &mut count, null_mut());
        needs("a file with 3 pages", count == PAGE as u32)
    }
}
/// The file's own handle is closed again before this comes back.
unsafe fn maps(holds: Holds, rights: u32, page: u32, view_as: u32) -> Mapped {
    let mut its = Mapped {
        section: None,
        view: zeroed(),
        first: LETTERS[0],
    };
    if holds == Holds::Nothing {
        return its;
    }
    let file = sure(tries(FRESH, rights, ALL, OPEN_EXISTING, 0));
    let section = CreateFileMappingW(file.0, null(), page, 0, 0, null());
    needs("a section", !section.is_null());
    let section = File(section);
    if holds != Holds::Section {
        its.view = MapViewOfFile(section.0, view_as, 0, 0, 0);
        needs("a view", !its.view.Value.is_null());
        if view_as != FILE_MAP_READ {
            its.first = b'X';
            its.view.Value.cast::<u8>().write_volatile(b'X')
        }
    }
    if holds != Holds::View {
        its.section = Some(section)
    }
    its
}
/// How long the file is now, or an error.
unsafe fn len_of(its: &File) -> Result<i64, u32> {
    let mut told: FILE_STANDARD_INFO = zeroed();
    let len = size_of::<FILE_STANDARD_INFO>() as u32;
    let to = (&raw mut told).cast();
    if GetFileInformationByHandleEx(its.0, FileStandardInfo, to, len) == 0 {
        Err(GetLastError())
    } else {
        Ok(told.EndOfFile)
    }
}
/// What a view still says of its three pages.
struct Seen([&'static str; 3]);
impl core::fmt::Display for Seen {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}, {}, {}", self.0[0], self.0[1], self.0[2])
    }
}
impl Mapped {
    /// Only pages that begin before the end of the file, and in the last one of these only bytes before it.
    unsafe fn seen(&self, len: Result<i64, u32>) -> Seen {
        let len = len.map_or(0, |len| usize::try_from(len).unwrap_or(0));
        let mut seen = Seen(["not asked"; 3]);
        if self.view.Value.is_null() {
            return Seen(["no view"; 3]);
        }
        for (nr, (seen, letter)) in seen.0.iter_mut().zip(LETTERS).enumerate() {
            let from = nr * PAGE;
            if from >= len {
                continue;
            }
            let is = |at: usize| self.view.Value.cast::<u8>().add(at).read_volatile();
            let first = if nr == 0 { self.first } else { letter };
            let last = len.min(from + PAGE) - 1;
            let same = is(from) == first && (last == from || is(last) == letter);
            *seen = if same { "same" } else { "other" }
        }
        seen
    }
}
/// What somebody does with the file while it's mapped. Each has a handle of its own, closed at once.
#[derive(Clone, Copy)]
enum Cut {
    /// `SetEndOfFile`.
    End(i64),
    /// One of the two classes.
    Class(i32, i64),
    Opens(u32),
    /// `NtSetInformationFile` with this class and these flags.
    Deletes(i32, u32),
    ByName,
    Replaced,
    /// With class 65 and the flags to replace and for POSIX.
    ReplacedAtOnce,
    /// It gets another name itself.
    Renamed,
}
/// `FILE_RENAME_INFORMATION` with room for a short name. The name has no folder, so it stays in the same one.
#[repr(C)]
struct Renames {
    flags: u32,
    root: HANDLE,
    /// In bytes.
    len: u32,
    name: [u16; 8],
}
impl Cut {
    /// An error, or a status of the kernel for those that ask it directly.
    unsafe fn is_done(self) -> u32 {
        let open = |name, rights| tries(name, rights, ALL, OPEN_EXISTING, 0);
        let mut block: IO_STATUS_BLOCK = zeroed();
        match self {
            Cut::End(len) => match open(FRESH, GENERIC_WRITE) {
                Ok(its) => cuts(&its, len),
                Err(error) => error,
            },
            Cut::Class(class, len) => match open(FRESH, GENERIC_WRITE) {
                Ok(its) => sets_len(&its, class, len),
                Err(error) => error,
            },
            Cut::Opens(how) => error_of(tries(FRESH, GENERIC_WRITE, ALL, how, 0)),
            Cut::Deletes(class, flags) => match open(FRESH, DELETE) {
                Ok(its) => {
                    let len = if class == 13 { 1 } else { 4 };
                    let flags = (&raw const flags).cast();
                    NtSetInformationFile(its.0, &mut block, flags, len, class) as u32
                }
                Err(error) => error,
            },
            Cut::ByName => why(DeleteFileW(FRESH)),
            Cut::Replaced => moves(NEXT, FRESH),
            Cut::ReplacedAtOnce => match open(NEXT, DELETE) {
                Ok(its) => {
                    let name = [0x66, 0x72, 0x65, 0x73, 0x68, 0, 0, 0];
                    let told = Renames {
                        flags: 3,
                        root: null_mut(),
                        len: 10,
                        name,
                    };
                    let room = size_of::<Renames>() as u32;
                    let told = (&raw const told).cast();
                    NtSetInformationFile(its.0, &mut block, told, room, 65) as u32
                }
                Err(error) => error,
            },
            Cut::Renamed => {
                DeleteFileW(NEXT);
                moves(FRESH, NEXT)
            }
        }
    }
}
/// How long the file under a name is.
struct Under(*const u16);
impl core::fmt::Display for Under {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // SAFETY: the name is one of ours, and ends with a zero.
        let len = unsafe {
            tries(self.0, FILE_READ_ATTRIBUTES, ALL, OPEN_EXISTING, 0).and_then(|its| len_of(&its))
        };
        match len {
            Ok(len) => write!(f, "{len} bytes"),
            Err(error) => write!(f, "nothing ({error})"),
        }
    }
}
unsafe fn cuts_of_a_map() {
    let read = (GENERIC_READ, PAGE_READONLY, FILE_MAP_READ, "to read");
    let write = (BOTH, PAGE_READWRITE, FILE_MAP_WRITE, "to write");
    let copy = (
        GENERIC_READ,
        PAGE_WRITECOPY,
        FILE_MAP_COPY,
        "as private copies",
    );
    let all = [
        (Cut::End(5000), "SetEndOfFile 5000"),
        (Cut::End(8192), "SetEndOfFile 8192"),
        (Cut::End(0), "SetEndOfFile 0"),
        (Cut::End(12288), "SetEndOfFile 12288"),
        (Cut::End(20000), "SetEndOfFile 20000"),
        (
            Cut::Class(FileEndOfFileInfo, 5000),
            "FileEndOfFileInfo 5000",
        ),
        (
            Cut::Class(FileEndOfFileInfo, 8192),
            "FileEndOfFileInfo 8192",
        ),
        (Cut::Class(FileEndOfFileInfo, 0), "FileEndOfFileInfo 0"),
        (
            Cut::Class(FileEndOfFileInfo, 20000),
            "FileEndOfFileInfo 20000",
        ),
        (
            Cut::Class(FileAllocationInfo, 5000),
            "FileAllocationInfo 5000",
        ),
        (
            Cut::Class(FileAllocationInfo, 8192),
            "FileAllocationInfo 8192",
        ),
        (Cut::Class(FileAllocationInfo, 0), "FileAllocationInfo 0"),
        (
            Cut::Class(FileAllocationInfo, 65536),
            "FileAllocationInfo 65536",
        ),
        (Cut::Opens(TRUNCATE_EXISTING), "TRUNCATE_EXISTING"),
        (Cut::Opens(CREATE_ALWAYS), "CREATE_ALWAYS"),
        (Cut::ByName, "DeleteFileW"),
        (Cut::Deletes(13, 1), "a delete with class 13"),
        (Cut::Deletes(64, 1), "a delete with class 64"),
        (Cut::Deletes(64, 3), "a delete with class 64 posix"),
        (Cut::Replaced, "MoveFileExW replaces it"),
        (Cut::ReplacedAtOnce, "class 65 posix replaces it"),
        (Cut::Renamed, "MoveFileExW gives it another name"),
    ];
    for (holds, held) in [
        (Holds::Nothing, "nobody has mapped it"),
        (Holds::Section, "there is only a section"),
        (Holds::Both, "there is a section and a view"),
        (
            Holds::View,
            "there is only a view, and the section is closed",
        ),
    ] {
        for (rights, page, view_as, called) in [read, write, copy] {
            if holds == Holds::Nothing && view_as != FILE_MAP_READ {
                continue;
            }
            let called = if holds == Holds::Nothing { "" } else { called };
            say!("a file of 3 pages, and {held} {called}");
            for (cut, what) in all {
                begins_empty();
                makes_pages();
                needs("a second file", makes(NEXT) == 0);
                let map = maps(holds, rights, page, view_as);
                // This one only asks, and it asks the file that was mapped whatever has its name now.
                let asks = sure(tries(FRESH, FILE_READ_ATTRIBUTES, ALL, OPEN_EXISTING, 0));
                let error = cut.is_done();
                let len = len_of(&asks);
                let seen = map.seen(len);
                let shown = len.unwrap_or(-1);
                say!(
                    "  {what}: {error}, or {error:#x}; it has {shown} bytes, the pages are {seen}"
                );
                let by_name = matches!(
                    cut,
                    Cut::ByName
                        | Cut::Deletes(..)
                        | Cut::Replaced
                        | Cut::ReplacedAtOnce
                        | Cut::Renamed
                );
                if by_name {
                    say!(
                        "    by its name {}, by the other {}",
                        Under(FRESH),
                        Under(NEXT)
                    );
                    drop(asks);
                    say!(
                        "    only the map is left: {}, {}",
                        Under(FRESH),
                        Under(NEXT)
                    );
                    drop(map);
                    say!("    and that is gone: {}, {}", Under(FRESH), Under(NEXT))
                } else {
                    drop(map);
                    let again = cut.is_done();
                    say!(
                        "    and without the map: {again}, {} bytes",
                        len_of(&asks).unwrap_or(-1)
                    )
                }
            }
        }
    }
    say!("a file without a byte, and how a section of it is made");
    begins_empty();
    let empty = tries(FRESH, BOTH, ALL, CREATE_NEW, 0);
    if let Ok(its) = empty {
        for (len, what) in [(0, "as long as it is"), (5000, "5000")] {
            let section = CreateFileMappingW(its.0, null(), PAGE_READWRITE, 0, len, null());
            let error = why(i32::from(!section.is_null()));
            say!(
                "  {what}: {error}, then the file has {} bytes",
                len_of(&its).unwrap_or(-1)
            );
            if !section.is_null() {
                CloseHandle(section);
            }
        }
    }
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
            (b't', who_changes as unsafe fn()),
            (b'h', handles),
            (b'n', new_ones),
            (b'v', values),
            (b'm', marks),
            (b'c', cuts_of_a_map),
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

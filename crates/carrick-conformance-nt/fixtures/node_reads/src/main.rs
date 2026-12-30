//! Clean-room x86_64 Windows console fixture asking what Node's program calls once its script comes from a file: what a handle says of its file and of the volume below it, what is in a
//! folder, what time it is here, and how much memory the program has.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature. They are looked up by their names, as libuv does it with those of `ntdll`.
//!
//! How they are asked is how libuv and ICU ask (`fs__stat_handle`, `fs__stat_directory` and `fs__scandir` in `deps/uv/src/win/fs.c`, `uv_resident_set_memory` and `uv_getrusage` in `deps/uv/src/win/util.c`,
//! `uprv_detectWindowsTimeZone` in `deps/icu-small/source/common/wintz.cpp`, all in Node v26.15.1).
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! It works in a folder of its own, below the folder for temporary files, and takes that away again. Times, numbers of files and of volumes are
//! different each time, so it says only how they fit together. **It makes its files without a word:** a machine without files that can be written finds them there.
//!
//! With no word it asks what handles say. With a word it's another question: `folder` what is in a folder, `pipes` what the ends of a pipe say, `zone` the time zone and the country, `memory` the
//! program's memory and what it has read and written.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{offset_of, size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{s, w};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetFileInformationByHandle, GetTempPathW, ReadFile,
    RemoveDirectoryW, SetFilePointerEx, WriteFile, BY_HANDLE_FILE_INFORMATION, CREATE_NEW,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{ExitProcess, GetCurrentProcess};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(core::fmt::Error)? = byte;
            self.len += 1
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

/// A function of a library, or the program ends.
unsafe fn found(library: *const u16, name: *const u8) -> unsafe extern "system" fn() -> isize {
    let its = GetProcAddress(GetModuleHandleW(library), name);
    let Some(its) = its else {
        say!("a function isn't there");
        ExitProcess(3)
    };
    its
}
macro_rules! function {
    ($library:literal, $name:literal, $kind:ty) => {
        transmute::<unsafe extern "system" fn() -> isize, $kind>(found(w!($library), s!($name)))
    };
}
/// `IO_STATUS_BLOCK`.
#[repr(C)]
struct StatusBlock {
    status: usize,
    information: usize,
}
/// `NtQueryInformationFile` and `NtQueryVolumeInformationFile`: a file, the block, where the answer goes, its length, and what is asked.
type Queries = unsafe extern "system" fn(HANDLE, *mut StatusBlock, *mut c_void, u32, u32) -> i32;
/// `NtQueryDirectoryFile`.
type Lists = unsafe extern "system" fn(
    HANDLE,
    HANDLE,
    *const c_void,
    *const c_void,
    *mut StatusBlock,
    *mut c_void,
    u32,
    u32,
    u8,
    *const Text,
    u8,
) -> i32;
/// `UNICODE_STRING`, with the lengths in bytes.
#[repr(C)]
struct Text {
    len: u16,
    room: u16,
    at: *const u16,
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// What is in the room for an answer before the call.
const UNTOUCHED: u8 = 0x2d;
#[repr(C, align(8))]
struct Room([u8; 1024]);
impl Room {
    fn new() -> Self {
        Room([UNTOUCHED; 1024])
    }
    /// How many bytes of it somebody has written, as far as one can see.
    fn touched(&self) -> usize {
        let last = self.0.iter().rposition(|byte| *byte != UNTOUCHED);
        last.map_or(0, |last| last + 1)
    }
    unsafe fn at<T: Copy>(&self, at: usize) -> T {
        self.0.as_ptr().add(at).cast::<T>().read_unaligned()
    }
}
/// One call. It says its status, the block, and how much was written.
unsafe fn asks(question: &str, call: Queries, of: HANDLE, len: usize, class: u32) -> Room {
    let mut block = StatusBlock {
        status: 0xaaaa,
        information: 0xaaaa,
    };
    let mut room = Room::new();
    let to = room.0.as_mut_ptr().cast();
    let status = call(of, &mut block, to, len as u32, class);
    let (low, information) = (block.status as u32, block.information);
    say!(
        "{question}: {status:#x} block {low:#x} {information}, written up to {}",
        room.touched()
    );
    room
}

/// `FileAllInformation`, up to the length of the name.
#[repr(C)]
#[derive(Clone, Copy)]
struct All {
    times: [i64; 4],
    attributes: u32,
    _unused: u32,
    room: i64,
    len: i64,
    links: u32,
    going: u8,
    folder: u8,
    _more: u16,
    number: u64,
    extended: u32,
    rights: u32,
    place: i64,
    mode: u32,
    align: u32,
    name: u32,
}
/// `FileAllInformation`, `FileFsVolumeInformation` and `FileFsDeviceInformation`.
const ALL: u32 = 18;
const VOLUME: u32 = 1;
const DEVICE: u32 = 4;
/// `sizeof(FILE_ALL_INFORMATION)`, `sizeof(FILE_FS_VOLUME_INFORMATION)` and `sizeof(FILE_FS_DEVICE_INFORMATION)`, as libuv has them.
const ALL_LEN: usize = 104;
const VOLUME_LEN: usize = 24;
const DEVICE_LEN: usize = 8;

/// All that libuv asks for one `stat`, in its order.
unsafe fn stat(question: &str, its: HANDLE) {
    say!("{question}");
    let files = function!("ntdll.dll", "NtQueryInformationFile", Queries);
    let volumes = function!("ntdll.dll", "NtQueryVolumeInformationFile", Queries);
    let device = asks("  its device", volumes, its, DEVICE_LEN, DEVICE);
    say!(
        "    kind {:#x} characteristics {:#x}",
        device.at::<u32>(0),
        device.at::<u32>(4)
    );
    let all = asks("  all of it", files, its, ALL_LEN, ALL);
    let volume = asks("  its volume", volumes, its, VOLUME_LEN, VOLUME);
    let mut known: BY_HANDLE_FILE_INFORMATION = zeroed();
    let done = GetFileInformationByHandle(its, &mut known);
    if done == 0 {
        return say!("    kernel32 says nothing of it: error {}", GetLastError());
    }
    if all.touched() != 0 {
        let all: All = all.at(0);
        say!(
            "    attributes {:#x} length {} on the disk {} links {} it's going away {} it's a folder {}",
            all.attributes,
            all.len,
            all.room,
            all.links,
            all.going,
            all.folder
        );
        say!(
            "    extended {} rights {:#x} place {} mode {:#x} aligned {:#x}",
            all.extended,
            all.rights,
            all.place,
            all.mode,
            all.align
        );
        let one = |high: u32, low: u32| i64::from(high) << 32 | i64::from(low);
        let time = |its: windows_sys::Win32::Foundation::FILETIME| {
            one(its.dwHighDateTime, its.dwLowDateTime)
        };
        let [made, read, written, changed] = all.times;
        say!(
            "    the same times as kernel32's: {} {} {}, and one more {}",
            made == time(known.ftCreationTime),
            read == time(known.ftLastAccessTime),
            written == time(known.ftLastWriteTime),
            changed != 0
        );
        let number = one(known.nFileIndexHigh, known.nFileIndexLow) as u64;
        say!("    the same number: {}", all.number == number);
    }
    if volume.touched() != 0 {
        // The time at which it was made, its number, the length of its name in bytes, and whether files have numbers.
        say!(
            "    its volume has a time {}, the same number {}, a name of {} bytes, and its files have numbers of their own {}",
            volume.at::<i64>(0) != 0,
            volume.at::<u32>(8) == known.dwVolumeSerialNumber,
            volume.at::<u32>(12),
            volume.at::<u8>(16)
        )
    }
}
unsafe fn opens(name: *const u16, access: u32) -> HANDLE {
    const SHARES_ALL: u32 = 7;
    let and_folders = FILE_FLAG_BACKUP_SEMANTICS;
    CreateFileW(
        name,
        access,
        SHARES_ALL,
        null(),
        OPEN_EXISTING,
        and_folders,
        null_mut(),
    )
}
unsafe fn handles() {
    let its = opens(HELLO, GENERIC_READ);
    let mut bytes = [0; 5];
    let mut count = 0;
    ReadFile(its, bytes.as_mut_ptr(), 5, &mut count, null_mut());
    stat("a file, once 5 bytes are read", its);
    SetFilePointerEx(its, 0, null_mut(), 0);

    let files = function!("ntdll.dll", "NtQueryInformationFile", Queries);
    let volumes = function!("ntdll.dll", "NtQueryVolumeInformationFile", Queries);
    say!("other lengths");
    // Its name is as long as the folder's, so only whether there is one is the same everywhere.
    let mut block: StatusBlock = zeroed();
    let mut room = Room::new();
    let to = room.0.as_mut_ptr().cast();
    let status = files(its, &mut block, to, 1024, ALL);
    // Without an answer there is no name either.
    let name = room.at::<u32>(offset_of!(All, name)).min(900) as usize;
    let first = room.at::<u16>(offset_of!(All, name) + 4);
    say!(
        "  all of it, with room for the name: {status:#x}, it begins with {first:#x}, the block counts it {}",
        block.information == offset_of!(All, name) + 4 + name
    );
    let last = room.at::<u16>(offset_of!(All, name) + 4 + name - 2);
    say!("  its last letter is {last:#x}");
    asks("  all of it, one byte less", files, its, ALL_LEN - 1, ALL);
    asks("  all of it, without its last word", files, its, 100, ALL);
    asks("  no room for it", files, its, 0, ALL);
    asks("  its volume, one byte less", volumes, its, 23, VOLUME);
    asks("  its volume, up to its name", volumes, its, 18, VOLUME);
    asks("  no room for its volume", volumes, its, 0, VOLUME);
    asks("  its device, one byte less", volumes, its, 7, DEVICE);
    asks("  its device, with more room", volumes, its, 64, DEVICE);
    asks("something else of its volume", volumes, its, 1024, 99);
    asks("nothing of its volume", volumes, its, 1024, 0);
    let null_block = volumes(its, null_mut(), to, 8, DEVICE);
    say!("its device, without a block: {null_block:#x}");
    let nowhere = volumes(its, &mut block, null_mut(), 8, DEVICE);
    say!("its device, without a place for the answer: {nowhere:#x}");
    CloseHandle(its);

    let its = opens(HELLO, FILE_READ_ATTRIBUTES);
    stat("a file, only for its attributes", its);
    CloseHandle(its);
    let its = opens(HELLO, 0);
    stat("a file, without any right", its);
    CloseHandle(its);
    let its = opens(FOLDER, FILE_LIST_DIRECTORY);
    stat("a folder", its);
    CloseHandle(its);
    let its = opens(w!("nul"), GENERIC_READ | GENERIC_WRITE);
    stat("nul", its);
    CloseHandle(its);
    stat("no handle", null_mut());
    stat("this process", GetCurrentProcess());
    let ansi = function!(
        "kernel32.dll",
        "AreFileApisANSI",
        unsafe extern "system" fn() -> i32
    );
    SetLastError(BEFORE);
    say!(
        "names of files in the older letters: {} error {}",
        ansi(),
        GetLastError()
    )
}
unsafe fn pipes() {
    type Makes = unsafe extern "system" fn(*mut HANDLE, *mut HANDLE, *const c_void, u32) -> i32;
    let makes = function!("kernel32.dll", "CreatePipe", Makes);
    let (mut from, mut to) = (null_mut(), null_mut());
    makes(&mut from, &mut to, null(), 0);
    stat("the end of a pipe that reads", from);
    stat("the end that writes", to);
    CloseHandle(to);
    stat("the end that reads, once the other one is gone", from);
    CloseHandle(from);
}

/// `FileDirectoryInformation` and `FileIdFullDirectoryInformation`: where the name begins, and where the number of the file is.
const PLAIN: (u32, usize) = (1, 64);
const WITH_NUMBERS: (u32, usize) = (38, 80);
struct Folder {
    its: HANDLE,
    lists: Lists,
}
/// Whether only one entry is wanted, and whether it begins anew.
const ONE: u8 = 1;
const MANY: u8 = 0;
const ANEW: u8 = 1;
const ON: u8 = 0;
impl Folder {
    /// One call, and all entries that came.
    unsafe fn next(
        &self,
        question: &str,
        (class, name): (u32, usize),
        len: usize,
        how: (u8, u8),
        mask: Option<&[u16]>,
    ) {
        let mut block = StatusBlock {
            status: 0xaaaa,
            information: 0xaaaa,
        };
        let mut room = Room::new();
        let to = room.0.as_mut_ptr().cast();
        let mask = mask.map(|mask| Text {
            len: size_of_val(mask) as u16,
            room: size_of_val(mask) as u16,
            at: mask.as_ptr(),
        });
        let mask = mask.as_ref().map_or(null(), core::ptr::from_ref);
        let (no, none) = (null_mut(), null());
        let status = (self.lists)(
            self.its, no, none, none, &mut block, to, len as u32, class, how.0, mask, how.1,
        );
        let (low, information) = (block.status as u32, block.information);
        say!(
            "{question}: {status:#x} block {low:#x} {information}, written up to {}",
            room.touched()
        );
        if status < 0 && status as u32 != OVERFLOW {
            return;
        }
        let mut at = 0;
        loop {
            // The next one, its index, four times, its length, that on the disk, its attributes, and the length of its name.
            let next: u32 = room.at(at);
            let times: [i64; 4] = room.at(at + 8);
            let its_name = room.at::<u32>(at + 60) as usize;
            let mut text = [b'?'; 64];
            let shown = (its_name / 2).min(64);
            for (nth, to) in text[..shown].iter_mut().enumerate() {
                let letter: u16 = room.at(at + name + 2 * nth);
                if (0x20..0x7f).contains(&letter) {
                    *to = letter as u8
                }
            }
            let is_a_step = its_name == 2 && text[0] == b'.' || &text[..shown] == b"..";
            let len: i64 = room.at(at + 40);
            let on_disk: i64 = room.at(at + 48);
            say!(
                "  the next is {next} further: `{}` of {its_name}, index {} attributes {:#x} length {} on the disk {} times {}",
                core::str::from_utf8(&text[..shown]).unwrap_or("?"),
                room.at::<u32>(at + 4),
                room.at::<u32>(at + 56),
                if is_a_step { 0 } else { len },
                if is_a_step { 0 } else { on_disk },
                times.iter().all(|time| *time != 0)
            );
            if class == WITH_NUMBERS.0 {
                say!(
                    "    extended {} it has a number {}",
                    room.at::<u32>(at + 64),
                    room.at::<u64>(at + 72) != 0
                )
            }
            if next == 0 {
                return;
            }
            at += next as usize
        }
    }
}
/// `STATUS_BUFFER_OVERFLOW`.
const OVERFLOW: u32 = 0x8000_0005;
unsafe fn folder() {
    let lists = function!("ntdll.dll", "NtQueryDirectoryFile", Lists);
    let one = |its| Folder { its, lists };
    let letters = |text: &[u8]| {
        let mut to = [0u16; 16];
        for (to, from) in to.iter_mut().zip(text) {
            *to = u16::from(*from)
        }
        to
    };
    let its = one(opens(FOLDER, FILE_LIST_DIRECTORY));
    its.next("all of it", PLAIN, 1024, (MANY, ANEW), None);
    its.next("and on", PLAIN, 1024, (MANY, ON), None);
    its.next("and on", PLAIN, 1024, (MANY, ON), None);
    its.next("anew, one of them", PLAIN, 1024, (ONE, ANEW), None);
    its.next("one more", PLAIN, 1024, (ONE, ON), None);
    its.next("room for one and a half", PLAIN, 120, (MANY, ON), None);
    its.next("all others", PLAIN, 1024, (MANY, ON), None);
    CloseHandle(its.its);

    let its = one(opens(FOLDER, FILE_LIST_DIRECTORY));
    its.next(
        "without a word about the beginning",
        PLAIN,
        1024,
        (ONE, ON),
        None,
    );
    its.next("no room for a name", PLAIN, 64, (MANY, ANEW), None);
    its.next(
        "no room for all but the name",
        PLAIN,
        63,
        (MANY, ANEW),
        None,
    );
    its.next("no room", PLAIN, 0, (MANY, ANEW), None);
    its.next("after that", PLAIN, 1024, (ONE, ON), None);
    its.next(
        "something that nobody has",
        (999, 64),
        1024,
        (MANY, ANEW),
        None,
    );
    CloseHandle(its.its);

    for (question, name) in [
        ("a name, as libuv asks for one", &b"Bee.txt"[..]),
        ("in other letters", b"bEE.TXT"),
        ("a name that nobody has", b"nobody.txt"),
        ("with a star", b"*.txt"),
        ("no name at all", b""),
    ] {
        let its = one(opens(FOLDER, FILE_LIST_DIRECTORY));
        let wide = letters(name);
        let mask = Some(&wide[..name.len()]);
        its.next(question, WITH_NUMBERS, 88, (ONE, ANEW), mask);
        its.next("  the next one", WITH_NUMBERS, 1024, (ONE, ON), None);
        CloseHandle(its.its);
    }
    let its = one(opens(w!("folder\\empty"), FILE_LIST_DIRECTORY));
    its.next(
        "a folder with nothing in it",
        PLAIN,
        1024,
        (MANY, ANEW),
        None,
    );
    its.next("and on", PLAIN, 1024, (MANY, ON), None);
    CloseHandle(its.its);
    let its = one(opens(HELLO, GENERIC_READ));
    its.next("a file", PLAIN, 1024, (MANY, ANEW), None);
    CloseHandle(its.its);
    let its = one(opens(FOLDER, FILE_READ_ATTRIBUTES));
    its.next(
        "a folder, only for its attributes",
        PLAIN,
        1024,
        (MANY, ANEW),
        None,
    );
    CloseHandle(its.its);
    let its = one(opens(w!("nul"), GENERIC_READ));
    its.next("nul", PLAIN, 1024, (MANY, ANEW), None);
    CloseHandle(its.its);
    let its = one(null_mut());
    its.next("no handle", PLAIN, 1024, (MANY, ANEW), None)
}

/// `DYNAMIC_TIME_ZONE_INFORMATION`.
#[repr(C)]
struct Zone {
    bias: i32,
    name: [u16; 32],
    ends: [u16; 8],
    normal: i32,
    summer: [u16; 32],
    begins: [u16; 8],
    in_summer: i32,
    key: [u16; 128],
    never: u8,
}
fn letters<const N: usize>(from: &[u16; N]) -> [u8; N] {
    let mut to = [0; N];
    for (to, from) in to.iter_mut().zip(from) {
        *to = if *from < 0x7f { *from as u8 } else { b'?' }
    }
    to
}
fn shown(text: &[u8]) -> &str {
    let len = text.iter().position(|one| *one == 0).unwrap_or(text.len());
    core::str::from_utf8(&text[..len]).unwrap_or("?")
}
unsafe fn zone() {
    type Asks = unsafe extern "system" fn(*mut Zone) -> u32;
    let its = function!("kernel32.dll", "GetDynamicTimeZoneInformation", Asks);
    let mut zone: Zone = zeroed();
    SetLastError(BEFORE);
    let kind = its(&mut zone);
    say!("the time zone: {kind} error {}", GetLastError());
    say!(
        "  {} minutes, `{}`, {} minutes more, ends {:?}",
        zone.bias,
        shown(&letters(&zone.name)),
        zone.normal,
        zone.ends
    );
    say!(
        "  in summer `{}`, {} minutes more, begins {:?}",
        shown(&letters(&zone.summer)),
        zone.in_summer,
        zone.begins
    );
    say!(
        "  its key `{}`, no summer at all {}",
        shown(&letters(&zone.key)),
        zone.never
    );

    type Where = unsafe extern "system" fn(u32) -> i32;
    type Says = unsafe extern "system" fn(i32, u32, *mut u16, i32, u16) -> i32;
    let place = function!("kernel32.dll", "GetUserGeoID", Where);
    let says = function!("kernel32.dll", "GetGeoInfoW", Says);
    // `GEOCLASS_NATION`, and `GEO_ISO2` with room for three letters: that's how ICU asks.
    const NATION: u32 = 16;
    const TWO_LETTERS: u32 = 4;
    SetLastError(BEFORE);
    let here = place(NATION);
    say!("the user's country: {here} error {}", GetLastError());
    SetLastError(BEFORE);
    let nowhere = place(99);
    say!(
        "  another kind of place: {nowhere} error {}",
        GetLastError()
    );
    for (question, id, room) in [
        ("  its two letters", here, 3),
        ("  with room for two", here, 2),
        ("  how much room they need", here, 0),
        ("  those of number 244", 244, 3),
        ("  those of a number that nobody has", 99_999, 3),
    ] {
        let mut to = [0x2du16; 8];
        SetLastError(BEFORE);
        let count = says(id, TWO_LETTERS, to.as_mut_ptr(), room, 0);
        let error = GetLastError();
        say!(
            "{question}: {count} error {error} `{}`",
            shown(&letters(&to))
        );
    }
}

/// `PROCESS_MEMORY_COUNTERS_EX`: its own length, how often a page wasn't there, and the bytes.
#[repr(C)]
struct Used {
    len: u32,
    faults: u32,
    bytes: [usize; 9],
}
unsafe fn memory() {
    type Asks = unsafe extern "system" fn(HANDLE, *mut Used, u32) -> i32;
    let its = function!("kernel32.dll", "K32GetProcessMemoryInfo", Asks);
    for (question, of, len) in [
        ("the program's memory", GetCurrentProcess(), 72),
        ("  with one more number", GetCurrentProcess(), 80),
        ("  one byte less", GetCurrentProcess(), 71),
        ("  no room", GetCurrentProcess(), 0),
        ("  much more room", GetCurrentProcess(), 1000),
        ("  of nobody", null_mut(), 72),
    ] {
        // More room than any of them says.
        #[repr(C)]
        struct Much(Used, [usize; 128]);
        let mut to: Much = zeroed();
        to.0.len = 0xaaaa;
        SetLastError(BEFORE);
        let done = its(of, &mut to.0, len);
        let error = GetLastError();
        let used = &to.0;
        say!("{question}: {done} error {error}, its length {}", used.len);
        if done == 0 {
            continue;
        }
        // The most that was there at once, what is there, four about the kernel's own, what the program has taken, the most of that, and the same as the last but one.
        let [most, now, _, paged, _, unpaged, taken, most_taken, own] = used.bytes;
        say!(
            "  pages weren't there {}, some is there {}, never less than now {}, taken {}, never less {}",
            used.faults != 0,
            now != 0,
            most >= now,
            taken != 0,
            most_taken >= taken
        );
        say!(
            "  the kernel's own {} {}, the last one is what is taken {}, or zero {}",
            paged != 0,
            unpaged != 0,
            own == taken,
            own == 0
        );
    }
    type Counts = unsafe extern "system" fn(HANDLE, *mut [u64; 6]) -> i32;
    let its = function!("kernel32.dll", "GetProcessIoCounters", Counts);
    let mut before = [0xaaaa; 6];
    SetLastError(BEFORE);
    let done = its(GetCurrentProcess(), &mut before);
    let error = GetLastError();
    let file = opens(HELLO, GENERIC_READ);
    let mut bytes = [0; 5];
    let mut count = 0;
    ReadFile(file, bytes.as_mut_ptr(), 5, &mut count, null_mut());
    CloseHandle(file);
    let mut after = [0xaaaa; 6];
    its(GetCurrentProcess(), &mut after);
    say!("what it has read and written: {done} error {error}");
    let [reads, writes, _, read, written, _] =
        core::array::from_fn(|nth| u64::wrapping_sub(after[nth], before[nth]));
    say!("  a read of 5 bytes later: {reads} more reads, {read} more bytes, {writes} more writes, {written} more bytes");
    SetLastError(BEFORE);
    let done = its(null_mut(), &mut after);
    say!("  of nobody: {done} error {}", GetLastError());
}

const HELLO: *const u16 = w!("hello.txt");
const FOLDER: *const u16 = w!("folder");
const INSIDE: [(*const u16, &[u8]); 3] = [
    (w!("folder\\a.txt"), b"one"),
    (w!("folder\\Bee.txt"), b""),
    (w!("folder\\some longer name.md"), b"0123456789"),
];
unsafe fn makes(name: *const u16, bytes: &[u8]) {
    let its = CreateFileW(name, GENERIC_WRITE, 0, null(), CREATE_NEW, 0, null_mut());
    let mut count = 0;
    WriteFile(
        its,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut count,
        null_mut(),
    );
    CloseHandle(its);
}
/// The first letter of the program's word, or 0.
unsafe fn word() -> u8 {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' '.into() && *line.add(at + 1) > b' '.into() {
            return *line.add(at + 1) as u8;
        }
        at += 1
    }
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let mut path = [0u16; 512];
        let len = GetTempPathW(400, path.as_mut_ptr()) as usize;
        for (to, from) in path[len..].iter_mut().zip(b"carrick_node_reads") {
            *to = u16::from(*from)
        }
        CreateDirectoryW(path.as_ptr(), null());
        if SetCurrentDirectoryW(path.as_ptr()) == 0 {
            ExitProcess(2)
        }
        makes(HELLO, b"twelve bytes");
        CreateDirectoryW(FOLDER, null());
        CreateDirectoryW(w!("folder\\empty"), null());
        for (name, bytes) in INSIDE {
            makes(name, bytes)
        }
        match word() {
            b'f' => folder(),
            b'p' => pipes(),
            b'z' => zone(),
            b'm' => memory(),
            _ => handles(),
        }
        for (name, _) in INSIDE {
            DeleteFileW(name);
        }
        RemoveDirectoryW(w!("folder\\empty"));
        RemoveDirectoryW(FOLDER);
        DeleteFileW(HELLO);
        SetCurrentDirectoryW(w!("C:\\"));
        RemoveDirectoryW(path.as_ptr());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

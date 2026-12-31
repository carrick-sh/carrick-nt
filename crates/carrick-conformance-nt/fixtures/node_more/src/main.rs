//! Clean-room x86_64 Windows console fixture asking the next small things that Node's own tests need: random bytes (`SystemFunction036`), how urgent a
//! thread is (`GetThreadPriority`, `SetThreadPriority`), short names of files (`GetShortPathNameW`), how large a volume is
//! (`NtQueryVolumeInformationFile`), a store of certificates that isn't there (`CertOpenStore`), names of addresses that nobody knows (`SymFromAddr`),
//! which libraries a program has (`K32EnumProcessModules`), and two edges of `node_registry`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1, and what becomes of the answer:
//! - `SystemFunction036`, on Microsoft's page `RtlGenRandom`: c-ares (`deps/cares/src/lib/util/ares_rand.c`) doesn't look at the answer. libuv
//!   (`deps/uv/src/win/util.c`) asks it only if `ProcessPrng` says no, and never for 0 bytes.
//! - `GetThreadPriority`, `SetThreadPriority`: V8 (`deps/v8/src/base/platform/time.cc`) and perfetto (`deps/perfetto/sdk/perfetto.cc`) make their own thread
//!   more urgent for a moment and go back. libuv's `uv_thread_getpriority` and `uv_thread_setpriority` take any thread and five values.
//! - `GetShortPathNameW`: libuv's `uv_fs_event_start` (`deps/uv/src/win/fs-event.c`) asks for the length and then for the name of a file, and goes on
//!   without one. `deps/uv/src/win/process.c` has a folder's name shortened in its own place.
//! - `NtQueryVolumeInformationFile` with `FileFsFullSizeInformation`: libuv's `uv_fs_statfs` (`deps/uv/src/win/fs.c`). It doesn't call `GetDiskFreeSpaceW`.
//! - `CertOpenStore`, `CertEnumCertificatesInStore`, `CertCloseStore`: `src/crypto/crypto_context.cc`, for `--use-system-ca`. A store that isn't there is
//!   passed over. The closing must say yes.
//! - `SymInitialize` and the others of `dbghelp.dll`: `src/debug_utils.cc`, for reports. If they say no, the names in a report are empty.
//! - `K32EnumProcessModules`: `src/debug_utils.cc`, for the list of libraries in a report. If it says no, the list is empty.
//!
//! **What it never prints:** a random byte, a path of the machine, a number of its volume, how many libraries there are, and anything about a certificate. Of
//! a volume it says only how the numbers fit each other. Of a path it says only what comes behind its own folder, which it makes below the one for temporary
//! files and takes away again. **It looks at no certificate.** It opens stores only if they are there already, and only to read. All but `ROOT` have a name
//! that nobody gives one, and it doesn't look into `ROOT`. It doesn't call `CertOpenSystemStoreW`, which would make a store that isn't there. It gives
//! `dbghelp.dll` no folder and loads no names, so nothing is looked up anywhere.
//!
//! The libraries `crypt32.dll` and `dbghelp.dll` are loaded by name, so that it says so if one isn't there.
//!
//! With a letter behind its name (`node_more t`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute, zeroed};
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use windows_sys::core::{s, w, PCSTR, PCWSTR, PSTR};
use windows_sys::Wdk::Storage::FileSystem::{
    FileFsDeviceInformation, FileFsFullSizeInformation, NtQueryVolumeInformationFile,
};
use windows_sys::Wdk::System::SystemServices::FILE_FS_FULL_SIZE_INFORMATION;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, BOOL, FARPROC, GENERIC_WRITE, HANDLE,
    HMODULE,
};
use windows_sys::Win32::Security::Authentication::Identity::RtlGenRandom;
use windows_sys::Win32::Security::Cryptography::{
    CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_READONLY_FLAG,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetShortPathNameW, GetTempPathW, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{IMAGEHLP_LINE64, SYMBOL_INFO};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcessModules;
use windows_sys::Win32::System::Registry::{
    RegOpenKeyExA, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, GetCurrentProcess, GetCurrentProcessId,
    GetCurrentThread, GetPriorityClass, GetThreadPriority, OpenProcess, SetEvent, SetPriorityClass,
    SetThreadPriority, WaitForSingleObject, BELOW_NORMAL_PRIORITY_CLASS, INFINITE,
    PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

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
/// What a call says, and the last error after it.
macro_rules! after {
    ($call:expr) => {{
        SetLastError(BEFORE);
        let its = $call;
        (its, GetLastError())
    }};
}
/// Nobody has given this program a handle with this number.
const NOBODYS: usize = 0x7ff4;

/// 1 MiB, and a few bytes behind it that nobody asks for.
const LARGE: usize = 0x10_0000;
static mut BYTES: [u8; LARGE + 16] = [0; LARGE + 16];

/// It says whether bytes have come and never which. That 16 random bytes are all zero happens once in 2 to the power of 128 times.
#[inline(never)]
unsafe fn random() {
    let bytes = addr_of_mut!(BYTES).cast::<u8>();
    let same = |from: usize, len: usize| (from..from + len).all(|nth| *bytes.add(nth) == 0);
    let (answer, error) = after!(RtlGenRandom(bytes.cast(), 0));
    say!(
        "0 random bytes: {answer} error {error}, the place is as before {}",
        same(0, 16)
    );
    let (answer, error) = after!(RtlGenRandom(null_mut(), 0));
    say!("0 random bytes without a place: {answer} error {error}");
    let (answer, error) = after!(RtlGenRandom(bytes.cast(), 16));
    say!(
        "16 random bytes: {answer} error {error}, all are zero {}, behind them it is as before {}",
        same(0, 16),
        same(16, 16)
    );
    let mut first = [0u8; 16];
    for (nth, to) in first.iter_mut().enumerate() {
        *to = *bytes.add(nth)
    }
    let (answer, error) = after!(RtlGenRandom(bytes.cast(), 16));
    let equal = (0..16).all(|nth| *bytes.add(nth) == first[nth]);
    say!("16 more: {answer} error {error}, they are the same {equal}");
    let (answer, error) = after!(RtlGenRandom(bytes.cast(), LARGE as u32));
    say!(
        "1 MiB: {answer} error {error}, the last 16 are all zero {}, behind them it is as before {}",
        same(LARGE - 16, 16),
        same(LARGE, 16)
    );
}

#[inline(never)]
unsafe fn urgent(question: &str, thread: HANDLE) {
    let (its, error) = after!(GetThreadPriority(thread));
    say!("{question}: {its} error {error}")
}
#[inline(never)]
unsafe fn urges(question: &str, thread: HANDLE, to: i32) {
    let (answer, error) = after!(SetThreadPriority(thread, to));
    let (its, its_error) = after!(GetThreadPriority(thread));
    say!("{question} {to}: {answer} error {error}, then it is {its} error {its_error}")
}
unsafe extern "system" fn waits(until: *mut c_void) -> u32 {
    WaitForSingleObject(until, INFINITE);
    0
}
/// No value here makes a thread more urgent than all others for longer than it takes to ask, and it goes back to 0 at the end.
#[inline(never)]
unsafe fn threads() {
    let own = GetCurrentThread();
    // Those that somebody may give a thread come first, in V8's and libuv's order, and then the two at the ends.
    for to in [2, 1, 0, -1, -2, 15, -15, 0] {
        urges("its own thread gets", own, to)
    }
    urges("its own thread gets", own, 1);
    for to in [3, -3, 7, -7, 14, 16, -16, 100, 0x7fff_ffff, i32::MIN] {
        urges("  a value that isn't one,", own, to)
    }
    // To work in the background, the documented way, and what a second call says.
    for (what, to) in [
        ("  the background begins,", 0x1_0000),
        ("  and once more,", 0x1_0000),
        ("  the background ends,", 0x2_0000),
        ("  and once more,", 0x2_0000),
    ] {
        urges(what, own, to)
    }
    let process = GetCurrentProcess();
    let began = GetPriorityClass(process);
    SetPriorityClass(process, BELOW_NORMAL_PRIORITY_CLASS);
    urgent("  while its program is less urgent", own);
    say!(
        "  the program is as at first: {}",
        SetPriorityClass(process, began) != 0 && GetPriorityClass(process) == began
    );
    let goes = CreateEventW(null(), 1, 0, null());
    urges("its own thread gets", own, 2);
    let other = CreateThread(null(), 0, Some(waits), goes, 0, null_mut());
    urgent("a thread that a more urgent one has started", other);
    urges("its own thread gets", own, 0);
    urges("the other gets", other, -1);
    urgent("  its own thread", own);
    urges("  a value that isn't one,", other, 3);
    // Handles of the same thread that may do less.
    for rights in [0x40, 0x800, 0x20, 0x400, 0x10_0000] {
        let mut its: HANDLE = null_mut();
        let made = DuplicateHandle(process, other, process, &mut its, rights, 0, 0);
        let (said, error) = after!(GetThreadPriority(its));
        let (answer, set_error) = after!(SetThreadPriority(its, 1));
        say!("the other by a handle with right {rights:#x}, made {made}: {said} error {error}, it gets 1: {answer} error {set_error}");
        SetThreadPriority(other, -1);
        CloseHandle(its);
    }
    SetEvent(goes);
    WaitForSingleObject(other, INFINITE);
    urgent("the other after its end", other);
    urges("  it gets", other, 1);
    urges("  a value that isn't one,", other, 3);
    CloseHandle(other);
    CloseHandle(goes);
    for (question, handle) in [
        ("no handle", null_mut()),
        ("a handle that nobody has", NOBODYS as HANDLE),
        ("the program itself in place of a thread", process),
    ] {
        urgent(question, handle);
        urges("  it gets", handle, 1);
        urges("  a value that isn't one,", handle, 3)
    }
    urgent("its own thread at the end", own)
}

/// It has no more than eight letters, so that no volume makes a shorter name of it.
const FOLDER: &[u8] = b"nodemore";
const SHORT: PCWSTR = w!("short.txt");
const LONG: PCWSTR = w!("A longer name.text");
const LONG_FOLDER: PCWSTR = w!("One longer folder");
const IN_IT: PCWSTR = w!("One longer folder\\A longer name.text");

struct Path([u16; 400], usize);
impl Path {
    const NONE: Path = Path([0; 400], 0);
    fn add(mut self, more: &[u8]) -> Path {
        for byte in more {
            self.0[self.1] = u16::from(*byte);
            self.1 += 1
        }
        self
    }
    fn at(&self) -> PCWSTR {
        self.0.as_ptr()
    }
    unsafe fn folder(before: &[u8]) -> Path {
        let mut its = Path::NONE.add(before);
        its.1 += GetTempPathW(261, its.0.as_mut_ptr().add(its.1)) as usize;
        its.add(FOLDER)
    }
}
/// A path with a drive is the machine's. Of that it says only what comes behind this program's folder.
struct Behind<'a>(&'a [u16]);
impl core::fmt::Display for Behind<'_> {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let rest = if self.0.contains(&u16::from(b':')) {
            let is = |its: &[u16]| its.iter().copied().eq(FOLDER.iter().map(|b| u16::from(*b)));
            match self.0.windows(FOLDER.len()).position(is) {
                Some(at) => {
                    to.write_str("its folder and ")?;
                    &self.0[at + FOLDER.len()..]
                }
                None => return to.write_str("another folder"),
            }
        } else {
            self.0
        };
        to.write_char('[')?;
        for unit in rest {
            to.write_char(match unit {
                0x20..=0x7e => *unit as u8 as char,
                _ => '.',
            })?
        }
        to.write_char(']')
    }
}
/// First the length, as libuv asks it, and then the name.
#[inline(never)]
unsafe fn shorter(question: &str, name: PCWSTR) {
    let mut to = [0x2au16; 400];
    let (needs, needs_error) = after!(GetShortPathNameW(name, null_mut(), 0));
    let (len, error) = after!(GetShortPathNameW(name, to.as_mut_ptr(), 400));
    if len == 0 {
        return say!(
            "{question}: 0 error {error}, for the length {needs} error {needs_error}, the place is as before {}",
            to[0] == 0x2a
        );
    }
    let len = (len as usize).min(399);
    let four = [92u16, 92, 63, 92];
    say!(
        "{question}: {} error {error}, a zero behind it {}, for the length one more {} error {needs_error}, {} in front {}",
        Behind(&to[..len]),
        to[len] == 0,
        needs as usize == len + 1,
        r"\\?\",
        to.starts_with(&four)
    )
}
#[inline(never)]
unsafe fn room(question: &str, room: u32) {
    let mut to = [0x2au16; 40];
    let (len, error) = after!(GetShortPathNameW(SHORT, to.as_mut_ptr(), room));
    say!(
        "  {question}: {len} error {error}, the place is as before {}, behind the room it is as before {}",
        to[0] == 0x2a,
        to[room as usize] == 0x2a
    )
}
unsafe fn makes(file: PCWSTR) {
    CloseHandle(CreateFileW(
        file,
        GENERIC_WRITE,
        0,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    ));
}
/// It makes its folder and goes there.
#[inline(never)]
unsafe fn goes_there() {
    let folder = Path::folder(b"");
    CreateDirectoryW(folder.at(), null());
    if SetCurrentDirectoryW(folder.at()) == 0 {
        ExitProcess(2)
    }
    makes(SHORT)
}
#[inline(never)]
unsafe fn goes_away() {
    DeleteFileW(SHORT);
    SetCurrentDirectoryW(w!("C:\\"));
    let gone = RemoveDirectoryW(Path::folder(b"").at());
    say!("its folder is gone again: {}", gone != 0)
}
#[inline(never)]
unsafe fn whole(question: &str, before: &[u8], behind: &[u8]) {
    shorter(question, Path::folder(before).add(behind).at())
}
/// Whether long names get short ones depends on the volume, and the first line about one says so.
#[inline(never)]
unsafe fn names() {
    goes_there();
    CreateDirectoryW(LONG_FOLDER, null());
    makes(LONG);
    makes(IN_IT);
    shorter("a file with a short name", SHORT);
    shorter("  in large letters", w!("SHORT.TXT"));
    room("no room, but a place", 0);
    room("room for 1", 1);
    room("room for all but the zero", 9);
    room("room for all", 10);
    shorter("a file with a longer name", LONG);
    shorter("  in large letters", w!("A LONGER NAME.TEXT"));
    shorter("a folder with a longer name", LONG_FOLDER);
    shorter("  with a backslash behind it", w!("One longer folder\\"));
    shorter("  a file in it", IN_IT);
    shorter(
        "  with the other slash",
        w!("One longer folder/A longer name.text"),
    );
    shorter("the folder where it is", w!("."));
    shorter("a file that isn't there", w!("missing.txt"));
    shorter(
        "a file with a longer name that isn't there",
        w!("A missing longer name.text"),
    );
    shorter(
        "a file in a folder that isn't there",
        w!("missing\\short.txt"),
    );
    shorter("a file below a file", w!("short.txt\\short.txt"));
    shorter("a name that no file can have", w!("a|b.txt"));
    shorter("an empty name", w!(""));
    whole("its whole folder", b"", b"");
    whole("the whole name of a short one", b"", b"\\short.txt");
    whole(
        "the whole name of a longer one",
        b"",
        b"\\A longer name.text",
    );
    whole("the same, longest kind of path", br"\\?\", b"\\short.txt");
    whole("  a longer one", br"\\?\", b"\\A longer name.text");
    whole("  one that isn't there", br"\\?\", b"\\missing.txt");
    // libuv gives a folder's name and its place as one.
    let mut its = Path::folder(b"").add(b"\\One longer folder");
    let one = its.0.as_mut_ptr();
    let (len, error) = after!(GetShortPathNameW(one, one, 400));
    say!(
        "a folder's name in its own place: {} error {error}",
        Behind(&its.0[..(len as usize).min(400)])
    );
    DeleteFileW(IN_IT);
    DeleteFileW(LONG);
    RemoveDirectoryW(LONG_FOLDER);
    goes_away()
}

unsafe fn opens(name: PCWSTR) -> HANDLE {
    CreateFileW(
        name,
        FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        null(),
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
        null_mut(),
    )
}
const FULL: usize = size_of::<FILE_FS_FULL_SIZE_INFORMATION>();
/// No number of the volume is said, only how they fit each other.
#[inline(never)]
unsafe fn size(question: &str, file: HANDLE, room: usize) {
    #[repr(C, align(8))]
    struct Place([u8; 48]);
    let mut place = Place([0x2a; 48]);
    let mut done: IO_STATUS_BLOCK = zeroed();
    done.Anonymous.Status = 0x2a2a;
    done.Information = 0x2a2a;
    let status = NtQueryVolumeInformationFile(
        file,
        &mut done,
        place.0.as_mut_ptr().cast(),
        room as u32,
        FileFsFullSizeInformation,
    );
    let untouched = |from: usize| place.0[from..].iter().all(|byte| *byte == 0x2a);
    say!(
        "{question}: {status:#x}, in the block {:#x} and {:#x}, the place is as before {}, behind {FULL} bytes {}",
        done.Anonymous.Status,
        done.Information,
        untouched(0),
        untouched(FULL)
    );
    if status != 0 {
        return;
    }
    let its = &*place.0.as_ptr().cast::<FILE_FS_FULL_SIZE_INFORMATION>();
    let (all, free, mine) = (
        its.TotalAllocationUnits,
        its.ActualAvailableAllocationUnits,
        its.CallerAvailableAllocationUnits,
    );
    say!(
        "  it has units {}, free ones are at most all {}, those for the caller at most the free ones {}, none is below zero {}",
        all > 0,
        free <= all,
        mine <= free,
        free >= 0 && mine >= 0
    );
    let (sectors, bytes) = (its.SectorsPerAllocationUnit, its.BytesPerSector);
    say!(
        "  sectors in a unit are a power of two {}, bytes in a sector are one {} and at least 512 {}",
        sectors.is_power_of_two(),
        bytes.is_power_of_two(),
        bytes >= 512
    )
}
#[inline(never)]
unsafe fn volume() {
    goes_there();
    let file = opens(SHORT);
    // The known one: a file lies on a disk, which is number 7.
    let mut kind = [0u32; 2];
    let mut done: IO_STATUS_BLOCK = zeroed();
    let status = NtQueryVolumeInformationFile(
        file,
        &mut done,
        kind.as_mut_ptr().cast(),
        8,
        FileFsDeviceInformation,
    );
    say!(
        "what the file lies on: {status:#x}, {} bytes, a disk {}",
        done.Information,
        kind[0] == 7
    );
    size("how large the volume of a file is", file, FULL);
    size("  with more room", file, FULL + 8);
    size("  with a byte too few", file, FULL - 1);
    size("  without room", file, 0);
    CloseHandle(file);
    let folder = opens(w!("."));
    size("the volume of a folder", folder, FULL);
    CloseHandle(folder);
    let nul = opens(w!("nul"));
    size("the volume of nul", nul, FULL);
    CloseHandle(nul);
    size("no handle", null_mut(), FULL);
    size("a handle that nobody has", NOBODYS as HANDLE, FULL);
    size("  with a byte too few", NOBODYS as HANDLE, FULL - 1);
    let event = CreateEventW(null(), 1, 0, null());
    size("an event in place of a file", event, FULL);
    CloseHandle(event);
    goes_away()
}

/// A function of a library that was loaded by name. If it isn't there, that is all that is said about the part.
unsafe fn find(library: HMODULE, name: PCSTR) -> FARPROC {
    let its = GetProcAddress(library, name);
    if its.is_none() {
        say!("  one of its functions isn't there")
    }
    its
}
macro_rules! found {
    ($library:expr, $name:literal, $kind:ty) => {
        match find($library, s!($name)) {
            Some(its) => transmute::<unsafe extern "system" fn() -> isize, $kind>(its),
            None => return,
        }
    };
}
type Store = *mut c_void;
#[inline(never)]
unsafe fn stores() {
    let library = LoadLibraryW(w!("crypt32.dll"));
    say!("crypt32.dll is there: {}", !library.is_null());
    if library.is_null() {
        return;
    }
    let open = found!(
        library,
        "CertOpenStore",
        unsafe extern "system" fn(usize, u32, usize, u32, PCWSTR) -> Store
    );
    let next = found!(
        library,
        "CertEnumCertificatesInStore",
        unsafe extern "system" fn(Store, *const c_void) -> *const c_void
    );
    let close = found!(
        library,
        "CertCloseStore",
        unsafe extern "system" fn(Store, u32) -> BOOL
    );
    // 2 is a store in memory, which begins without anything in it.
    let (its, error) = after!(open(2, 0, 0, 0, null()));
    say!(
        "a new store in memory: it is there {}, error {error}",
        !its.is_null()
    );
    if !its.is_null() {
        for question in ["  its first certificate", "  and once more"] {
            let (first, error) = after!(next(its, null()));
            say!("{question}: none {}, error {error:#x}", first.is_null())
        }
        let (answer, error) = after!(close(its, 0));
        say!("  closed: {answer} error {error}")
    }
    // 10 is a store of the system. Node asks these five places.
    let there = CERT_STORE_OPEN_EXISTING_FLAG | CERT_STORE_READONLY_FLAG;
    for (question, place) in [
        ("of the machine", 2),
        ("of the machine's group policy", 8),
        ("of the machine's enterprise", 9),
        ("of the user", 1),
        ("of the user's group policy", 7),
    ] {
        let place = place << 16;
        let (its, error) = after!(open(10, 0, 0, place | there, w!("NobodyHasThisStore")));
        say!(
            "a store that nobody has, {question}: none {}, error {error:#x}",
            its.is_null()
        );
        if !its.is_null() {
            close(its, 0);
        }
    }
    let (its, error) = after!(open(10, 0, 0, 2 << 16 | there, w!("ROOT")));
    say!(
        "the store ROOT of the machine: it is there {}, error {error:#x}",
        !its.is_null()
    );
    if !its.is_null() {
        let (answer, error) = after!(close(its, 0));
        say!("  closed, and nobody has looked into it: {answer} error {error}")
    }
    let (answer, error) = after!(close(null_mut(), 0));
    say!("no store closed: {answer} error {error}")
}

/// A record for a name, with room for 255 letters behind it.
#[repr(C)]
struct Symbol(SYMBOL_INFO, [u8; 256]);
type FromAddress = unsafe extern "system" fn(HANDLE, u64, *mut u64, *mut SYMBOL_INFO) -> BOOL;
type LineOf = unsafe extern "system" fn(HANDLE, u64, *mut u32, *mut IMAGEHLP_LINE64) -> BOOL;
/// An address in this program, which has a name nowhere.
#[inline(never)]
unsafe fn symbol(question: &str, of: HANDLE, name: FromAddress, line: LineOf) {
    let address = mainCRTStartup as extern "C" fn() -> ! as usize as u64;
    let mut its: Symbol = zeroed();
    its.0.SizeOfStruct = size_of::<SYMBOL_INFO>() as u32;
    its.0.MaxNameLen = 255;
    let mut away = 0;
    let (answer, error) = after!(name(of, address, &mut away, &mut its.0));
    say!(
        "{question}, a name: {answer} error {error}, the name is empty {}",
        its.0.Name[0] == 0
    );
    let mut its: IMAGEHLP_LINE64 = zeroed();
    its.SizeOfStruct = size_of::<IMAGEHLP_LINE64>() as u32;
    let mut away = 0;
    let (answer, error) = after!(line(of, address, &mut away, &mut its));
    say!(
        "{question}, a line: {answer} error {error}, number {}, a file {}",
        its.LineNumber,
        !its.FileName.is_null()
    )
}
#[inline(never)]
unsafe fn symbols() {
    let library = LoadLibraryW(w!("dbghelp.dll"));
    say!("dbghelp.dll is there: {}", !library.is_null());
    if library.is_null() {
        return;
    }
    let begin = found!(
        library,
        "SymInitialize",
        unsafe extern "system" fn(HANDLE, PCSTR, BOOL) -> BOOL
    );
    let end = found!(
        library,
        "SymCleanup",
        unsafe extern "system" fn(HANDLE) -> BOOL
    );
    let name = found!(library, "SymFromAddr", FromAddress);
    let line = found!(library, "SymGetLineFromAddr64", LineOf);
    let options = found!(library, "SymGetOptions", unsafe extern "system" fn() -> u32);
    let sets = found!(
        library,
        "SymSetOptions",
        unsafe extern "system" fn(u32) -> u32
    );
    let plain = found!(
        library,
        "UnDecorateSymbolName",
        unsafe extern "system" fn(PCSTR, PSTR, u32, u32) -> u32
    );
    let own = GetCurrentProcess();
    let (at_first, error) = after!(options());
    say!("its options at first: {at_first:#x} error {error}");
    // 2 shows names as they were written, 4 waits with loading, 16 loads lines.
    let (answer, error) = after!(sets(0x16));
    say!(
        "  other options: {answer:#x} error {error}, then {:#x}",
        options()
    );
    sets(at_first);
    symbol("before the beginning", own, name, line);
    let (answer, error) = after!(end(own));
    say!("an end before the beginning: {answer} error {error}");
    let (answer, error) = after!(begin(own, null(), 0));
    say!("a beginning without any library: {answer} error {error}");
    let (answer, error) = after!(begin(own, null(), 0));
    say!("  and once more: {answer} error {error}");
    symbol("  an address that nobody knows", own, name, line);
    let (answer, error) = after!(end(own));
    say!("  its end: {answer} error {error}");
    let (answer, error) = after!(end(own));
    say!("  and once more: {answer} error {error}");
    symbol("  after the end", own, name, line);
    let (answer, error) = after!(begin(null_mut(), null(), 0));
    say!("a beginning without a handle: {answer} error {error}");
    if answer != 0 {
        end(null_mut());
    }
    for (question, its, room) in [
        ("a plain name", s!("main"), 32),
        ("a name as a compiler writes it", s!("?f@@YAXXZ"), 32),
        ("  with room for 4", s!("?f@@YAXXZ"), 4),
        ("  without room", s!("?f@@YAXXZ"), 0),
        ("an empty name", s!(""), 32),
    ] {
        let mut to = [0x2au8; 40];
        let (len, error) = after!(plain(its, to.as_mut_ptr(), room, 0));
        let text = to.split(|byte| *byte == 0).next().unwrap_or(&[]);
        let text = core::str::from_utf8(text).unwrap_or("no text");
        say!("{question}: {len} error {error}, [{text}]")
    }
}

/// It doesn't say how many libraries there are, for that is Windows' own affair.
#[inline(never)]
unsafe fn modules() {
    const MOST: usize = 128;
    let own = OpenProcess(
        PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
        0,
        GetCurrentProcessId(),
    );
    let mut needs = 5u32;
    let (answer, error) = after!(K32EnumProcessModules(own, null_mut(), 0, &mut needs));
    say!(
        "how much room the list of libraries needs: {answer} error {error}, more than nothing {}, a multiple of 8 {}",
        needs > 0,
        needs % 8 == 0
    );
    let mut list = [null_mut::<c_void>(); MOST];
    let mut then = 5u32;
    let (answer, error) = after!(K32EnumProcessModules(
        own,
        list.as_mut_ptr(),
        size_of::<[HMODULE; MOST]>() as u32,
        &mut then
    ));
    let len = (then as usize / 8).min(MOST);
    say!(
        "the list: {answer} error {error}, it needs as much as before {}, none in it is null {}, behind it the place is as before {}",
        then == needs,
        list[..len].iter().all(|its| !its.is_null()),
        list[len..].iter().all(|its| its.is_null())
    );
    let program = GetModuleHandleW(null());
    say!(
        "  the program is the first {}, ntdll.dll is the second {}, kernel32.dll the third {}, a library is there twice {}",
        list[0] == program,
        list[1] == GetModuleHandleW(w!("ntdll.dll")),
        list[2] == GetModuleHandleW(w!("kernel32.dll")),
        (0..len).any(|nth| list[..nth].contains(&list[nth]))
    );
    for (question, room) in [
        ("room for one", 8),
        ("a byte less than for one", 7),
        ("a byte less than for two", 15),
    ] {
        let mut list = [null_mut::<c_void>(); 4];
        let mut then = 5u32;
        let (answer, error) = after!(K32EnumProcessModules(
            own,
            list.as_mut_ptr(),
            room,
            &mut then
        ));
        say!(
            "  {question}: {answer} error {error}, it needs as much as before {}, the first is the program {}, the second is null {}",
            then == needs,
            list[0] == program,
            list[1].is_null()
        )
    }
    CloseHandle(own);
    for (question, rights) in [
        ("only to ask about it", 0x400),
        ("only to ask a little", 0x1000),
        ("only to read its memory", 0x10),
        ("a little and its memory", 0x1010),
    ] {
        let its = OpenProcess(rights, 0, GetCurrentProcessId());
        listed(question, its, needs);
        CloseHandle(its);
    }
    listed("the handle that means oneself", GetCurrentProcess(), needs);
    listed("no handle", null_mut(), needs);
    listed("a handle that nobody has", NOBODYS as HANDLE, needs);
    listed("a thread in place of a program", GetCurrentThread(), needs)
}
#[inline(never)]
unsafe fn listed(question: &str, of: HANDLE, needs: u32) {
    let mut first = null_mut();
    let mut then = 5u32;
    let (answer, error) = after!(K32EnumProcessModules(of, &mut first, 8, &mut then));
    say!(
        "  {question}: {answer} error {error}, it needs as much {}, that place is as before {}, the first is the program {}",
        then == needs,
        then == 5,
        first == GetModuleHandleW(null())
    )
}

const LETTERS: usize = 301;
/// `node_registry` has asked for 256 letters and for 300. This says where the answer changes between them.
#[inline(never)]
unsafe fn long_keys() {
    let mut short = [b'n'; LETTERS + 1];
    let mut wide = [u16::from(b'n'); LETTERS + 1];
    let mut said = [BEFORE; 2];
    for len in 254..=LETTERS {
        short[len] = 0;
        wide[len] = 0;
        let mut its: HKEY = null_mut();
        let now = [
            RegOpenKeyExA(HKEY_LOCAL_MACHINE, short.as_ptr(), 0, KEY_READ, &mut its),
            RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide.as_ptr(), 0, KEY_READ, &mut its),
        ];
        if now != said {
            say!(
                "a key's name of {len} letters and more: A {}, W {}",
                now[0],
                now[1]
            );
            said = now
        }
        short[len] = b'n';
        wide[len] = u16::from(b'n')
    }
    say!("  that was the last change up to {LETTERS} letters")
}
/// Which right of a handle is enough to ask how urgent a program is. It never says how urgent that is.
#[inline(never)]
unsafe fn rights() {
    let class = GetPriorityClass(GetCurrentProcess());
    for right in [
        0x1000, 0x400, 0x200, 0x2000, 0x1, 0x2, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x800,
        0x2_0000, 0x10_0000,
    ] {
        let (its, open_error) = after!(OpenProcess(right, 0, GetCurrentProcessId()));
        let (answer, error) = after!(GetPriorityClass(its));
        say!(
            "itself with right {right:#x}: opened {} error {open_error}, its class {} error {error}, null {}",
            !its.is_null(),
            answer == class,
            answer == 0
        );
        CloseHandle(its);
    }
}

/// Places that aren't there. They come last, because nobody has promised that a call survives them.
#[inline(never)]
unsafe fn nulls() {
    let mut to = [0x2au16; 8];
    let (len, error) = after!(GetShortPathNameW(null(), to.as_mut_ptr(), 8));
    say!(
        "a short name of nothing: {len} error {error}, the place is as before {}",
        to[0] == 0x2a
    );
    let (len, error) = after!(GetShortPathNameW(null(), null_mut(), 0));
    say!("  its length: {len} error {error}")
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b'k', long_keys as unsafe fn()),
            (b'p', rights),
            (b'v', volume),
            (b't', threads),
            (b'r', random),
            (b's', names),
            (b'c', stores),
            (b'd', symbols),
            (b'm', modules),
            (b'0', nulls),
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

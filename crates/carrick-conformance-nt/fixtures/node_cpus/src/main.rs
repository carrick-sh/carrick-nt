//! Clean-room x86_64 Windows console fixture asking about processors and where libraries lie: how long each processor has worked
//! (`NtQuerySystemInformation` with `SystemProcessorPerformanceInformation`), what the registry says of one (`RegOpenKeyExW`, `RegQueryValueExW`,
//! `RegCloseKey`), and the paths of Windows' own libraries (`GetModuleFileNameW`).
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it, in Node v26.15.1, and what becomes of the answer:
//! - The first two: libuv's `uv_cpu_info` (`deps/uv/src/win/util.c`), for `os.cpus()` and for Node's reports. If any call says no, there is no list at all.
//!   It opens a key for each processor, only to ask for values, and reads `~MHz` with room for 4 bytes and `ProcessorNameString` with room for 512.
//! - The last one: Node's reports name each library that the program has (`src/debug_utils.cc`).
//!
//! **What it never prints:** how many processors there are, what they are called, how fast they are, how long they have worked, or how long any of these
//! texts is. It says only whether they are as asked for. It opens keys only to read, and changes nothing.
//!
//! With a letter behind its name (`node_cpus r`) it asks only the questions of one part. The recording is of all of them.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right. The cases whose answer is known: the number of
//! processors from `GetSystemInfo`, the key `SOFTWARE`, which is there, and the path of the program itself.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::{w, PCWSTR};
use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows_sys::Win32::Foundation::{GetLastError, SetLastError, HMODULE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleW, LoadLibraryW,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::Threading::ExitProcess;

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
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 320], len: 0 };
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
const UNTOUCHED: u8 = 0x2a;

/// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`, "an array of structures, one for each processor installed in the system", as Microsoft's page has it, with the
/// two parts that are reserved there as numbers.
#[repr(C)]
#[derive(Clone, Copy)]
struct Worked {
    idle: i64,
    kernel: i64,
    user: i64,
    others: [i64; 2],
    count: u32,
}
const ONE: u32 = size_of::<Worked>() as u32;
const MOST: usize = 256;

unsafe fn processors() -> u32 {
    let mut its: SYSTEM_INFO = zeroed();
    GetSystemInfo(&mut its);
    its.dwNumberOfProcessors
}
/// One question with room for so many bytes. It never says what the times are.
#[inline(never)]
unsafe fn worked(question: &str, all: &mut [Worked; MOST], room: u32, all_of_them: u32) {
    all.as_mut_ptr()
        .cast::<u8>()
        .write_bytes(UNTOUCHED, size_of::<Worked>() * MOST);
    let mut needs = BEFORE;
    let status = NtQuerySystemInformation(
        SystemProcessorPerformanceInformation,
        all.as_mut_ptr().cast(),
        room,
        &mut needs,
    );
    let bytes = all.as_ptr().cast::<u8>();
    let end = (0..size_of::<Worked>() * MOST)
        .rev()
        .find(|at| bytes.add(*at).read() != UNTOUCHED)
        .map_or(0, |at| at + 1);
    let is_whole = |bytes: usize| bytes == all_of_them as usize;
    say!(
        "{question}: {status:#x}, the length is as before {}, is for all processors {}, is 0 {}; written nothing {}, for all processors {}, for one {}",
        needs == BEFORE,
        is_whole(needs as usize),
        needs == 0,
        end == 0,
        // The last four bytes of each are for nobody, and may stay as they are.
        is_whole(end.next_multiple_of(8)),
        end.next_multiple_of(8) == ONE as usize
    )
}
unsafe fn times() {
    static mut ALL: [Worked; MOST] = [Worked {
        idle: 0,
        kernel: 0,
        user: 0,
        others: [0; 2],
        count: 0,
    }; MOST];
    let all = &mut *(&raw mut ALL);
    let count = processors();
    let len = ONE * count;
    say!(
        "the record is {ONE} bytes, and there is a processor {}, more than one {}",
        count > 0,
        count > 1
    );
    worked("room for all processors", all, len, len);
    let is = |good: fn(&Worked) -> bool| all[..count as usize].iter().all(good);
    say!(
        "  each has worked in the kernel {}, no longer idle than in the kernel {}, no time is below 0 {}, the two others are no longer than the kernel's {}",
        is(|its| its.kernel > 0),
        is(|its| its.idle <= its.kernel),
        is(|its| its.idle >= 0 && its.user >= 0 && its.others.iter().all(|its| *its >= 0)),
        is(|its| its.others.iter().all(|other| *other <= its.kernel))
    );
    worked("  a byte more", all, len + 1, len);
    worked("  room for one more", all, len + ONE, len);
    worked("  a byte less", all, len - 1, len);
    worked("  room for one processor", all, ONE, len);
    worked("  a byte less than for one", all, ONE - 1, len);
    worked("  no room", all, 0, len);
    let status = NtQuerySystemInformation(
        SystemProcessorPerformanceInformation,
        all.as_mut_ptr().cast(),
        len,
        null_mut(),
    );
    say!("  nobody wants the length: {status:#x}");
    let mut needs = BEFORE;
    let status = NtQuerySystemInformation(0x7fff, all.as_mut_ptr().cast(), len, &mut needs);
    say!(
        "a question that nobody has: {status:#x}, the length is as before {}",
        needs == BEFORE
    )
}

/// The key of one processor.
unsafe fn key_of(nth: u32) -> [u16; 64] {
    const BEFORE_IT: &[u8] = br"HARDWARE\DESCRIPTION\System\CentralProcessor\";
    let mut its = [0u16; 64];
    for (to, from) in its.iter_mut().zip(BEFORE_IT) {
        *to = u16::from(*from)
    }
    let mut at = BEFORE_IT.len();
    let mut unit = 1;
    while nth / unit >= 10 {
        unit *= 10
    }
    while unit > 0 {
        its[at] = u16::from(b'0') + (nth / unit % 10) as u16;
        at += 1;
        unit /= 10
    }
    its
}
unsafe fn opens(name: PCWSTR, rights: u32) -> (u32, HKEY) {
    let mut key = null_mut();
    (
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, name, 0, rights, &mut key),
        key,
    )
}
/// One value, with room for so many bytes. It says only whether the value is as asked for.
#[inline(never)]
unsafe fn value(question: &str, key: HKEY, name: PCWSTR, room: u32) {
    let mut to = [UNTOUCHED; 1024];
    let (mut kind, mut len) = (BEFORE, room);
    let (error, last) = after!(RegQueryValueExW(
        key,
        name,
        null(),
        &mut kind,
        to.as_mut_ptr(),
        &mut len
    ));
    let written = to.iter().rposition(|byte| *byte != UNTOUCHED);
    let written = written.map_or(0, |at| at + 1);
    let ends = len >= 2 && to.get(len as usize - 2..len as usize) == Some(&[0, 0]);
    say!(
        "{question}: {error} last error {last}, kind {kind}, its length is as before {}, is 4 {}, is even {}, is more than the room {}; written nothing {}, no more than the length {}, a zero is the last of it {}",
        len == room,
        len == 4,
        len % 2 == 0,
        len > room,
        written == 0,
        written <= len as usize,
        ends
    )
}
unsafe fn registry() {
    let (error, key) = opens(w!("SOFTWARE"), KEY_QUERY_VALUE);
    say!("the key SOFTWARE: {error}");
    say!("  closed: {}", RegCloseKey(key));
    let count = processors();
    let all =
        (0..count)
            .map(|nth| key_of(nth))
            .all(|name| match opens(name.as_ptr(), KEY_QUERY_VALUE) {
                (0, key) => RegCloseKey(key) == 0,
                _ => false,
            });
    say!("each processor has a key: {all}");
    let (error, _) = opens(key_of(count).as_ptr(), KEY_QUERY_VALUE);
    say!("  one more than there are: {error}");
    let ((error, key), last) = after!(opens(key_of(0).as_ptr(), KEY_QUERY_VALUE));
    say!("the first one: {error} last error {last}");
    let [speed, name] = [w!("~MHz"), w!("ProcessorNameString")];
    value("  how fast it is", key, speed, 4);
    value("    with much room", key, speed, 512);
    value("    a byte less", key, speed, 3);
    value("    no room", key, speed, 0);
    value("    in large letters", key, w!("~MHZ"), 4);
    value("  what it's called", key, name, 512);
    value("    room for two letters", key, name, 4);
    value("    no room", key, name, 0);
    value(
        "  a value that nobody has",
        key,
        w!("CarrickNobodysValue"),
        512,
    );
    value("  the value without a name", key, null(), 512);
    let mut len = BEFORE;
    let ask = |name, len| RegQueryValueExW(key, name, null(), null_mut(), null_mut(), len);
    let error = ask(speed, &mut len);
    say!(
        "  only how long the speed is: {error}, it's 4 {}, as before {}",
        len == 4,
        len == BEFORE
    );
    let error = ask(speed, null_mut());
    say!("  only whether it's there: {error}");
    let mut to = [0u32; 1];
    let mut len = 4;
    let error = RegQueryValueExW(
        key,
        speed,
        null(),
        null_mut(),
        to.as_mut_ptr().cast(),
        &mut len,
    );
    say!(
        "  nobody wants its kind: {error}, it's more than 0 {}",
        to[0] > 0
    );
    let error = RegQueryValueExW(
        key,
        speed,
        null(),
        null_mut(),
        to.as_mut_ptr().cast(),
        null_mut(),
    );
    say!("  a place and no length: {error}");
    say!("  closed: {}", RegCloseKey(key));
    let (error, key) = opens(key_of(0).as_ptr(), 0x8);
    say!("the same only to list it: {error}");
    value("  how fast it is", key, speed, 4);
    say!("  closed: {}", RegCloseKey(key));
    value("no key", null_mut(), speed, 4);
    say!("  closed: {}", RegCloseKey(null_mut()));
    say!(
        "the parent of all closed: {}",
        RegCloseKey(HKEY_LOCAL_MACHINE)
    );
    let (error, key) = opens(w!("SOFTWARE"), KEY_QUERY_VALUE);
    say!("  and it's still there: {error}");
    say!("  closed: {}", RegCloseKey(key));
}

/// Where a library lies. All that it asks for are Windows' own.
#[inline(never)]
unsafe fn lies(question: &str, module: HMODULE, room: u32) {
    let mut to = [u16::from(UNTOUCHED); 300];
    let (count, last) = after!(GetModuleFileNameW(module, to.as_mut_ptr(), room));
    let written = to.iter().position(|unit| *unit == u16::from(UNTOUCHED));
    let mut text = [0u8; 64];
    let mut len = 0;
    for unit in to.iter().take(written.unwrap_or(0).min(text.len())) {
        // A letter that isn't ASCII, or a zero.
        text[len] = u8::try_from(*unit)
            .ok()
            .filter(|its| its.is_ascii_graphic())
            .unwrap_or(b'?');
        len += 1
    }
    let text = core::str::from_utf8(&text[..len]).unwrap_or("");
    say!("{question}: {count} error {last}, [{text}]")
}
unsafe fn paths() {
    let mut to = [0u16; 300];
    let own = GetModuleFileNameW(null_mut(), to.as_mut_ptr(), 300);
    let mut again = [0u16; 300];
    let base = GetModuleHandleW(null());
    let count = GetModuleFileNameW(base, again.as_mut_ptr(), 300);
    say!(
        "the program itself: it has a path {}, and the same one by its address {}",
        own > 0,
        // One by one, for a comparison of arrays would need a C library.
        own == count && to.iter().zip(&again).all(|(one, other)| one == other)
    );
    let there = |name| GetModuleHandleW(name);
    let [ntdll, kernel32] = [there(w!("ntdll.dll")), there(w!("kernel32.dll"))];
    lies("ntdll.dll", ntdll, 300);
    lies("kernel32.dll", kernel32, 300);
    lies("advapi32.dll", there(w!("advapi32.dll")), 300);
    lies("ws2_32.dll", LoadLibraryW(w!("ws2_32.dll")), 300);
    lies(
        "WINMM.DLL, as it's asked for",
        LoadLibraryW(w!("WINMM.DLL")),
        300,
    );
    // `C:\Windows\System32\ntdll.dll` has 29 letters.
    lies("ntdll.dll with room for 30", ntdll, 30);
    lies("  for 29", ntdll, 29);
    lies("  for 1", ntdll, 1);
    lies("  for none", ntdll, 0);
    lies(
        "an address inside of it",
        ntdll.wrapping_byte_add(0x1000),
        300,
    );
    lies("an address where nobody is", 0x10000 as HMODULE, 300)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let line = GetCommandLineW();
        let len = (0..).take_while(|at| *line.add(*at) != 0).count();
        let only =
            (len > 2 && *line.add(len - 2) == u16::from(b' ')).then(|| *line.add(len - 1) as u8);
        for (letter, part) in [
            (b't', times as unsafe fn()),
            (b'r', registry),
            (b'p', paths),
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

//! Clean-room x86_64 Windows console fixture asking what `CreateProcessW` says of a file that is no program. `start_rules.exe` has asked about an empty file and
//! about one with a text. Both didn't start, and the last error was still the one from before the call. Here each file is asked about with three
//! errors from before, with a list of attributes and without one, and there are files that begin like a program and go wrong later.
//!
//! Who needs it: Go's `os/exec`, which shows that error to whoever starts a program.
//!
//! It makes a folder of its own below the one for temporary files, and takes it away again.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output says what the program saw and never whether that is right: the recording from Windows is the answer.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    WriteFile, CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    GetEnvironmentVariableW, SetCurrentDirectoryW, SetEnvironmentVariableW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetExitCodeProcess, WaitForSingleObject,
    CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION, STARTUPINFOEXW,
    STARTUPINFOW,
};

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
/// Only if something is wrong. Each new program ends at once.
const TOO_LONG: u32 = 20_000;
/// The program's own file, and room for a mistake in it.
static mut ROOM: [u8; 65_536] = [0; 65_536];
const NAME: *const u16 = w!("asked.exe");

unsafe fn makes(with: &[u8]) {
    let file = CreateFileW(NAME, GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
    if file == INVALID_HANDLE_VALUE {
        ExitProcess(3)
    }
    let mut written = 0;
    let len = with.len() as u32;
    WriteFile(file, with.as_ptr(), len, &mut written, null_mut());
    CloseHandle(file);
}
/// What the file has, asked in six ways.
#[inline(never)]
unsafe fn asks(question: &str, with: &[u8]) {
    say!("{}", question);
    makes(with);
    for (how, flags, cb) in [
        (
            "with a list",
            EXTENDED_STARTUPINFO_PRESENT,
            size_of::<STARTUPINFOEXW>(),
        ),
        ("without", 0, size_of::<STARTUPINFOW>()),
    ] {
        for before in [0, 5, 777] {
            let mut info: STARTUPINFOEXW = zeroed();
            info.StartupInfo.cb = cb as u32;
            let mut child: PROCESS_INFORMATION = zeroed();
            SetLastError(before);
            let started = CreateProcessW(
                NAME,
                null_mut(),
                null(),
                null(),
                0,
                CREATE_UNICODE_ENVIRONMENT | flags,
                null(),
                null(),
                (&raw const info).cast(),
                &mut child,
            );
            let error = GetLastError();
            if started == 0 {
                say!("  {}, {} before: error {}", how, before, error);
                continue;
            }
            let mut code = 0;
            WaitForSingleObject(child.hProcess, TOO_LONG);
            GetExitCodeProcess(child.hProcess, &mut code);
            CloseHandle(child.hThread);
            CloseHandle(child.hProcess);
            say!("  {}, {} before: it ends with {:#x}", how, before, code);
        }
    }
}
/// Its own file. The place of its second head is at 60 ("e_lfanew").
unsafe fn mine() -> &'static mut [u8] {
    let mut path = [0; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 320);
    let file = CreateFileW(
        path.as_ptr(),
        GENERIC_READ,
        FILE_SHARE_READ,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    let room = (&raw mut ROOM).cast::<u8>();
    let mut len = 0;
    ReadFile(file, room, 65_536, &mut len, null_mut());
    CloseHandle(file);
    core::slice::from_raw_parts_mut(room, len as usize)
}
/// Two bytes are something else while somebody asks.
unsafe fn with(question: &str, file: &mut [u8], at: usize, its: u16) {
    let place = file.as_mut_ptr().add(at).cast::<u16>();
    let was = place.read_unaligned();
    place.write_unaligned(its);
    asks(question, file);
    place.write_unaligned(was)
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if GetEnvironmentVariableW(w!("ENDS"), null_mut(), 0) != 0 {
            ExitProcess(5)
        }
        SetEnvironmentVariableW(w!("ENDS"), w!("5"));
        let mut folder = [0u16; 320];
        let len = GetTempPathW(261, folder.as_mut_ptr()) as usize;
        for (to, from) in folder[len..].iter_mut().zip(b"carrick_start_files") {
            *to = u16::from(*from)
        }
        CreateDirectoryW(folder.as_ptr(), null());
        if SetCurrentDirectoryW(folder.as_ptr()) == 0 {
            ExitProcess(2)
        }
        asks("an empty file", b"");
        asks(
            "a text",
            b"this is no program, but it is long enough for its first heads.....",
        );
        asks("MZ and nothing more", b"MZ");
        asks("MZ and 64 zeros", &{
            let mut its = [0; 66];
            its[0] = b'M';
            its[1] = b'Z';
            its
        });
        let file = mine();
        let second = usize::from(file[60]) | usize::from(file[61]) << 8;
        asks("this program", file);
        with("it begins with something else", file, 0, 0x4141);
        with("its second head is behind its end", file, 62, 0x7000);
        with(
            "its second head begins with something else",
            file,
            second,
            0x4141,
        );
        // "Machine"
        with("it's for a CPU that nobody knows", file, second + 4, 0x1234);
        // "Magic" of the optional heads.
        with(
            "its optional heads are of no kind",
            file,
            second + 24,
            0x1234,
        );
        // "Characteristics"
        with("nobody says that it can run", file, second + 22, 0x20);
        with("it says that it's a library", file, second + 22, 0x2022);
        // "Subsystem", 68 bytes into the optional heads.
        with("it's for no subsystem", file, second + 24 + 68, 0);
        asks("it ends in its heads", &file[..second + 40]);
        asks("it ends behind its heads", &file[..1024]);
        DeleteFileW(NAME);
        SetCurrentDirectoryW(w!("C:\\"));
        RemoveDirectoryW(folder.as_ptr());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

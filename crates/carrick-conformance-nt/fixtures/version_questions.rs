// The questions of `version_plain.exe` and `version_manifest.exe`. They are the same, and only the second program has a manifest that knows Windows 10.
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::null_mut;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::SystemInformation::{
    VerSetConditionMask, VerifyVersionInfoW, OSVERSIONINFOEXW,
};
use windows_sys::Win32::System::Threading::ExitProcess;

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
/// Which fields count, as "VerifyVersionInfoW function" has them.
const MINOR: u32 = 0x1;
const MAJOR: u32 = 0x2;
const BUILD: u32 = 0x4;
const SERVICE_PACK_MAJOR: u32 = 0x20;
/// How they are compared, as "VerSetConditionMask function" has it.
const EQUAL: u8 = 1;
const GREATER: u8 = 2;
const AT_LEAST: u8 = 3;
const LESS: u8 = 4;
const AT_MOST: u8 = 5;

unsafe fn is_it(question: &str, version: [u32; 3], fields: u32, how: u8) {
    let mut its: OSVERSIONINFOEXW = zeroed();
    its.dwOSVersionInfoSize = size_of::<OSVERSIONINFOEXW>() as u32;
    [its.dwMajorVersion, its.dwMinorVersion, its.dwBuildNumber] = version;
    let mut mask = 0;
    for field in [MAJOR, MINOR, SERVICE_PACK_MAJOR, BUILD] {
        if fields & field != 0 {
            mask = VerSetConditionMask(mask, field, how)
        }
    }
    let [major, minor, build] = version;
    SetLastError(BEFORE);
    let done = VerifyVersionInfoW(&mut its, fields, mask);
    say!(
        "{question} {major}.{minor}.{build}: {done} error {}",
        GetLastError()
    )
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // The mask itself: one field after the other, one field twice, two fields at once, and none.
        for (text, first, field, how) in [
            ("nothing, major at least", 0, MAJOR, AT_LEAST),
            ("nothing, minor equal", 0, MINOR, EQUAL),
            (
                "nothing, service pack at least",
                0,
                SERVICE_PACK_MAJOR,
                AT_LEAST,
            ),
            ("nothing, build greater", 0, BUILD, GREATER),
            (
                "major at least, minor at least",
                VerSetConditionMask(0, MAJOR, AT_LEAST),
                MINOR,
                AT_LEAST,
            ),
            (
                "major at least, major less",
                VerSetConditionMask(0, MAJOR, AT_LEAST),
                MAJOR,
                LESS,
            ),
            ("nothing, major and minor equal", 0, MAJOR | MINOR, EQUAL),
            ("nothing, no field", 0, 0, EQUAL),
            ("nothing, major with 0", 0, MAJOR, 0),
            ("nothing, major with 9", 0, MAJOR, 9),
        ] {
            say!(
                "mask of {text}: {:#x}",
                VerSetConditionMask(first, field, how)
            )
        }
        // libuv asks the first one: is it Windows 10?
        let whole = MAJOR | MINOR | SERVICE_PACK_MAJOR;
        for version in [
            [10, 0, 0],
            [10, 1, 0],
            [11, 0, 0],
            [6, 3, 0],
            [6, 2, 0],
            [6, 1, 0],
            [5, 1, 0],
        ] {
            is_it("at least", version, whole, AT_LEAST)
        }
        for version in [[10, 0, 0], [6, 2, 0]] {
            for (question, how) in [
                ("equal", EQUAL),
                ("greater", GREATER),
                ("less", LESS),
                ("at most", AT_MOST),
            ] {
                is_it(question, version, MAJOR | MINOR, how)
            }
        }
        is_it("only the minor one, at least", [0, 1, 0], MINOR, AT_LEAST);
        is_it("a build of at least", [0, 0, 17763], BUILD, AT_LEAST);
        is_it("a build of at least", [0, 0, 99999], BUILD, AT_LEAST);
        is_it("no field", [10, 0, 0], 0, AT_LEAST);
        // A field without a word on how to compare it.
        let mut its: OSVERSIONINFOEXW = zeroed();
        its.dwOSVersionInfoSize = size_of::<OSVERSIONINFOEXW>() as u32;
        SetLastError(BEFORE);
        let done = VerifyVersionInfoW(&mut its, MAJOR, 0);
        say!(
            "a field without a condition: {done} error {}",
            GetLastError()
        );
        its.dwOSVersionInfoSize = 0;
        SetLastError(BEFORE);
        let done = VerifyVersionInfoW(&mut its, MAJOR, VerSetConditionMask(0, MAJOR, AT_LEAST));
        say!(
            "a record without its length: {done} error {}",
            GetLastError()
        );
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

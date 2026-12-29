//! Clean-room x86_64 Windows console fixture asking about the words that a program finds in its environment: names that aren't there,
//! too little room, new ones, changed ones and those that go, and which names there can be.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It sets its own names, which begin with `CARRICK_`, and lists no others.

#![no_std]
#![no_main]

use core::fmt::{Display, Formatter, Write};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{
    FreeEnvironmentStringsW, GetEnvironmentStringsW, GetEnvironmentVariableW,
    SetEnvironmentVariableW,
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
/// Units up to the first zero. What isn't a plain letter is its number.
struct Units<'a>(&'a [u16]);
impl Display for Units<'_> {
    fn fmt(&self, to: &mut Formatter<'_>) -> core::fmt::Result {
        for &unit in self.0.iter().take_while(|unit| **unit != 0) {
            match u8::try_from(unit) {
                Ok(byte @ 0x20..=0x7e) => to.write_char(byte.into())?,
                _ => write!(to, "<{unit:x}>")?,
            }
        }
        Ok(())
    }
}

unsafe fn gets_with(question: &str, name: *const u16, room: u32) {
    let mut to = [u16::from(b'-'); 32];
    let place = if room == 0 {
        null_mut()
    } else {
        to.as_mut_ptr()
    };
    SetLastError(BEFORE);
    let got = GetEnvironmentVariableW(name, place, room);
    let error = GetLastError();
    say!("{}: {} error {} {}", question, got, error, Units(&to[..12]));
}
unsafe fn gets(question: &str, name: *const u16) {
    gets_with(question, name, 32);
}
unsafe fn sets(question: &str, name: *const u16, value: *const u16) {
    SetLastError(BEFORE);
    let done = SetEnvironmentVariableW(name, value);
    say!("{}: {} error {}", question, done, GetLastError());
}
/// Its own words in a copy, in the order in which they are there.
unsafe fn lists(question: &str, all: *const u16) {
    say!("{}", question);
    let mut at = all;
    while *at != 0 {
        let mut len = 0;
        while *at.add(len) != 0 {
            len += 1;
        }
        let its = core::slice::from_raw_parts(at, len);
        let begins = "CARRICK_".encode_utf16();
        let same = |(unit, wants): (&u16, u16)| *unit == wants || *unit == wants + 0x20;
        if len >= 8 && its.iter().zip(begins).all(same) {
            say!("  {}", Units(its));
        }
        at = at.add(len + 1);
    }
}
unsafe fn lists_now(question: &str) {
    let all = GetEnvironmentStringsW();
    lists(question, all);
    FreeEnvironmentStringsW(all);
}

unsafe fn one_word() {
    let name = w!("CARRICK_ONE");
    gets("a name that isn't there", name);
    gets_with("  and no room", name, 0);
    sets("  take it away", name, null());
    sets("a new one", name, w!("four"));
    gets("  what is it", name);
    gets_with("  with no room", name, 0);
    gets_with("  with room for its letters alone", name, 4);
    gets_with("  with room for the zero too", name, 5);
    gets("  in small letters", w!("carrick_one"));
    let before = GetEnvironmentStringsW();
    sets("  set it in small letters", w!("carrick_one"), w!("five5"));
    gets("  what is it", name);
    lists_now("  how is it written now");
    lists("  and in a copy from before", before);
    FreeEnvironmentStringsW(before);
    sets("  set it to nothing", name, w!(""));
    gets("  what is it", name);
    gets_with("  with no room", name, 0);
    gets_with("  with room for one", name, 1);
    lists_now("  is it still in the list");
    sets("  take it away", name, null());
    gets("  what is it", name);
    sets("  take it away again", name, null());
}
unsafe fn names() {
    let value = w!("v");
    sets("a name without a letter", w!(""), value);
    gets("  what is it", w!(""));
    sets("a name with = inside", w!("CARRICK_A=B"), value);
    gets("  what is it", w!("CARRICK_A=B"));
    gets("  and the part before it", w!("CARRICK_A"));
    sets("a name that begins with =", w!("=CARRICK_C"), value);
    gets("  what is it", w!("=CARRICK_C"));
    sets("only =", w!("="), value);
    gets("  what is it", w!("="));
    sets("a value with =", w!("CARRICK_D"), w!("a=b"));
    gets("  what is it", w!("CARRICK_D"));
    sets("a name with a space behind", w!("CARRICK_D "), value);
    gets("  is it the same as without", w!("CARRICK_D"));
    // An a with two dots, small and then large.
    let small = [0x43, 0x41, 0x52, 0x52, 0x49, 0x43, 0x4b, 0x5f, 0xe4, 0];
    let large = [0x43, 0x41, 0x52, 0x52, 0x49, 0x43, 0x4b, 0x5f, 0xc4, 0];
    sets("a letter with two dots", small.as_ptr(), value);
    gets("  as a large letter", large.as_ptr());
    sets("one more", w!("CARRICK_Z"), value);
    sets("  and one", w!("CARRICK_B"), value);
    lists_now("in which order are they");
}
static mut LONG: [u16; 40_001] = [0; 40_001];
unsafe fn lengths() {
    let name = w!("CARRICK_LONG");
    let long = (&raw mut LONG).cast::<u16>();
    for nth in 0..40_000 {
        // One after the other, because a fill would need a function that nobody links.
        long.add(nth).write_volatile(u16::from(b'x'));
    }
    for (question, len) in [
        ("a value of 32766 letters", 32_766),
        ("  of 32767", 32_767),
        ("  of 40000", 40_000),
    ] {
        *long.add(len) = 0;
        sets(question, name, long);
        *long.add(len) = u16::from(b'x');
        gets_with("  how much room does it need", name, 0);
        gets("  and with room for 32", name);
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        one_word();
        names();
        lengths();
        // The last one, because the program may end with it.
        sets("no name", null(), w!("v"));
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

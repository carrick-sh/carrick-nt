//! Clean-room x86_64 Windows console fixture asking the four functions for bytes that every program in Rust or C names: `memcpy`, `memmove`,
//! `memset` and `memcmp`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies. It names four functions of `vcruntime140.dll` and has none of them in it. That
//!   library comes with Microsoft's redistributable, and the machine that records needs it.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! It asks for many lengths, and for places that lie in each other in every way. It compares each with a loop of its own, and says how many were
//! wrong. Of `memcmp` it says only the sign, because the page promises no more.

#![no_std]
#![no_main]

use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;

/// By another name here, because the compiler has its own idea of these four.
mod library {
    #[link(name = "vcruntime140", kind = "raw-dylib")]
    extern "C" {
        #[link_name = "memcpy"]
        pub fn copies(to: *mut u8, from: *const u8, len: usize) -> *mut u8;
        #[link_name = "memmove"]
        pub fn moves(to: *mut u8, from: *const u8, len: usize) -> *mut u8;
        #[link_name = "memset"]
        pub fn fills(to: *mut u8, value: i32, len: usize) -> *mut u8;
        #[link_name = "memcmp"]
        pub fn compares(one: *const u8, other: *const u8, len: usize) -> i32;
    }
}

/// The longest one fits at the place furthest behind.
const ROOM: usize = 4205 + 4200 + 4097;
static mut OURS: [u8; ROOM] = [0; ROOM];
static mut THEIRS: [u8; ROOM] = [0; ROOM];
/// Short ones, those around a multiple of 16, and around a page.
const LENGTHS: [usize; 24] = [
    0, 1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 127, 129, 255, 1000, 4095, 4096,
    4097,
];
/// So far the second place is behind the first one, or before it.
const FAR: [isize; 17] = [
    -4200, -65, -33, -16, -9, -8, -2, -1, 0, 1, 2, 8, 9, 16, 33, 65, 4200,
];

unsafe fn begins(ours: *mut u8, theirs: *mut u8) {
    for at in 0..ROOM {
        let byte = (at * 31 + at / 256) as u8;
        ours.add(at).write_volatile(byte);
        theirs.add(at).write_volatile(byte);
    }
}
unsafe fn are_the_same(ours: *const u8, theirs: *const u8) -> bool {
    (0..ROOM).all(|at| ours.add(at).read_volatile() == theirs.add(at).read_volatile())
}
/// One byte after the other, and in the order in which nothing is written over before it's read.
unsafe fn one_by_one(to: *mut u8, from: *const u8, len: usize) {
    for nth in 0..len {
        let nth = if (to as usize) <= from as usize {
            nth
        } else {
            len - 1 - nth
        };
        to.add(nth).write_volatile(from.add(nth).read_volatile())
    }
}

struct Line([u8; 128], usize);
impl Line {
    fn text(&mut self, text: &[u8]) -> &mut Line {
        for byte in text {
            if let Some(to) = self.0.get_mut(self.1) {
                *to = *byte;
                self.1 += 1
            }
        }
        self
    }
    fn number(&mut self, number: usize) -> &mut Line {
        if number >= 10 {
            self.number(number / 10);
        }
        self.text(&[b'0' + (number % 10) as u8])
    }
    unsafe fn ends(&mut self) {
        self.text(b"\r\n");
        let mut written = 0;
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        WriteFile(
            out,
            self.0.as_ptr(),
            self.1 as u32,
            &mut written,
            null_mut(),
        );
    }
}
fn line() -> Line {
    Line([0; 128], 0)
}

type Copies = unsafe extern "C" fn(*mut u8, *const u8, usize) -> *mut u8;
unsafe fn asks_a_copy(what: &[u8], copies: Copies, may_overlap: bool) {
    let (ours, theirs) = (&raw mut OURS as *mut u8, &raw mut THEIRS as *mut u8);
    let (mut asked, mut wrong, mut other) = (0, 0, 0);
    for len in LENGTHS {
        for far in FAR {
            if !may_overlap && far.unsigned_abs() < len {
                continue;
            }
            // Neither place begins at a multiple of 16.
            let (to, from) = (4205usize, 4205usize.wrapping_add_signed(far));
            begins(ours, theirs);
            one_by_one(ours.add(to), ours.add(from), len);
            let said = copies(theirs.add(to), theirs.add(from), len);
            asked += 1;
            wrong += usize::from(!are_the_same(ours, theirs));
            other += usize::from(said != theirs.add(to));
        }
    }
    let mut line = line();
    line.text(what)
        .text(b": ")
        .number(asked)
        .text(b" times, wrong ");
    line.number(wrong)
        .text(b", another address ")
        .number(other)
        .ends()
}
unsafe fn asks_to_fill() {
    let (ours, theirs) = (&raw mut OURS as *mut u8, &raw mut THEIRS as *mut u8);
    let (mut asked, mut wrong, mut other) = (0, 0, 0);
    for len in LENGTHS {
        // Only the lowest byte counts.
        for value in [0, 0x5a, 0xff, 0x1234_56a7, -2] {
            begins(ours, theirs);
            for at in 0..len {
                ours.add(4205 + at).write_volatile(value as u8)
            }
            let said = library::fills(theirs.add(4205), value, len);
            asked += 1;
            wrong += usize::from(!are_the_same(ours, theirs));
            other += usize::from(said != theirs.add(4205));
        }
    }
    let mut line = line();
    line.text(b"memset: ").number(asked).text(b" times, wrong ");
    line.number(wrong)
        .text(b", another address ")
        .number(other)
        .ends()
}
unsafe fn asks_to_compare() {
    let (one, other) = (&raw mut OURS as *mut u8, &raw mut THEIRS as *mut u8);
    let (mut asked, mut wrong) = (0, 0);
    for len in LENGTHS {
        begins(one, other);
        let (one, other) = (one.add(4205), other.add(4205));
        asked += 1;
        wrong += usize::from(library::compares(one, other, len) != 0);
        for at in [0, 1, 7, 8, 9, len / 2, len.wrapping_sub(1)] {
            if at >= len {
                continue;
            }
            // 0x80 is more than 0x7f, and what comes behind the first difference doesn't count.
            let was = [one.add(at).read(), one.add(len - 1).read()];
            one.add(len - 1).write_volatile(0);
            other.add(len - 1).write_volatile(0xff);
            one.add(at).write_volatile(0x80);
            other.add(at).write_volatile(0x7f);
            asked += 2;
            wrong += usize::from(library::compares(one, other, len) <= 0);
            wrong += usize::from(library::compares(other, one, len) >= 0);
            for its in [one, other] {
                its.add(at).write_volatile(was[0]);
                its.add(len - 1).write_volatile(was[1]);
            }
        }
    }
    let mut line = line();
    line.text(b"memcmp: ").number(asked).text(b" times, wrong ");
    line.number(wrong).ends();
    // Nobody reads anything of no length.
    let nothing = library::compares(null(), null(), 0);
    line = self::line();
    line.text(b"nothing at null: ")
        .number(nothing as usize)
        .ends()
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        asks_a_copy(b"memcpy", library::copies, false);
        asks_a_copy(b"memmove", library::moves, true);
        asks_to_fill();
        asks_to_compare();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

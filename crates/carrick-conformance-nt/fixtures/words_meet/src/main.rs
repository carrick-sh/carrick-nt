//! Clean-room x86_64 Windows console program in which one thread sets a word of the environment while another call is reading that word. No clock and no luck
//! is needed for it: the reader copies into a page that fails once, and the program's own handler sets the word right there, in the middle of the copy.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! It also sets words of eight lengths, one after the other. Each list lies right before a block of the program's, and nothing of it may come in there.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//! It's about the memory of our own `kernel32`, so nobody asks real Windows.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::STATUS_GUARD_PAGE_VIOLATION;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Environment::{GetEnvironmentVariableW, SetEnvironmentVariableW};
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, HeapSize, VirtualAlloc, VirtualProtect, MEM_COMMIT,
    MEM_RESERVE, PAGE_GUARD, PAGE_READWRITE,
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

const PAGE: usize = 4096;
/// Longer than a page, so the copy comes to the second one.
const LEN: usize = 3000;
const BLOCKS: usize = 4;
/// The value for each round is one letter, many times.
static mut VALUES: [[u16; LEN + 1]; 2] = [[0; LEN + 1]; 2];
static ROUND: AtomicUsize = AtomicUsize::new(0);
static MET: AtomicU32 = AtomicU32::new(0);

unsafe fn sets(which: usize) {
    let value = (&raw const VALUES).cast::<[u16; LEN + 1]>().add(which);
    if SetEnvironmentVariableW(w!("CARRICK"), value.cast()) == 0 {
        ExitProcess(102)
    }
}
/// The reader is in the middle of its copy.
unsafe extern "system" fn hears(told: *mut EXCEPTION_POINTERS) -> i32 {
    if (*(*told).ExceptionRecord).ExceptionCode != STATUS_GUARD_PAGE_VIOLATION {
        return 0;
    }
    MET.fetch_add(1, SeqCst);
    sets((ROUND.load(SeqCst) + 1) % 2);
    // If the reader's list has gone, these take its place and write over it.
    let heap = GetProcessHeap();
    let mut blocks = [null_mut(); BLOCKS];
    for block in &mut blocks {
        *block = HeapAlloc(heap, 0, 2 * LEN + 64);
        (*block).cast::<u8>().write_bytes(b'x', 2 * LEN + 64);
    }
    for block in blocks {
        HeapFree(heap, 0, block);
    }
    // "EXCEPTION_CONTINUE_EXECUTION". The page doesn't fail a second time.
    -1
}
/// Where a new block lies. A heap takes the first place that is free, so this is further up if somebody has left blocks behind.
unsafe fn new_block() -> usize {
    let heap = GetProcessHeap();
    let block = HeapAlloc(heap, 0, 2 * LEN + 64);
    HeapFree(heap, 0, block);
    block as usize
}

/// Whether the program's block is as it was, after a list of this length has come right before it. `None` if the list lies somewhere else.
unsafe fn is_left_alone(letters: usize) -> Option<bool> {
    // The list has `NAME=value` with a zero, and one zero more. Before it are 16 bytes of `kernel32`'s own.
    let bytes = 16 + 2 * ("CARRICK=".len() + letters + 2);
    let heap = GetProcessHeap();
    let mut blocks = [null_mut(); 8];
    for block in &mut blocks {
        *block = HeapAlloc(heap, 0, bytes);
        for at in 0..bytes {
            (*block).cast::<u8>().add(at).write_volatile(b'x')
        }
    }
    // A block, and the next one behind it, with the heap's own 16 bytes between them.
    let step = bytes.next_multiple_of(16) + 16;
    let next = |one: &*mut c_void| {
        let at = *one as usize + step;
        Some([*one, *blocks.iter().find(|other| **other as usize == at)?])
    };
    let two = blocks.iter().find_map(next);
    let its = two.map(|two| {
        HeapFree(heap, 0, two[0]);
        let mut value = [b'v' as u16; 17];
        value[letters] = 0;
        if SetEnvironmentVariableW(w!("CARRICK"), value.as_ptr()) == 0 {
            ExitProcess(103)
        }
        let is_there = *two[0].cast::<u8>().add(16).cast::<u16>() == b'C' as u16;
        let mut all = (0..bytes).map(|at| *two[1].cast::<u8>().add(at));
        let is_same = HeapSize(heap, 0, two[1]) == bytes && all.all(|byte| byte == b'x');
        is_there.then_some(is_same)
    });
    for block in blocks {
        if two.is_none_or(|two| two[0] != block) {
            HeapFree(heap, 0, block);
        }
    }
    its.flatten()
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        for (which, letter) in [b'a', b'b'].into_iter().enumerate() {
            let value = (&raw mut VALUES).cast::<[u16; LEN + 1]>().add(which);
            for nth in 0..LEN {
                (*value)[nth] = letter.into()
            }
        }
        AddVectoredExceptionHandler(1, Some(hears));
        let to = VirtualAlloc(null(), 2 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        let to = to.cast::<u16>();
        sets(0);
        let mut good = 0;
        let mut places = [0; 2];
        for (half, place) in places.iter_mut().enumerate() {
            for nth in 0..1000 {
                let round = 1000 * half + nth;
                ROUND.store(round, SeqCst);
                let mut was = 0;
                let second = to.cast::<u8>().add(PAGE).cast();
                VirtualProtect(second, PAGE, PAGE_READWRITE | PAGE_GUARD, &mut was);
                let len = GetEnvironmentVariableW(w!("CARRICK"), to, PAGE as u32);
                let letter = u16::from([b'a', b'b'][round % 2]);
                let mut all = (0..LEN).map(|at| *to.add(at));
                good += u32::from(len as usize == LEN && all.all(|unit| unit == letter));
            }
            *place = new_block();
        }
        say!(
            "met: {}, and read what it began with: {}",
            MET.load(SeqCst),
            good
        );
        say!(
            "a new block after 2000 rounds lies {} bytes from the one after 1000",
            places[1].abs_diff(places[0])
        );
        let mut lie_before = 0;
        let mut left_alone = 0;
        // The list before is of another class, so it isn't in the way.
        for letters in 8..16 {
            sets(0);
            let its = is_left_alone(letters);
            lie_before += u32::from(its.is_some());
            left_alone += u32::from(its == Some(true));
        }
        say!(
            "lists right before a block: {}, and it was left alone: {}",
            lie_before,
            left_alone
        );
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

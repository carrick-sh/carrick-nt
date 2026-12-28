//! Clean-room x86_64 Windows console fixture asking how the heap of a process behaves: where a block
//! lies, how long it is, and what stays as it becomes longer or shorter.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, HeapReAlloc, HeapSize, HEAP_NO_SERIALIZE,
    HEAP_REALLOC_IN_PLACE_ONLY, HEAP_ZERO_MEMORY,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, WaitForSingleObject, INFINITE,
};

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

unsafe fn new(question: &str, heap: HANDLE, how: u32, len: usize) -> *mut u8 {
    SetLastError(BEFORE);
    let its = HeapAlloc(heap, how, len) as *mut u8;
    let error = GetLastError();
    if its.is_null() {
        say!("{} {:#x} bytes: none, error {}", question, len, error);
    } else {
        say!(
            "{} {:#x} bytes: there, error {}, its place modulo 16 is {}, and its length {:#x}",
            question,
            len,
            error,
            its as usize % 16,
            HeapSize(heap, 0, its.cast())
        );
    }
    its
}
unsafe fn gives_back(question: &str, heap: HANDLE, its: *mut u8) {
    SetLastError(BEFORE);
    let done = HeapFree(heap, 0, its.cast());
    say!("{}: {} error {}", question, done, GetLastError());
}
unsafe fn fill(its: *mut u8, from: usize, to: usize, with: u8) {
    for nth in from..to {
        *its.add(nth) = with
    }
}
unsafe fn all_are(its: *mut u8, from: usize, to: usize, with: u8) -> bool {
    (from..to).all(|nth| *its.add(nth) == with)
}
/// It becomes `to` bytes long. The old bytes are all 7.
unsafe fn changes(question: &str, heap: HANDLE, how: u32, from: usize, to: usize) {
    let before = HeapAlloc(heap, 0, from) as *mut u8;
    fill(before, 0, from, 7);
    SetLastError(BEFORE);
    let after = HeapReAlloc(heap, how, before.cast(), to) as *mut u8;
    let error = GetLastError();
    if after.is_null() {
        say!(
            "{}, {:#x} become {:#x}: none, error {}, the old one is still there {}",
            question,
            from,
            to,
            error,
            all_are(before, 0, from, 7)
        );
        HeapFree(heap, 0, before.cast());
        return;
    }
    let both = from.min(to);
    say!(
        "{}, {:#x} become {:#x}: there, error {}, modulo 16 {}, length {:#x}, the old bytes stay {}",
        question,
        from,
        to,
        error,
        after as usize % 16,
        HeapSize(heap, 0, after.cast()),
        all_are(after, 0, both, 7)
    );
    if how & HEAP_ZERO_MEMORY != 0 && to > from {
        say!("  the new ones are 0 {}", all_are(after, from, to, 0));
    }
    if how & HEAP_REALLOC_IN_PLACE_ONLY != 0 {
        say!("  it's at the same place {}", before == after);
    }
    HeapFree(heap, 0, after.cast());
}
unsafe extern "system" fn frees(its: *mut c_void) -> u32 {
    gives_back(
        "  another thread gives it back",
        GetProcessHeap(),
        its.cast(),
    );
    0
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let heap = GetProcessHeap();
        say!("the heap is there {}", !heap.is_null());
        say!("  the same twice {}", heap == GetProcessHeap());
        for len in [
            0,
            1,
            8,
            15,
            16,
            17,
            24,
            100,
            4_096,
            65_536,
            0x7_f000,
            1 << 20,
            1 << 24,
        ] {
            let its = new("a block of", heap, 0, len);
            fill(its, 0, len, 1);
            HeapFree(heap, 0, its.cast());
        }
        for len in [1, 100, 1 << 20] {
            // Something was there before.
            let before = HeapAlloc(heap, 0, len) as *mut u8;
            fill(before, 0, len, 9);
            HeapFree(heap, 0, before.cast());
            let its = new("one with zeros of", heap, HEAP_ZERO_MEMORY, len);
            say!("  all are 0 {}", all_are(its, 0, len, 0));
            HeapFree(heap, 0, its.cast());
        }
        new("one that nobody has room for,", heap, 0, 1 << 47);
        new("one that nobody has room for,", heap, 0, usize::MAX);
        let two = [HeapAlloc(heap, 0, 0), HeapAlloc(heap, 0, 0)];
        say!("two of no bytes are at the same place {}", two[0] == two[1]);
        let its = new("without a lock,", heap, HEAP_NO_SERIALIZE, 16);
        gives_back("  given back", heap, its);
        gives_back("null given back", heap, null_mut());

        for (from, to) in [
            (16, 17),
            (16, 1_000),
            (1_000, 16),
            (16, 0),
            (0, 16),
            (100, 1 << 20),
            (1 << 20, 100),
            (1 << 20, 1 << 21),
        ] {
            changes("a block changes", heap, 0, from, to);
        }
        changes("with zeros", heap, HEAP_ZERO_MEMORY, 20, 1_000);
        changes("with zeros", heap, HEAP_ZERO_MEMORY, 20, 25);
        changes("at its place", heap, HEAP_REALLOC_IN_PLACE_ONLY, 1_000, 16);
        changes(
            "at its place",
            heap,
            HEAP_REALLOC_IN_PLACE_ONLY,
            16,
            1 << 22,
        );
        changes("too long", heap, 0, 16, 1 << 47);
        SetLastError(BEFORE);
        let none = HeapReAlloc(heap, 0, null_mut(), 16);
        say!(
            "null becomes 16 long: there {}, error {}",
            !none.is_null(),
            GetLastError()
        );

        let its = new("one for another thread,", heap, 0, 50);
        let thread = CreateThread(null_mut(), 0, Some(frees), its.cast(), 0, null_mut());
        WaitForSingleObject(thread, INFINITE);
        CloseHandle(thread);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

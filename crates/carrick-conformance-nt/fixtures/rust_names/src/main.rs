//! Clean-room x86_64 Windows console fixture asking three things that every Rust program names, whether
//! it uses them or not: a mutex with a name, a thread's own registers, and a read without `kernel32`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature. `NtReadFile` is on Microsoft Learn among the functions for
//!   drivers, and `RtlCaptureContext` among those of `winnt.h`.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::mem::zeroed;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::core::s;
use windows_sys::Wdk::Storage::FileSystem::NtReadFile;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{RtlCaptureContext, CONTEXT};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexA, CreateThread, ExitProcess, ReleaseMutex, WaitForSingleObject,
    WaitForSingleObjectEx, INFINITE,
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
/// No program has anything in its first 64 KiB.
const NOWHERE: usize = 0x1000;

unsafe fn makes(question: &str, owned: i32, name: *const u8) -> HANDLE {
    SetLastError(BEFORE);
    let its = CreateMutexA(null(), owned, name);
    say!(
        "{}: there {} error {}",
        question,
        !its.is_null(),
        GetLastError()
    );
    its
}
unsafe fn lets_go(question: &str, its: HANDLE) {
    SetLastError(BEFORE);
    let done = ReleaseMutex(its);
    say!("{}: {} error {}", question, done, GetLastError());
}
unsafe fn takes(question: &str, its: HANDLE) {
    SetLastError(BEFORE);
    let end = WaitForSingleObjectEx(its, 0, 0);
    say!("{}: {:#x} error {}", question, end, GetLastError());
}
unsafe extern "system" fn another(its: *mut c_void) -> u32 {
    takes("  another thread takes it", its);
    lets_go("  another thread lets it go", its);
    0
}
unsafe fn runs(what: unsafe extern "system" fn(*mut c_void) -> u32, with: *mut c_void) {
    let thread = CreateThread(null(), 0, Some(what), with, 0, null_mut());
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
}
unsafe fn mutexes() {
    let its = makes("a mutex without a name", 0, null());
    lets_go("  let it go, and nobody has it", its);
    takes("  take it", its);
    takes("  take it again", its);
    runs(another, its);
    lets_go("  let it go", its);
    runs(another, its);
    lets_go("  let it go again", its);
    lets_go("  and once more", its);
    runs(another, its);
    CloseHandle(its);
    let its = makes("one that its maker has", 1, null());
    runs(another, its);
    lets_go("  let it go", its);
    lets_go("  and again", its);
    CloseHandle(its);

    let name = s!("Local\\carrick_rust_names");
    let first = makes("one with a name", 0, name);
    let second = makes("  the same name once more", 1, name);
    say!("  it's another handle: {}", first != second);
    takes("  take it by the first handle", first);
    runs(another, second);
    lets_go("  let it go by the second", second);
    lets_go("  and again by the first", first);
    CloseHandle(first);
    let third = makes("  the first handle is closed, the name again", 0, name);
    CloseHandle(second);
    CloseHandle(third);
    let its = makes("  all are closed, the name again", 0, name);
    CloseHandle(its);
    let its = makes("  in other letters", 0, s!("LOCAL\\CARRICK_RUST_NAMES"));
    let other = makes("  and as before beside it", 0, name);
    CloseHandle(other);
    CloseHandle(its);
    makes(
        "a name with a backslash too many",
        0,
        s!("Local\\carrick\\rust"),
    );
    let its = makes("no letters", 0, s!(""));
    CloseHandle(its);
    let event = CreateEventW(null(), 0, 0, null());
    lets_go("let go of an event", event);
    lets_go("let go of null", null_mut());
}
unsafe fn registers() {
    #[repr(align(16))]
    struct Place(CONTEXT);
    let mut place: Place = zeroed();
    let its = &mut place.0;
    let kept: u64;
    let (before, after, sp): (u64, u64, u64);
    core::arch::asm!(
        "mov r12, 0x1212121212121212",
        "lea r13, [rip + 2f]",
        "lea r14, [rip + 3f]",
        "mov r15, rsp",
        "and rsp, -16",
        "sub rsp, 32",
        "lea rax, [rsp]",
        "2: call {capture}",
        "3: mov rdi, rsp",
        "mov rsp, r15",
        capture = sym RtlCaptureContext,
        out("rdi") sp,
        in("rcx") its as *mut CONTEXT,
        out("r12") kept,
        out("r13") before,
        out("r14") after,
        out("r15") _,
        clobber_abi("system"),
    );
    say!("its own registers: flags {:#x}", its.ContextFlags);
    say!(
        "  it goes on behind the call: {}, and not at it: {}",
        its.Rip == after,
        its.Rip != before
    );
    say!(
        "  the stack pointer is as after the call: {}, or as in it: {}",
        its.Rsp == sp,
        its.Rsp == sp - 8
    );
    say!(
        "  r12 is there: {} and stays: {}",
        its.R12 == 0x1212_1212_1212_1212,
        kept == 0x1212_1212_1212_1212
    );
    say!(
        "  mxcsr {:#x} and {:#x}",
        its.MxCsr,
        its.Anonymous.FltSave.MxCsr
    );
    say!(
        "  segments: cs {:#x} ss {:#x} ds {:#x} gs {:#x}",
        its.SegCs,
        its.SegSs,
        its.SegDs,
        its.SegGs
    );
}
unsafe fn reads(question: &str, from: HANDLE, to: *mut u8, len: u32, place: *mut IO_STATUS_BLOCK) {
    let status = NtReadFile(
        from,
        null_mut(),
        None,
        null(),
        place,
        to.cast(),
        len,
        null(),
        null(),
    );
    say!("{}: {:#x}", question, status);
    if !place.is_null() && place as usize != NOWHERE {
        say!(
            "  its status {:#x} and count {}",
            (*place).Anonymous.Status,
            (*place).Information as isize
        );
        (*place).Anonymous.Status = 0x77;
        (*place).Information = 77;
    }
}
unsafe fn a_read() {
    let mut place: IO_STATUS_BLOCK = zeroed();
    place.Anonymous.Status = 0x77;
    place.Information = 77;
    let place = &raw mut place;
    let nowhere = NOWHERE as *mut u8;
    let mut bytes = [0x2du8; 16];
    let to = bytes.as_mut_ptr();
    let (mut from, mut into) = (null_mut(), null_mut());
    CreatePipe(&mut from, &mut into, null(), 0);
    let mut count = 0;
    // More than all of these reads could take, so none of them can wait.
    let text = b"a text that is longer than what all of the reads take together, whatever each of them does";
    WriteFile(
        into,
        text.as_ptr(),
        text.len() as u32,
        &mut count,
        null_mut(),
    );
    reads("a read of 4 bytes", from, to, 4, place);
    reads("  of no bytes", from, to, 0, place);
    reads("  to a place that isn't there", from, nowhere, 4, place);
    reads(
        "  its status goes where nothing is",
        from,
        to,
        4,
        nowhere.cast(),
    );
    reads("  both", from, nowhere, 4, nowhere.cast());
    reads("  no place for its status", from, to, 4, null_mut());
    reads("  from the end that is for writing", into, to, 4, place);
    reads("  from null", null_mut(), to, 4, place);
    reads(
        "  from null, to a place that isn't there",
        null_mut(),
        nowhere,
        4,
        place,
    );
    reads("  of 16 bytes", from, to, 16, place);
    say!(
        "  the bytes: `{}`",
        core::str::from_utf8(&bytes).unwrap_or("?")
    );
    CloseHandle(into);
    for _ in 0..text.len() / 16 {
        NtReadFile(
            from,
            null_mut(),
            None,
            null(),
            place,
            to.cast(),
            16,
            null(),
            null(),
        );
    }
    (*place).Anonymous.Status = 0x77;
    (*place).Information = 77;
    say!("nobody writes any more");
    reads("  and nothing is left", from, to, 16, place);
    reads("  of no bytes", from, to, 0, place);
    reads("  to a place that isn't there", from, nowhere, 4, place);
    CloseHandle(from);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        mutexes();
        registers();
        a_read();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

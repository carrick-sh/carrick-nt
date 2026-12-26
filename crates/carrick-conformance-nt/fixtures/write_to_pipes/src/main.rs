//! What does `NtWriteFile` answer for a pipe that nobody reads any more, for the end that is only for reading, and for a write of nothing?
//!
//! Our own `kernel32` can't make a pipe, so only Windows runs this one. Its answers say what our kernel has to answer.
//!
//! One line for each question, in hexadecimal: the answer, and both members of the status block. `aaaaaaaa` is what the program had
//! written there before.
#![no_std]
#![no_main]

use core::{
    ffi::c_void,
    panic::PanicInfo,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE},
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE},
        Pipes::CreatePipe,
        Threading::ExitProcess,
    },
};

/// No program has anything in its first 64 KiB: `VirtualAlloc`, "null-pointer assignments".
const NOWHERE: usize = 0x1000;

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    let line = b"written\r\n";
    let (good, len) = (line.as_ptr(), line.len() as u32);
    let bad = NOWHERE as *const u8;
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let (mut reads, mut writes) = (null_mut(), null_mut());
        if CreatePipe(&mut reads, &mut writes, null(), 0) == 0 {
            ExitProcess(1)
        }
        asks(out, b"a pipe", writes, good, len);
        asks(out, b"nothing", writes, good, 0);
        asks(out, b"no such buffer", writes, bad, len);
        asks(out, b"the end for reading", reads, good, len);
        asks(
            out,
            b"the end for reading, and no such buffer",
            reads,
            bad,
            len,
        );
        CloseHandle(reads);
        asks(out, b"nobody reads", writes, good, len);
        asks(out, b"nobody reads, and nothing", writes, good, 0);
        asks(out, b"nobody reads, and no such buffer", writes, bad, len);

        // What `WriteFile` makes of it.
        let mut written = UNTOUCHED;
        let done = WriteFile(writes, good, len, &mut written, null_mut());
        let why = GetLastError();
        hex(out, b"WriteFile when nobody reads: ", done as u32);
        hex(out, b", error ", why);
        hex(out, b", written ", written);
        write(out, b"\r\n");
        CloseHandle(writes);
        asks(out, b"a closed handle", writes, good, len);
        ExitProcess(0)
    }
}

/// `NtWriteFile`, as its page declares it.
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtWriteFile(
        file: HANDLE,
        event: HANDLE,
        apc_routine: *const c_void,
        apc_context: *const c_void,
        status: *mut StatusBlock,
        buffer: *const u8,
        length: u32,
        offset: *const i64,
        key: *const u32,
    ) -> u32;
}
/// `IO_STATUS_BLOCK`. A status is 4 bytes, and the first member is as long as a pointer.
#[repr(C)]
struct StatusBlock {
    status: u32,
    rest: u32,
    information: u64,
}
/// Nobody else writes such a thing there.
const UNTOUCHED: u32 = 0xaaaa_aaaa;

/// Makes the call, and prints what it has answered and what is in the status block then.
unsafe fn asks(out: HANDLE, name: &[u8], file: HANDLE, buffer: *const u8, length: u32) {
    let mut block = StatusBlock {
        status: UNTOUCHED,
        rest: 0,
        information: UNTOUCHED.into(),
    };
    let its = &raw mut block;
    let answer = NtWriteFile(
        file,
        null_mut(),
        null(),
        null(),
        its,
        buffer,
        length,
        null(),
        null(),
    );
    write(out, name);
    hex(out, b": ", answer);
    hex(out, b", block ", (&raw const block.status).read_volatile());
    hex(
        out,
        b" ",
        (&raw const block.information).read_volatile() as u32,
    );
    write(out, b"\r\n")
}
unsafe fn hex(out: HANDLE, before: &[u8], value: u32) {
    let mut digits = *b"00000000";
    for (n, digit) in digits.iter_mut().enumerate() {
        let half = (value >> (28 - 4 * n)) as u8 & 15;
        *digit = half + if half < 10 { b'0' } else { b'a' - 10 };
    }
    write(out, before);
    write(out, &digits)
}
unsafe fn write(out: HANDLE, bytes: &[u8]) {
    let mut written = 0;
    WriteFile(
        out,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut written,
        null_mut(),
    );
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

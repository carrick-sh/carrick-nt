//! Which status does `NtWriteFile` answer with if something is wrong, in which order does it look, and does it write the status block
//! then? Its page names a few codes and says none of that.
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
    Foundation::HANDLE,
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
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
    // It looks like a handle, and nobody has given it out.
    let nobodys = 0x7ff0 as HANDLE;
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let input = GetStdHandle(STD_INPUT_HANDLE);
        asks(out, b"all is well", out, good, len);
        asks(out, b"no handle", null_mut(), good, len);
        asks(out, b"nobody's handle", nobodys, good, len);
        asks(out, b"the input", input, good, len);
        asks(out, b"no such buffer", out, bad, len);
        asks(
            out,
            b"nobody's handle and no such buffer",
            nobodys,
            bad,
            len,
        );
        asks(out, b"the input and no such buffer", input, bad, len);
        asks(out, b"nothing", out, good, 0);
        asks(out, b"nothing, and no such buffer", out, bad, 0);
        asks(out, b"nothing, and nobody's handle", nobodys, good, 0);

        // Without a place for the status block. Do the bytes go out?
        let block = NOWHERE as *mut StatusBlock;
        let answer = NtWriteFile(
            out,
            null_mut(),
            null(),
            null(),
            block,
            good,
            len,
            null(),
            null(),
        );
        hex(out, b"no such block: ", answer);
        write(out, b"\r\n");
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

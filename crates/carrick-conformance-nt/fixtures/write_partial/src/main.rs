//! What does `NtWriteFile` do when only the first part of the buffer is mapped and the rest is not?
//! Does it fail with `STATUS_ACCESS_VIOLATION` before writing any byte, or do the mapped bytes go out first?
//!
//! Our own `kernel32` has no `VirtualAlloc` or `CreatePipe`, so only Windows runs this one.
//!
//! One line for each question, in hexadecimal: the answer, and both members of the status block.
//! `aaaaaaaa` is what the program had written there before.
#![no_std]
#![no_main]

use core::{
    ffi::c_void,
    panic::PanicInfo,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE},
        Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE},
        Pipes::{CreatePipe, PeekNamedPipe},
        Threading::ExitProcess,
    },
};

const PAGE: usize = 0x1000;

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);

        // Reserve two contiguous pages and commit only the first, so `base + PAGE` is unmapped.
        let base = VirtualAlloc(null(), 2 * PAGE, MEM_RESERVE, PAGE_NOACCESS);
        if base.is_null() {
            ExitProcess(1);
        }
        if VirtualAlloc(base, PAGE, MEM_COMMIT, PAGE_READWRITE).is_null() {
            ExitProcess(2);
        }

        let page0 = base as *mut u8;
        let mut i = 0;
        while i < PAGE {
            page0.add(i).write(b'A');
            i += 1;
        }
        let marker = b"PARTIAL!\r\n";
        let tail = page0.add(PAGE - marker.len());
        let mut j = 0;
        while j < marker.len() {
            tail.add(j).write(marker[j]);
            j += 1;
        }

        // 1. 10 mapped bytes followed by 6 unmapped bytes, to stdout.
        asks(out, b"partial 10+6", out, tail, 16);

        // 2. One full mapped page followed by 1 unmapped byte, to stdout.
        asks(out, b"partial 4096+1", out, page0, (PAGE + 1) as u32);

        // 3. Same on a fresh pipe, checking how many bytes actually entered the pipe.
        let (mut reads, mut writes) = (null_mut(), null_mut());
        if CreatePipe(&mut reads, &mut writes, null(), 0) == 0 {
            ExitProcess(3);
        }
        asks(out, b"pipe partial 10+6", writes, tail, 16);
        let mut avail: u32 = UNTOUCHED;
        let _ = PeekNamedPipe(reads, null_mut(), 0, null_mut(), &mut avail, null_mut());
        hex(out, b"pipe avail after 10+6: ", avail);
        write(out, b"\r\n");

        asks(out, b"pipe partial 4096+1", writes, page0, (PAGE + 1) as u32);
        avail = UNTOUCHED;
        let _ = PeekNamedPipe(reads, null_mut(), 0, null_mut(), &mut avail, null_mut());
        hex(out, b"pipe avail after 4096+1: ", avail);
        write(out, b"\r\n");

        CloseHandle(writes);
        CloseHandle(reads);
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

//! Reads address 0, and has nobody who would handle that. With which code does its process end, and does anybody say something on its
//! error output?
#![no_std]
#![no_main]

use core::{arch::asm, panic::PanicInfo, ptr::null_mut};
use windows_sys::Win32::{
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE},
        Threading::ExitProcess,
    },
};

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    let line = b"it reads address 0\r\n";
    let mut written = 0;
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        WriteFile(
            out,
            line.as_ptr(),
            line.len() as u32,
            &mut written,
            null_mut(),
        );
        // Not a pointer of Rust's: the compiler may do anything with one that is 0.
        asm!("mov eax, dword ptr [{}]", in(reg) 0u64, out("eax") _);
        ExitProcess(1)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

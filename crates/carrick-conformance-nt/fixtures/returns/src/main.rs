//! Returns 7 from its entry point, and calls nobody to end. Does its process end with 7? Microsoft's pages say so for `main`, which has a
//! C library around it, and not for an entry point.
#![no_std]
#![no_main]

use core::{panic::PanicInfo, ptr::null_mut};
use windows_sys::Win32::{
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE},
        Threading::ExitProcess,
    },
};

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> u32 {
    let line = b"it returns 7\r\n";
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
    }
    7
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

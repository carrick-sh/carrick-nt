//! Ends with a code that needs all 32 bits, and more than the 8 that Linux keeps. "The exit code for the process and all threads" is a
//! UINT: `ExitProcess`.
#![no_std]
#![no_main]

use core::panic::PanicInfo;
use windows_sys::Win32::System::Threading::ExitProcess;

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe { ExitProcess(0x1234_5678) }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

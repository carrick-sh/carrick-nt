//! Clean-room in-guest user32.dll for Carrick NT. There are no windows here, and nobody to look at one.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{Teb, Win32Error};
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// Says that nobody has written it. So does the Windows of our recordings, a server without windows: 0, and error 120 (`first_calls.json`).
///
/// Who calls it: libuv asks as it starts how Windows was started (`SM_CLEANBOOT`), and takes the 0 for "as always" (`deps/uv/src/win` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetSystemMetrics function
#[no_mangle]
pub extern "system" fn GetSystemMetrics(_which: i32) -> i32 {
    // SAFETY: each thread begins with its block there.
    unsafe {
        let block: *mut Teb;
        core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags));
        (*block).last_error = Win32Error::CALL_NOT_IMPLEMENTED
    }
    0
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

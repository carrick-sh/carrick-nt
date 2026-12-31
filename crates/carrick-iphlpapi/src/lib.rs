//! Clean-room in-guest iphlpapi.dll for Carrick NT: which network adapters there are. There is no network yet, and so there is none.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, Teb, Win32Error};
use carrick_nt_user::{adapters, last_error_after};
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

/// Says that no adapter has been found. Nothing is written, neither to the room nor to its length. The error is what it gives back. The last error is 0 after a good
/// question, and stays as it was after a wrong one.
///
/// Who calls it: c-ares looks for the servers of names as Node's `dns` is loaded (`get_DNS_Windows` in `deps/cares/src/lib/ares_sysconfig_win.c`), and goes on
/// without. libuv lists the adapters for `os.networkInterfaces()`, and takes this error for an empty list (`uv_interface_addresses` in
/// `deps/uv/src/win/util.c`, both in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetAdaptersAddresses function
#[no_mangle]
pub extern "system" fn GetAdaptersAddresses(
    family: u32,
    _flags: u32,
    _reserved: GuestVa,
    _to: GuestVa,
    len: GuestVa,
) -> Win32Error {
    let its = adapters(family, len);
    if let Some(last) = last_error_after(its) {
        // SAFETY: each thread begins with its block there.
        unsafe {
            let block: *mut Teb;
            core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags));
            (*block).last_error = last
        }
    }
    its
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

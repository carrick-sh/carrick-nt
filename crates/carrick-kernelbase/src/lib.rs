//! Clean-room in-guest kernelbase.dll for Carrick NT. Programs in Rust find here how a thread sleeps on an address.
//!
//! They ask for `api-ms-win-core-synch-l1-2-0.dll`, and that is another name for this library (`carrick_nt_user::is_a_set`). On Windows it also has
//! most of what `kernel32.dll` has. Here that is only in `kernel32.dll`.
//!
//! **A function is exported only if real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, NtStatus, Win32Error};
use carrick_nt_user::Width;
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_watch(address: GuestVa, was: u64, len: u32, milliseconds: u32) -> NtStatus;
    fn carrick_wake_watchers(address: GuestVa, all: u32) -> NtStatus;
}
#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn SetLastError(error: Win32Error);
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// Sleeps for as long as the value at `address` is the one at `was`, or until the time is over. Only another thread that says so ends the sleep, and not
/// the change by itself. It may end for no reason, so whoever calls this looks again.
///
/// Citations:
/// - Microsoft Learn: WaitOnAddress function
///
/// # Safety
/// The first value has to be there, and as many bytes of the second.
#[no_mangle]
pub unsafe extern "system" fn WaitOnAddress(
    address: GuestVa,
    was: *const u8,
    len: usize,
    milliseconds: u32,
) -> i32 {
    let width = match Width::of(len) {
        Ok(width) => width,
        Err(why) => {
            SetLastError(why);
            return 0;
        }
    };
    // If the value isn't there, that's an exception, as on Windows (`address_rules-value-nowhere.json`). The kernel would only have an error for it.
    let watched = address.as_u64() as *const u8;
    let last = usize::from(width.bytes()).saturating_sub(1);
    for at in [watched, watched.wrapping_add(last)] {
        #[expect(
            clippy::disallowed_methods,
            reason = "the program's own address, and only its fault counts"
        )]
        let _: u8 = at.read_volatile();
    }
    let mut its = 0u64;
    for nth in (0..width.bytes()).rev() {
        its = its << 8 | u64::from(*was.add(nth.into()));
    }
    match Win32Error::of(carrick_watch(
        address,
        its,
        width.bytes().into(),
        milliseconds,
    )) {
        None => 1,
        Some(why) => {
            // Here a time that is over has another number than after `WaitForSingleObject`.
            let is_late = why == Win32Error::WAIT_TIMEOUT;
            SetLastError(if is_late { Win32Error::TIMEOUT } else { why });
            0
        }
    }
}
/// The one that has slept there for the longest time looks again.
///
/// Citations:
/// - Microsoft Learn: WakeByAddressSingle function
///
/// # Safety
/// It touches nothing of the program's. The address needn't be there any more.
#[no_mangle]
pub unsafe extern "system" fn WakeByAddressSingle(address: GuestVa) {
    // Nobody hears why not.
    let _ = carrick_wake_watchers(address, 0);
}
/// All that sleep there look again.
///
/// Citations:
/// - Microsoft Learn: WakeByAddressAll function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn WakeByAddressAll(address: GuestVa) {
    let _ = carrick_wake_watchers(address, 1);
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

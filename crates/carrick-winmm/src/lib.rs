//! Clean-room in-guest winmm.dll for Carrick NT. There is no sound and no joystick here, only a clock.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_tell_time(to: *mut [u64; 2]);
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// How many milliseconds the machine has run. After 2^32 of them, about 50 days, it begins again.
///
/// Who calls it: V8, for the time of day between two looks at the wall clock (`Clock` in `deps/v8/src/base/platform/time.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: timeGetTime function
#[no_mangle]
pub extern "system" fn timeGetTime() -> u32 {
    let mut both = [0; 2];
    // SAFETY: there is room for both.
    unsafe { carrick_tell_time(&mut both) }
    let [run, _] = both;
    (run / 10_000) as u32
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

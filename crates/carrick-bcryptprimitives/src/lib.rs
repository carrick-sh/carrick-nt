//! Clean-room in-guest bcryptprimitives.dll for Carrick NT. Programs in Go and in Rust get their random bytes here.
//!
//! **A function is exported only if real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_wire::bytes_of;
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_give_random(to: *mut [u64; 2]);
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// Fills all of it with random bytes that nobody else gets, and always says yes.
///
/// Our kernel gives 16 at a time, in registers. So if a place isn't there, that's an exception of the program's, as with any write.
///
/// Citations:
/// - Microsoft Learn: ProcessPrng function
///
/// # Safety
/// The place for so many bytes has to be there.
#[no_mangle]
pub unsafe extern "system" fn ProcessPrng(to: *mut u8, count: usize) -> i32 {
    let mut done = 0;
    while done < count {
        let mut some = [0u64; 2];
        carrick_give_random(&mut some);
        for its in bytes_of(&some).iter().take(count - done) {
            *to.add(done) = *its;
            done += 1;
        }
    }
    1
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

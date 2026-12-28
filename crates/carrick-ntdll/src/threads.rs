//! Where a program begins, and where its thread finds its block. A program can't make other threads yet.
use carrick_nt_abi::{NtServiceId, OurParameters, Peb, RtlUserProcessParameters, Teb};
use core::arch::asm;

/// The block of this thread.
pub(crate) fn block() -> *mut Teb {
    let its: *mut Teb;
    // SAFETY: each thread begins with its block there.
    unsafe {
        asm!("mov {}, gs:[0x30]", out(reg) its, options(pure, readonly, nostack, preserves_flags))
    }
    its
}
/// What our loader has written for our libraries. Nobody changes it.
pub(crate) fn our_parameters() -> *const OurParameters {
    // SAFETY: our loader has filled both blocks.
    unsafe {
        let process = (*block()).process_environment_block.as_u64() as *const Peb;
        let parameters = (*process).process_parameters.as_u64() as *const RtlUserProcessParameters;
        &raw const (*parameters).ours
    }
}
/// The first thread begins here, with the program's entry point and with its own number. Its block is there already, but for the number.
///
/// **If the entry point returns, only this thread ends.** The process goes on for as long as it has others, and ends with 0 if they are gone.
/// On real Windows, a program that returned 7 ended with 0 too, but only after up to two and a half minutes (`returns.json`). Why, nobody knows:
/// maybe Windows had started threads of its own there, and they were the last ones. We have none, so there is nobody to wait for.
///
/// # Safety
/// Only our kernel starts here, once for each process.
#[no_mangle]
unsafe extern "system" fn carrick_process_start(
    entry: unsafe extern "system" fn() -> u32,
    number: u64,
) -> ! {
    // SAFETY: the block is there, and nobody else knows it yet.
    unsafe {
        (*block()).number = number;
        entry();
    }
    exit_thread(0)
}

/// This thread ends, and nobody else.
///
/// Bare: a code. Only the program knows what it means.
fn exit_thread(code: u32) -> ! {
    // SAFETY: the thread ends, and nothing of its stack is needed.
    unsafe {
        asm!(
            "syscall",
            "ud2",
            in("eax") NtServiceId::EndsThread.as_u32(),
            in("r10") u64::from(code),
            options(noreturn),
        )
    }
}

//! Clean-room in-guest NTDLL.dll for Carrick NT.
//!
//! Citations:
//! - docs/design/ntdll-bootstrap.md Section 2.3: "The Carrick NT Hypercall / System Call Contract"
//! - Microsoft Learn: WDK Native APIs (NtWriteFile, NtTerminateProcess)
//! - Clean-Room Rules: No Wine/ReactOS, no leaked Microsoft code.
//!
//! **A function is exported only if real Windows has been asked about it.** What begins with `carrick_` is our own, for our kernel and our
//! other library, and Windows has nothing with that name. A test reads the exports of the built file: `every_export_has_its_question`.

#![no_std]

use carrick_nt_abi::{exception::Told, GuestVa, IoStatusBlock, NtHandle, NtStatus};
use core::panic::PanicInfo;

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// Issues Carrick NT syscall 2 (`NtWriteFile`).
///
/// On x86_64 Microsoft calling convention:
/// - `rcx`: `file_handle` -> moved to `r10` for `syscall`
/// - `rdx`: `event`
/// - `r8`: `apc_routine`
/// - `r9`: `apc_context`
/// - `[rsp + 0x28]`: `io_status_block`
/// - `[rsp + 0x30]`: `buffer`
/// - `[rsp + 0x38]`: `length`
/// - `[rsp + 0x40]`: `byte_offset`
/// - `[rsp + 0x48]`: `key`
/// - `eax`: holds Carrick `NtServiceId::NtWriteFile` (2)
///
/// # Safety
/// Caller must ensure guest memory pointers and buffer ranges are valid.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn NtWriteFile(
    _file_handle: NtHandle,
    _event: NtHandle,
    _apc_routine: GuestVa,
    _apc_context: GuestVa,
    _io_status_block: *mut IoStatusBlock,
    _buffer: *const u8,
    _length: u32,
    _byte_offset: GuestVa,
    _key: *const u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 2", // NtServiceId::NtWriteFile
        "syscall",
        "ret",
    );
}

/// Issues Carrick NT syscall 1 (`NtTerminateProcess`).
///
/// On x86_64 Microsoft calling convention:
/// - `rcx`: `process_handle` -> moved to `r10` for `syscall`
/// - `rdx`: `exit_status`
/// - `eax`: holds Carrick `NtServiceId::NtTerminateProcess` (1)
///
/// # Safety
/// Terminates execution of the target process.
#[unsafe(naked)]
unsafe extern "system" fn terminate_process(
    _process_handle: NtHandle,
    _exit_status: NtStatus,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 1", // NtServiceId::NtTerminateProcess
        "syscall",
        "ret",
    );
}

/// Ends this process with this code. `ExitProcess` in our `kernel32` calls it.
///
/// # Safety
/// Terminates the calling process and does not return.
#[no_mangle]
pub unsafe extern "system" fn carrick_exit_process(exit_status: u32) -> ! {
    let _ = terminate_process(NtHandle::CURRENT_PROCESS, NtStatus::from_raw(exit_status));
    loop {
        core::arch::asm!("pause", options(nomem, nostack));
    }
}

/// Carrick-specific process start entry point.
///
/// Entered by Carrick's NT personality kernel with the mapped PE image's
/// `AddressOfEntryPoint` and process parameter context.
///
/// What we do: when `entry_point` returns, we end the process immediately with
/// exit code `0` (discarding its return value).
///
/// Why: on real Windows Server 2025 (`tests/oracle/receipts/returns.json`),
/// returning `7` from the entry point did not end the process immediately with
/// `7`; the process ended with `0` after up to two and a half minutes. We have
/// only one thread and cannot wait minutes, so we end immediately with `0`.
///
/// What isn't known: why real Windows waited before ending with `0`. One
/// hypothesis is that returning from the entry point only terminates the main
/// thread and the process waits for threads that Windows itself had started;
/// that is unproven.
///
/// # Safety
/// Caller must ensure `entry_point` points to executable code or is None.
#[no_mangle]
pub unsafe extern "system" fn carrick_process_start(
    entry_point: Option<unsafe extern "system" fn() -> u32>,
    _context: usize,
) -> ! {
    if let Some(entry) = entry_point {
        let _ = entry();
    }
    carrick_exit_process(0);
}

/// One of the program's instructions has failed, and the kernel has written a [`Told`](carrick_nt_abi::exception::Told) at the stack
/// pointer, which `rcx` has too. Nobody asks the program's handlers yet, so the process ends with the exception's code.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn carrick_exception(_told: *const Told) -> ! {
    core::arch::naked_asm!(
        "mov r10d, dword ptr [rcx]",
        "mov eax, 5", // NtServiceId::NobodyTookIt
        "syscall",
        "ud2",
    );
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe {
        carrick_exit_process(1);
    }
}

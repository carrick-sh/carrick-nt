//! Clean-room in-guest KERNEL32.dll for Carrick NT.
//!
//! Citations:
//! - docs/design/ntdll-bootstrap.md Section 2.3 & 3.8: Standard Handles & Console Initialization
//! - Microsoft Learn: Win32 Console & Process APIs (GetStdHandle, WriteFile, ExitProcess)
//! - Microsoft Learn: winternl.h (PEB, RTL_USER_PROCESS_PARAMETERS)
//! - Clean-Room Rules: No Wine/ReactOS, no leaked Microsoft code.
//!
//! **A function is exported only if real Windows has been asked about it.** A program that wants another one doesn't start, and hears its
//! name. A test reads the exports of the built file: `every_export_has_its_question`.

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, IoStatusBlock, NtHandle, NtStatus, Peb, RtlUserProcessParameters};
use core::panic::PanicInfo;

// The compiler makes what the linker needs for this by itself.
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtWriteFile(
        file_handle: NtHandle,
        event: NtHandle,
        apc_routine: GuestVa,
        apc_context: GuestVa,
        io_status_block: *mut IoStatusBlock,
        buffer: *const u8,
        length: u32,
        byte_offset: GuestVa,
        key: *const u32,
    ) -> NtStatus;

    fn carrick_exit_process(exit_status: u32) -> !;
    fn carrick_end_process(process: NtHandle, exit_status: u32) -> NtStatus;
    fn carrick_add_handler(is_first: u32, at_the_front: u32, handler: GuestVa) -> GuestVa;
    fn carrick_remove_handler(is_first: u32, handle: GuestVa) -> u32;
    fn carrick_set_filter(filter: GuestVa) -> GuestVa;
}
// `in_ntdll` jumps to these. Nobody calls them from here, so their arguments are left out.
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_raise();
    fn carrick_unwind();
    fn carrick_function_entry();
    fn carrick_step_up();
}

// Where a library begins and ends, for the linker, and what the compiler calls to copy memory. They are assembler because a Rust function
// with a name of its own would be exported too, and no program may call these.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
    // `rcx` is where it goes, `rdx` where it comes from, `r8` how many bytes. It returns `rcx`.
    ".globl memcpy",
    "memcpy:",
    "mov rax, rcx",
    "2: test r8, r8",
    "jz 3f",
    "dec r8",
    "mov r9b, [rdx + r8]",
    "mov [rcx + r8], r9b",
    "jmp 2b",
    "3: ret",
);

/// Win32 Standard Handle IDs
pub const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6; // ((DWORD)-10)
pub const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // ((DWORD)-11)
pub const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4; // ((DWORD)-12)

/// Retrieves a handle to the specified standard device (standard input, output, or error).
///
/// Citations:
/// - Microsoft Learn: GetStdHandle function
/// - Where the handles lie is ours: `carrick_nt_abi::OurParameters`
///
/// Implementation reads `PEB.ProcessParameters` via `GS:[0x60]` and returns the corresponding handle.
///
/// # Safety
/// Requires valid `GS` base pointer initialized to current thread's TEB.
#[no_mangle]
pub unsafe extern "system" fn GetStdHandle(n_std_handle: u32) -> NtHandle {
    // 1. Read PEB pointer from GS:[0x60] per Microsoft x64 software conventions
    let peb: *const Peb;
    core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(pure, nomem, nostack));

    if peb.is_null() {
        return NtHandle::INVALID;
    }

    // 2. Read ProcessParameters pointer from PEB
    let proc_params = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
    if proc_params.is_null() {
        return NtHandle::INVALID;
    }

    // 3. Read handle from typed RTL_USER_PROCESS_PARAMETERS struct
    match n_std_handle {
        STD_INPUT_HANDLE => (*proc_params).ours.standard_input,
        STD_OUTPUT_HANDLE => (*proc_params).ours.standard_output,
        STD_ERROR_HANDLE => (*proc_params).ours.standard_error,
        _ => NtHandle::INVALID,
    }
}

/// Retrieves the command-line string for the current process.
///
/// Citations:
/// - Microsoft Learn: GetCommandLineW function
///   https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-getcommandlinew
/// - winternl.h / Microsoft Learn: RTL_USER_PROCESS_PARAMETERS.CommandLine
///
/// Returns a pointer to the UTF-16 command-line string buffer in `PEB->ProcessParameters->CommandLine`.
///
/// # Safety
/// Requires valid `GS` base pointer initialized to current thread's TEB.
#[no_mangle]
pub unsafe extern "system" fn GetCommandLineW() -> *const u16 {
    let peb: *const Peb;
    core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(pure, nomem, nostack));
    if peb.is_null() {
        return core::ptr::null();
    }

    let proc_params = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
    if proc_params.is_null() {
        return core::ptr::null();
    }

    (*proc_params).command_line.buffer.as_u64() as *const u16
}

/// The environment: names and values in UTF-16, each with a zero at its end, and one more zero at the end of all.
///
/// Where it lies is ours: `carrick_nt_abi::OurParameters`.
///
/// # Safety
/// Requires valid `GS` base pointer initialized to current thread's TEB.
unsafe fn environment() -> *const u16 {
    let peb: *const Peb;
    core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(pure, nomem, nostack));
    if peb.is_null() {
        return core::ptr::null();
    }

    let proc_params = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
    if proc_params.is_null() {
        return core::ptr::null();
    }

    (*proc_params).ours.environment.as_u64() as *const u16
}

/// All of a text up to its null.
///
/// # Safety
/// It has to be there for as long as the slice is used, and to have a null.
unsafe fn text<'a>(at: *const u16) -> &'a [u16] {
    let mut len = 0;
    while *at.add(len) != 0 {
        len += 1;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "a program's text is an address, and ends with a null"
    )]
    core::slice::from_raw_parts(at, len)
}

/// Retrieves the contents of the specified variable from the environment block of the calling process.
///
/// Citations:
/// - Microsoft Learn: GetEnvironmentVariableW function
///   https://learn.microsoft.com/en-us/windows/win32/api/processenv/nf-processenv-getenvironmentvariablew
///
/// Behavior:
/// - Case-insensitive match on variable name.
/// - If `lp_name` is found:
///   - If `n_size` is greater than the value length: copies value + null terminator to `lp_buffer`,
///     and returns the number of characters stored (excluding terminating null).
///   - If `n_size` is not large enough (including `n_size == 0` when probing size):
///     returns required buffer size in characters (including terminating null).
/// - If `lp_name` is not found or null: returns 0.
///
/// # Safety
/// Caller must ensure `lp_name` is a valid null-terminated UTF-16 string and `lp_buffer` is writable
/// for at least `n_size` UTF-16 elements.
#[no_mangle]
pub unsafe extern "system" fn GetEnvironmentVariableW(
    lp_name: *const u16,
    lp_buffer: *mut u16,
    n_size: u32,
) -> u32 {
    if lp_name.is_null() {
        return 0;
    }

    let env_ptr = environment();
    if env_ptr.is_null() {
        return 0;
    }

    let name = text(lp_name);
    if name.is_empty() {
        return 0;
    }

    // Scan double-null terminated environment block
    let mut curr = env_ptr;
    while *curr != 0 {
        let entry = text(curr);
        if let Some(eq_pos) = entry
            .iter()
            .enumerate()
            .position(|(i, &c)| i > 0 && c == b'=' as u16)
        {
            let var_name = &entry[..eq_pos];
            let var_val = &entry[eq_pos + 1..];

            if carrick_nt_abi::wire::eq_ignore_ascii_case_utf16(var_name, name) {
                let val_len = var_val.len() as u32;
                if n_size > val_len {
                    if !lp_buffer.is_null() {
                        #[expect(
                            clippy::disallowed_methods,
                            reason = "a program's buffer is an address and a length"
                        )]
                        core::ptr::copy_nonoverlapping(var_val.as_ptr(), lp_buffer, var_val.len());
                        *lp_buffer.add(var_val.len()) = 0;
                    }
                    return val_len;
                } else {
                    return val_len + 1;
                }
            }
        }

        curr = curr.add(entry.len() + 1);
    }

    0
}

/// Writes data to the specified file or input/output (I/O) device.
///
/// Forwards directly to NTDLL `NtWriteFile`.
///
/// # Safety
/// `lp_buffer` must point to readable memory of at least `n_number_of_bytes_to_write` bytes.
/// `lp_number_of_bytes_written` must be writable if non-null.
#[no_mangle]
pub unsafe extern "system" fn WriteFile(
    h_file: NtHandle,
    lp_buffer: *const u8,
    n_number_of_bytes_to_write: u32,
    lp_number_of_bytes_written: *mut u32,
    _lp_overlapped: *mut core::ffi::c_void,
) -> i32 {
    let mut iosb = IoStatusBlock::default();

    let status = NtWriteFile(
        h_file,
        NtHandle::NULL,
        GuestVa::NULL,
        GuestVa::NULL,
        &mut iosb,
        lp_buffer,
        n_number_of_bytes_to_write,
        GuestVa::NULL,
        core::ptr::null(),
    );

    if !lp_number_of_bytes_written.is_null() {
        *lp_number_of_bytes_written = iosb.information as u32;
    }

    if status.is_success() {
        1 // TRUE
    } else {
        0 // FALSE
    }
}

/// Ends the calling process and all its threads.
///
/// Forwards to `carrick_exit_process` in our `ntdll`.
///
/// # Safety
/// Immediately terminates process execution and never returns.
#[no_mangle]
pub unsafe extern "system" fn ExitProcess(u_exit_code: u32) -> ! {
    carrick_exit_process(u_exit_code);
}

/// Ends a process, and `GetCurrentProcess` says which one we mean.
///
/// Citations:
/// - Microsoft Learn: TerminateProcess function
///
/// # Safety
/// It can end the calling process.
#[no_mangle]
pub unsafe extern "system" fn TerminateProcess(process: NtHandle, exit_code: u32) -> i32 {
    carrick_end_process(process, exit_code).is_success().into()
}
/// The page says that it's a constant, and that it's -1 now.
///
/// Citations:
/// - Microsoft Learn: GetCurrentProcess function
#[no_mangle]
pub extern "system" fn GetCurrentProcess() -> NtHandle {
    NtHandle::CURRENT_PROCESS
}

/// Puts a handler into the list of those who are asked first.
///
/// Citations:
/// - Microsoft Learn: AddVectoredExceptionHandler function
///
/// # Safety
/// `handler` has to be one.
#[no_mangle]
pub unsafe extern "system" fn AddVectoredExceptionHandler(
    at_the_front: u32,
    handler: GuestVa,
) -> GuestVa {
    carrick_add_handler(1, at_the_front, handler)
}
/// Puts a handler into the list of those who hear that the program goes on.
///
/// Citations:
/// - Microsoft Learn: AddVectoredContinueHandler function
///
/// # Safety
/// `handler` has to be one.
#[no_mangle]
pub unsafe extern "system" fn AddVectoredContinueHandler(
    at_the_front: u32,
    handler: GuestVa,
) -> GuestVa {
    carrick_add_handler(0, at_the_front, handler)
}
/// Citations:
/// - Microsoft Learn: RemoveVectoredExceptionHandler function
///
/// # Safety
/// Whoever is taken out isn't asked any more.
#[no_mangle]
pub unsafe extern "system" fn RemoveVectoredExceptionHandler(handle: GuestVa) -> u32 {
    carrick_remove_handler(1, handle)
}
/// Citations:
/// - Microsoft Learn: RemoveVectoredContinueHandler function
///
/// # Safety
/// Whoever is taken out isn't asked any more.
#[no_mangle]
pub unsafe extern "system" fn RemoveVectoredContinueHandler(handle: GuestVa) -> u32 {
    carrick_remove_handler(0, handle)
}
/// Sets who is asked if nobody has handled an exception, and returns who was asked before.
///
/// Citations:
/// - Microsoft Learn: SetUnhandledExceptionFilter function
///
/// # Safety
/// `filter` has to be one, or null.
#[no_mangle]
pub unsafe extern "system" fn SetUnhandledExceptionFilter(filter: GuestVa) -> GuestVa {
    carrick_set_filter(filter)
}

// These only go on in our `ntdll`. With a jump, their arguments and their caller's registers stay as they are, and they have no frame that a
// search could come through.
macro_rules! in_ntdll {
    ($($(#[$text:meta])* $name:ident => $there:ident;)*) => {$(
        $(#[$text])*
        #[no_mangle]
        #[unsafe(naked)]
        pub unsafe extern "system" fn $name() {
            core::arch::naked_asm!(
                "jmp {there}",
                there = sym $there,
            )
        }
    )*};
}
in_ntdll! {
    /// Raises an exception: a code, flags, a count of arguments, and where they are.
    ///
    /// Citations:
    /// - Microsoft Learn: RaiseException function
    ///
    /// # Safety
    /// The arguments have to be there.
    RaiseException => carrick_raise;
    /// Leaves all frames up to one, and goes on there.
    ///
    /// Citations:
    /// - Microsoft Learn: RtlUnwindEx function
    ///
    /// # Safety
    /// It never returns, unless the program goes on right behind it.
    RtlUnwindEx => carrick_unwind;
    /// Finds the entry of the function that has an address.
    ///
    /// Citations:
    /// - Microsoft Learn: RtlLookupFunctionEntry function
    ///
    /// # Safety
    /// There has to be room for the image's address.
    RtlLookupFunctionEntry => carrick_function_entry;
    /// One step up from a frame.
    ///
    /// Citations:
    /// - Microsoft Learn: RtlVirtualUnwind function
    ///
    /// # Safety
    /// Everything that it's told about has to be there.
    RtlVirtualUnwind => carrick_step_up;
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe {
        ExitProcess(1);
    }
}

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

mod changes;
mod children;
mod environment;
mod fibers;
mod files;
mod go_asks;
mod heap;
mod items;
mod jobs;
mod libraries;
mod mutexes;
mod node_asks;
mod pipe_state;
mod pipes;
mod registered;
mod sections;
mod small;
mod starts;
mod texts;
mod uses;
mod words;

use carrick_nt_abi::{
    GuestVa, IoStatusBlock, MemoryInformation, NtHandle, NtStatus, OverlappedEntry, Peb,
    ProgramTimes, RtlUserProcessParameters, SystemInfo, Teb, ThreadSlots, ThreadTimes, Win32Error,
};
use carrick_nt_user::{guarantee, Change, ControlHandlers, ErrorMode, SecurityAttributes, Slots};
use core::panic::PanicInfo;
use files::{read_from, write_to, Overlapped};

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

    fn NtReadFile(
        file_handle: NtHandle,
        event: NtHandle,
        apc_routine: GuestVa,
        apc_context: GuestVa,
        io_status_block: *mut IoStatusBlock,
        buffer: *mut u8,
        length: u32,
        byte_offset: GuestVa,
        key: *const u32,
    ) -> NtStatus;
    fn carrick_exit_process(exit_status: u32) -> !;
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_end_process(process: NtHandle, exit_status: u32) -> NtStatus;
    fn carrick_add_handler(is_first: u32, at_the_front: u32, handler: GuestVa) -> GuestVa;
    fn carrick_remove_handler(is_first: u32, handle: GuestVa) -> u32;
    fn carrick_set_filter(filter: GuestVa) -> GuestVa;
    fn carrick_close(handle: NtHandle) -> NtStatus;
    fn carrick_wait(object: NtHandle, milliseconds: u32) -> NtStatus;
    fn carrick_wait_for_any(
        count: u32,
        handles: *const NtHandle,
        milliseconds: u32,
        to: *mut u32,
    ) -> NtStatus;
    fn carrick_sleep(milliseconds: u32) -> NtStatus;
    fn carrick_make_semaphore(count: i32, most: i32, to: *mut NtHandle) -> NtStatus;
    fn carrick_make_event(stays: u32, is_set: u32, to: *mut NtHandle) -> NtStatus;
    fn carrick_let_more_through(semaphore: NtHandle, more: i32, before: *mut u32) -> NtStatus;
    fn carrick_set_event(event: NtHandle, is_set: u32) -> NtStatus;
    fn carrick_make_mutex(
        is_owned: u32,
        name: *const u16,
        units: u32,
        is_global: u32,
        to: *mut NtHandle,
        was_there: *mut u32,
    ) -> NtStatus;
    fn carrick_let_mutex_go(mutex: NtHandle) -> NtStatus;
    fn carrick_make_timer(stays: u32, to: *mut NtHandle) -> NtStatus;
    fn carrick_set_timer(timer: NtHandle, first: i64, period: u32) -> NtStatus;
    fn carrick_stop_timer(timer: NtHandle) -> NtStatus;
    fn carrick_tell_time(to: *mut [u64; 2]);
    fn carrick_tell_machine(to: *mut [u64; 2]);
    fn carrick_tell_free_memory(to: *mut [u64; 2]);
    fn carrick_tell_handle(handle: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_copy_handle(
        handle: NtHandle,
        along: u32,
        has_others: u32,
        rights: u32,
        to: *mut NtHandle,
    ) -> NtStatus;
    fn carrick_mark_handle(handle: NtHandle, along: u32) -> NtStatus;
    fn carrick_tell_mark(handle: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_open_process(number: u32, rights: u32, to: *mut NtHandle) -> NtStatus;
    fn carrick_tell_process(process: NtHandle, to: *mut [u32; 2]) -> NtStatus;
    fn carrick_tell_times(process: NtHandle, to: *mut ProgramTimes) -> NtStatus;
    fn carrick_tell_thread_times(thread: NtHandle, to: *mut ThreadTimes) -> NtStatus;
    fn carrick_tell_priority(process: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_set_priority(process: NtHandle, class: u32) -> NtStatus;
    fn carrick_tell_thread_priority(thread: NtHandle, to: *mut i32) -> NtStatus;
    fn carrick_set_thread_priority(thread: NtHandle, to: i32) -> NtStatus;
    fn carrick_make_port(to: *mut NtHandle) -> NtStatus;
    fn carrick_bind_to_port(file: NtHandle, port: NtHandle, key: u64) -> NtStatus;
    fn carrick_put_packet(port: NtHandle, bytes: u32, key: u64, overlapped: GuestVa) -> NtStatus;
    fn carrick_take_packets(
        port: NtHandle,
        entries: *mut OverlappedEntry,
        room: u32,
        milliseconds: u32,
        to: *mut u32,
    ) -> NtStatus;
    fn carrick_make_thread(
        runs: GuestVa,
        argument: GuestVa,
        stack: u64,
        to: *mut [u64; 2],
        waits: u32,
    ) -> NtStatus;
    fn carrick_stop_thread(thread: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_let_thread_go(thread: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_tell_registers(thread: NtHandle, context: GuestVa) -> NtStatus;
    fn carrick_set_registers(thread: NtHandle, context: GuestVa) -> NtStatus;
    fn carrick_allocate(
        at: GuestVa,
        bytes: u64,
        how: u32,
        protection: u32,
        to: *mut GuestVa,
    ) -> NtStatus;
    fn carrick_free(at: GuestVa, bytes: u64, how: u32) -> NtStatus;
    fn carrick_protect(at: GuestVa, bytes: u64, protection: u32, old: GuestVa) -> NtStatus;
    fn carrick_tell_memory(at: GuestVa, to: GuestVa) -> NtStatus;
    fn carrick_exit_thread(code: u32) -> !;
    fn carrick_fail_fast(code: u32) -> !;
    fn carrick_tell_thread(thread: NtHandle, to: *mut [u32; 2]) -> NtStatus;
}
// `in_ntdll` jumps to these. Nobody calls them from here, so their arguments are left out.
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_capture();
    fn carrick_raise();
    fn carrick_unwind();
    fn carrick_function_entry();
    fn carrick_step_up();
}

// Where a library begins and ends, for the linker, and what the compiler calls for memory and texts. They are assembler because a Rust function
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
    // How long the text at `rcx` is, without its zero.
    ".globl strlen",
    "strlen:",
    "xor eax, eax",
    "2: cmp byte ptr [rcx + rax], 0",
    "je 3f",
    "inc rax",
    "jmp 2b",
    "3: ret",
    // 0 if the `r8` bytes at `rcx` and `rdx` are the same. If not, it's below or above 0, as the first of them that differs.
    ".globl memcmp",
    "memcmp:",
    "xor r9d, r9d",
    "2: cmp r9, r8",
    "je 3f",
    "movzx eax, byte ptr [rcx + r9]",
    "movzx r10d, byte ptr [rdx + r9]",
    "inc r9",
    "sub eax, r10d",
    "jz 2b",
    "ret",
    "3: xor eax, eax",
    "ret",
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
    lp_overlapped: *mut core::ffi::c_void,
) -> i32 {
    if !lp_overlapped.is_null() && pipes::has_a_name(h_file) {
        return pipes::goes_on(
            h_file,
            pipes::Does::Writes(lp_buffer),
            n_number_of_bytes_to_write,
            lp_number_of_bytes_written,
            lp_overlapped.cast(),
        );
    }
    if !lp_overlapped.is_null() {
        return write_to(
            h_file,
            lp_buffer,
            n_number_of_bytes_to_write,
            lp_number_of_bytes_written,
            lp_overlapped.cast(),
        );
    }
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

    says(status)
}

/// Reads what is there, and waits if there is nothing yet. 0 bytes are the end of a file, and no error.
///
/// Citations:
/// - Microsoft Learn: ReadFile function
///
/// # Safety
/// The buffer has to have so many bytes. The place for the count can be null.
#[no_mangle]
pub unsafe extern "system" fn ReadFile(
    file: NtHandle,
    buffer: *mut u8,
    len: u32,
    count: *mut u32,
    overlapped: *mut Overlapped,
) -> i32 {
    if !overlapped.is_null() {
        if pipes::has_a_name(file) {
            return pipes::goes_on(file, pipes::Does::Reads(buffer), len, count, overlapped);
        }
        return read_from(file, buffer, len, count, overlapped);
    }
    let mut block = IoStatusBlock::default();
    let none = GuestVa::NULL;
    let nobody = NtHandle::NULL;
    let key = core::ptr::null();
    let status = NtReadFile(file, nobody, none, none, &mut block, buffer, len, none, key);
    if !count.is_null() {
        gives(count, block.information as u32)
    }
    if status == NtStatus::STATUS_END_OF_FILE {
        return 1;
    }
    says(status)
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

/// Ends a process. It says no if whoever opened the handle hasn't asked for that right, and if the process has already ended.
///
/// Citations:
/// - Microsoft Learn: TerminateProcess function
///
/// # Safety
/// It can end the calling process.
#[no_mangle]
pub unsafe extern "system" fn TerminateProcess(process: NtHandle, exit_code: u32) -> i32 {
    says(carrick_end_process(process, exit_code))
}
/// A handle of the process with this number. A program finds itself, and those that it has started until they end.
///
/// Of the rights, only those to end it, to ask how urgent it is and to change that make a difference here. All the rest each handle may do.
///
/// Who calls it: libuv, for `os.getPriority()`, `os.setPriority()` and `process.kill()` with a number (`uv_os_getpriority` and `uv_os_setpriority` in
/// `deps/uv/src/win/util.c`, `uv_kill` in `deps/uv/src/win/process.c` in Node v26.15.1). Error 87 means there that nobody has the number.
///
/// Citations:
/// - Microsoft Learn: OpenProcess function, Process Security and Access Rights
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn OpenProcess(access: u32, inherits: i32, number: u32) -> NtHandle {
    let mut its = NtHandle::NULL;
    if says(carrick_open_process(number, access, &mut its)) != 0 && inherits != 0 {
        let _ = carrick_mark_handle(its, 1);
    }
    its
}
/// What a process has ended with, or 259 if it still runs.
///
/// Citations:
/// - Microsoft Learn: GetExitCodeProcess function
///
/// # Safety
/// `code` has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetExitCodeProcess(process: NtHandle, code: *mut u32) -> i32 {
    let mut its = [0; 2];
    let done = says(carrick_tell_process(process, &mut its));
    if done != 0 {
        code.write(its[0])
    }
    done
}
/// When a process began and ended, and how long it has had a CPU in the kernel and by itself. While it runs, its end is 0.
///
/// Who calls it: Go's `os/exec`, about each program that it has waited for. And libuv, about its own, for `process.cpuUsage()` and `process.resourceUsage()` (`uv_getrusage` in
/// `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetProcessTimes function, FILETIME structure
///
/// # Safety
/// All four places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetProcessTimes(
    process: NtHandle,
    began: *mut u64,
    ended: *mut u64,
    kernel: *mut u64,
    user: *mut u64,
) -> i32 {
    let mut its = ProgramTimes::default();
    let done = says(carrick_tell_times(process, &mut its));
    if done != 0 {
        gives(began, its.began);
        gives(ended, its.ended);
        gives(kernel, its.kernel);
        gives(user, its.user)
    }
    done
}
/// When a thread began and ended, and how long it has had a CPU in the kernel and by itself. While it runs, its end is 0.
///
/// Who calls it: libuv, for `process.threadCpuUsage()` (`uv_getrusage_thread` in `deps/uv/src/win/util.c` in Node v26.15.1), and V8
/// (`deps/v8/src/base/platform/platform-win32.cc`), each about its own thread.
///
/// Citations:
/// - Microsoft Learn: GetThreadTimes function, FILETIME structure
///
/// # Safety
/// All four places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetThreadTimes(
    thread: NtHandle,
    began: *mut u64,
    ended: *mut u64,
    kernel: *mut u64,
    user: *mut u64,
) -> i32 {
    let mut its = ThreadTimes::default();
    let done = says(carrick_tell_thread_times(thread, &mut its));
    if done != 0 {
        gives(began, its.times.began);
        gives(ended, its.times.ended);
        gives(kernel, its.times.kernel);
        gives(user, its.times.user)
    }
    done
}
/// How many cycles a thread has had, in the kernel and by itself: ticks of the CPU's own clock (`rdtsc`) while the thread had a CPU.
///
/// Who calls it: V8, for the time of a thread (`deps/v8/src/base/platform/time.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: QueryThreadCycleTime function
///
/// # Safety
/// The place has to be there.
#[no_mangle]
pub unsafe extern "system" fn QueryThreadCycleTime(thread: NtHandle, cycles: *mut u64) -> i32 {
    let mut its = ThreadTimes::default();
    let done = says(carrick_tell_thread_times(thread, &mut its));
    if done != 0 {
        gives(cycles, its.cycles)
    }
    done
}
/// How urgent a process is, or 0 and an error. The handle needs the right to ask.
///
/// Who calls it: libuv, for `os.getPriority()` (`uv_os_getpriority` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetPriorityClass function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetPriorityClass(process: NtHandle) -> u32 {
    let mut its = 0;
    says(carrick_tell_priority(process, &mut its));
    its
}
/// How urgent a process is from now on. **It's only remembered,** and every thread here gets its turn like the others. The handle needs the right to change it.
///
/// Who calls it: libuv, for `os.setPriority()` (`uv_os_setpriority` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: SetPriorityClass function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetPriorityClass(process: NtHandle, class: u32) -> i32 {
    says(carrick_set_priority(process, class))
}
/// The number of a process, or 0 and an error.
///
/// Citations:
/// - Microsoft Learn: GetProcessId function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetProcessId(process: NtHandle) -> u32 {
    let mut its = [0; 2];
    says(carrick_tell_process(process, &mut its));
    its[1]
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
    /// Its caller's registers.
    ///
    /// Citations:
    /// - Microsoft Learn: RtlCaptureContext function
    ///
    /// # Safety
    /// There has to be room for them, at a multiple of 16.
    RtlCaptureContext => carrick_capture;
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

/// What a program has been told when it was started.
unsafe fn process() -> *const RtlUserProcessParameters {
    let its = (*thread()).process_environment_block.as_u64() as *const Peb;
    (*its).process_parameters.as_u64() as *const RtlUserProcessParameters
}
/// The block of this thread.
unsafe fn thread() -> *mut Teb {
    let its: *mut Teb;
    core::arch::asm!("mov {}, gs:[0x30]", out(reg) its, options(pure, nomem, nostack));
    its
}
/// A program hears yes or no, and finds the reason for a no with [`GetLastError`]. A yes leaves the last one alone.
unsafe fn says(status: NtStatus) -> i32 {
    match Win32Error::of(status) {
        None => 1,
        Some(why) => {
            SetLastError(why);
            0
        }
    }
}
/// Citations:
/// - Microsoft Learn: GetLastError function
#[no_mangle]
pub extern "system" fn GetLastError() -> Win32Error {
    // SAFETY: each thread begins with its block.
    unsafe { (*thread()).last_error }
}
/// Citations:
/// - Microsoft Learn: SetLastError function
#[no_mangle]
pub extern "system" fn SetLastError(error: Win32Error) {
    // SAFETY: as above.
    unsafe { (*thread()).last_error = error }
}

/// Citations:
/// - Microsoft Learn: CloseHandle function
///
/// # Safety
/// Whoever still uses this handle hears that it's wrong, or uses another object that has it now.
#[no_mangle]
pub unsafe extern "system" fn CloseHandle(handle: NtHandle) -> i32 {
    says(carrick_close(handle))
}

/// "The stack size is rounded up to the nearest page", and what Windows really reserves is a multiple of 64 KiB ("Thread Stack Size").
const STACK_STEP: u64 = 64 << 10;
/// `STACK_SIZE_PARAM_IS_A_RESERVATION`: the size says how long the stack is, and not how much of it is there from the beginning.
const SIZE_IS_ALL: u32 = 0x0001_0000;
/// `CREATE_SUSPENDED`.
const WAITS_TO_BE_STARTED: u32 = 4;
/// How long a new thread's stack is. `None` if a program has no room for one that long, whatever else it has.
///
/// Our stacks have no part that comes later: each page comes with its first touch. So if the size says how much is there from the beginning, it
/// counts only if it's more than the program's stacks have. "The reserve size is rounded up to the nearest multiple of 1 MB" then.
///
/// Real Windows takes a size of 1 as if there were none, also with the flag (`thread_rules.json`). Up to where it does so, nobody has asked. We
/// do it below the shortest stack that there is.
///
/// Bare: counts of bytes.
fn stack_len(wants: u64, usual: u64, flags: u32) -> Option<u64> {
    let len = if wants < STACK_STEP {
        usual
    } else if flags & SIZE_IS_ALL != 0 {
        wants.checked_next_multiple_of(STACK_STEP)?
    } else if wants > usual {
        wants.checked_next_multiple_of(1 << 20)?
    } else {
        usual
    };
    // A program's addresses have 47 bits.
    (len < 1 << 47).then_some(len)
}
/// Makes a thread of this process. Flags that nobody knows mean nothing, as on real Windows (`thread_rules.json`).
///
/// Citations:
/// - Microsoft Learn: CreateThread function
///
/// # Safety
/// `runs` has to be a function for a thread. `id` may be null.
#[no_mangle]
pub unsafe extern "system" fn CreateThread(
    security: GuestVa,
    stack: u64,
    runs: GuestVa,
    argument: GuestVa,
    flags: u32,
    id: *mut u32,
) -> NtHandle {
    let peb = (*thread()).process_environment_block.as_u64() as *const Peb;
    let ours = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
    let Some(stack) = stack_len(stack, (*ours).ours.stack_len, flags) else {
        says(NtStatus::STATUS_INVALID_PARAMETER);
        return NtHandle::NULL;
    };
    let mut new = [0; 2];
    let waits = flags & WAITS_TO_BE_STARTED;
    if says(carrick_make_thread(runs, argument, stack, &mut new, waits)) == 0 {
        return NtHandle::NULL;
    }
    let [handle, number] = new;
    // If nobody can write there, that's an exception. The thread is there all the same, as it would be if the program wrote it down itself.
    if !id.is_null() {
        id.write(number as u32)
    }
    marked(security, NtHandle::from_raw(handle))
}
/// Citations:
/// - Microsoft Learn: ExitThread function
///
/// # Safety
/// This thread ends, and its stack goes with it.
#[no_mangle]
pub unsafe extern "system" fn ExitThread(code: u32) -> ! {
    carrick_exit_thread(code)
}
/// What a thread has ended with, or 259 if it still runs.
///
/// Citations:
/// - Microsoft Learn: GetExitCodeThread function
///
/// # Safety
/// `code` has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetExitCodeThread(thread: NtHandle, code: *mut u32) -> i32 {
    let mut its = [0; 2];
    let done = says(carrick_tell_thread(thread, &mut its));
    if done != 0 {
        code.write(its[0])
    }
    done
}
/// A thread stops before its next instruction. The answer is how often it was suspended before, or -1 and an error.
///
/// Citations:
/// - Microsoft Learn: SuspendThread function
///
/// # Safety
/// What the thread holds, such as a lock, it holds until somebody resumes it.
#[no_mangle]
pub unsafe extern "system" fn SuspendThread(thread: NtHandle) -> u32 {
    let mut before = 0;
    how_often(carrick_stop_thread(thread, &mut before), before)
}
/// One of those is taken back. The answer is the same.
///
/// Citations:
/// - Microsoft Learn: ResumeThread function
///
/// # Safety
/// The thread goes on where it was, or where somebody has put it.
#[no_mangle]
pub unsafe extern "system" fn ResumeThread(thread: NtHandle) -> u32 {
    let mut before = 0;
    how_often(carrick_let_thread_go(thread, &mut before), before)
}
unsafe fn how_often(status: NtStatus, before: u32) -> u32 {
    if says(status) == 0 {
        u32::MAX
    } else {
        before
    }
}
/// What a thread has in the registers that `context` asks for. The rest of it stays as it is.
///
/// Citations:
/// - Microsoft Learn: GetThreadContext function
///
/// # Safety
/// The kernel looks at `context` itself.
#[no_mangle]
pub unsafe extern "system" fn GetThreadContext(thread: NtHandle, context: GuestVa) -> i32 {
    says(carrick_tell_registers(thread, context))
}
/// A thread has these from now on, as far as `context` names them.
///
/// Citations:
/// - Microsoft Learn: SetThreadContext function
///
/// # Safety
/// The thread goes on with whatever is there.
#[no_mangle]
pub unsafe extern "system" fn SetThreadContext(thread: NtHandle, context: GuestVa) -> i32 {
    says(carrick_set_registers(thread, context))
}
/// Citations:
/// - Microsoft Learn: GetCurrentThread function
#[no_mangle]
pub extern "system" fn GetCurrentThread() -> NtHandle {
    NtHandle::CURRENT_THREAD
}
/// Citations:
/// - Microsoft Learn: GetCurrentThreadId function
#[no_mangle]
pub extern "system" fn GetCurrentThreadId() -> u32 {
    // SAFETY: each thread begins with its block.
    unsafe { (*thread()).number as u32 }
}
/// Citations:
/// - Microsoft Learn: GetCurrentThreadStackLimits function
///
/// # Safety
/// Both places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetCurrentThreadStackLimits(low: *mut GuestVa, high: *mut GuestVa) {
    low.write((*thread()).stack_limit);
    high.write((*thread()).stack_base)
}
/// How much of its stack a thread has free if it runs over the end. It gets back what it had before, also if that much isn't there.
///
/// Citations:
/// - Microsoft Learn: SetThreadStackGuarantee function
///
/// # Safety
/// The number has to be there.
#[no_mangle]
pub unsafe extern "system" fn SetThreadStackGuarantee(bytes: *mut u32) -> i32 {
    let wants = taken(bytes);
    let all = (*thread()).stack_base.as_u64() - (*thread()).stack_limit.as_u64();
    let its = &mut (*thread().byte_add(ThreadSlots::AT).cast::<ThreadSlots>()).guarantee;
    let before = *its;
    gives(bytes, before);
    let Some(now) = guarantee(before, wants, all) else {
        SetLastError(Win32Error::INVALID_PARAMETER);
        return 0;
    };
    *its = now;
    1
}
/// Nobody can look into a program here.
///
/// Citations:
/// - Microsoft Learn: IsDebuggerPresent function
#[no_mangle]
pub extern "system" fn IsDebuggerPresent() -> i32 {
    0
}
/// Waits for an object, or until the time is over: 0, 258, or -1 and an error. 128 is a mutex whose owner has ended with it, and the caller has it
/// now.
///
/// Citations:
/// - Microsoft Learn: WaitForSingleObject function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn WaitForSingleObject(object: NtHandle, milliseconds: u32) -> u32 {
    match carrick_wait(object, milliseconds) {
        its @ (NtStatus::STATUS_SUCCESS
        | NtStatus::STATUS_TIMEOUT
        | NtStatus::STATUS_ABANDONED_WAIT_0) => its.as_u32(),
        why => {
            says(why);
            u32::MAX
        }
    }
}
/// The same. Nobody here can call a function in a thread that waits, so it's no matter whether that would be allowed.
///
/// Citations:
/// - Microsoft Learn: WaitForSingleObjectEx function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn WaitForSingleObjectEx(
    object: NtHandle,
    milliseconds: u32,
    _may_be_called: i32,
) -> u32 {
    WaitForSingleObject(object, milliseconds)
}
/// Waits until one of several objects is set, or until the time is over: which one, 258, or -1 and an error. If it's a mutex whose
/// owner has ended with it, 128 is added.
///
/// It can't wait until all of them are.
///
/// Citations:
/// - Microsoft Learn: WaitForMultipleObjects function
///
/// # Safety
/// The kernel looks at `handles` itself.
#[no_mangle]
pub unsafe extern "system" fn WaitForMultipleObjects(
    count: u32,
    handles: *const NtHandle,
    all: i32,
    milliseconds: u32,
) -> u32 {
    let mut which = 0;
    let status = if all != 0 && (2..=64).contains(&count) {
        NtStatus::STATUS_NOT_IMPLEMENTED
    } else {
        carrick_wait_for_any(count, handles, milliseconds, &mut which)
    };
    match status {
        NtStatus::STATUS_SUCCESS => which,
        // At most 63 is added.
        NtStatus::STATUS_ABANDONED_WAIT_0 => status.as_u32() | which,
        NtStatus::STATUS_TIMEOUT => status.as_u32(),
        why => {
            says(why);
            u32::MAX
        }
    }
}
/// Citations:
/// - Microsoft Learn: Sleep function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn Sleep(milliseconds: u32) {
    // It can't fail.
    let _ = carrick_sleep(milliseconds);
}

/// Everybody else who is ready gets a turn. It always says that nobody was, because our kernel doesn't tell.
///
/// Citations:
/// - Microsoft Learn: SwitchToThread function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SwitchToThread() -> i32 {
    Sleep(0);
    0
}
/// Makes an event without a name. One with a name would be there for other programs too, and nobody can find another program's yet.
///
/// Citations:
/// - Microsoft Learn: CreateEventW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateEventW(
    security: GuestVa,
    stays: i32,
    is_set: i32,
    name: GuestVa,
) -> NtHandle {
    let mut event = NtHandle::NULL;
    says(if name == GuestVa::NULL {
        carrick_make_event((stays != 0).into(), (is_set != 0).into(), &mut event)
    } else {
        NtStatus::STATUS_NOT_IMPLEMENTED
    });
    marked(security, event)
}
/// Makes a semaphore without a name, as [`CreateEventW`] an event.
///
/// Who calls it: libuv, for what several threads write to a console (`uv_sem_init` in `deps/uv/src/win/tty.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateSemaphoreA function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateSemaphoreA(
    security: GuestVa,
    count: i32,
    most: i32,
    name: GuestVa,
) -> NtHandle {
    let mut semaphore = NtHandle::NULL;
    let done = says(if name == GuestVa::NULL {
        carrick_make_semaphore(count, most, &mut semaphore)
    } else {
        NtStatus::STATUS_NOT_IMPLEMENTED
    });
    if done != 0 {
        // Windows says that there was none with this name before, also if it has none (`first_calls.json`).
        SetLastError(Win32Error::NONE)
    }
    marked(security, semaphore)
}
/// Lets so many more waits for a semaphore through, or none if that is more than it may ever have. Whoever calls it can hear how many it would have let through before.
///
/// Who calls it: libuv, once it has written to a console or needs one of its threads (`uv_sem_post` in `deps/uv/src/win/thread.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: ReleaseSemaphore function
///
/// # Safety
/// `before` is null or a place for the count.
#[no_mangle]
pub unsafe extern "system" fn ReleaseSemaphore(
    semaphore: NtHandle,
    more: i32,
    before: *mut u32,
) -> i32 {
    let mut was = 0;
    let done = says(carrick_let_more_through(semaphore, more, &mut was));
    if done != 0 && !before.is_null() {
        gives(before, was)
    }
    done
}
/// Citations:
/// - Microsoft Learn: SetEvent function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetEvent(event: NtHandle) -> i32 {
    says(carrick_set_event(event, 1))
}
/// Citations:
/// - Microsoft Learn: ResetEvent function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn ResetEvent(event: NtHandle) -> i32 {
    says(carrick_set_event(event, 0))
}

/// What a program has at an address of its own choice. If nobody can read there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn taken<T: Copy>(from: *const T) -> T {
    from.read_unaligned()
}
/// Whether a new handle goes along to a program that this one starts, as `SECURITY_ATTRIBUTES` says it. Null says no.
///
/// If another thread starts a program between the two calls, the handle doesn't go along to that one.
unsafe fn marked(security: GuestVa, handle: NtHandle) -> NtHandle {
    if security.is_null() || handle.is_null() || handle == NtHandle::INVALID {
        return handle;
    }
    let its = taken(security.as_u64() as *const SecurityAttributes);
    if its.inherits != 0 {
        // Another thread can have closed it already. Then there is nothing to mark.
        let _ = carrick_mark_handle(handle, 1);
    }
    handle
}
/// The same, to write there.
#[expect(clippy::disallowed_methods, reason = "as above")]
unsafe fn gives<T: Copy>(to: *mut T, its: T) {
    to.write_unaligned(its)
}
/// Whether [`gives`] will work there: if not, it's the same exception, and nothing has been taken for it yet. It writes back what is there, in one
/// step, so another thread loses nothing.
unsafe fn has_place<T>(to: *mut T) {
    let last = to.cast::<u8>().wrapping_add(size_of::<T>() - 1);
    for byte in [to.cast::<u8>(), last] {
        core::arch::asm!("lock or byte ptr [{}], 0", in(reg) byte, options(nostack));
    }
}

/// `CREATE_WAITABLE_TIMER_MANUAL_RESET`.
const TIMER_STAYS: u32 = 1;
/// `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`. Ours are all as exact as the machine's clock.
const TIMER_IS_EXACT: u32 = 2;
/// Makes a timer without a name, as with an event. If it's done, the last error is 0.
///
/// Citations:
/// - Microsoft Learn: CreateWaitableTimerExW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateWaitableTimerExW(
    security: GuestVa,
    name: GuestVa,
    flags: u32,
    _access: u32,
) -> NtHandle {
    let mut timer = NtHandle::NULL;
    let status = if flags & !(TIMER_STAYS | TIMER_IS_EXACT) != 0 {
        NtStatus::STATUS_INVALID_PARAMETER
    } else if name != GuestVa::NULL {
        NtStatus::STATUS_NOT_IMPLEMENTED
    } else {
        carrick_make_timer(flags & TIMER_STAYS, &mut timer)
    };
    if says(status) != 0 {
        SetLastError(Win32Error::NONE)
    }
    marked(security, timer)
}
/// Sets a timer. If it's done, the last error is 0.
///
/// "If the system does not support a restore, the call succeeds, but GetLastError returns ERROR_NOT_SUPPORTED." Here nothing sleeps that a
/// timer could wake up.
///
/// Citations:
/// - Microsoft Learn: SetWaitableTimer function
///
/// # Safety
/// The time has to be there.
#[no_mangle]
pub unsafe extern "system" fn SetWaitableTimer(
    timer: NtHandle,
    first: *const i64,
    period: i32,
    calls: GuestVa,
    _argument: GuestVa,
    wakes: i32,
) -> i32 {
    let status = match u32::try_from(period) {
        Err(_) => NtStatus::STATUS_INVALID_PARAMETER,
        Ok(_) if calls != GuestVa::NULL => NtStatus::STATUS_NOT_IMPLEMENTED,
        Ok(period) => carrick_set_timer(timer, taken(first), period),
    };
    let done = says(status);
    if done != 0 {
        SetLastError(if wakes != 0 {
            Win32Error::NOT_SUPPORTED
        } else {
            Win32Error::NONE
        })
    }
    done
}
/// Citations:
/// - Microsoft Learn: CancelWaitableTimer function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CancelWaitableTimer(timer: NtHandle) -> i32 {
    says(carrick_stop_timer(timer))
}
/// How long the machine's counter has run, in units of 100 ns, and how many of them it is since 1601.
unsafe fn time() -> [u64; 2] {
    let mut its = [0; 2];
    carrick_tell_time(&mut its);
    its
}
/// Citations:
/// - Microsoft Learn: QueryPerformanceCounter function
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn QueryPerformanceCounter(to: *mut u64) -> i32 {
    let [run, _] = time();
    gives(to, run);
    1
}
/// Citations:
/// - Microsoft Learn: QueryPerformanceFrequency function
/// - What Windows says: `timer_rules.json`
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn QueryPerformanceFrequency(to: *mut u64) -> i32 {
    gives(to, 10_000_000);
    1
}
/// Two numbers of 32 bits, the lower one first. That is a number of 64 bits at an address that needn't be a multiple of 8.
///
/// Citations:
/// - Microsoft Learn: GetSystemTimeAsFileTime function, FILETIME structure
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetSystemTimeAsFileTime(to: *mut u64) {
    let [_, now] = time();
    gives(to, now)
}

/// What a handle is for: a pipe, or a device where everything is gone.
///
/// Citations:
/// - Microsoft Learn: GetFileType function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetFileType(handle: NtHandle) -> u32 {
    let mut kind = 0; // FILE_TYPE_UNKNOWN
    says(carrick_tell_handle(handle, &mut kind));
    kind
}
/// Nothing here is a console.
///
/// Citations:
/// - Microsoft Learn: GetConsoleMode function
#[no_mangle]
pub extern "system" fn GetConsoleMode(_handle: NtHandle, _to: *mut u32) -> i32 {
    SetLastError(Win32Error::INVALID_HANDLE);
    0
}
/// The title of a console, and nothing here is one. Windows says the same to a program without a console (`node_spends-title.json`).
///
/// libuv calls it when a script sets `process.title`.
///
/// Citations:
/// - Microsoft Learn: SetConsoleTitle function
#[no_mangle]
pub extern "system" fn SetConsoleTitleW(_title: *const u16) -> i32 {
    SetLastError(Win32Error::INVALID_HANDLE);
    0
}
/// Gives a second handle for the same thing. Both processes have to be this one. With DUPLICATE_CLOSE_SOURCE there needn't be another one: Go
/// closes the copies that it has made for a new program that way.
///
/// Only for a program can the copy have other rights than the first one, and then it has them whatever the first one had. Go ends a program like
/// that. "In some cases, the new handle can have more access rights than the original handle." All other handles allow the same.
///
/// Citations:
/// - Microsoft Learn: DuplicateHandle function
///
/// # Safety
/// The place for it has to be there, or it's null. Then nobody hears of the second handle.
#[no_mangle]
pub unsafe extern "system" fn DuplicateHandle(
    from: NtHandle,
    handle: NtHandle,
    into: NtHandle,
    to: *mut NtHandle,
    access: u32,
    inherits: i32,
    options: u32,
) -> i32 {
    const CLOSES_THE_FIRST: u32 = 1; // DUPLICATE_CLOSE_SOURCE
    const ALLOWS_THE_SAME: u32 = 2; // DUPLICATE_SAME_ACCESS
    if !to.is_null() {
        has_place(to)
    }
    let mut copy = NtHandle::NULL;
    let us = [from, into].map(|its| its == NtHandle::CURRENT_PROCESS);
    let closes = options & CLOSES_THE_FIRST != 0 && us[0];
    let done = if us == [true; 2] {
        let others = options & ALLOWS_THE_SAME == 0;
        carrick_copy_handle(handle, inherits as u32, others.into(), access, &mut copy)
    } else if into == NtHandle::NULL && closes {
        NtStatus::STATUS_SUCCESS
    } else {
        NtStatus::STATUS_INVALID_HANDLE
    };
    if closes {
        // "This occurs regardless of any error status returned."
        let _ = carrick_close(handle);
    }
    if !to.is_null() {
        gives(to, copy)
    }
    says(done)
}
/// `HANDLE_FLAG_INHERIT`: the handle goes along to a program that this one starts.
const GOES_ALONG: u32 = 1;
/// Whether a handle goes along to a program that this one starts. No handle can have another flag here.
///
/// Who calls it: the recorded programs, to see what `SetHandleInformation` has done and what a new program has got.
///
/// Citations:
/// - Microsoft Learn: GetHandleInformation function
///
/// # Safety
/// The place for the flags has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetHandleInformation(handle: NtHandle, to: *mut u32) -> i32 {
    let mut is_marked = 0;
    let status = carrick_tell_mark(handle, &mut is_marked);
    if status == NtStatus::STATUS_SUCCESS {
        gives(to, if is_marked == 0 { 0 } else { GOES_ALONG })
    }
    says(status)
}
/// Whether a handle goes along to a program that this one starts. Go and libuv take the mark away from what they keep for themselves, and Node's program does so for its input, its output and
/// its errors, before its first line.
///
/// There is no other flag here. Windows says yes for one that nobody has, and so do we (`pipe_handles.json`). `HANDLE_FLAG_PROTECT_FROM_CLOSE` would make a difference at once, and it's refused.
///
/// Citations:
/// - Microsoft Learn: SetHandleInformation function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetHandleInformation(handle: NtHandle, mask: u32, to: u32) -> i32 {
    const STAYS_OPEN: u32 = 2; // HANDLE_FLAG_PROTECT_FROM_CLOSE
    let is_there = match carrick_tell_handle(handle, &mut 0) {
        NtStatus::STATUS_OBJECT_TYPE_MISMATCH => NtStatus::STATUS_SUCCESS,
        other => other,
    };
    says(if is_there != NtStatus::STATUS_SUCCESS {
        is_there
    } else if mask & to & STAYS_OPEN != 0 {
        NtStatus::STATUS_NOT_IMPLEMENTED
    } else if mask & GOES_ALONG != 0 {
        carrick_mark_handle(handle, to & GOES_ALONG)
    } else {
        is_there
    })
}
/// Makes an event, as [`CreateEventW`]. Without a name, the two are the same.
///
/// Citations:
/// - Microsoft Learn: CreateEventA function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateEventA(
    security: GuestVa,
    stays: i32,
    is_set: i32,
    name: GuestVa,
) -> NtHandle {
    CreateEventW(security, stays, is_set, name)
}

static ERROR_MODE: ErrorMode = ErrorMode::new();
/// Citations:
/// - Microsoft Learn: GetErrorMode function
#[no_mangle]
pub extern "system" fn GetErrorMode() -> u32 {
    ERROR_MODE.now()
}
/// Citations:
/// - Microsoft Learn: SetErrorMode function
#[no_mangle]
pub extern "system" fn SetErrorMode(to: u32) -> u32 {
    ERROR_MODE.sets(to)
}
static CONTROL_HANDLERS: ControlHandlers = ControlHandlers::new();
/// Adds a handler for Ctrl+C, or takes one out. Without a handler, the program only says whether it wants to hear of Ctrl+C at all, and nobody
/// can press it here.
///
/// Citations:
/// - Microsoft Learn: SetConsoleCtrlHandler function
#[no_mangle]
pub extern "system" fn SetConsoleCtrlHandler(handler: GuestVa, adds: i32) -> i32 {
    let its = handler.as_u64();
    let why = if its == 0 {
        return 1;
    } else if adds != 0 {
        if CONTROL_HANDLERS.add(its) {
            return 1;
        }
        Win32Error::NOT_ENOUGH_MEMORY
    } else {
        if CONTROL_HANDLERS.remove(its) {
            return 1;
        }
        Win32Error::INVALID_PARAMETER
    };
    SetLastError(why);
    0
}

/// On which CPUs a program may run, a bit for each, and its number.
unsafe fn machine() -> [u64; 2] {
    let mut its = [0; 2];
    carrick_tell_machine(&mut its);
    its
}
/// Citations:
/// - Microsoft Learn: GetCurrentProcessId function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetCurrentProcessId() -> u32 {
    let [_, number] = machine();
    number as u32
}
/// On which CPUs this program may run, and which there are. Here that's the same.
///
/// Citations:
/// - Microsoft Learn: GetProcessAffinityMask function
///
/// # Safety
/// Both places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetProcessAffinityMask(
    process: NtHandle,
    mine: *mut u64,
    all: *mut u64,
) -> i32 {
    if process != NtHandle::CURRENT_PROCESS {
        return says(NtStatus::STATUS_INVALID_HANDLE);
    }
    let [cpus, _] = machine();
    gives(mine, cpus);
    gives(all, cpus);
    1
}
/// Says yes, and changes nothing: whoever has waited gets no turn ahead of others here anyway.
///
/// Citations:
/// - Microsoft Learn: SetProcessPriorityBoost function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetProcessPriorityBoost(process: NtHandle, _off: i32) -> i32 {
    says(if process == NtHandle::CURRENT_PROCESS {
        NtStatus::STATUS_SUCCESS
    } else {
        NtStatus::STATUS_INVALID_HANDLE
    })
}
/// Reserves addresses, or commits pages, or both. Null, and the last error, if it can't.
///
/// Citations:
/// - Microsoft Learn: VirtualAlloc function
///
/// # Safety
/// Pages that are there already may have another protection from now on.
#[no_mangle]
pub unsafe extern "system" fn VirtualAlloc(
    at: GuestVa,
    bytes: u64,
    how: u32,
    protection: u32,
) -> GuestVa {
    let mut start = GuestVa::NULL;
    says(carrick_allocate(at, bytes, how, protection, &mut start));
    start
}
/// Takes pages back, or a whole region.
///
/// Citations:
/// - Microsoft Learn: VirtualFree function
///
/// # Safety
/// Nobody uses them any more.
#[no_mangle]
pub unsafe extern "system" fn VirtualFree(at: GuestVa, bytes: u64, how: u32) -> i32 {
    says(carrick_free(at, bytes, how))
}
/// Pages have another protection from now on. `old` hears which one the first of them had, and "nothing" if it can't be.
///
/// Citations:
/// - Microsoft Learn: VirtualProtect function
///
/// # Safety
/// Whoever uses them has to do without what they don't allow any more. The kernel looks at `old` itself.
#[no_mangle]
pub unsafe extern "system" fn VirtualProtect(
    at: GuestVa,
    bytes: u64,
    protection: u32,
    old: GuestVa,
) -> i32 {
    says(carrick_protect(at, bytes, protection, old))
}
/// What is there, and how much more of it. It gives back the length of the answer, or 0.
///
/// Citations:
/// - Microsoft Learn: VirtualQuery function
///
/// # Safety
/// The kernel looks at `to` itself.
#[no_mangle]
pub unsafe extern "system" fn VirtualQuery(at: GuestVa, to: GuestVa, room: u64) -> u64 {
    const LEN: u64 = size_of::<MemoryInformation>() as u64;
    if room < LEN {
        SetLastError(Win32Error::BAD_LENGTH);
        return 0;
    }
    if says(carrick_tell_memory(at, to)) == 0 {
        0
    } else {
        LEN
    }
}
/// Citations:
/// - Microsoft Learn: GetSystemInfo function, SYSTEM_INFO structure
/// - The addresses are those of `small_answers.json`
///
/// # Safety
/// The place for it has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetSystemInfo(to: *mut SystemInfo) {
    let [cpus, _] = machine();
    // "Intel 64 and IA-32 Architectures Software Developer's Manual", CPUID with EAX = 1. Every CPU of 64 bits has it.
    let cpu = core::arch::x86_64::__cpuid(1).eax;
    let part = |from: u32, bits: u32| cpu >> from & ((1 << bits) - 1);
    let mut family = part(8, 4);
    let model = part(16, 4) << 4 | part(4, 4);
    if family == 15 {
        family += part(20, 8)
    }
    let (architecture, kind) = SystemInfo::AMD64;
    let its = SystemInfo {
        architecture,
        reserved: 0,
        page_size: 0x1000,
        lowest: SystemInfo::LOWEST,
        highest: SystemInfo::HIGHEST,
        cpus,
        count: cpus.count_ones(),
        kind,
        granularity: 0x1_0000,
        level: family as u16,
        revision: (model << 8 | part(0, 4)) as u16,
    };
    gives(to, its)
}

/// Which slots for thread-local data this program has.
static SLOTS: Slots = Slots::new();
/// `TLS_OUT_OF_INDEXES`.
const NO_SLOT: u32 = u32::MAX;
/// Where this thread has its value of a slot, and the number that belongs to the value. `None` if there is no such slot.
unsafe fn its_slot(index: u32) -> Option<(*mut u64, *mut u32)> {
    let index = index as usize;
    let its = thread().byte_add(ThreadSlots::AT).cast::<ThreadSlots>();
    let value = match index.checked_sub(ThreadSlots::FIRST) {
        None => (&raw mut (*its).first).cast::<u64>().add(index),
        Some(more) if index < ThreadSlots::ALL => (&raw mut (*its).more).cast::<u64>().add(more),
        Some(_) => return None,
    };
    Some((value, (&raw mut (*its).noted).cast::<u32>().add(index)))
}
/// Gives out a slot. Each thread finds 0 in it.
///
/// Citations:
/// - Microsoft Learn: TlsAlloc function
#[no_mangle]
pub extern "system" fn TlsAlloc() -> u32 {
    SLOTS.take().unwrap_or_else(|| {
        SetLastError(Win32Error::NOT_ENOUGH_MEMORY);
        NO_SLOT
    })
}
/// Citations:
/// - Microsoft Learn: TlsFree function
#[no_mangle]
pub extern "system" fn TlsFree(index: u32) -> i32 {
    let done = SLOTS.back(index);
    if !done {
        SetLastError(Win32Error::INVALID_PARAMETER)
    }
    done.into()
}
/// "The TlsGetValue function calls SetLastError to clear a thread's last error when it succeeds", because 0 can be a value too.
///
/// Citations:
/// - Microsoft Learn: TlsGetValue function
#[no_mangle]
pub extern "system" fn TlsGetValue(index: u32) -> u64 {
    // SAFETY: each thread begins with its block, and nobody else touches it.
    unsafe {
        let (Some(now), Some((value, noted))) = (SLOTS.change(index), its_slot(index)) else {
            SetLastError(Win32Error::INVALID_PARAMETER);
            return 0;
        };
        SetLastError(Win32Error::NONE);
        now.value_of(Change::of(*noted), *value)
    }
}
/// Citations:
/// - Microsoft Learn: TlsSetValue function
#[no_mangle]
pub extern "system" fn TlsSetValue(index: u32, new: u64) -> i32 {
    // SAFETY: as above.
    unsafe {
        let (Some(now), Some((value, noted))) = (SLOTS.change(index), its_slot(index)) else {
            SetLastError(Win32Error::INVALID_PARAMETER);
            return 0;
        };
        *value = new;
        *noted = now.as_u32();
        1
    }
}

/// Makes a port, or a port hears of a pipe's handle from now on, or both. Of files only a pipe with a name can have one, if its reads and writes may go on
/// after their calls.
///
/// Citations:
/// - Microsoft Learn: CreateIoCompletionPort function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateIoCompletionPort(
    file: NtHandle,
    existing: NtHandle,
    key: u64,
    _threads: u32,
) -> NtHandle {
    let mut port = NtHandle::NULL;
    let status = if file != NtHandle::INVALID {
        let mut its = existing;
        let is_new = existing == NtHandle::NULL;
        let mut status = NtStatus::STATUS_SUCCESS;
        if is_new {
            status = carrick_make_port(&mut its)
        }
        if status == NtStatus::STATUS_SUCCESS {
            status = carrick_bind_to_port(file, its, key);
            if status == NtStatus::STATUS_SUCCESS {
                port = its
            } else if is_new {
                let _ = carrick_close(its);
            }
        }
        status
    } else if existing != NtHandle::NULL {
        // "If a value other than NULL is specified, FileHandle must be a valid file handle"
        NtStatus::STATUS_INVALID_PARAMETER
    } else {
        carrick_make_port(&mut port)
    };
    says(status);
    port
}

/// Puts a packet into a port.
///
/// Citations:
/// - Microsoft Learn: PostQueuedCompletionStatus function
///
/// # Safety
/// Nobody looks at `overlapped`.
#[no_mangle]
pub unsafe extern "system" fn PostQueuedCompletionStatus(
    port: NtHandle,
    bytes: u32,
    key: u64,
    overlapped: GuestVa,
) -> i32 {
    says(carrick_put_packet(port, bytes, key, overlapped))
}

/// Waits for one packet. If none comes, `overlapped` is null, and the other two stay as they are.
///
/// Citations:
/// - Microsoft Learn: GetQueuedCompletionStatus function
///
/// # Safety
/// The three places have to be there.
#[no_mangle]
pub unsafe extern "system" fn GetQueuedCompletionStatus(
    port: NtHandle,
    bytes: *mut u32,
    key: *mut u64,
    overlapped: *mut GuestVa,
    milliseconds: u32,
) -> i32 {
    let mut packet = OverlappedEntry::default();
    // A bad address fails before a packet is gone.
    has_place(bytes);
    has_place(key);
    // The page says that it's null if there is no packet.
    gives(overlapped, GuestVa::NULL);
    let done = says(carrick_take_packets(
        port,
        &mut packet,
        1,
        milliseconds,
        &mut 0,
    ));
    if done == 0 {
        return 0;
    }
    gives(bytes, packet.bytes);
    gives(key, packet.key);
    gives(overlapped, packet.overlapped);
    // A packet about something that has failed is there all the same, and the error is its own (`pipe_operations.json`).
    says(NtStatus::from_raw(packet.internal as u32))
}

/// Waits for a packet, and takes as many as there are then.
///
/// Citations:
/// - Microsoft Learn: GetQueuedCompletionStatusEx function
///
/// # Safety
/// `count` has to be there. The kernel looks at `entries` itself.
#[no_mangle]
pub unsafe extern "system" fn GetQueuedCompletionStatusEx(
    port: NtHandle,
    entries: *mut OverlappedEntry,
    room: u32,
    count: *mut u32,
    milliseconds: u32,
    _alertable: i32,
) -> i32 {
    let mut its = 0;
    let status = if entries.is_null() {
        // Every other address that can't be is `ERROR_NOACCESS`.
        NtStatus::STATUS_INVALID_PARAMETER
    } else {
        has_place(count);
        carrick_take_packets(port, entries, room, milliseconds, &mut its)
    };
    // Windows says 0 if there was a wait and nothing has come, and nothing at all if somebody has asked in a wrong way.
    if matches!(
        status,
        NtStatus::STATUS_SUCCESS | NtStatus::STATUS_TIMEOUT | NtStatus::STATUS_ABANDONED_WAIT_0
    ) {
        gives(count, its)
    }
    says(status)
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program. The functions of its file don't hear of it, as with a panic in `ntdll`: nobody knows what still works.
    unsafe { carrick_ends_now(1) }
}

//! Clean-room in-guest NTDLL.dll for Carrick NT.
//!
//! Citations:
//! - docs/design/ntdll-bootstrap.md Section 2.3: "The Carrick NT Hypercall / System Call Contract"
//! - Microsoft Learn: WDK Native APIs (NtWriteFile, NtTerminateProcess)
//! - Clean-Room Rules: No Wine/ReactOS, no leaked Microsoft code.
//!
//! **A function is exported only if real Windows has been asked about it.** What begins with `carrick_` is our own, for our kernel and our
//! other library, and Windows has nothing with that name. A test reads the exports of the built file: `every_export_has_its_question`.

#![cfg(windows)]
#![no_std]

extern crate alloc;

mod exceptions;
mod files;
mod found_by_name;
mod heap;
mod jobs;
mod libraries;
mod lists;
mod own_data;
mod sockets;
mod threads;
mod told;

use carrick_nt_abi::{GuestVa, IoStatusBlock, NtHandle, NtServiceId, NtStatus, WhoseImage};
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

/// Issues Carrick NT syscall 39 (`NtReadFile`). Its arguments lie where those of [`NtWriteFile`] do.
///
/// Citations:
/// - Microsoft Learn: NtReadFile function
///
/// # Safety
/// The buffer has to have so many bytes.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn NtReadFile(
    _file_handle: NtHandle,
    _event: NtHandle,
    _apc_routine: GuestVa,
    _apc_context: GuestVa,
    _io_status_block: *mut IoStatusBlock,
    _buffer: *mut u8,
    _length: u32,
    _byte_offset: GuestVa,
    _key: *const u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 39", // NtServiceId::NtReadFile
        "syscall",
        "ret",
    );
}

/// Issues Carrick NT syscall 40 (`NtQueryInformationFile`).
///
/// Citations:
/// - Microsoft Learn: NtQueryInformationFile function
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn NtQueryInformationFile(
    _file_handle: NtHandle,
    _io_status_block: *mut IoStatusBlock,
    _to: GuestVa,
    _length: u32,
    _class: u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 40", // NtServiceId::TellsFile
        "syscall",
        "ret",
    );
}

/// Issues Carrick NT syscall 62 (`NtQueryVolumeInformationFile`).
///
/// libuv calls it for each `stat` (`fs__stat_handle` in `deps/uv/src/win/fs.c`, Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: NtQueryVolumeInformationFile function
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn NtQueryVolumeInformationFile(
    _file_handle: NtHandle,
    _io_status_block: *mut IoStatusBlock,
    _to: GuestVa,
    _length: u32,
    _class: u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 62", // NtServiceId::TellsVolume
        "syscall",
        "ret",
    );
}

/// Issues Carrick NT syscall 78 (`NtQuerySystemInformation`): how long each processor has worked, and nothing else.
///
/// libuv calls it for `os.cpus()` and looks for it as it starts (`uv_cpu_info` in `deps/uv/src/win/util.c`, Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: NtQuerySystemInformation function
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn NtQuerySystemInformation(
    _class: u32,
    _to: GuestVa,
    _length: u32,
    _length_to: *mut u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, 78", // NtServiceId::TellsSystem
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

/// `ExitProcess`: the functions that the program's file names hear of it, and then the process ends with this code, or with the first one that somebody has said.
///
/// # Safety
/// Terminates the calling process and does not return.
#[no_mangle]
pub unsafe extern "system" fn carrick_exit_process(exit_status: u32) -> ! {
    carrick_ends_now(own_data::process_ends(exit_status))
}
/// The process ends, and none of the program's functions hears of it.
#[no_mangle]
unsafe extern "system" fn carrick_ends_now(exit_status: u32) -> ! {
    let _ = terminate_process(NtHandle::CURRENT_PROCESS, NtStatus::from_raw(exit_status));
    loop {
        core::arch::asm!("pause", options(nomem, nostack));
    }
}

/// `TerminateProcess`. It only comes back if this is no handle of a process.
///
/// # Safety
/// It can end the calling process.
#[no_mangle]
pub unsafe extern "system" fn carrick_end_process(process: NtHandle, exit_status: u32) -> NtStatus {
    terminate_process(process, NtStatus::from_raw(exit_status))
}

/// A call that gives back two words beside its status, or none.
///
/// Bare: the words of a call. Only the call knows what they are.
fn asks(service: NtServiceId, words: [u64; 4]) -> (NtStatus, [u64; 2]) {
    let status: u32;
    let [first, mut second, mut third, fourth] = words;
    // SAFETY: the kernel keeps every register but these, and looks at each address itself. What it does to the program's memory, whoever
    // calls this wants.
    unsafe {
        core::arch::asm!(
            "syscall",
            inout("eax") service.as_u32() => status,
            in("r10") first,
            inout("rdx") second,
            inout("r8") third,
            in("r9") fourth,
            out("rcx") _,
            out("r11") _,
            options(nostack),
        )
    }
    (NtStatus::from_raw(status), [second, third])
}

/// `VirtualAlloc`: where, how many bytes, how, a protection, and where the address goes.
///
/// # Safety
/// `to` is on the stack of our `kernel32`.
#[no_mangle]
pub unsafe extern "system" fn carrick_allocate(
    at: GuestVa,
    bytes: u64,
    how: u32,
    protection: u32,
    to: *mut GuestVa,
) -> NtStatus {
    let words = [at.as_u64(), bytes, how.into(), protection.into()];
    let (status, [start, _]) = asks(NtServiceId::AllocatesMemory, words);
    if status == NtStatus::STATUS_SUCCESS {
        to.write(GuestVa::new(start))
    }
    status
}

/// Takes memory for a file that is a program or a library: how many bytes, where, and [whose it is](WhoseImage). Null is anywhere. All of them are 0 and can be written to. `VirtualFree` doesn't take it back, and [`free_image`] does, if it's a library's. No other library of ours can call
/// these two.
///
/// Bare: a count of bytes.
fn take_image(bytes: u64, at: GuestVa, whose: WhoseImage) -> Result<GuestVa, NtStatus> {
    let words = [bytes, at.as_u64(), whose.as_u64(), 0];
    let (status, [start, _]) = asks(NtServiceId::TakesImage, words);
    match status {
        NtStatus::STATUS_SUCCESS => Ok(GuestVa::new(start)),
        why => Err(why),
    }
}
/// Gives back what [`take_image`] has given, and nothing else: where it begins.
///
/// # Safety
/// Nobody uses that memory any more.
unsafe fn free_image(at: GuestVa) -> NtStatus {
    asks(NtServiceId::FreesImage, [at.as_u64(), 0, 0, 0]).0
}

/// Our services with four arguments at most. The first one is `NtClose`.
macro_rules! services {
    ($($(#[$text:meta])* $name:ident($($argument:ident: $kind:ty),+) = $service:ident;)*) => {$(
        $(#[$text])*
        ///
        /// # Safety
        /// The kernel looks at each address itself, and says no to a wrong one.
        #[no_mangle]
        #[unsafe(naked)]
        pub unsafe extern "system" fn $name($($argument: $kind),+) -> NtStatus {
            core::arch::naked_asm!(
                "mov r10, rcx",
                "mov eax, {service}",
                "syscall",
                "ret",
                service = const NtServiceId::$service.as_u32(),
            );
        }
    )*};
}
services! {
    /// `closesocket`.
    carrick_close_socket(_socket: NtHandle) = ClosesSocket;
    /// `bind`: where the address is, and how many bytes it has.
    carrick_bind_socket(_socket: NtHandle, _address: GuestVa, _len: u32) = BindsSocket;
    /// `setsockopt`: one of [`SocketOptions`](carrick_nt_abi::SocketOptions), and whether it's there from now on.
    carrick_set_socket(_socket: NtHandle, _one: u32, _to: u32) = SetsSocket;
    /// `listen`: how many may stand in its queue.
    carrick_listen(_socket: NtHandle, _queue: i32) = ListensSocket;
    /// `LockFileEx`, as `NtLockFile` has it: the handle, an event, a routine and its word, the status block, where the part begins and how long it is, a key, at once, alone.
    carrick_lock_part(_file: NtHandle, _event: NtHandle, _routine: GuestVa, _context: GuestVa, _block: *mut IoStatusBlock, _from: GuestVa, _len: GuestVa, _key: u32, _at_once: u32, _alone: u32) = NtLockFile;
    /// `UnlockFileEx`, as `NtUnlockFile` has it.
    carrick_unlock_part(_file: NtHandle, _block: *mut IoStatusBlock, _from: GuestVa, _len: GuestVa, _key: u32) = NtUnlockFile;
    /// `CloseHandle`.
    carrick_close(_handle: NtHandle) = NtClose;
    /// `SetHandleInformation`: whether it goes along to a program that this one starts.
    carrick_mark_handle(_handle: NtHandle, _along: u32) = MarksHandle;
    /// `SetInformationJobObject` with an [`ExtendedLimits`](carrick_nt_abi::ExtendedLimits), and how many bytes it has.
    carrick_limit_job(_job: NtHandle, _limits: GuestVa, _len: u32) = LimitsJob;
    /// `AssignProcessToJobObject`.
    carrick_join_job(_job: NtHandle, _process: NtHandle) = JoinsJob;
    /// `WaitForSingleObject`.
    carrick_wait(_object: NtHandle, _milliseconds: u32) = WaitsForOne;
    /// `WaitOnAddress`: what the value was, how many bytes of it count, and a time.
    carrick_watch(_address: GuestVa, _was: u64, _len: u32, _milliseconds: u32) = WatchesValue;
    /// `WakeByAddressSingle` and `WakeByAddressAll`: whether it's all.
    carrick_wake_watchers(_address: GuestVa, _all: u32) = WakesWatchers;
    /// `SetEvent` and `ResetEvent`: whether it's set from now on.
    carrick_set_event(_event: NtHandle, _is_set: u32) = SetsEvent;
    /// `ReleaseMutex`.
    carrick_let_mutex_go(_mutex: NtHandle) = LetsMutexGo;
    /// `SetWaitableTimer`: when it comes, in units of 100 ns, and after how many milliseconds once more, or 0.
    carrick_set_timer(_timer: NtHandle, _first: i64, _period: u32) = SetsTimer;
    /// `CancelWaitableTimer`.
    carrick_stop_timer(_timer: NtHandle) = StopsTimer;
    /// `PostQueuedCompletionStatus`.
    carrick_put_packet(_port: NtHandle, _bytes: u32, _key: u64, _overlapped: GuestVa) = PutsPacket;
    /// `CreateIoCompletionPort` with a file: its handle, the port's, and a key.
    carrick_bind_to_port(_file: NtHandle, _port: NtHandle, _key: u64) = BindsToPort;
    /// `GetThreadContext`: a `CONTEXT`, whose flags say which parts of it are filled in.
    carrick_tell_registers(_thread: NtHandle, _context: GuestVa) = TellsRegisters;
    /// `SetThreadContext`: the same, and the thread has them from now on.
    carrick_set_registers(_thread: NtHandle, _context: GuestVa) = SetsRegisters;
    /// `VirtualFree`: where, how many bytes, and how.
    carrick_free(_at: GuestVa, _bytes: u64, _how: u32) = FreesMemory;
    /// `VirtualProtect`: where, how many bytes, the new protection, and where the old one goes.
    carrick_protect(_at: GuestVa, _bytes: u64, _protection: u32, _old: GuestVa) = ProtectsMemory;
    /// `VirtualQuery`: an address, and where the answer goes.
    carrick_tell_memory(_at: GuestVa, _to: GuestVa) = TellsMemory;
    /// What `GetFileInformationByHandle` and others say of a file.
    carrick_tell_facts(_file: NtHandle, _to: GuestVa) = TellsFacts;
    /// `SetCurrentDirectoryW`: a path below the drive, and how many units it has.
    carrick_keep_folder(_path: GuestVa, _units: u64) = KeepsFolder;
    /// What the process has used until now: where a [`ProcessUse`](carrick_nt_abi::ProcessUse) goes.
    carrick_tell_use(_to: GuestVa) = TellsUse;
    /// `SetFileCompletionNotificationModes`: a handle, and the modes.
    carrick_set_modes(_handle: NtHandle, _modes: u32) = SetsModes;
    /// `CancelSynchronousIo`: a thread's handle.
    carrick_cancel_thread(_thread: NtHandle) = CancelsThread;
    /// `FlushFileBuffers` for a pipe: until the other side has read all.
    carrick_flush(_pipe: NtHandle) = Flushes;
    /// `CancelIoEx`, for whatever its thread does with this handle's end of a pipe, and `CancelIo`: a record or null, and whether it's only for this thread's.
    carrick_cancel(_handle: NtHandle, _record: GuestVa, _only_mine: u32) = CancelsCall;
    /// `ConnectNamedPipe`: until somebody has come. Where its status block lies, or null, its event, and whether a packet comes.
    carrick_meet_at_pipe(_server: NtHandle, _block: GuestVa, _event: NtHandle, _packet: u32) = MeetsAtPipe;
    /// `WaitNamedPipeW`: a pipe's name, how many units it has, and a time, or 0 for the name's own.
    carrick_wait_for_pipe(_name: GuestVa, _units: u64, _milliseconds: u32) = WaitsForPipe;
    /// `Sleep`.
    carrick_sleep(_milliseconds: u32) = Sleeps;
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe {
        carrick_ends_now(1);
    }
}

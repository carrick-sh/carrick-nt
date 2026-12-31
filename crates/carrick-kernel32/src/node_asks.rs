//! What Node's program asks until it has printed an answer, and nobody before it did: how much memory there is, the language, which processors belong together, and how a pipe waits. And a thread that
//! ends with its library.
use crate::{
    carrick_tell_free_memory, carrick_tell_memory, gives, machine, says, text, ExitThread,
    SetLastError,
};
use carrick_nt_abi::{
    GuestVa, IoStatusBlock, MemoryInformation, MemoryStatus, NtHandle, NtStatus,
    ProcessorInformation, SystemInfo, Win32Error,
};
use carrick_nt_user::{has_room, language, memory_status, pipe_becomes, processors, Speaks};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryInformationFile(
        file: NtHandle,
        block: *mut IoStatusBlock,
        to: *mut u32,
        room: u32,
        class: u32,
    ) -> NtStatus;
}

/// How many of the program's addresses nobody has yet. Other threads may take some meanwhile, as at any time.
///
/// Bare: a count of bytes.
unsafe fn free_addresses() -> u64 {
    let (mut free, mut at) = (0, SystemInfo::LOWEST.as_u64());
    while at < SystemInfo::HIGHEST.as_u64() {
        let mut its = MemoryInformation::default();
        let to = GuestVa::new(&raw mut its as u64);
        if carrick_tell_memory(GuestVa::new(at), to) != NtStatus::STATUS_SUCCESS || its.len == 0 {
            break;
        }
        if its.state == MemoryInformation::FREE {
            free += its.len
        }
        at += its.len
    }
    free
}
/// How much memory the whole machine has. It says the same in each container.
///
/// Who calls it: V8 and libuv, to know how large a heap may be (`SysInfo::AmountOfPhysicalMemory` in `deps/v8/src/base/sys-info.cc`, `uv_get_total_memory` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GlobalMemoryStatusEx function, MEMORYSTATUSEX structure
///
/// # Safety
/// The place for the answer has to be there, and its length in it.
#[no_mangle]
pub unsafe extern "system" fn GlobalMemoryStatusEx(to: *mut MemoryStatus) -> i32 {
    if (*to).len != MemoryStatus::LEN {
        return says(NtStatus::STATUS_INVALID_PARAMETER);
    }
    let mut both = [0; 2];
    carrick_tell_free_memory(&mut both);
    let [memory, free] = both;
    gives(to, memory_status(memory, free, free_addresses()));
    1
}

/// What the language is called. Everybody speaks English here.
///
/// Who calls it: ICU, for the words and numbers that a program shows (`getDefaultLocaleID` in `deps/icu-small/source/common/putil.cpp` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetLocaleInfoEx function
///
/// # Safety
/// The name has to be there, or null, and room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetLocaleInfoEx(
    name: *const u16,
    kind: u32,
    to: *mut u16,
    room: i32,
) -> i32 {
    let of = if name.is_null() {
        Speaks::TheUser
    } else {
        Speaks::Named(text(name))
    };
    let its = language(of, kind).and_then(|its| Ok((its, has_room(its, room)?)));
    match its {
        Ok((its, needs)) => {
            if room != 0 {
                for (nth, letter) in its.bytes().chain([0]).enumerate() {
                    gives(to.add(nth), letter.into())
                }
            }
            needs
        }
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

/// Which processors belong together. The program says how many bytes it has room for, and hears how many it needs.
///
/// Who calls it: Abseil, to count the cores (`absl/base/internal/sysinfo.cc` in `deps/v8/third_party/abseil-cpp` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetLogicalProcessorInformation function
///
/// # Safety
/// There has to be room for so many bytes, and the place for the length.
#[no_mangle]
pub unsafe extern "system" fn GetLogicalProcessorInformation(
    to: *mut ProcessorInformation,
    len: *mut u32,
) -> i32 {
    let [cpus, _] = machine();
    let all = processors(cpus);
    let needs = all.clone().count() as u32 * ProcessorInformation::LEN;
    let room = *len;
    gives(len, needs);
    if room < needs {
        SetLastError(Win32Error::INSUFFICIENT_BUFFER);
        return 0;
    }
    for (nth, its) in all.enumerate() {
        gives(to.add(nth), its)
    }
    1
}

/// How a pipe waits, and how much is read at once. Ours stay as they begin. How many bytes go together and how long somebody waits for them is only for pipes between two machines, and nobody reads it.
///
/// Who calls it: libuv, for each standard handle that is a pipe (`uv_pipe_open` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: SetNamedPipeHandleState function
///
/// # Safety
/// The mode has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn SetNamedPipeHandleState(
    pipe: NtHandle,
    mode: *const u32,
    _together: *const u32,
    _waits: *const u32,
) -> i32 {
    // Then nothing changes, and Windows doesn't even look at the handle.
    if mode.is_null() {
        return 1;
    }
    /// `FileAccessInformation`.
    const RIGHTS: u32 = 8;
    let (mut block, mut rights) = (IoStatusBlock::default(), 0);
    let status = NtQueryInformationFile(pipe, &mut block, &mut rights, 4, RIGHTS);
    if says(status) == 0 {
        return 0;
    }
    match pipe_becomes(*mode, rights) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

/// Says of all shared memory that nobody has written it.
///
/// Who calls it: Node makes some with a name, so that a debugger can wake it, and goes on without (`StartWatchdogHandler` in `src/inspector_agent.cc` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateFileMappingW function
#[no_mangle]
pub extern "system" fn CreateFileMappingW(
    _file: NtHandle,
    _security: GuestVa,
    _protection: u32,
    _len_above: u32,
    _len_below: u32,
    _name: *const u16,
) -> NtHandle {
    SetLastError(Win32Error::CALL_NOT_IMPLEMENTED);
    NtHandle::NULL
}

/// Nobody can make shared memory here, so none has this name.
///
/// Who calls it: Node, to wake the debugger of another Node (`process._debugProcess`, `DebugProcess` in `src/node_process_methods.cc` in Node v26.15.1). It looks for
/// the memory that the other one has made with [`CreateFileMappingW`], and throws an error if there is none.
///
/// Citations:
/// - Microsoft Learn: OpenFileMappingW function
#[no_mangle]
pub extern "system" fn OpenFileMappingW(
    _access: u32,
    _inherits: i32,
    _name: *const u16,
) -> NtHandle {
    SetLastError(Win32Error::FILE_NOT_FOUND);
    NtHandle::NULL
}

/// A thread ends, and doesn't need its library any more. All of ours stay to the program's end anyway.
///
/// Who calls it: a thread that a runtime library of C has started, as it ends.
///
/// Citations:
/// - Microsoft Learn: FreeLibraryAndExitThread function
///
/// # Safety
/// As [`ExitThread`].
#[no_mangle]
pub unsafe extern "system" fn FreeLibraryAndExitThread(_library: GuestVa, code: u32) -> ! {
    ExitThread(code)
}

/// Names of files are in the letters of the system, and not in those of an old console. Only `SetFileApisToOEM` would change that, and nobody has it here.
///
/// Who calls it: `node.exe` v26.15.1, once its script comes from a file.
///
/// Citations:
/// - Microsoft Learn: AreFileApisANSI function
#[no_mangle]
pub extern "system" fn AreFileApisANSI() -> i32 {
    1
}

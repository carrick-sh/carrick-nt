//! What our `kernel32` asks the kernel about files. `services!` has those that give nothing back.
use crate::asks;
use carrick_nt_abi::{
    GuestVa, IoStatusBlock, Lists, NewNamedPipe, NtHandle, NtServiceId, NtStatus, ObjectAttributes,
    Opens, PipeRights,
};

/// One word that a call gives back, if it's done.
///
/// # Safety
/// `to` is on the stack of our `kernel32`.
pub(crate) unsafe fn gives<T>(
    done: (NtStatus, [u64; 2]),
    to: *mut T,
    its: impl FnOnce(u64) -> T,
) -> NtStatus {
    let (status, [word, _]) = done;
    if status == NtStatus::STATUS_SUCCESS {
        to.write(its(word))
    }
    status
}
/// `GetHandleInformation`: whether it goes along to a program that this one starts.
#[no_mangle]
unsafe extern "system" fn carrick_tell_mark(handle: NtHandle, to: *mut u32) -> NtStatus {
    let done = asks(NtServiceId::TellsMark, [handle.as_u64(), 0, 0, 0]);
    gives(done, to, |its| its as u32)
}
/// `CreateFileW`: the path below the drive, how many units it has, and what `FileAsked` makes of the rest. `to` gets the handle, and what has been done.
#[no_mangle]
pub(crate) unsafe extern "system" fn carrick_open_file(
    path: *const u16,
    units: u64,
    asked: *const [u64; 2],
    to: *mut [u64; 2],
) -> NtStatus {
    let [first, second] = *asked;
    let (status, both) = asks(NtServiceId::OpensFile, [path as u64, units, first, second]);
    if status == NtStatus::STATUS_SUCCESS {
        to.write(both)
    }
    status
}
/// `CreateFileW` for `NUL`.
#[no_mangle]
unsafe extern "system" fn carrick_open_nothing(how: Opens, to: *mut NtHandle) -> NtStatus {
    let words = [how.as_u32().into(), 0, 0, 0];
    let done = asks(NtServiceId::OpensNothing, words);
    gives(done, to, NtHandle::from_raw)
}
/// `CreateNamedPipeW`. `to` gets the handle, and whether the name was there already: 1 or 0.
#[no_mangle]
unsafe extern "system" fn carrick_make_named_pipe(
    new: *const NewNamedPipe,
    to: *mut [u64; 2],
) -> NtStatus {
    let (status, both) = asks(NtServiceId::MakesNamedPipe, [new as u64, 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        to.write(both)
    }
    status
}
/// `CreateFileW` with a pipe's name: that, how many units it has, the handle's rights, and whether it may go on after a call.
#[no_mangle]
unsafe extern "system" fn carrick_open_named_pipe(
    name: *const u16,
    units: u64,
    rights: PipeRights,
    goes_on: u32,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [name as u64, units, rights.as_u32().into(), goes_on.into()];
    let done = asks(NtServiceId::OpensNamedPipe, words);
    gives(done, to, NtHandle::from_raw)
}
/// The program that has come to a pipe, or 0, and the one that has made it.
#[no_mangle]
unsafe extern "system" fn carrick_tell_pipe(pipe: NtHandle, to: *mut [u64; 2]) -> NtStatus {
    let (status, both) = asks(NtServiceId::TellsPipe, [pipe.as_u64(), 0, 0, 0]);
    if status == NtStatus::STATUS_SUCCESS {
        to.write(both)
    }
    status
}
/// `PeekNamedPipe`: how many bytes are there.
#[no_mangle]
unsafe extern "system" fn carrick_look_into_pipe(pipe: NtHandle, to: *mut u64) -> NtStatus {
    let words = [pipe.as_u64(), 0, 0, 0];
    gives(asks(NtServiceId::LooksIntoPipe, words), to, |count| count)
}
/// `SetFilePointerEx`: how far, from where, and where it's then.
#[no_mangle]
unsafe extern "system" fn carrick_move_in_file(
    file: NtHandle,
    by: i64,
    from: u32,
    to: *mut u64,
) -> NtStatus {
    let words = [file.as_u64(), by as u64, from.into(), 0];
    gives(asks(NtServiceId::MovesInFile, words), to, |now| now)
}
/// The next names of a folder: where they go, how many bytes there are, and from where on. `to` says how many bytes have come.
#[no_mangle]
unsafe extern "system" fn carrick_list_folder(
    folder: NtHandle,
    room: GuestVa,
    len: u32,
    how: Lists,
    to: *mut u64,
) -> NtStatus {
    let words = [
        folder.as_u64(),
        room.as_u64(),
        len.into(),
        how.as_u32().into(),
    ];
    gives(asks(NtServiceId::ListsFolder, words), to, |len| len)
}
/// The path of the current folder below the drive, and how many units it has.
#[no_mangle]
pub(crate) unsafe extern "system" fn carrick_tell_folder(path: *mut u16, to: *mut u64) -> NtStatus {
    let words = [path as u64, 0, 0, 0];
    gives(asks(NtServiceId::TellsFolder, words), to, |len| len)
}
/// `GetFinalPathNameByHandleW`: where the path behind the drive goes, and for how many letters there is room. `count` says how many it has. Only if there is room for all, they are there.
#[no_mangle]
unsafe extern "system" fn carrick_tell_path(
    file: NtHandle,
    to: *mut u16,
    room: u64,
    count: *mut u64,
) -> NtStatus {
    let words = [file.as_u64(), to as u64, room, 0];
    gives(asks(NtServiceId::TellsPath, words), count, |its| its)
}
/// The next names of a folder. libuv lists one so (`fs__scandir` in `deps/uv/src/win/fs.c`, Node v26.15.1), and nobody on our way asks for a single name, for those that fit a pattern, or
/// for another kind of entry. Whoever does hears that nobody has written it.
///
/// Citations:
/// - Microsoft Learn: NtQueryDirectoryFile function
///
/// # Safety
/// The places for the block and for the names have to be there.
#[no_mangle]
unsafe extern "system" fn NtQueryDirectoryFile(
    folder: NtHandle,
    event: NtHandle,
    then: GuestVa,
    with: GuestVa,
    block: *mut IoStatusBlock,
    room: GuestVa,
    len: u32,
    class: u32,
    only_one: u8,
    pattern: GuestVa,
    anew: u8,
) -> NtStatus {
    /// `FileDirectoryInformation`.
    const PLAIN: u32 = 1;
    // The page's structure has 72 bytes, with one letter of the name.
    if len < 72 {
        return NtStatus::STATUS_INFO_LENGTH_MISMATCH;
    }
    let waits = event.as_u64() | then.as_u64() | with.as_u64() == 0;
    if class != PLAIN || only_one != 0 || pattern.as_u64() != 0 || !waits {
        return NtStatus::STATUS_NOT_IMPLEMENTED;
    }
    let from = if anew == 0 { Lists::ON } else { Lists::ANEW };
    let mut count = 0;
    let status = carrick_list_folder(folder, room, len, from.with(Lists::PLAIN), &mut count);
    match status {
        NtStatus::STATUS_SUCCESS => block.write(IoStatusBlock::success(count)),
        NtStatus::STATUS_NO_MORE_FILES | NtStatus::STATUS_INVALID_PARAMETER => {
            block.write(IoStatusBlock::error(status))
        }
        _ => {}
    }
    status
}
/// Issues Carrick NT syscall 96 (`NtCreateFile`). Go's `os.Root` opens each file so, below the handle of a folder (`Openat` in `internal/syscall/windows/at_windows.go`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: NtCreateFile function
///
/// # Safety
/// The kernel looks at all places itself.
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn NtCreateFile(
    _to: *mut NtHandle,
    _rights: u32,
    _what: *const ObjectAttributes,
    _block: *mut IoStatusBlock,
    _length: *const i64,
    _marks: u32,
    _shares: u32,
    _how: u32,
    _options: u32,
    _more: GuestVa,
    _more_len: u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, {service}",
        "syscall",
        "ret",
        service = const NtServiceId::NtCreateFile.as_u32(),
    );
}
/// Issues Carrick NT syscall 97 (`NtSetInformationFile`). Our `kernel32` sets by it all that it sets by a handle, and so does Go's `os.Root` (`internal/syscall/windows/at_windows.go`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: NtSetInformationFile function
///
/// # Safety
/// The kernel looks at all places itself.
#[no_mangle]
#[unsafe(naked)]
unsafe extern "system" fn NtSetInformationFile(
    _file: NtHandle,
    _block: *mut IoStatusBlock,
    _what: GuestVa,
    _len: u32,
    _class: u32,
) -> NtStatus {
    core::arch::naked_asm!(
        "mov r10, rcx",
        "mov eax, {service}",
        "syscall",
        "ret",
        service = const NtServiceId::NtSetInformationFile.as_u32(),
    );
}
/// `NtCreateFile` for something that is there. Windows gave the same answers to both (`open_rules.json`).
///
/// Citations:
/// - Microsoft Learn: NtOpenFile function
///
/// # Safety
/// The kernel looks at all places itself.
#[no_mangle]
unsafe extern "system" fn NtOpenFile(
    to: *mut NtHandle,
    rights: u32,
    what: *const ObjectAttributes,
    block: *mut IoStatusBlock,
    shares: u32,
    options: u32,
) -> NtStatus {
    /// `FILE_OPEN`.
    const OPEN: u32 = 1;
    let no_length = core::ptr::null();
    let nothing = GuestVa::NULL;
    NtCreateFile(
        to, rights, what, block, no_length, 0, shares, OPEN, options, nothing, 0,
    )
}

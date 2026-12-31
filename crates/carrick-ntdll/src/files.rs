//! What our `kernel32` asks the kernel about files. `services!` has those that give nothing back.
use crate::asks;
use carrick_nt_abi::{GuestVa, IoStatusBlock, Lists, NtHandle, NtServiceId, NtStatus, Opens};

/// One word that a call gives back, if it's done.
///
/// # Safety
/// `to` is on the stack of our `kernel32`.
unsafe fn gives<T>(done: (NtStatus, [u64; 2]), to: *mut T, its: impl FnOnce(u64) -> T) -> NtStatus {
    let (status, [word, _]) = done;
    if status == NtStatus::STATUS_SUCCESS {
        to.write(its(word))
    }
    status
}
/// `CreateFileW`: the path below the drive, and how many units it has.
#[no_mangle]
unsafe extern "system" fn carrick_open_file(
    path: *const u16,
    units: u64,
    how: Opens,
    to: *mut NtHandle,
) -> NtStatus {
    let words = [path as u64, units, how.as_u32().into(), 0];
    gives(asks(NtServiceId::OpensFile, words), to, NtHandle::from_raw)
}
/// `CreateFileW` for `NUL`.
#[no_mangle]
unsafe extern "system" fn carrick_open_nothing(how: Opens, to: *mut NtHandle) -> NtStatus {
    let words = [how.as_u32().into(), 0, 0, 0];
    let done = asks(NtServiceId::OpensNothing, words);
    gives(done, to, NtHandle::from_raw)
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
unsafe extern "system" fn carrick_tell_folder(path: *mut u16, to: *mut u64) -> NtStatus {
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

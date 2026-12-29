//! What our `kernel32` asks the kernel about files. `services!` has those that give nothing back.
use crate::asks;
use carrick_nt_abi::{GuestVa, NtHandle, NtServiceId, NtStatus, Opens};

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
/// The next names of a folder: where they go, how many bytes there are, and whether it begins again. `to` says how many bytes have come.
#[no_mangle]
unsafe extern "system" fn carrick_list_folder(
    folder: NtHandle,
    room: GuestVa,
    len: u32,
    again: u32,
    to: *mut u64,
) -> NtStatus {
    let words = [folder.as_u64(), room.as_u64(), len.into(), again.into()];
    gives(asks(NtServiceId::ListsFolder, words), to, |len| len)
}
/// The path of the current folder below the drive, and how many units it has.
#[no_mangle]
unsafe extern "system" fn carrick_tell_folder(path: *mut u16, to: *mut u64) -> NtStatus {
    let words = [path as u64, 0, 0, 0];
    gives(asks(NtServiceId::TellsFolder, words), to, |len| len)
}

//! Mutexes. What they do is in our kernel, and what their names mean in [`carrick_nt_user::ObjectName`].
use crate::{
    carrick_let_mutex_go, carrick_make_mutex, marked, says, text, texts::wide_name, SetLastError,
};
use carrick_nt_abi::{GuestVa, NtHandle, Win32Error};
use carrick_nt_user::ObjectName;

/// Makes a mutex, or a handle for the one that has this name already. Then the last error is 183, and nobody asks who has it. All
/// programs of the container know the name.
///
/// Citations:
/// - Microsoft Learn: CreateMutexW function
///
/// # Safety
/// The name has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn CreateMutexW(
    security: GuestVa,
    is_owned: i32,
    name: *const u16,
) -> NtHandle {
    if name.is_null() {
        return marked(security, makes(is_owned, ObjectName::NONE));
    }
    let name = text(name);
    if name.len() >= ObjectName::ROOM {
        return no(Win32Error::FILENAME_EXCED_RANGE);
    }
    match ObjectName::of(name) {
        Ok(name) => marked(security, makes(is_owned, name)),
        Err(why) => no(why),
    }
}
/// The same with a name in the letters of the code page.
///
/// Citations:
/// - Microsoft Learn: CreateMutexA function
///
/// # Safety
/// The name has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn CreateMutexA(
    security: GuestVa,
    is_owned: i32,
    name: *const u8,
) -> NtHandle {
    if name.is_null() {
        return CreateMutexW(security, is_owned, core::ptr::null());
    }
    wide_name(name).map_or_else(
        || no(Win32Error::FILENAME_EXCED_RANGE),
        |name| CreateMutexW(security, is_owned, name.as_ptr()),
    )
}
unsafe fn makes(is_owned: i32, name: ObjectName<'_>) -> NtHandle {
    let (mut mutex, mut was_there) = (NtHandle::NULL, 0);
    let status = carrick_make_mutex(
        (is_owned != 0).into(),
        name.units.as_ptr(),
        name.units.len() as u32,
        name.is_global.into(),
        &mut mutex,
        &mut was_there,
    );
    if says(status) != 0 {
        // Also "it worked" is said here (`rust_names.json`).
        SetLastError(if was_there != 0 {
            Win32Error::ALREADY_EXISTS
        } else {
            Win32Error::NONE
        })
    }
    mutex
}
fn no(why: Win32Error) -> NtHandle {
    SetLastError(why);
    NtHandle::NULL
}
/// Lets a mutex go, once. The caller has to have it.
///
/// Citations:
/// - Microsoft Learn: ReleaseMutex function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn ReleaseMutex(mutex: NtHandle) -> i32 {
    says(carrick_let_mutex_go(mutex))
}

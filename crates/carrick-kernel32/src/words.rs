//! The words for an error, and the folder in which a program is.
use crate::{gives, libraries::tells, text, SetLastError};
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::{fits, goes_to, Message, FOLDER};

/// The words are our own. With too little room a program gets the beginning of them, and the error says so.
///
/// Citations:
/// - Microsoft Learn: FormatMessageW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn FormatMessageW(
    how: u32,
    _from: GuestVa,
    code: u32,
    language: u32,
    to: *mut u16,
    room: u32,
    _arguments: GuestVa,
) -> u32 {
    let message = match Message::of(how, code, language) {
        Ok(message) => message,
        Err(why) => {
            SetLastError(why);
            return 0;
        }
    };
    let found = fits(message.count(), room);
    let Some(last) = (room as usize).checked_sub(1) else {
        SetLastError(Win32Error::INSUFFICIENT_BUFFER);
        return 0;
    };
    let mut end = 0;
    for (nth, letter) in message.letters().take(last).enumerate() {
        gives(to.add(nth), letter);
        end = nth + 1
    }
    gives(to.add(end), 0);
    found.unwrap_or_else(|_| {
        SetLastError(Win32Error::INSUFFICIENT_BUFFER);
        0
    })
}

/// Citations:
/// - Microsoft Learn: GetCurrentDirectory function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetCurrentDirectoryW(room: u32, to: *mut u16) -> u32 {
    tells(
        FOLDER.as_bytes().iter().map(|its| u16::from(*its)),
        to,
        room,
    )
}
/// Citations:
/// - Microsoft Learn: SetCurrentDirectory function
///
/// # Safety
/// The path has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn SetCurrentDirectoryW(path: *const u16) -> i32 {
    match goes_to(text(path)) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

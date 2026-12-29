//! The words for an error.
use crate::{gives, SetLastError};
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::{fits, Message};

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

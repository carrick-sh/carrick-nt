//! Texts in the letters of a code page, which is UTF-8, and in UTF-16.
//!
//! What a text becomes is in `carrick-nt-user`, where it can be tested. Here are the calls.
use crate::{gives, taken, text, SetLastError};
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::{Compare, Into, Length, ObjectName, Rewrite, CODE_PAGE};

/// Each unit of a text, as it lies there. A program may change it at the same time, so each is read only once.
///
/// # Safety
/// So many of them have to be there, or a zero.
unsafe fn units<T: Copy + Default + PartialEq>(
    from: *const T,
    length: Length,
) -> impl Iterator<Item = T> {
    let (mut nth, mut is_over) = (0, false);
    core::iter::from_fn(move || {
        if is_over || length == Length::Units(nth) {
            return None;
        }
        // SAFETY: as above.
        let its = unsafe { taken(from.wrapping_add(nth)) };
        is_over = length == Length::ToItsZero && its == T::default();
        nth += 1;
        Some(its)
    })
}
fn or_none(count: Result<i32, Win32Error>) -> i32 {
    count.unwrap_or_else(|why| {
        SetLastError(why);
        0
    })
}
/// Whether both places can be right.
fn places<A, B>(from: *const A, to: *mut B, room: i32) -> Result<(), Win32Error> {
    let is_wrong = from.is_null() || room != 0 && (to.is_null() || to.addr() == from.addr());
    if is_wrong {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    Ok(())
}

/// Citations:
/// - Microsoft Learn: MultiByteToWideChar function
///
/// # Safety
/// The text has to be there, and the room.
#[no_mangle]
pub unsafe extern "system" fn MultiByteToWideChar(
    page: u32,
    how: u32,
    from: *const u8,
    len: i32,
    to: *mut u16,
    room: i32,
) -> i32 {
    let ask = places(from, to, room).and_then(|()| Rewrite::of(Into::Wide, page, how, len, room));
    or_none(
        ask.and_then(|ask| ask.widens(units(from, ask.length), |at, unit| gives(to.add(at), unit))),
    )
}
/// UTF-8 can write every letter but half of a pair, and that one becomes U+FFFD, whatever letter the program wants instead (`node_again.json`). Microsoft's page says that a
/// program may pass neither of the last two for UTF-8, and Windows takes both.
///
/// Who calls it: the C++ library in `node.exe` v26.15.1, for each path that becomes a text. It passes a place for "was a letter replaced".
///
/// Citations:
/// - Microsoft Learn: WideCharToMultiByte function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn WideCharToMultiByte(
    page: u32,
    how: u32,
    from: *const u16,
    len: i32,
    to: *mut u8,
    room: i32,
    _instead: GuestVa,
    was_instead: *mut i32,
) -> i32 {
    let ask = places(from, to, room).and_then(|()| Rewrite::of(Into::Narrow, page, how, len, room));
    or_none(ask.and_then(|ask| {
        let says = |its: bool| {
            if !was_instead.is_null() {
                gives(was_instead, its.into())
            }
        };
        ask.narrows(
            units(from, ask.length),
            |at, byte| gives(to.add(at), byte),
            says,
        )
    }))
}
/// Citations:
/// - Microsoft Learn: GetACP function
#[no_mangle]
pub extern "system" fn GetACP() -> u32 {
    CODE_PAGE
}
/// Nothing is a console here, and Windows gives a program without one the same answer.
///
/// Citations:
/// - Microsoft Learn: GetConsoleOutputCP function
#[no_mangle]
pub extern "system" fn GetConsoleOutputCP() -> u32 {
    CODE_PAGE
}
/// Citations:
/// - Microsoft Learn: lstrlenW function
///
/// # Safety
/// The text has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn lstrlenW(its: *const u16) -> i32 {
    if its.is_null() {
        return 0;
    }
    i32::try_from(text(its).len()).unwrap_or(i32::MAX)
}

/// Which of two texts comes first, by the numbers of their units. If somebody wants large and small letters to be the same, they are so by the table that names of
/// files have too.
///
/// Who calls it: libuv, SQLite, OpenSSL and the writer of reports in Node v26.15.1, for names of files and of variables.
///
/// Citations:
/// - Microsoft Learn: CompareStringOrdinal function
///
/// # Safety
/// Both texts have to be there, as long as they are said to be, or null.
#[no_mangle]
pub unsafe extern "system" fn CompareStringOrdinal(
    one: *const u16,
    one_len: i32,
    other: *const u16,
    other_len: i32,
    any_size: i32,
) -> i32 {
    let its = if one.is_null() || other.is_null() {
        Err(Win32Error::INVALID_PARAMETER)
    } else {
        Compare::of(one_len, other_len, any_size)
    };
    or_none(its.map(|its| {
        its.texts(units(one, its.one), units(other, its.other))
            .as_i32()
    }))
}

/// Room for a name: `MAX_PATH`.
pub(crate) const NAME: usize = ObjectName::ROOM;
/// The name of a library or a mutex, for the functions that want UTF-16. `None` if it's longer than any that is there.
///
/// # Safety
/// It has to be there, up to its zero.
pub(crate) unsafe fn wide_name(name: *const u8) -> Option<[u16; NAME]> {
    wide(name)
}
/// The same with another room.
///
/// # Safety
/// As above.
pub(crate) unsafe fn wide<const ROOM: usize>(name: *const u8) -> Option<[u16; ROOM]> {
    let mut its = [0; ROOM];
    let ask = Rewrite::of(Into::Wide, CODE_PAGE, 0, -1, ROOM as i32).ok()?;
    ask.widens(units(name, ask.length), |at, unit| its[at] = unit)
        .ok()?;
    Some(its)
}

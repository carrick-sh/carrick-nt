//! The words for an error.
use crate::{gives, heap::takes, SetLastError};
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::{fits, Message};

/// What both functions are asked.
struct Asks {
    /// Bare: the flags, the error and the language, as a program passes them.
    how: u32,
    code: u32,
    language: u32,
    /// Bare: a count of letters. For a block it's the least that the block has to have.
    room: u32,
    /// With too little room a program gets the beginning. `FormatMessageA` writes nothing then (`node_again.json`).
    may_be_cut: bool,
}
impl Asks {
    /// The words, in units of the caller's kind.
    ///
    /// # Safety
    /// There has to be room for so many of them, or for the address of a block.
    unsafe fn answered<T: Copy + From<u8>>(self, to: *mut T) -> Result<u32, Win32Error> {
        if Message::is_for_a_block(self.how) {
            // Whoever gets no words finds null there.
            gives(to.cast(), GuestVa::NULL);
        }
        let message = Message::of(self.how, self.code, self.language)?;
        if Message::is_for_a_block(self.how) {
            let units = message.count().saturating_add(1).max(self.room as usize);
            let bytes = units.saturating_mul(size_of::<T>());
            let block = takes(bytes as u64);
            if block.is_null() {
                return Err(Win32Error::NOT_ENOUGH_MEMORY);
            }
            let words: *mut T = core::ptr::with_exposed_provenance_mut(block.as_u64() as usize);
            let count = puts(&message, words, units);
            gives(to.cast(), block);
            return Ok(count as u32);
        }
        let room = self.room as usize;
        let count = fits(message.count(), self.room);
        if room != 0 && (count.is_ok() || self.may_be_cut) {
            puts(&message, to, room);
        }
        count.map_err(|_| Win32Error::INSUFFICIENT_BUFFER)
    }
}
/// As much of it as there is room for, and a zero behind that.
///
/// # Safety
/// There is room for so many units, and for one at least.
unsafe fn puts<T: Copy + From<u8>>(message: &Message, to: *mut T, room: usize) -> usize {
    let mut end = 0;
    for letter in message.letters().take(room.saturating_sub(1)) {
        gives(to.add(end), letter.into());
        end += 1
    }
    gives(to.add(end), 0.into());
    end
}
fn or_none(count: Result<u32, Win32Error>) -> u32 {
    count.unwrap_or_else(|why| {
        SetLastError(why);
        0
    })
}

/// The words are our own. With too little room a program gets the beginning of them, and the error says so.
///
/// Citations:
/// - Microsoft Learn: FormatMessageW function
///
/// # Safety
/// There has to be room for so many letters, or for the address of a block.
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
    or_none(
        Asks {
            how,
            code,
            language,
            room,
            may_be_cut: true,
        }
        .answered(to),
    )
}
/// The same in the letters of the code page, which is UTF-8. With too little room a program gets nothing.
///
/// Who calls it: Node, for what a function of Windows says (`winapi_strerror` in `src/api/exceptions.cc` in Node v26.15.1), and libuv, for a library that can't be
/// loaded and before it gives up (`uv__dlerror` in `deps/uv/src/win/dl.c`, `uv_fatal_error` in `error.c`). All of them want a block, and give it back with
/// [`LocalFree`](crate::heap::LocalFree).
///
/// Citations:
/// - Microsoft Learn: FormatMessageA function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn FormatMessageA(
    how: u32,
    _from: GuestVa,
    code: u32,
    language: u32,
    to: *mut u8,
    room: u32,
    _arguments: GuestVa,
) -> u32 {
    or_none(
        Asks {
            how,
            code,
            language,
            room,
            may_be_cut: false,
        }
        .answered(to),
    )
}

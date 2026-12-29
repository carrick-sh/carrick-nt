//! The words of the program's environment. What a list of them looks like, and which one counts, [`carrick_nt_user::Words`] and
//! [`carrick_nt_user::Newest`] know. Here is their memory.
//!
//! The first list comes with the program (`carrick_nt_abi::OurParameters`). Every other one is a block of the program's heap: 16 bytes of ours, and
//! then the words.
use crate::{gives, heap, text, SetLastError};
use carrick_nt_abi::{GuestVa, Peb, RtlUserProcessParameters, Win32Error};
use carrick_nt_user::{fits, Newest, Shared64, Then, Which, Words};

static NEWEST: Newest<Shared64> = Newest::new(Shared64::new(0));
/// Bare: a count of bytes. The words behind them begin at a multiple of 16 too.
const HEAD: u64 = 16;

/// Where the words of a list begin.
unsafe fn words_of(which: Which) -> *const u16 {
    if which != Which::FIRST {
        return (which.address() + HEAD) as *const u16;
    }
    let peb: *const Peb;
    core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(pure, nomem, nostack));
    let told = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
    (*told).ours.environment.as_u64() as *const u16
}
/// The list's own word, for those that still read it when a new one comes. The first list needs none: nobody gives it back.
unsafe fn left<'a>(which: Which) -> Option<&'a Shared64> {
    (which != Which::FIRST).then(|| &*(which.address() as *const Shared64))
}
unsafe fn all_of<'a>(which: Which) -> Words<'a> {
    let at = words_of(which);
    let mut len = 0;
    while *at.add(len) != 0 {
        len += text(at.add(len)).len() + 1
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "a list is an address, and ends with an empty word"
    )]
    Words::of(core::slice::from_raw_parts(at, len))
}
unsafe fn done_with(which: Which, then: Then) {
    if then == Then::Goes {
        heap::back(GuestVa(which.address()))
    }
}
/// Does something with the words that count now. They stay as they are meanwhile, also if another thread sets one.
///
/// If the program's own memory fails in there, this list stays for ever.
pub unsafe fn reads<T>(does: impl FnOnce(Words<'_>) -> T) -> T {
    let which = NEWEST.take();
    let its = does(all_of(which));
    done_with(which, NEWEST.back(which, left(which)));
    its
}
/// What [`GetEnvironmentVariableW`] says. `None` if there is no such name.
///
/// Bare: UTF-16 and counts of its units, as a program has them.
pub unsafe fn says(name: &[u16], to: *mut u16, room: u32) -> Option<u32> {
    reads(|all| {
        let value = all.value(name)?;
        Some(match fits(value.len(), room) {
            Ok(len) => {
                if !to.is_null() {
                    for (nth, unit) in value.iter().chain(&[0]).enumerate() {
                        gives(to.add(nth), *unit)
                    }
                }
                len
            }
            Err(needs) => {
                // It's an empty text then, and nothing else changes.
                if room > 0 && !to.is_null() {
                    gives(to, 0)
                }
                needs
            }
        })
    })
}
/// The value of a name, and how long it is. With too little room it's how much room it needs, with the zero. Nobody looks at the size of the
/// name's letters. An empty value has the length 0 too, and only the last error says whether there is one: it stays as it was.
///
/// Citations:
/// - Microsoft Learn: GetEnvironmentVariableW function
///
/// # Safety
/// The name has to be there, and room for so many units.
#[no_mangle]
pub unsafe extern "system" fn GetEnvironmentVariableW(
    name: *const u16,
    to: *mut u16,
    room: u32,
) -> u32 {
    let its = if name.is_null() {
        None
    } else {
        says(text(name), to, room)
    };
    its.unwrap_or_else(|| {
        SetLastError(Win32Error::ENVVAR_NOT_FOUND);
        0
    })
}
/// Gives a name another value, or takes it away if the value is null. It's no mistake if there is no such name then.
///
/// Citations:
/// - Microsoft Learn: SetEnvironmentVariableW function
///
/// # Safety
/// The name has to be there, and the value too if it isn't null.
#[no_mangle]
pub unsafe extern "system" fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32 {
    let name = text(name);
    let value = if value.is_null() {
        None
    } else {
        Some(text(value))
    };
    loop {
        let was = NEWEST.take();
        let new = match all_of(was).with(name, value) {
            Ok(Some(changed)) => makes(changed.units()),
            Ok(None) => Ok(None),
            Err(why) => Err(why),
        };
        if let Ok(Some(new)) = new {
            if let Some(then) = NEWEST.becomes(was, left(was), new) {
                done_with(was, then);
                return 1;
            }
            // Another thread has set a word meanwhile. This one is set in that thread's list.
            heap::back(GuestVa(new.address()))
        }
        done_with(was, NEWEST.back(was, left(was)));
        match new {
            Ok(Some(_)) => {}
            Ok(None) => return 1,
            Err(why) => {
                SetLastError(why);
                return 0;
            }
        }
    }
}
/// A list in new memory. Nobody else knows it yet.
unsafe fn makes(units: impl Iterator<Item = u16> + Clone) -> Result<Option<Which>, Win32Error> {
    let bytes = HEAD + 2 * units.clone().count() as u64;
    let block = heap::takes(bytes);
    let which = Which::at(block.as_u64()).ok_or(Win32Error::NOT_ENOUGH_MEMORY)?;
    gives(block.as_u64() as *mut [u64; 2], [0; 2]);
    let to = words_of(which).cast_mut();
    for (nth, unit) in units.enumerate() {
        gives(to.add(nth), unit)
    }
    Ok(Some(which))
}

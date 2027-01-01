//! The words of the program's environment. What a list of them looks like, and which one counts, [`carrick_nt_user::Words`] and
//! [`carrick_nt_user::Newest`] know. Here is their memory.
//!
//! The first list comes with the program (`carrick_nt_abi::OurParameters`). Every other one is a block of the program's heap: 16 bytes of ours, and
//! then the words ([`carrick_nt_user::InBlock`]).
use crate::{gives, heap, text, SetLastError};
use carrick_nt_abi::{GuestVa, Peb, RtlUserProcessParameters, Win32Error};
use carrick_nt_user::{fits, InBlock, Lists, Newest, Shared64, Which, Words};

static NEWEST: Newest<Shared64> = Newest::new(Shared64::new(0));

/// The program's memory. Whoever makes one of these has to be in a program that our loader has laid out.
struct Memory;
impl Memory {
    /// Where the words of a list begin.
    fn words_of(which: Which) -> *const u16 {
        if which != Which::FIRST {
            return (which.address() + Which::HEAD) as *const u16;
        }
        // SAFETY: the loader has written all three, and nobody writes there again.
        unsafe {
            let peb: *const Peb;
            core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(pure, nomem, nostack));
            let told = (*peb).process_parameters.as_u64() as *const RtlUserProcessParameters;
            (*told).ours.environment.as_u64() as *const u16
        }
    }
}
impl Lists<Shared64> for Memory {
    fn words(&self, which: Which) -> Words<'_> {
        let at = Memory::words_of(which);
        let mut len = 0;
        // SAFETY: this thread has the list, so it's there, and it ends with an empty word.
        unsafe {
            while *at.add(len) != 0 {
                len += text(at.add(len)).len() + 1
            }
            #[expect(
                clippy::disallowed_methods,
                reason = "a list is an address, and ends with an empty word"
            )]
            Words::of(core::slice::from_raw_parts(at, len))
        }
    }
    fn left(&self, which: Which) -> Option<&Shared64> {
        // SAFETY: as above. The word is the first thing in the block.
        (which != Which::FIRST).then(|| unsafe { &*(which.address() as *const Shared64) })
    }
    fn makes(&self, units: impl Iterator<Item = u16> + Clone) -> Result<Which, Win32Error> {
        let list = InBlock(units);
        // SAFETY: the block is new, and has room for all of them.
        unsafe {
            let block = heap::takes(list.bytes());
            let which = Which::at(block.as_u64()).ok_or(Win32Error::NOT_ENOUGH_MEMORY)?;
            gives(block.as_u64() as *mut [u64; 2], [0; 2]);
            for (at, unit) in list.each() {
                gives((block.as_u64() + at) as *mut u16, unit)
            }
            Ok(which)
        }
    }
    fn gives_back(&self, which: Which) {
        // SAFETY: `makes` has got it from there, and nobody has it any more.
        unsafe { heap::back(GuestVa(which.address())) }
    }
}
/// Does something with the words that count now. They stay as they are meanwhile, also if another thread sets one.
///
/// If the program's own memory fails in there, this list stays for ever.
pub fn reads<T>(does: impl FnOnce(Words<'_>) -> T) -> T {
    NEWEST.reads(&Memory, does)
}
/// A copy of a word on the heap. Whoever gets it gives it back.
pub(crate) struct Copied {
    pub(crate) at: GuestVa,
    /// Bare: a count of units.
    pub(crate) units: u64,
}
/// The value of a name, or nothing if there is no such name. `None` without memory for it.
pub(crate) unsafe fn copies(name: &[u16]) -> Option<Copied> {
    reads(|all| {
        let value = all.value(name).unwrap_or(&[]);
        let at = heap::takes(size_of_val(value) as u64 + 1);
        if at.is_null() {
            return None;
        }
        for (nth, unit) in value.iter().enumerate() {
            gives((at.as_u64() as *mut u16).add(nth), *unit)
        }
        let units = value.len() as u64;
        Some(Copied { at, units })
    })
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
                // It's an empty text then. We leave the rest alone, and nobody has asked Windows about that.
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
/// Whether whoever looks for a program with this name should look in the current folder too: always, unless the variable `NoDefaultCurrentDirectoryInExePath` is there, whatever it says. Then only
/// for a name with a backslash in it. A `/` or a drive makes no difference (`child_ends.json`).
///
/// Who calls it: libuv, before it looks for the program of a child (`search_path` in `deps/uv/src/win/process.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: NeedCurrentDirectoryForExePathW function
///
/// # Safety
/// The name has to be there.
#[no_mangle]
pub unsafe extern "system" fn NeedCurrentDirectoryForExePathW(name: *const u16) -> i32 {
    let variable = b"NoDefaultCurrentDirectoryInExePath".map(u16::from);
    let has_a_folder = text(name).contains(&u16::from(b'\\'));
    (has_a_folder || reads(|all| all.value(&variable).is_none())).into()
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
    let value = (!value.is_null()).then(|| text(value));
    match NEWEST.sets(&Memory, name, value) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

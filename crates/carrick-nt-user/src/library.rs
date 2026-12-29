//! How a program finds a library, and a function in it, by their names (`library_names.json`).
use crate::large_name;
use carrick_nt_abi::{
    Image, Rva, Win32Error,
    exports::{ExportDirectory, OURS},
};
use carrick_wire::wrong;

const POINT: u16 = b'.' as u16;

/// A library that lies in memory.
#[derive(Clone, Copy, Debug)]
pub struct Library<'a> {
    image: Image<'a>,
    exports: Rva,
    /// Bare: a count of bytes.
    len: u32,
}
impl<'a> Library<'a> {
    /// `exports` is where its list of functions begins, and `len` how long that is.
    ///
    /// Bare: a count of bytes.
    pub fn new(image: Image<'a>, exports: Rva, len: u32) -> Library<'a> {
        Library {
            image,
            exports,
            len,
        }
    }
    fn says(&self) -> Option<ExportDirectory> {
        self.image.at(self.exports)?.take()
    }
    /// Where a function begins. "The spelling and case" must be the library's. What is only for ourselves isn't there, and neither is one that
    /// lives in another library: nobody goes on to that one yet.
    ///
    /// Bare: what a program has written.
    pub fn function(&self, wanted: &[u8]) -> Option<Rva> {
        if wanted.starts_with(OURS.as_bytes()) && !wrong!(OurOwnFunctionsAreFound) {
            return None;
        }
        let its = self.says()?;
        let (mut names, mut numbers) = (self.image.at(its.names)?, self.image.at(its.ordinals)?);
        // Whatever the count says, this ends with the image.
        for _ in 0..its.num_names {
            let (name, number) = (names.take::<Rva>()?, numbers.take::<u16>()?);
            let name = self.image.at(name)?.text(wanted.len());
            if name != Ok(wanted) {
                continue;
            }
            if u32::from(number) >= its.num_functions && !wrong!(ATableHasNoEnd) {
                return None;
            }
            let entry = u32::from(number).checked_mul(4)?;
            let at: Rva = self.image.at(its.functions.behind(entry)?)?.take()?;
            let is_elsewhere = at.after(self.exports).is_some_and(|into| into < self.len);
            let is_a_place = at != Rva(0) && (!is_elsewhere || wrong!(ATextIsAFunction));
            return is_a_place.then_some(at);
        }
        None
    }
}
/// Whether a program means the library whose file has this path. Small and large letters are the same, as in any name of a file.
///
/// It can say the name alone, or the whole path. If the name has no point, it means a `.dll`.
///
/// Bare: both are in UTF-16, and `wanted` is what a program has written.
pub fn means(wanted: &[u16], path: &[u16]) -> bool {
    const BACKSLASH: u16 = b'\\' as u16;
    let name = |its: &[u16]| {
        let behind = its.iter().rposition(|letter| *letter == BACKSLASH);
        behind.map_or(0, |at| at.saturating_add(1))
    };
    let at = name(wanted);
    let is_a_path = at != 0 && !wrong!(OnlyTheNameCounts);
    let its = if is_a_path {
        Some(path)
    } else {
        path.get(name(path)..)
    };
    let has_point = wanted.get(at..).is_some_and(|name| name.contains(&POINT));
    let ending: &[u8] = if has_point || wrong!(EveryNameIsWhole) {
        b""
    } else {
        b".dll"
    };
    let ending = ending.iter().map(|byte| u16::from(*byte));
    let wanted = if is_a_path {
        wanted
    } else {
        wanted.get(at..).unwrap_or_default()
    };
    let wanted = large_name(wanted.iter().copied().chain(ending));
    its.is_some_and(|its| !its.is_empty() && wanted.eq(large_name(its.iter().copied())))
}
/// What is behind each of the names that [`is_a_set`] knows.
pub const BEHIND_THE_SETS: &str = "kernelbase.dll";
/// "API sets", which Windows was asked about (`rust_asks.json`). Behind each is a number, and any will do. The numbers before that count.
const SETS: [&str; 3] = [
    "api-ms-win-core-file-l1-1-",
    "api-ms-win-core-heap-l1-1-",
    "api-ms-win-core-synch-l1-2-",
];
/// Whether this is no library's own name, but one of those that Windows has for a part of [`BEHIND_THE_SETS`]. It's written as any library's
/// name: in small or large letters, and with or without `.dll`. Programs in Rust find `WaitOnAddress` by such a name.
///
/// Bare: what a program has written, in UTF-16.
pub fn is_a_set(wanted: &[u16]) -> bool {
    let is = |its: &[u16], text: &str| {
        let text = text.bytes().map(u16::from);
        its.iter().copied().map(small).eq(text)
    };
    let point = wanted.iter().position(|letter| *letter == POINT);
    let (name, ending) = wanted.split_at(point.unwrap_or(wanted.len()));
    if !ending.is_empty() && !is(ending, ".dll") {
        return false;
    }
    SETS.iter().any(|set| {
        let Some((begins, number)) = name.split_at_checked(set.len()) else {
            return false;
        };
        let is_a_digit = |letter: &u16| u8::try_from(*letter).is_ok_and(|its| its.is_ascii_digit());
        let is_a_number = !number.is_empty() && number.iter().all(is_a_digit);
        is(begins, set) && (is_a_number || wrong!(ASetNeedsNoNumber))
    })
}
/// Windows knows small letters of other alphabets too. No library of ours has one in its name.
fn small(letter: u16) -> u16 {
    match u8::try_from(letter) {
        Ok(byte) => byte.to_ascii_lowercase().into(),
        Err(_) => letter,
    }
}

/// What a path has behind this folder, if it begins with it. Small and large letters are the same.
///
/// Bare: what a program has written, in UTF-16, and a folder without its last `\`.
pub fn in_folder<'w>(path: &'w [u16], folder: &[u8]) -> Option<&'w [u16]> {
    let (begins, rest) = path.split_at_checked(folder.len())?;
    let folder = folder.iter().map(|byte| small(u16::from(*byte)));
    let is_there = begins.iter().copied().map(small).eq(folder);
    let (first, name) = rest.split_first()?;
    let is_whole = *first == u16::from(b'\\') || wrong!(AFolderEndsAnywhere);
    (is_there && is_whole).then_some(name)
}

/// How many letters a text has, if a program has room for it and for a zero. If not, how much room it needs (`GetSystemDirectoryW`).
///
/// Bare: counts of letters.
pub fn fits(len: usize, room: u32) -> Result<u32, u32> {
    let len = u32::try_from(len).unwrap_or(u32::MAX);
    if len < room || wrong!(TheZeroNeedsNoRoom) && len == room {
        Ok(len)
    } else {
        Err(len.saturating_add(1))
    }
}

/// What a program looks for with `GetModuleHandleExW`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finds {
    /// The library with this name.
    AName,
    /// The one that has this address.
    AnAddress,
}
impl Finds {
    /// `GET_MODULE_HANDLE_EX_FLAG_PIN` and `GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT`: only one of them (`runtime_calls.json`).
    const STAYS: [u32; 3] = [0, 1, 2];
    /// `GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS`.
    const BY_ADDRESS: u32 = 4;
    /// Bare: bits, as a program says them.
    pub fn of(flags: u32) -> Result<Finds, Win32Error> {
        if !Self::STAYS.contains(&(flags & !Self::BY_ADDRESS)) && !wrong!(AnyFlagFindsALibrary) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        Ok(if flags & Self::BY_ADDRESS != 0 {
            Finds::AnAddress
        } else {
            Finds::AName
        })
    }
}

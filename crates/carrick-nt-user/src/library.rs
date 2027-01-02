//! How a program finds a library, and a function in it, by their names (`library_names.json`).
use crate::large_name;
use carrick_nt_abi::{
    Image, Numbers, Rva, Win32Error,
    exports::{ExportDirectory, OURS},
};
use carrick_wire::wrong;

const POINT: u16 = b'.' as u16;
/// "C:\Windows\system32", as Windows writes it itself (`library_names.json`).
///
/// Bare: a folder's name, without the last `\`.
pub const SYSTEM_FOLDER: &[u8] = br"C:\Windows\system32";
/// The same folder, as it's written in the path of a library that lies there (`node_cpus.json`).
pub const LIBRARIES_LIE_IN: &[u8] = br"C:\Windows\System32";

/// How somebody asks a library for a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called<'a> {
    /// Bare: whatever has been written there. "The spelling and case" must be the library's.
    Name(&'a [u8]),
    /// Bare: a number that only this library gives a meaning.
    Number(u16),
}
impl Called<'_> {
    /// What a program hears if a library doesn't have it (`library_names.json`).
    const fn missing(self) -> Win32Error {
        match self {
            Called::Name(_) => Win32Error::PROC_NOT_FOUND,
            Called::Number(_) => Win32Error::INVALID_ORDINAL,
        }
    }
}
/// What a library says of a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found<'a> {
    /// It has it, at this place.
    Here(Rva),
    /// "This is a forwarder RVA": another library has it.
    Elsewhere {
        /// Bare: its name, mostly without `.dll`.
        library: &'a [u8],
        /// What it's called there.
        wanted: Called<'a>,
    },
}
/// A function that isn't there, for whoever wants to say which one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nowhere<'a> {
    /// What a program hears of it.
    pub why: Win32Error,
    /// To which library somebody was sent last, and for what. `None`: the first one doesn't have it itself.
    ///
    /// Bare: a library's name, mostly without `.dll`.
    pub sent_to: Option<(&'a [u8], Called<'a>)>,
}
/// How long a text may be that sends somebody on: the name of a file and the name of a function.
///
/// Bare: a count of bytes. Microsoft's pages have no limit for the second one.
const MOST_OF_A_TEXT: usize = 4096;
/// How often somebody is sent on, at most. The host has the same limit for a file's list of imports.
///
/// Bare: a count.
const MOST_TIMES: usize = 16;

/// A library that lies in memory.
#[derive(Clone, Copy, Debug)]
pub struct Library<'a> {
    image: Image<'a>,
    exports: Rva,
    /// Bare: a count of bytes.
    len: u32,
    numbers: Numbers,
}
impl<'a> Library<'a> {
    /// `exports` is where its list of functions begins, and `len` how long that is. `numbers` says whether the numbers in it are right.
    ///
    /// Bare: a count of bytes.
    pub fn new(image: Image<'a>, exports: Rva, len: u32, numbers: Numbers) -> Library<'a> {
        Library {
            image,
            exports,
            len,
            numbers,
        }
    }
    fn says(&self) -> Option<ExportDirectory> {
        self.image.at(self.exports)?.take()
    }
    /// What it says of a function. What is only for ourselves isn't there, and no number of a library of ours is right.
    pub fn function(&self, wanted: Called<'_>) -> Option<Found<'a>> {
        match wanted {
            Called::Name(name) => self.by_name(name),
            Called::Number(_) if self.numbers != Numbers::OF_ITS_FILE => None,
            Called::Number(number) => {
                let its = self.says()?;
                let first = if wrong!(NumbersBeginAtNothing) {
                    0
                } else {
                    its.ordinal_base
                };
                self.nth(&its, u32::from(number).checked_sub(first)?)
            }
        }
    }
    fn by_name(&self, wanted: &[u8]) -> Option<Found<'a>> {
        if wanted.starts_with(OURS.as_bytes()) && !wrong!(OurOwnFunctionsAreFound) {
            return None;
        }
        let its = self.says()?;
        let (mut names, mut numbers) = (self.image.at(its.names)?, self.image.at(its.ordinals)?);
        // Whatever the count says, this ends with the image.
        for _ in 0..its.num_names {
            let (name, number) = (names.take::<Rva>()?, numbers.take::<u16>()?);
            let name = self.image.at(name)?.text(wanted.len());
            if name == Ok(wanted) {
                return self.nth(&its, number.into());
            }
        }
        None
    }
    /// The one at this place in its list.
    ///
    /// Bare: counted from 0.
    fn nth(&self, its: &ExportDirectory, nth: u32) -> Option<Found<'a>> {
        if nth >= its.num_functions && !wrong!(ATableHasNoEnd) {
            return None;
        }
        let entry = nth.checked_mul(4)?;
        let at: Rva = self.image.at(its.functions.behind(entry)?)?.take()?;
        if at == Rva(0) {
            return None;
        }
        let is_elsewhere = at.after(self.exports).is_some_and(|into| into < self.len);
        if !is_elsewhere || wrong!(ATextIsAFunction) {
            return Some(Found::Here(at));
        }
        let text = self.image.at(at)?.text(MOST_OF_A_TEXT).ok()?;
        // The last one: `a.b.says` is `says` in the file `a.b` (`late_ends.json`).
        let point = if wrong!(TheFirstPointDivides) {
            text.iter().position(|byte| *byte == b'.')
        } else {
            text.iter().rposition(|byte| *byte == b'.')
        }?;
        let (library, function) = text.split_at_checked(point)?;
        let (_, function) = function.split_first()?;
        let wanted = match function.split_first()? {
            (b'#', number) => {
                Called::Number(core::str::from_utf8(number).ok()?.parse::<u16>().ok()?)
            }
            _ => Called::Name(function),
        };
        Some(Found::Elsewhere { library, wanted })
    }
    /// Which library has a function, and where in it. That's this one, or another one to which it sends whoever asks. `other` finds a library by its name,
    /// if it's there: nobody loads one for this. `who` stands for this one, and `other` says who another one is.
    pub fn follows<Who>(
        self,
        who: Who,
        wanted: Called<'a>,
        other: impl Fn(&[u8]) -> Option<(Who, Library<'a>)>,
    ) -> Result<(Who, Rva), Win32Error> {
        self.looks(who, wanted, other).map_err(|no| no.why)
    }
    /// The same, and if it's nowhere, who was asked last.
    pub fn looks<Who>(
        self,
        who: Who,
        wanted: Called<'a>,
        other: impl Fn(&[u8]) -> Option<(Who, Library<'a>)>,
    ) -> Result<(Who, Rva), Nowhere<'a>> {
        let mut sent_to = None;
        let (mut who, mut its, mut wanted) = (who, self, wanted);
        let most = if wrong!(OnceIsEnough) { 1 } else { MOST_TIMES };
        // The last one may only have it itself.
        for _ in 0..=most {
            let no = |why| Nowhere { why, sent_to };
            match its.function(wanted).ok_or(no(wanted.missing()))? {
                Found::Here(at) => return Ok((who, at)),
                Found::Elsewhere {
                    library,
                    wanted: next,
                } => {
                    let next_one = Some((library, next));
                    if !wrong!(TheFirstOneLacksIt) {
                        sent_to = next_one
                    }
                    (who, its) = other(library).ok_or(Nowhere {
                        why: Win32Error::MOD_NOT_FOUND,
                        sent_to: next_one,
                    })?;
                    wanted = next
                }
            }
        }
        Err(Nowhere {
            why: Win32Error::PROC_NOT_FOUND,
            sent_to,
        })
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
    let ending = its_ending(wanted.get(at..).unwrap_or_default());
    let ending = ending.iter().map(|byte| u16::from(*byte));
    let wanted = if is_a_path {
        wanted
    } else {
        wanted.get(at..).unwrap_or_default()
    };
    let wanted = large_name(wanted.iter().copied().chain(ending));
    its.is_some_and(|its| !its.is_empty() && wanted.eq(large_name(its.iter().copied())))
}
/// What follows a file's name that has no point.
///
/// Bare: what a program has written, in UTF-16.
pub fn its_ending(name: &[u16]) -> &'static [u8] {
    if name.contains(&POINT) || wrong!(EveryNameIsWhole) {
        b""
    } else {
        b".dll"
    }
}
/// Whether a library that a program loads by its name alone may lie beside the program. Microsoft's own library for C counts only from Windows' folder, as for a file's list of imports.
///
/// Bare: what a program has written, in UTF-16.
pub fn may_lie_beside(name: &[u16]) -> bool {
    let whole = |its: &str| {
        name.iter()
            .copied()
            .map(small)
            .eq(its.bytes().map(u16::from))
    };
    !(whole("ucrtbase.dll") || whole("ucrtbase")) || wrong!(ALateRuntimeBesideItCounts)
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
    /// What that is for our `ntdll`: 0 only looks, 1 counts, and 2 is a pin.
    ///
    /// Bare: bits, as a program says them, and a word of ours.
    pub fn counts(flags: u32) -> u32 {
        match flags & !Self::BY_ADDRESS {
            1 => 2,
            2 if !wrong!(EveryLookCounts) => 0,
            _ => 1,
        }
    }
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

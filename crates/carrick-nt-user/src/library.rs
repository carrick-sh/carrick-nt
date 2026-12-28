//! How a program finds a library, and a function in it, by their names (`library_names.json`).
use carrick_nt_abi::{
    Image, Rva,
    exports::{ExportDirectory, OURS},
};
use carrick_wire::wrong;

/// Longer than any name of ours. Somebody else's file may have no zero for a long time.
const LONGEST_NAME: usize = 260;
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
    /// Whether a program means this one. Small and large letters are the same. If the name has no point, it means a `.dll`.
    ///
    /// A path is no name, and here nobody has it.
    ///
    /// Bare: what a program has written, in UTF-16.
    pub fn is_called(&self, wanted: &[u16]) -> bool {
        let its = self.says().and_then(|its| self.image.at(its.name));
        let Some(Ok(its)) = its.map(|its| its.text(LONGEST_NAME)) else {
            return false;
        };
        let has_point = wanted.contains(&POINT) || wrong!(EveryNameIsWhole);
        let ending: &[u8] = if has_point { b"" } else { b".dll" };
        let wanted = wanted.iter().copied().map(small);
        let wanted = wanted.chain(ending.iter().map(|byte| u16::from(*byte)));
        wanted.eq(its.iter().map(|byte| small(u16::from(*byte))))
    }
    /// Where a function begins. "The spelling and case" must be the library's. What is only for ourselves isn't there, and neither is one that
    /// lives in another library: ours have none, and a program's own file can't say so yet.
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

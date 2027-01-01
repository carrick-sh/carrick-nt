//! `CopyFileW`: how it opens both files (`copy_rules.json`). Whatever is wrong with the first one is said before anybody looks at the second one. A folder is refused on both sides, because neither open takes
//! one.
//!
//! The copy gets the marks of the first file, and then its bytes and the time at which that was written. When it was made is its own.
use crate::{FileAsked, Opening};
use carrick_nt_abi::{FileMarks, FileRights, FileShares, OpenOptions, Win32Error};
use carrick_wire::wrong;

/// What becomes of a file that is there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copies {
    /// The copy takes its place.
    Over,
    /// It stays, and there is no copy.
    OnlyNew,
}
/// Both ways to open the first file. The second one is only for a file that somebody has open to write, so that the first one is refused with [`SHARING_VIOLATION`](Win32Error::SHARING_VIOLATION). Otherwise
/// nobody may write to it meanwhile, and so nobody can copy a file onto itself.
pub fn copies_from() -> [FileAsked; 2] {
    let alone = FileShares::READING.with(FileShares::DELETING);
    let first = if wrong!(ACopyLetsOthersWrite) {
        FileShares::ALL
    } else {
        alone
    };
    let options = OpenOptions::WAITS.with(OpenOptions::NO_FOLDER);
    [first, FileShares::ALL].map(|shares| FileAsked::to_open(FileRights::TO_READ, shares, options))
}
impl Copies {
    /// How the second one is opened, for a first one with these marks. It's what a program would say to `CreateFileW`, so [`is_refused`](Opening::is_refused) has the last word about an error.
    pub fn onto(self, marks: FileMarks) -> Result<(Opening, FileAsked), Win32Error> {
        /// `GENERIC_WRITE`.
        const WRITES: u32 = 0x4000_0000;
        let how = match self {
            Copies::OnlyNew => 1,
            Copies::Over => 2,
        };
        let opening = Opening::of(WRITES, how, marks.as_u32())?;
        let shares = FileShares::READING.with(FileShares::WRITING);
        Ok((opening, opening.of_a_file(shares.as_u32())?))
    }
}

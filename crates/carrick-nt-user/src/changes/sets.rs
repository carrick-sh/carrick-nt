//! What a program sets by a file's handle, as far as it can be seen without the file: the class, how long the record has to be, and the right that the handle needs.
//!
//! **In this order:** the class, the length, the handle and its right, and then what is in the record (`copy_rules.json`).
use carrick_nt_abi::{
    BasicInfo, DeleteFlags, FileLen, FileRights, NtStatus, RenameHead, UserLength,
};
use carrick_wire::wrong;

/// The classes of `NtSetInformationFile` that somebody on our way sets for a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sets {
    /// `FileBasicInformation`: the [times and the marks](super::SetTimes).
    Basics,
    /// `FileRenameInformation`: [another name](super::Renames::of_the_old).
    Name,
    /// `FileRenameInformationEx`: [the same](super::Renames::of) with flags.
    NameByFlags,
    /// `FileDispositionInformation`: whether the name [goes](super::Deletes::of_the_old).
    Goes,
    /// `FileDispositionInformationEx`: [the same](super::Deletes::of) with flags.
    GoesByFlags,
    /// `FileEndOfFileInformation`: how long the file is.
    Length,
}
impl Sets {
    /// The last class on Microsoft's page about `FILE_INFORMATION_CLASS`, or one behind it. Windows was asked about 200, and about a far larger number (`copy_rules.json`, `first_calls.json`).
    ///
    /// Bare: a number of a class.
    const LAST: u32 = 80;
    /// What this class is, if the record is long enough for it. Windows has more classes, and nobody has written those.
    ///
    /// Bare: a number of `FILE_INFORMATION_CLASS`, as the program has said it.
    pub fn of(class: u32, length: UserLength) -> Result<Sets, NtStatus> {
        let its = match class {
            4 => Sets::Basics,
            10 => Sets::Name,
            13 => Sets::Goes,
            20 => Sets::Length,
            64 => Sets::GoesByFlags,
            65 => Sets::NameByFlags,
            1..=Sets::LAST => return Err(NtStatus::STATUS_NOT_IMPLEMENTED),
            _ => return Err(NtStatus::STATUS_INVALID_INFO_CLASS),
        };
        if length.as_usize() < its.takes() {
            return Err(NtStatus::STATUS_INFO_LENGTH_MISMATCH);
        }
        Ok(its)
    }
    /// The least that the record has.
    ///
    /// Bare: a count of bytes.
    const fn takes(self) -> usize {
        match self {
            Sets::Basics => size_of::<BasicInfo>(),
            // With the first letter of the name.
            Sets::Name | Sets::NameByFlags => size_of::<RenameHead>(),
            Sets::Goes => 1,
            Sets::GoesByFlags => size_of::<DeleteFlags>(),
            Sets::Length => size_of::<FileLen>(),
        }
    }
    /// Whether a handle with these rights may do it.
    pub fn may(self, rights: FileRights) -> Result<(), NtStatus> {
        let needs = match self {
            Sets::Basics => FileRights::WRITE_MARKS,
            Sets::Name | Sets::NameByFlags | Sets::Goes | Sets::GoesByFlags => FileRights::DELETE,
            Sets::Length => FileRights::WRITE,
        };
        if !rights.has(needs) && !wrong!(AnyHandleSetsAll) {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        Ok(())
    }
}

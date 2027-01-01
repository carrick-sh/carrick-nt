//! What may take which name (`rename_rules.json`, `copy_rules.json`).
//!
//! **Which of two mistakes comes first** is asked for some pairs only. The [right of the handle](super::Sets::may) comes before the record, in the record the length of the name before the flags and
//! the root, and with [`AT_ONCE`](RenameFlags::AT_ONCE) the kind before who has it open. For the others the order is ours.
use super::{Name, What, is_read_only};
use crate::{Claim, Comes, Openers, may_name};
use carrick_nt_abi::{
    FileMarks, FileRights, FileShares, NtHandle, NtStatus, RenameFlags, RenameHead, UserLength,
    Win32Error,
};
use carrick_wire::wrong;

/// What a program says to give something another name: `FileRenameInformation` and `FileRenameInformationEx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renames {
    /// How.
    pub flags: RenameFlags,
    /// The folder below which the name is. `None` is the one where the file is now.
    pub root: Option<NtHandle>,
    /// How many units the name has.
    ///
    /// Bare: a count of units in UTF-16.
    pub units: usize,
}
/// Where the way to a new name begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begins {
    /// In the folder where the file is now. The name has no folder in it.
    Beside,
    /// In the folder of the root's handle.
    AtTheRoot,
    /// It's a whole path, such as `\??\C:\folder\file`.
    AtTheTop,
}
impl Renames {
    /// The new class, 65. Its flags have four bytes. The length is that of the whole record, as the program says it.
    pub fn of(length: UserLength, head: RenameHead) -> Result<Renames, NtStatus> {
        let nobody_knows = Err(NtStatus::STATUS_NOT_SUPPORTED);
        if head.flags.has_unknown() && wrong!(AFlagComesBeforeTheLength) {
            return nobody_knows;
        }
        let its = Renames::with(length, head, head.flags)?;
        if head.flags.has_unknown() {
            return nobody_knows;
        }
        Ok(its)
    }
    /// The old class, 10. It has one byte there, and that says only whether something may be replaced.
    pub fn of_the_old(length: UserLength, head: RenameHead) -> Result<Renames, NtStatus> {
        let flags = if head.flags.first_byte() == RenameFlags::NOTHING {
            RenameFlags::NOTHING
        } else {
            RenameFlags::REPLACES
        };
        Renames::with(length, head, flags)
    }
    /// A record that is shorter than one with one letter is none, also if the name ends in it.
    fn with(length: UserLength, head: RenameHead, flags: RenameFlags) -> Result<Renames, NtStatus> {
        let length = length.as_usize();
        let room = length
            .checked_sub(RenameHead::NAME_AT)
            .filter(|_| length >= size_of::<RenameHead>())
            .ok_or(NtStatus::STATUS_INFO_LENGTH_MISMATCH)?;
        let bytes = usize::try_from(head.len).unwrap_or(usize::MAX);
        if bytes == 0 || bytes % 2 != 0 || bytes > room {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        Ok(Renames {
            flags,
            root: (!head.root.is_null()).then_some(head.root),
            units: bytes / 2,
        })
    }
    /// Whether the letters are a name, and where the way to it begins.
    ///
    /// Bare: a name in UTF-16.
    pub fn begins(&self, name: &[u16]) -> Result<Begins, NtStatus> {
        const FOLDER: u16 = b'\\' as u16;
        let is_whole = name.first() == Some(&FOLDER);
        let from = match (self.root, is_whole) {
            (Some(_), true) => return Err(NtStatus::STATUS_INVALID_PARAMETER),
            // `\??\C:\folder\file`: its first letters aren't names of files, and whoever goes there looks at them.
            (None, true) => return Ok(Begins::AtTheTop),
            (None, false) if name.contains(&FOLDER) => {
                return Err(NtStatus::STATUS_OBJECT_NAME_INVALID);
            }
            (None, false) => Begins::Beside,
            (Some(_), false) => Begins::AtTheRoot,
        };
        let mut names = name.split(|unit| *unit == FOLDER).peekable();
        while let Some(one) = names.next() {
            let comes = if names.peek().is_some() {
                Comes::OnTheWay
            } else {
                Comes::AtTheEnd
            };
            may_name(one, comes)?
        }
        Ok(from)
    }
}

/// What gets another name, by a handle that may [delete](FileRights::DELETE) it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Old {
    /// What it is.
    pub what: What,
    /// The name by which the handle was opened.
    pub name: Name,
    /// For a folder.
    pub below: Below,
}
/// Whether anything is open below a folder, however deep, and for whatever it was opened. The folder itself doesn't count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Below {
    /// Nothing is, or it's a file.
    AllIsClosed,
    /// Something is.
    SomethingIsOpen,
}
/// What is there under the new name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum New {
    /// Nothing, but its folder is there.
    Nothing,
    /// The same file, by this name or by another one of it.
    Itself,
    /// Somebody else.
    Another(Another),
    /// It would lie in the folder that gets the name.
    InItself,
    /// A file is where a folder should be, or the root is a file.
    InAFile,
    /// Nothing is where a folder should be.
    InNoFolder,
}
/// Something that has the new name already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Another {
    /// What it is.
    pub what: What,
    /// Its marks.
    pub marks: FileMarks,
    /// Who has it open by the name that is asked for.
    pub by_this_name: ByThisName,
    /// All who have it open and count, by whatever name.
    pub openers: Openers,
}
/// Whether somebody has a file open by one of its names, whatever for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByThisName {
    /// Perhaps by another one.
    Nobody,
    /// Also if that only asks for marks.
    Somebody,
}
/// What has to be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renamed {
    /// Nobody has the new name. It takes that, in the letters of the program.
    Takes,
    /// It has it already. The old name goes, if it's another one, and the new one gets the letters of the program.
    HasIt,
    /// Whoever has the new name loses it, and that [has gone](Name::Gone) then.
    Replaces,
}
impl Renames {
    /// Whether something may take the new name. The handle's rights have been looked at before.
    pub fn finds(&self, old: Old, new: New) -> Result<Renamed, NtStatus> {
        let refused = NtStatus::STATUS_ACCESS_DENIED;
        // One that goes (`copy_rules.json`) counts as one that has gone.
        if old.name != Name::There {
            return Err(refused);
        }
        let another = match new {
            New::InItself | New::InAFile => return Err(NtStatus::STATUS_INVALID_PARAMETER),
            New::InNoFolder => return Err(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND),
            // So for its own name too, in whatever letters.
            _ if old.below == Below::SomethingIsOpen && !wrong!(AFolderMovesWithAnOpenFileInIt) => {
                return Err(refused);
            }
            New::Nothing => return Ok(Renamed::Takes),
            New::Itself => return Ok(Renamed::HasIt),
            New::Another(another) => another,
        };
        if !self.flags.has(RenameFlags::REPLACES) {
            return Err(NtStatus::STATUS_OBJECT_NAME_COLLISION);
        }
        if self.flags.has(RenameFlags::AT_ONCE) {
            return self.replaces_at_once(old, another);
        }
        let is_open =
            another.by_this_name == ByThisName::Somebody && !wrong!(WhoeverHasTheNameOpenIsNobody);
        // That a file is in some program's memory by a view holds nobody up, though a delete in this way can't be then. Nobody has asked about a section that is still open.
        if another.is_fixed(self.flags) || is_open || another.what.is_a_folder() {
            return Err(refused);
        }
        Ok(Renamed::Replaces)
    }
    /// It goes from under those who have it open, if they let others delete it.
    fn replaces_at_once(&self, old: Old, another: Another) -> Result<Renamed, NtStatus> {
        let refused = NtStatus::STATUS_ACCESS_DENIED;
        let is_fixed = another.is_fixed(self.flags);
        if is_fixed && wrong!(TheMarkComesBeforeTheKind) {
            return Err(refused);
        }
        match (old.what.is_a_folder(), another.what) {
            (true, What::File) => return Err(NtStatus::STATUS_NOT_A_DIRECTORY),
            (false, What::EmptyFolder | What::FullFolder) => {
                return Err(NtStatus::STATUS_FILE_IS_A_DIRECTORY);
            }
            (true, What::FullFolder) => return Err(NtStatus::STATUS_DIRECTORY_NOT_EMPTY),
            (true, What::EmptyFolder) | (false, What::File) => {}
        }
        if is_fixed {
            return Err(refused);
        }
        if another.by_this_name == ByThisName::Somebody && wrong!(WhoeverOnlyLooksHoldsTheName) {
            return Err(NtStatus::STATUS_SHARING_VIOLATION);
        }
        // As if somebody opened it to delete it.
        let deletes = Claim::of(FileRights::DELETE, FileShares::ALL);
        let mut openers = another.openers;
        deletes.map_or(Ok(()), |deletes| openers.enters(deletes))?;
        Ok(Renamed::Replaces)
    }
}
impl Another {
    /// It's read-only, and that counts.
    fn is_fixed(&self, flags: RenameFlags) -> bool {
        is_read_only(self.marks) && !flags.has(RenameFlags::EVEN_READ_ONLY)
    }
}
/// The flags of `MoveFileExW`. Only the one to replace says what may become of the new name.
///
/// A copy to another volume is never needed, because there is only one. All others that Windows was asked about change nothing (`copy_rules.json`). `MOVEFILE_DELAY_UNTIL_REBOOT` and
/// `MOVEFILE_CREATE_HARDLINK` are refused: no machine here starts again, and Microsoft's page keeps the second one for later use.
///
/// Bare: as the program has said them.
pub fn moves_by(flags: u32) -> Result<RenameFlags, Win32Error> {
    const REPLACES: u32 = 1;
    const NOBODY_HAS_WRITTEN: u32 = 4 | 0x10;
    if flags & NOBODY_HAS_WRITTEN != 0 {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    Ok(if flags & REPLACES == 0 {
        RenameFlags::NOTHING
    } else {
        RenameFlags::REPLACES
    })
}
/// `CreateHardLinkW`: whether a file may have one more name. That the new one lies in another folder of the same volume is for whoever looks for it.
pub const fn has_second_name(what: What, new: New) -> Result<(), NtStatus> {
    if what.is_a_folder() {
        return Err(NtStatus::STATUS_FILE_IS_A_DIRECTORY);
    }
    match new {
        New::Nothing => Ok(()),
        // It has it already, or somebody else has.
        New::Itself | New::Another(_) => Err(NtStatus::STATUS_OBJECT_NAME_COLLISION),
        New::InNoFolder | New::InItself | New::InAFile => {
            Err(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND)
        }
    }
}

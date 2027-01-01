//! How a name goes, and when (`delete_rules.json`, `rename_rules.json`, `copy_rules.json`).
//!
//! **It goes with a handle, and never at the call itself.** What the call says is known for the name at once: whoever opens it is refused. With [`AT_ONCE`](DeleteFlags::AT_ONCE) the name goes as
//! soon as this handle is closed, and without it with the last one. A copy of a handle is the same one, also in another program.
use super::{Mapped, What, is_read_only};
use carrick_nt_abi::{DeleteFlags, FileMarks, NtStatus};
use carrick_wire::wrong;

/// How a name of a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// Anybody can open the file by it.
    There,
    /// Somebody has said that it goes, and somebody has it open. It's still in its folder. The file has one name less already.
    Going,
    /// It's in no folder any more, and somebody else can have it. Whoever has the file open goes on, but gives it no name.
    Gone,
}
impl Name {
    /// What somebody hears who opens it.
    pub const fn opens(self) -> Result<(), NtStatus> {
        match self {
            Name::There => Ok(()),
            Name::Going => Err(NtStatus::STATUS_DELETE_PENDING),
            Name::Gone => Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND),
        }
    }
}
/// What a program says by a handle that may delete: `FileDispositionInformation` and `FileDispositionInformationEx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deletes(DeleteFlags);
impl Deletes {
    /// The new class, 64. `FILE_DISPOSITION_ON_CLOSE` is refused beside a delete, and says nothing without one.
    pub fn of(flags: DeleteFlags) -> Result<Deletes, NtStatus> {
        if flags.has_unknown() || flags.has(DeleteFlags::GOES.with(DeleteFlags::ON_CLOSE)) {
            return Err(NtStatus::STATUS_NOT_SUPPORTED);
        }
        Ok(Deletes(flags))
    }
    /// The old class, 13. It has one byte, and 0 says that the file stays after all.
    pub fn of_the_old(said: DeleteFlags) -> Deletes {
        let goes = said.first_byte() != DeleteFlags::NOTHING;
        Deletes(if goes {
            DeleteFlags::GOES
        } else {
            DeleteFlags::NOTHING
        })
    }
}
/// What is known of a file and of the name by which the handle was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Its {
    /// What it is.
    pub what: What,
    /// The file's marks.
    pub marks: FileMarks,
    /// Whether it's in some program's memory.
    pub mapped: Mapped,
    /// Only this name goes, and not the file's other ones.
    pub name: Name,
}
/// What a handle takes with it when it's closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaves {
    /// Nothing. If it's the last one, a name that goes is gone.
    #[default]
    AsItIs,
    /// It has been opened with `FILE_DELETE_ON_CLOSE`. Until then nobody sees that, and nobody can take it back.
    SaysThatItGoes,
    /// It has said that the name goes at once, and nothing else since.
    TakesTheName,
}
impl Its {
    /// The name after that, and what the handle does at its end. The handle's rights have been looked at before.
    pub fn after(self, says: Deletes, leaves: Leaves) -> Result<(Name, Leaves), NtStatus> {
        if self.name == Name::Gone {
            return Err(NtStatus::STATUS_FILE_DELETED);
        }
        let Deletes(flags) = says;
        // The last word counts, also if the handle has said "at once" before.
        let leaves = if leaves == Leaves::TakesTheName && !wrong!(AnEarlierWordCounts) {
            Leaves::AsItIs
        } else {
            leaves
        };
        if !flags.has(DeleteFlags::GOES) {
            return Ok((Name::There, leaves));
        }
        let at_once = flags.has(DeleteFlags::AT_ONCE);
        if is_read_only(self.marks) && !flags.has(DeleteFlags::EVEN_READ_ONLY) {
            return Err(NtStatus::STATUS_CANNOT_DELETE);
        }
        if self.what == What::FullFolder {
            return Err(NtStatus::STATUS_DIRECTORY_NOT_EMPTY);
        }
        if self.mapped == Mapped::Yes && !at_once && !wrong!(AFileInMemoryGoesLater) {
            return Err(NtStatus::STATUS_CANNOT_DELETE);
        }
        let leaves = if at_once {
            Leaves::TakesTheName
        } else {
            leaves
        };
        Ok((Name::Going, leaves))
    }
}
/// Whether the name is still open by another handle. A copy of this one counts as this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Others {
    /// This was the last one.
    Nobody,
    /// Somebody has it.
    HaveIt,
}
/// The name after a handle has been closed, with all of its copies.
///
/// Whoever has the file open by another of its names keeps none of this one.
pub fn closes(its: Its, leaves: Leaves, others: Others) -> Name {
    let name = match (its.name, leaves) {
        (Name::Gone, _) => return Name::Gone,
        (Name::Going, Leaves::TakesTheName) if !wrong!(ANameWaitsForEverybody) => {
            return Name::Gone;
        }
        // The mark was asked at the open, and doesn't count any more. A folder stays if it has got a name meanwhile. For a file that is in some program's memory nobody has asked.
        (Name::There, Leaves::SaysThatItGoes) => {
            let says = if wrong!(AMarkHoldsAFileThatGoes) {
                DeleteFlags::GOES
            } else {
                DeleteFlags::GOES.with(DeleteFlags::EVEN_READ_ONLY)
            };
            its.after(Deletes(says), leaves)
                .map_or(Name::There, |(name, _)| name)
        }
        (name, _) => name,
    };
    match (name, others) {
        (Name::Going, Others::Nobody) => Name::Gone,
        (name, _) => name,
    }
}
/// Whether a close needs no look at the file, because it changes nothing about the name: the open takes nothing along, and the name doesn't go, or somebody else has it too. For such a one
/// [`closes`] leaves the name as it is, whatever the file is like.
pub fn closes_alone(name: Name, leaves: Leaves, others: Others) -> bool {
    match (name, leaves, others) {
        (Name::Gone, _, _)
        | (Name::There, Leaves::AsItIs, _)
        | (Name::Going, Leaves::AsItIs, Others::HaveIt) => true,
        (Name::There | Name::Going, Leaves::SaysThatItGoes | Leaves::TakesTheName, _)
        | (Name::Going, Leaves::AsItIs, Others::Nobody) => wrong!(TheLastOneLeavesAlone),
    }
}
/// Whether a file may be opened so that it goes with its handle. A new one with the mark isn't made either.
pub const fn goes_with_its_handle(marks: FileMarks) -> Result<(), NtStatus> {
    if is_read_only(marks) {
        return Err(NtStatus::STATUS_CANNOT_DELETE);
    }
    Ok(())
}

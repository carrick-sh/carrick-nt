//! Which call changes which of a file's four times and its marks, and what may be made shorter (`time_rules.json`).
//!
//! **To read changes nothing,** nor to open, to close, to list or to flush. The time of reading changes only with a write.
use super::{Mapped, What};
use crate::FileAsked;
use carrick_nt_abi::{BasicInfo, FileLen, FileMarks, FileTime, NtStatus};
use carrick_wire::wrong;

/// Some of the four times.
///
/// Bare: a bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moments(u8);
impl Moments {
    /// None of them.
    pub const NONE: Moments = Moments(0);
    /// `CreationTime`
    pub const MADE: Moments = Moments(1);
    /// `LastAccessTime`
    pub const READ: Moments = Moments(2);
    /// `LastWriteTime`
    pub const WRITTEN: Moments = Moments(4);
    /// `ChangeTime`
    pub const CHANGED: Moments = Moments(8);
    /// All four.
    pub const ALL: Moments = Moments(1 | 2 | 4 | 8);
    /// Those that a write changes.
    const OF_A_WRITE: Moments = Moments(2 | 4 | 8);
    /// Both.
    #[must_use]
    pub const fn with(self, other: Moments) -> Moments {
        Moments(self.0 | other.0)
    }
    /// All but these.
    #[must_use]
    pub const fn without(self, other: Moments) -> Moments {
        Moments(self.0 & !other.0)
    }
    /// Whether all of these are among them.
    pub const fn has(self, other: Moments) -> bool {
        self.0 & other.0 == other.0
    }
}
/// The four times of a file or a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// `CreationTime`
    pub made: FileTime,
    /// `LastAccessTime`
    pub read: FileTime,
    /// `LastWriteTime`
    pub written: FileTime,
    /// `ChangeTime`
    pub changed: FileTime,
}
impl Times {
    /// Those of a new one. Nothing is left of a file that had the name a moment ago.
    pub const fn new(now: FileTime) -> Times {
        Times {
            made: now,
            read: now,
            written: now,
            changed: now,
        }
    }
    /// These are now.
    pub fn are(&mut self, which: Moments, now: FileTime) {
        for (one, time) in [
            (Moments::MADE, &mut self.made),
            (Moments::READ, &mut self.read),
            (Moments::WRITTEN, &mut self.written),
            (Moments::CHANGED, &mut self.changed),
        ] {
            if which.has(one) {
                *time = now
            }
        }
    }
}

/// Something that has happened to a file, or to a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// So many bytes have been written, whatever they were before.
    Wrote(FileLen),
    /// Somebody has said how long it is, also if it was as long before. A file that is emptied by its open counts too, and one that loses its room.
    HasALength,
    /// `FileAllocationInformation` with more room than it needs.
    HasMoreRoom,
    /// It's called something else now, or lies in another folder.
    HasANewName,
    /// It has one name more.
    HasOneMoreName,
    /// It has lost one, and is still there.
    HasOneNameLess,
    /// It has got these marks instead of those.
    HasMarks {
        /// Those before.
        old: FileMarks,
        /// Those that it has now.
        new: FileMarks,
    },
    /// For a folder: a name in it has come, has gone, or is another one now. What is done to a file in it is nothing of the folder's.
    ItsNamesChange,
}
/// When a file gets the mark that says that nobody has saved it since. A folder never does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// This changes nothing.
    AsBefore,
    /// As soon as the handle is closed that has done it, or says something about times or marks. Its times change at once.
    WithTheHandle,
    /// At once.
    Now,
}
/// What an event changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touches {
    /// These times are now, but for those that the handle [keeps](Keeps).
    pub times: Moments,
    /// The mark.
    pub unsaved: Unsaved,
}
/// What an event changes in the file itself. A name's folder has an event of its own: [`Event::ItsNamesChange`].
pub fn touches(what: What, event: Event) -> Touches {
    let (times, unsaved) = match event {
        Event::Wrote(FileLen(0)) if !wrong!(AWriteOfNothingCounts) => {
            (Moments::NONE, Unsaved::AsBefore)
        }
        Event::Wrote(_) | Event::HasALength => (Moments::OF_A_WRITE, Unsaved::WithTheHandle),
        Event::HasMoreRoom => (Moments::CHANGED, Unsaved::WithTheHandle),
        Event::HasANewName | Event::HasOneMoreName => (Moments::CHANGED, Unsaved::Now),
        Event::HasOneNameLess => (Moments::CHANGED, Unsaved::AsBefore),
        Event::HasMarks { old, new } if old == new => (Moments::NONE, Unsaved::AsBefore),
        Event::HasMarks { .. } => (Moments::CHANGED, Unsaved::AsBefore),
        Event::ItsNamesChange => (Moments::OF_A_WRITE, Unsaved::AsBefore),
    };
    let unsaved = if what.is_a_folder() {
        Unsaved::AsBefore
    } else {
        unsaved
    };
    Touches { times, unsaved }
}

/// The times that a handle leaves alone, whatever is done by it. Another handle of the same file has its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keeps(Moments);
impl Keeps {
    /// Those of these that change.
    #[must_use]
    pub const fn of(self, which: Moments) -> Moments {
        which.without(self.0)
    }
}
/// What a program says of the four times: `SetFileTime`, and `FileBasicInformation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetTimes([(Moments, Says); 4]);
/// What it says of one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    /// 0.
    Nothing,
    /// -1: this handle leaves it alone from now on.
    Leaves,
    /// -2: this handle changes it again.
    Changes,
    /// A time. The handle leaves it alone from now on too, or a program that sets a time and writes would lose it.
    Sets(FileTime),
}
impl SetTimes {
    /// -3 and less is no time.
    pub fn of(info: &BasicInfo) -> Result<SetTimes, NtStatus> {
        let says = |time| {
            Ok(match time {
                FileTime(0) => Says::Nothing,
                FileTime(-1) => Says::Leaves,
                FileTime(-2) => Says::Changes,
                FileTime(..=-3) => return Err(NtStatus::STATUS_INVALID_PARAMETER),
                FileTime(1..) => Says::Sets(time),
            })
        };
        Ok(SetTimes([
            (Moments::MADE, says(info.made)?),
            (Moments::READ, says(info.read)?),
            (Moments::WRITTEN, says(info.written)?),
            (Moments::CHANGED, says(info.changed)?),
        ]))
    }
    /// Does it. A file one of whose times is set has changed now.
    pub fn sets(self, keeps: &mut Keeps, times: &mut Times, now: FileTime) {
        for (which, says) in self.0 {
            match says {
                Says::Nothing => {}
                Says::Leaves if wrong!(AHandleKeepsNoTime) => {}
                Says::Leaves => keeps.0 = keeps.0.with(which),
                Says::Changes => keeps.0 = keeps.0.without(which),
                Says::Sets(time) => {
                    keeps.0 = keeps.0.with(which);
                    times.are(which, time)
                }
            }
        }
        let sets = |(_, says): &(Moments, Says)| matches!(says, Says::Sets(_));
        if self.0.iter().any(sets) {
            times.are(keeps.of(Moments::CHANGED), now)
        }
    }
}

/// How marks are said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// `SetFileAttributesW`. 0 is no mark at all, and a file that is called a folder stays a file.
    ItsName,
    /// `FileBasicInformation`. 0 leaves them as they are.
    AHandle,
}
/// Those that a program can give. All others are dropped, and have calls of their own.
const TO_GIVE: FileMarks = FileMarks::of(0x1a_3127);
/// The marks that it has afterwards. `None` leaves those that it has.
pub fn marks(what: What, by: By, said: FileMarks) -> Result<Option<FileMarks>, NtStatus> {
    let refused = NtStatus::STATUS_INVALID_PARAMETER;
    if what.is_a_folder() {
        if said.has(FileMarks::FOR_A_WHILE) {
            return Err(refused);
        }
    } else if said.has(FileMarks::FOLDER) && by == By::AHandle {
        return Err(refused);
    }
    if said == FileMarks::of(0) && by == By::AHandle {
        return Ok(None);
    }
    Ok(Some(given(what, said)))
}
fn given(what: What, said: FileMarks) -> FileMarks {
    let its = said.only(TO_GIVE);
    if what.is_a_folder() {
        its.with(FileMarks::FOLDER)
    } else if its == FileMarks::of(0) {
        FileMarks::NONE
    } else {
        its
    }
}
/// Those of a new file or folder. Nobody has saved a new file.
pub fn new_marks(what: What, said: FileMarks) -> FileMarks {
    let its = said.only(TO_GIVE);
    its.with(if what.is_a_folder() {
        FileMarks::FOLDER
    } else {
        FileMarks::UNSAVED
    })
}
/// Those of a file that is written over by its open. `CREATE_ALWAYS` gives it all marks that the program says, so a file can become hidden in this way (`copy_rules.json`). `TRUNCATE_EXISTING`
/// says for every file that it's hidden and the system's, and there both stay as they were.
pub fn written_over(old: FileMarks, asked: FileAsked) -> FileMarks {
    let hides = FileMarks::HIDDEN.with(FileMarks::SYSTEM);
    let said = asked.marks().only(TO_GIVE);
    let its = if asked.leaves_it_hidden() {
        let others = said.only(FileMarks::of(!hides.as_u32()));
        others.with(old.only(hides))
    } else {
        said
    };
    its.with(FileMarks::UNSAVED)
}

/// Whether a file may have this length. In some program's memory it can only stay as long or become longer.
pub fn cuts(to: FileLen, now: FileLen, mapped: Mapped) -> Result<(), NtStatus> {
    if to < now && mapped == Mapped::Yes && !wrong!(AFileInMemoryIsCut) {
        return Err(NtStatus::STATUS_USER_MAPPED_FILE);
    }
    Ok(())
}
/// `FileAllocationInformation`: the length that a file has with so much room, or `None` if that is enough for all of it. Room comes in steps of 4,096 bytes.
pub fn has_room(room: FileLen, now: FileLen) -> Option<FileLen> {
    const STEP: u64 = 4_096;
    let room = room.0.checked_next_multiple_of(STEP)?;
    (room < now.0).then_some(FileLen(room))
}

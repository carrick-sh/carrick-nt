//! What may be done to a file and its name, and what it changes: names, deletes, times, marks, lengths and bytes (`rename_rules.json`, `delete_rules.json`, `time_rules.json`, `write_rules.json`, `copy_rules.json`), and who hears of it (`folder_changes.json`).
//!
//! **Decisions, and nothing else.** Nobody here has a folder, a list or a lock. Whoever has the files looks at one or two of them, puts what it has seen into a small value, and hears what has to
//! be done, or the status. So the same rules hold for every kind of folder. `tests/changes` has one on paper that says each line of the recordings.
//!
//! **A name isn't a file.** A file can have several, and each open is by one of them. A name [is there, goes, or has gone](Name), and a file is there for as long as it has a name or is open.
//!
//! Citations:
//! - Microsoft Learn: FILE_RENAME_INFORMATION, FILE_DISPOSITION_INFORMATION_EX, FILE_BASIC_INFORMATION, FILE_END_OF_FILE_INFORMATION and FILE_ALLOCATION_INFORMATION structures
//! - Microsoft Learn: MoveFileExW, CreateHardLinkW, SetFileTime, SetFileAttributesW and SetEndOfFile functions
mod copies;
mod deletes;
mod names;
mod sets;
mod times;
mod watch;
mod writes;

pub use copies::{Copies, copies_from};
pub use deletes::{Deletes, Its, Leaves, Name, Others, closes, closes_alone, goes_with_its_handle};
pub use names::{
    Another, Begins, Below, ByThisName, New, Old, Renamed, Renames, has_second_name, moves_by,
};
pub use sets::Sets;
pub use times::{
    By, Event, Keeps, Moments, SetTimes, Times, Touches, Unsaved, cuts, has_room, marks, new_marks,
    touches, written_over,
};
pub use watch::{
    Action, Called, Comes, Happens, Kept, Kinds, News, NewsLen, ReadEnds, Stands, To, Watches,
    Whole, says,
};
pub use writes::{Came, FilePlace, SaidPlace, Waits, Writes, may_flush, new_length, written};

use carrick_nt_abi::FileMarks;

/// What something is, as far as names go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// A file.
    File,
    /// A folder with no name in it. One that [goes](Name::Going) is still in it, and one that has gone isn't.
    EmptyFolder,
    /// A folder with at least one.
    FullFolder,
}
impl What {
    /// Whether it's a folder, full or not.
    pub const fn is_a_folder(self) -> bool {
        matches!(self, What::EmptyFolder | What::FullFolder)
    }
}
/// Whether some program has the file in its memory, by a section or by a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapped {
    /// Nobody has.
    No,
    /// At least one. What it may do there doesn't count.
    Yes,
}
/// Read-only, as `rename_rules.json` and `delete_rules.json` have it. For a delete a folder can be that too.
const fn is_read_only(marks: FileMarks) -> bool {
    marks.has(FileMarks::READ_ONLY)
}

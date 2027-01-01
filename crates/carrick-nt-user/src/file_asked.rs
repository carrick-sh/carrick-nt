//! What a program says to `NtCreateFile`, and what comes of it (`open_rules.json`).
//!
//! **In this order:** the numbers that are wrong whatever the file is, the folder's handle, whether both a folder and no folder are wanted, the name, what is there already, its kind, its
//! marks, and at last who shares it ([`sharing`](crate::Claim)). A program that has made two mistakes hears of the first one.
use crate::{
    Claim,
    changes::{Leaves, goes_with_its_handle},
    is_a_name,
    open_names::Empties,
};
use carrick_nt_abi::{Disposition, FileMarks, FileRights, FileShares, NtStatus, OpenOptions};
use carrick_wire::{low_half, wrong};

/// All that a program has said, but for the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileAsked {
    /// What the handle shall be good for.
    pub rights: FileRights,
    /// What others may do meanwhile.
    pub shares: FileShares,
    how: Disposition,
    /// How it's opened.
    pub options: OpenOptions,
    marks: FileMarks,
}
/// What is there under the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum There {
    /// It has marks too, and none of them changes anything here.
    Folder,
    /// With these marks.
    File(FileMarks),
}
/// What can become of names where something is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewNames {
    /// All that is there stays, and nothing new comes.
    Never,
    /// New files and folders can come, and whoever has a file open can write to it. Somebody can empty it as it's opened too, and take its name away. No name changes, for now.
    Come,
}
/// What has been done. The status block has this number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FileDone {
    /// `FILE_SUPERSEDED`
    Superseded = 0,
    /// `FILE_OPENED`
    Opened = 1,
    /// `FILE_CREATED`
    Created = 2,
    /// `FILE_OVERWRITTEN`
    Overwritten = 3,
}
impl FileDone {
    /// Bare: as our kernel has said it.
    pub const fn of(said: u64) -> FileDone {
        match said {
            0 => FileDone::Superseded,
            2 => FileDone::Created,
            3 => FileDone::Overwritten,
            _ => FileDone::Opened,
        }
    }
}
impl FileAsked {
    /// Whether something new comes if nobody has the name.
    pub fn may_make(self) -> bool {
        match self.how {
            Disposition::Open | Disposition::Overwrite => false,
            Disposition::Create
            | Disposition::OpenOrCreate
            | Disposition::OverwriteOrCreate
            | Disposition::Supersede => true,
        }
    }
    /// The marks that the file gets if it's new or written over.
    pub const fn marks(self) -> FileMarks {
        self.marks
    }
    /// Whoever empties a file that has to be there says both marks for every file, and means none ([`written_over`](crate::changes::written_over)).
    pub(crate) fn leaves_it_hidden(self) -> bool {
        self.how == Disposition::Overwrite
    }
    /// It has to be there, and stays as it is.
    pub fn to_open(rights: FileRights, shares: FileShares, options: OpenOptions) -> FileAsked {
        FileAsked {
            rights,
            shares,
            how: Disposition::Open,
            options,
            marks: FileMarks::of(0),
        }
    }
    /// A new folder, for `CreateDirectoryW`. Nobody has it open afterwards, so it counts for nobody.
    pub fn to_make_a_folder() -> FileAsked {
        let options = OpenOptions::A_FOLDER.with(OpenOptions::WAITS);
        FileAsked {
            how: Disposition::Create,
            ..FileAsked::to_open(FileRights::TO_ASK, FileShares::ALL, options)
        }
    }
    /// Bare: arguments of `NtCreateFile`: the rights, the marks, the shares, the disposition and the options.
    pub fn of(
        rights: u32,
        marks: u32,
        shares: u32,
        how: u32,
        options: u32,
    ) -> Result<FileAsked, NtStatus> {
        let refused = NtStatus::STATUS_INVALID_PARAMETER;
        let its = FileAsked {
            rights: FileRights::of(rights),
            shares: FileShares::of(shares).ok_or(refused)?,
            how: Disposition::of(how).ok_or(refused)?,
            options: OpenOptions::of(options).ok_or(refused)?,
            marks: FileMarks::of(marks),
        };
        let has = |option| its.options.has(option);
        let waits = has(OpenOptions::WAITS) || has(OpenOptions::WAITS_ALERTED);
        let both_ways = has(OpenOptions::WAITS) && has(OpenOptions::WAITS_ALERTED);
        let can_wait = its.rights.has(FileRights::WAIT) || wrong!(AnybodyMayWait);
        let can_go = its.rights.has(FileRights::DELETE) || !has(OpenOptions::GOES_WITH_ITS_HANDLE);
        let a_folder_is_written_over = has(OpenOptions::A_FOLDER) && its.writes_over();
        let is_wrong = its.marks.has_unknown()
            || both_ways
            || (waits && !can_wait)
            || !can_go
            || a_folder_is_written_over;
        (!is_wrong).then_some(its).ok_or(refused)
    }
    /// As our `kernel32` says it to the kernel.
    ///
    /// Bare: the rights and the options, and the marks, the shares and the disposition.
    pub const fn words(self) -> [u64; 2] {
        let options = (self.options.as_u32() as u64) << 32;
        let how = (self.shares.as_u32() as u64) << 32 | (self.how as u64) << 40;
        [
            self.rights.as_u32() as u64 | options,
            self.marks.as_u32() as u64 | how,
        ]
    }
    /// The other way round. A program can say anything here too.
    ///
    /// Bare: as above.
    pub fn of_words([first, second]: [u64; 2]) -> Result<FileAsked, NtStatus> {
        let high = |word: u64| low_half(word >> 32);
        let shares = high(second) & 0xff;
        let how = high(second) >> 8;
        FileAsked::of(low_half(first), low_half(second), shares, how, high(first))
    }
    /// Behind the look at the folder's handle, and before the name.
    pub fn kinds_agree(self) -> Result<(), NtStatus> {
        let both = self
            .options
            .has(OpenOptions::A_FOLDER.with(OpenOptions::NO_FOLDER));
        (!both)
            .then_some(())
            .ok_or(NtStatus::STATUS_INVALID_PARAMETER)
    }
    /// What the open takes along at its end.
    pub fn leaves(self) -> Leaves {
        if self.options.has(OpenOptions::GOES_WITH_ITS_HANDLE) {
            Leaves::SaysThatItGoes
        } else {
            Leaves::AsItIs
        }
    }
    /// What the open counts as, among all who have the file open.
    pub fn claims(self) -> Option<Claim> {
        Claim::of(self.rights.for_what_stays(), self.shares)
    }
    /// Whether the open takes the bytes away that it finds.
    pub fn empties(self) -> Empties {
        if self.writes_over() {
            Empties::Yes
        } else {
            Empties::No
        }
    }
    /// What there was is gone afterwards.
    fn writes_over(self) -> bool {
        match self.how {
            Disposition::Supersede | Disposition::Overwrite | Disposition::OverwriteOrCreate => {
                true
            }
            Disposition::Open | Disposition::Create | Disposition::OpenOrCreate => false,
        }
    }
    /// What becomes of it, or why nothing does. Only sharing is asked after this.
    pub fn finds(self, there: Option<There>) -> Result<FileDone, NtStatus> {
        let done = match there {
            None if self.may_make() => FileDone::Created,
            None => return Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND),
            Some(There::Folder) => self.finds_a_folder()?,
            Some(There::File(marks)) => self.finds_a_file(marks)?,
        };
        if self.rights.is_nothing() || self.rights.has_unknown() {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        Ok(done)
    }
    /// [`may_here`](Self::may_here) in a place where nothing changes.
    pub fn only_reads(self, done: FileDone) -> Result<FileRights, NtStatus> {
        self.may_here(done, NewNames::Never)
    }
    /// Only some places allow a new file, a write or a delete. Whoever wants that elsewhere hears it as one who may not, before anybody asks who shares the file. The answer is what the handle is good for.
    ///
    /// On Windows a read-only file can be opened to delete it, and here only in such a place. Elsewhere a yes that nobody keeps would be worse.
    pub fn may_here(self, done: FileDone, new: NewNames) -> Result<FileRights, NtStatus> {
        let rights = self.rights.for_what_stays();
        let (comes, too_much) = match new {
            NewNames::Never => (
                wrong!(NewNamesComeAnywhere) && done == FileDone::Created,
                FileRights::TO_CHANGE,
            ),
            NewNames::Come => (true, FileRights::TO_SAY_WHO_MAY),
        };
        let goes = self.options.has(OpenOptions::GOES_WITH_ITS_HANDLE);
        let wants_more = rights.has_one_of(too_much) || (goes && new == NewNames::Never);
        let changes = wants_more || (done != FileDone::Opened && !comes);
        if changes && !wrong!(AHandleMayChangeAFile) {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        Ok(rights)
    }
    /// Behind all that [`finds`](Self::finds) says: whether it may go with its handle. `marks` are those of the file, or those that a new one gets.
    pub fn may_go(self, marks: FileMarks) -> Result<(), NtStatus> {
        match self.leaves() {
            Leaves::SaysThatItGoes => goes_with_its_handle(marks),
            Leaves::AsItIs | Leaves::TakesTheName => Ok(()),
        }
    }
    fn finds_a_folder(self) -> Result<FileDone, NtStatus> {
        if self.options.has(OpenOptions::NO_FOLDER) {
            return Err(NtStatus::STATUS_FILE_IS_A_DIRECTORY);
        }
        if self.how == Disposition::Create || self.writes_over() {
            return Err(NtStatus::STATUS_OBJECT_NAME_COLLISION);
        }
        Ok(FileDone::Opened)
    }
    fn finds_a_file(self, marks: FileMarks) -> Result<FileDone, NtStatus> {
        if self.how == Disposition::Create {
            return Err(NtStatus::STATUS_OBJECT_NAME_COLLISION);
        }
        if self.options.has(OpenOptions::A_FOLDER) {
            return Err(NtStatus::STATUS_NOT_A_DIRECTORY);
        }
        let writes = self
            .rights
            .has_one_of(FileRights::WRITE.with(FileRights::APPEND));
        // A new file that takes the place of a read-only one is no write to that. Windows says so, and nobody on our way asks for it.
        let changes = writes || (self.writes_over() && self.how != Disposition::Supersede);
        if marks.has(FileMarks::READ_ONLY) && changes {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        let repeats = |mark| !marks.has(mark) || self.marks.has(mark);
        let is_repeated = repeats(FileMarks::HIDDEN) && repeats(FileMarks::SYSTEM);
        if self.writes_over() && !is_repeated && !wrong!(AHiddenFileIsWrittenOver) {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        Ok(match self.how {
            Disposition::Supersede => FileDone::Superseded,
            Disposition::Overwrite | Disposition::OverwriteOrCreate => FileDone::Overwritten,
            Disposition::Open | Disposition::OpenOrCreate | Disposition::Create => FileDone::Opened,
        })
    }
}
/// Which name of a path it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comes {
    /// The last one.
    AtTheEnd,
    /// One with a backslash behind it.
    OnTheWay,
}
/// One name of a path as `NtCreateFile` takes it. The points of a path are for `kernel32`, and a name with one of them is none ("Naming Files, Paths, and Namespaces", `open_rules.json`).
///
/// Bare: a name in UTF-16.
pub fn may_name(units: &[u16], comes: Comes) -> Result<(), NtStatus> {
    const POINT: u16 = b'.' as u16;
    match units {
        // Windows looks for a folder of this name, and there is none.
        [POINT] if comes == Comes::OnTheWay => Err(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND),
        [] | [POINT] | [POINT, POINT] => Err(NtStatus::STATUS_OBJECT_NAME_INVALID),
        _ if is_a_name(units) || wrong!(AStarIsALetter) => Ok(()),
        _ => Err(NtStatus::STATUS_OBJECT_NAME_INVALID),
    }
}

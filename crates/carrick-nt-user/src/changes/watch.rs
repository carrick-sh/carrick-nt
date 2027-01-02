//! What a change says to whoever watches a folder, and how a read of such news ends: `ReadDirectoryChangesW` (`folder_changes.json`).
//!
//! **Nobody calls this yet,** because no file can change here. It's for `fs.watch` of Node, which libuv does with this one call (`deps/uv/src/win/fs-event.c`), and so for Node's tests `fs-watch-*`,
//! `fs-promises-watch-*` and `watch-mode-*`, and for its test runner with `--watch`.
//!
//! **Decisions, and nothing else.** Who watches what, who waits for news and who wakes whom belongs to whoever has the files. They ask in this order:
//! 1. [`Watches::of`], as a program asks for news: whether it may. The first call of a handle also says how much is kept for it between two calls: [`Kept::new`].
//! 2. [`says`], as something changes: which news there are, and whose name is in each.
//! 3. [`Watches::hears`], for each of these and each who watches: whether it's for them. The name is the way from their folder.
//! 4. [`Kept::comes`], for the news that they hear: whether a waiting read ends with them, or they are kept, or lost. [`Kept::is_read`] is the next call.
//!
//! A change is news at once here. When Windows tells of bytes that nobody has flushed, while the file stays open, is up to its own clock, and nobody has asked.
//!
//! Citations:
//! - Microsoft Learn: ReadDirectoryChangesW function, FILE_NOTIFY_INFORMATION structure
use super::{Renamed, What};
use carrick_nt_abi::{FileRights, NewsHead, NtStatus, UserLength};
use carrick_wire::wrong;

/// Which changes a program wants to hear of: `dwNotifyFilter`.
///
/// **Windows was asked only with all that libuv wants, `0x17f`.** Which of our news belongs to which of them is from Microsoft's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kinds(u32);
impl Kinds {
    /// A file's name has come, has gone, or is another one: `FILE_NOTIFY_CHANGE_FILE_NAME`.
    pub const FILE_NAMES: Kinds = Kinds(0x1);
    /// The same for a folder.
    pub const FOLDER_NAMES: Kinds = Kinds(0x2);
    /// `FILE_NOTIFY_CHANGE_ATTRIBUTES`.
    pub const MARKS: Kinds = Kinds(0x4);
    /// `FILE_NOTIFY_CHANGE_SIZE`.
    pub const LENGTH: Kinds = Kinds(0x8);
    /// The time of the last write: `FILE_NOTIFY_CHANGE_LAST_WRITE`.
    pub const WRITTEN: Kinds = Kinds(0x10);
    /// The time of the last read: `FILE_NOTIFY_CHANGE_LAST_ACCESS`.
    pub const READ: Kinds = Kinds(0x20);
    /// The time at which it was made: `FILE_NOTIFY_CHANGE_CREATION`.
    pub const MADE: Kinds = Kinds(0x40);
    /// Those that Windows takes. Four of them have no name on Microsoft's page, and we never have such news.
    const ALL: u32 = 0xfff;
    /// These and the other ones.
    #[must_use]
    pub const fn with(self, other: Kinds) -> Kinds {
        Kinds(self.0 | other.0)
    }
    const fn has_one_of(self, these: Kinds) -> bool {
        self.0 & these.0 != 0
    }
    const fn of_a_name(what: What) -> Kinds {
        if what.is_a_folder() {
            Kinds::FOLDER_NAMES
        } else {
            Kinds::FILE_NAMES
        }
    }
}
/// How far down somebody watches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    /// Only the names in the folder itself.
    No,
    /// `bWatchSubtree`: all that is below it too.
    Yes,
}
/// What a program wants to hear of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watches {
    kinds: Kinds,
    whole: Whole,
}
impl Watches {
    /// A call of `ReadDirectoryChangesW`. Windows was asked about one mistake at a time.
    ///
    /// The place for the news may be any, also an odd one. One that isn't there is error 998, and only whoever writes there knows that.
    ///
    /// Bare: the kinds, as the program has said them.
    pub fn of(
        what: What,
        rights: FileRights,
        kinds: u32,
        whole: Whole,
    ) -> Result<Watches, NtStatus> {
        if !what.is_a_folder() {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        // The same right has two names: to read a file, and to list a folder.
        if !rights.has(FileRights::READ) && !wrong!(AnyHandleWatches) {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        if kinds == 0 || kinds & !Kinds::ALL != 0 {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        let kinds = Kinds(kinds);
        Ok(Watches { kinds, whole })
    }
    /// Whether these news are for whoever watches, if the folder in which that name is stands there.
    pub fn hears(self, news: News, stands: Stands) -> bool {
        let is_near = match stands {
            Stands::Here => true,
            Stands::Below => self.whole == Whole::Yes || wrong!(EverybodyHearsOfAllBelow),
            Stands::Elsewhere => false,
        };
        is_near && self.kinds.has_one_of(news.kinds)
    }
}
/// Where the folder is in which a name is, for somebody who watches.
///
/// Nobody hears of the folder itself that they watch: its name is in the one above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// It's the one that they watch.
    Here,
    /// It's in that one, however deep.
    Below,
    /// Neither.
    Elsewhere,
}

/// What a program hears: `FILE_ACTION_ADDED` and so on, with their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Action {
    /// It has this name now, and it's new in this folder.
    New = 1,
    /// Nothing has this name any more.
    Gone = 2,
    /// Its bytes, marks or times, or the names in it.
    Changed = 3,
    /// Something is called otherwise in the same folder, and this was its name. The next news have the other one.
    Was = 4,
    /// The name of what was called otherwise.
    Is = 5,
}
/// Whose name is in the news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    /// The one that has changed. For a file with two names, the one by which somebody has changed it. For another name, the old one.
    Its,
    /// The folder in which that is. Its own name is one in the folder above.
    ItsFolder,
    /// The new name.
    AnotherName,
    /// The folder of the new name, if that's another one.
    AnotherFolder,
    /// What had the new name before, with its own letters.
    WhatWasThere,
}
/// One thing that a program hears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct News {
    /// What has happened.
    pub action: Action,
    /// To whom.
    pub called: Called,
    /// Whoever wants one of these hears it.
    pub kinds: Kinds,
}
/// Something has happened to a file or a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happens {
    /// It has a name that it didn't have: it's new, or has a second one.
    Comes(What),
    /// A name has gone for good. One that only [goes](super::Name::Going) is no news yet.
    Goes(What),
    /// It's called otherwise.
    Moves {
        /// What it is.
        what: What,
        /// What the rules for [names](super::Renames::finds) have said.
        renamed: Renamed,
        /// Where the new name is.
        to: To,
    },
    /// Bytes, marks or times of it are others. Marks are only news if they really are. To set a time is one also if it's the same.
    Changes(Kinds),
}
/// Where the other name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// In the folder of the old one.
    SameFolder,
    /// In another one.
    AnotherFolder,
}
/// All that this says, one after the other. Windows promises no order, but that `Is` follows `Was`.
pub fn says(happens: Happens) -> impl Iterator<Item = News> {
    let news = |action, called, kinds| {
        Some(News {
            action,
            called,
            kinds,
        })
    };
    // Names that come and go in a folder are a change of that, too.
    let changes = |called| {
        let its = news(Action::Changed, called, Kinds::WRITTEN);
        its.filter(|_| !wrong!(AFoldersNamesAreNotItsOwnNews))
    };
    let all = match happens {
        Happens::Comes(what) => [
            news(Action::New, Called::Its, Kinds::of_a_name(what)),
            changes(Called::ItsFolder),
            None,
            None,
            None,
            None,
        ],
        Happens::Goes(what) => [
            news(Action::Gone, Called::Its, Kinds::of_a_name(what)),
            changes(Called::ItsFolder),
            None,
            None,
            None,
            None,
        ],
        Happens::Changes(kinds) => [
            news(Action::Changed, Called::Its, kinds),
            None,
            None,
            None,
            None,
            None,
        ],
        Happens::Moves { what, renamed, to } => {
            let kinds = Kinds::of_a_name(what);
            let (was, is, folder) = match to {
                To::AnotherFolder if !wrong!(AMoveIsAnotherName) => {
                    (Action::Gone, Action::New, changes(Called::AnotherFolder))
                }
                To::SameFolder | To::AnotherFolder => (Action::Was, Action::Is, None),
            };
            // Also if it has the name already, and only its letters are larger now.
            let there = match renamed {
                Renamed::Takes => None,
                Renamed::HasIt | Renamed::Replaces => {
                    news(Action::Gone, Called::WhatWasThere, kinds)
                }
            };
            // A folder with a file in it said so, and an empty one didn't. Whether that is the reason, nobody has asked. It could also be that Windows told only then of the file that had been made in it.
            let itself = match what {
                What::FullFolder => changes(Called::AnotherName),
                What::File | What::EmptyFolder => None,
            };
            [
                there,
                news(was, Called::Its, kinds),
                news(is, Called::AnotherName, kinds),
                itself,
                changes(Called::ItsFolder),
                folder,
            ]
        }
    };
    all.into_iter().flatten()
}

/// How a read of news ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEnds {
    /// So many bytes are in the program's place.
    With(NewsLen),
    /// Something has happened, and nobody can say what: there wasn't room for it. The program has to look for itself. libuv says "change" without a name then.
    WithoutNews,
    /// `CancelIoEx` or `CancelIo`. News that come after it are kept for the next read.
    TakenBack,
    /// The last handle of the folder has been closed. It's no error.
    Closed,
    /// The folder itself goes, or has gone, by whatever way. Each later read hears the same at once. libuv asks `FileStandardInfo` then, and says "rename" with the folder's name.
    TheFolderGoes,
}
impl ReadEnds {
    /// What the program hears.
    pub const fn status(self) -> NtStatus {
        match self {
            ReadEnds::With(_) => NtStatus::STATUS_SUCCESS,
            ReadEnds::WithoutNews => NtStatus::STATUS_NOTIFY_ENUM_DIR,
            ReadEnds::TakenBack => NtStatus::STATUS_CANCELLED,
            ReadEnds::Closed => NtStatus::STATUS_NOTIFY_CLEANUP,
            ReadEnds::TheFolderGoes => NtStatus::STATUS_DELETE_PENDING,
        }
    }
    /// How much has been written for the program.
    pub const fn len(self) -> NewsLen {
        match self {
            ReadEnds::With(len) => len,
            ReadEnds::WithoutNews
            | ReadEnds::TakenBack
            | ReadEnds::Closed
            | ReadEnds::TheFolderGoes => NewsLen(0),
        }
    }
}
/// A length of news, or a place in them.
///
/// Bare: a count of bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct NewsLen(pub u32);
impl NewsLen {
    /// One with a name of so many letters in UTF-16. It has no zero at its end, and nothing behind it counts.
    ///
    /// Bare: a count of letters.
    pub fn of(letters: usize) -> NewsLen {
        const HEAD: usize = size_of::<NewsHead>();
        let len = letters.saturating_mul(2).saturating_add(HEAD);
        NewsLen(u32::try_from(len).unwrap_or(u32::MAX))
    }
    /// The next one begins at a multiple of 4.
    fn next_place(self) -> NewsLen {
        if wrong!(NewsLieCloseTogether) {
            return self;
        }
        match self.0.checked_next_multiple_of(4) {
            Some(at) => NewsLen(at),
            None => NewsLen(u32::MAX),
        }
    }
}
/// How much is kept for one open folder while nobody reads. All copies of its handle have one together.
///
/// **It begins with the first read,** and nobody hears of anything before that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The room of the first read, but never more than [`Kept::MOST`]. It stays, whatever the later ones have.
    most: NewsLen,
    len: NewsLen,
    are_lost: bool,
}
/// What becomes of news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comes {
    /// They lie here among those that are kept. If there is one before them, its [`NewsHead::next`] says how far it is from there to here.
    AreKept(NewsLen),
    /// The waiting read ends. If it's with news, they lie at its beginning.
    EndTheRead(ReadEnds),
    /// They and all that were kept are lost. Nothing has to be kept any more until the next read.
    AreLost,
}
impl Kept {
    /// No more than this is kept for one open folder, whatever room its first read has: 64 KiB. **The number is ours.** Nobody has asked Windows with more than 4,096 bytes, which is what libuv
    /// has. Microsoft's page names 64 KB as the most for a folder on another machine. A read that waits may have more room.
    pub const MOST: NewsLen = NewsLen(0x1_0000);
    /// For a handle's first read.
    pub fn new(room: UserLength) -> Kept {
        let said = NewsLen(room.as_u32());
        let most = if wrong!(AsMuchIsKeptAsAProgramSays) {
            said
        } else {
            said.min(Kept::MOST)
        };
        Kept {
            most,
            len: NewsLen(0),
            are_lost: false,
        }
    }
    /// The news are so long, and a read with so much room waits, or none.
    ///
    /// A read that waits gets them at once, also if they are more than what may be kept. But if nothing may be kept, because the first read had no room, no later one ever hears more than that something has
    /// happened.
    pub fn comes(&mut self, news: NewsLen, waits: Option<UserLength>) -> Comes {
        if let Some(room) = waits {
            let fits = news.0 <= room.as_u32() && self.most != NewsLen(0);
            return Comes::EndTheRead(if fits {
                ReadEnds::With(news)
            } else {
                ReadEnds::WithoutNews
            });
        }
        let at = self.len.next_place();
        let end = NewsLen(at.0.saturating_add(news.0));
        if self.are_lost || end > self.most && !wrong!(NewsAreKeptWithoutEnd) {
            self.are_lost = true;
            self.len = NewsLen(0);
            return Comes::AreLost;
        }
        self.len = end;
        Comes::AreKept(at)
    }
    /// Something has happened, and nobody knows what. True if a read waits: it ends [without news](ReadEnds::WithoutNews). Otherwise the next one does, and nothing is kept until then.
    pub fn loses(&mut self, waits: Option<UserLength>) -> bool {
        if waits.is_none() {
            self.are_lost = true;
            self.len = NewsLen(0)
        }
        waits.is_some()
    }
    /// A read that is taken back had this end already. Its news are kept before all others. False if all are lost, because that is more than may be kept.
    pub fn comes_back(&mut self, end: ReadEnds) -> bool {
        let first = match end {
            ReadEnds::With(len) => len,
            ReadEnds::WithoutNews => {
                self.loses(None);
                return false;
            }
            // That is no news, and the next read hears it all the same.
            ReadEnds::TakenBack | ReadEnds::Closed | ReadEnds::TheFolderGoes => return true,
        };
        let all = match self.len {
            NewsLen(0) => first,
            NewsLen(len) => NewsLen(first.next_place().0.saturating_add(len)),
        };
        if self.are_lost || all > self.most && !wrong!(NewsComeBackWithoutEnd) {
            self.loses(None);
            return false;
        }
        self.len = all;
        true
    }
    /// A read with so much room. It ends at once if there is something to hear, and with `None` it waits. Then nothing is kept any more.
    ///
    /// All that is kept goes into one read or is lost. It's never divided.
    pub fn is_read(&mut self, room: UserLength) -> Option<ReadEnds> {
        let (len, are_lost) = (self.len, self.are_lost);
        self.len = NewsLen(0);
        self.are_lost = false;
        if are_lost || len.0 > room.as_u32() && !wrong!(NewsGoPastTheRoom) {
            return Some(ReadEnds::WithoutNews);
        }
        (len > NewsLen(0)).then_some(ReadEnds::With(len))
    }
}

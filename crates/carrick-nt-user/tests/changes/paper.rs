//! A folder on paper: its files, their names, and who has them open. It only looks things up and writes down what the rules have said.
use carrick_nt_abi::{
    BasicInfo, DeleteFlags, FileLen, FileMarks, FileRights, FileShares, FileTime, NtHandle,
    NtStatus, OpenOptions, RenameFlags, RenameHead, UserLength, Win32Error,
};
use carrick_nt_user::{
    Claim, FileAsked, FileDone, Openers, Opening, There,
    changes::{
        self, Action, Another, Begins, Below, By, ByThisName, Called, Came, Comes, Copies, Deletes,
        Event, FilePlace, Happens, Its, Keeps, Kept, Kinds, Leaves, Mapped, Name, New, NewsLen,
        Old, Others, ReadEnds, Renamed, Renames, SaidPlace, SetTimes, Sets, Stands, Times, To,
        Unsaved, Waits, Watches, What, Whole, Writes,
    },
    opens_again,
};
use std::{cell::RefCell, rc::Rc};

pub const READ: u32 = 0x8000_0000;
pub const WRITE: u32 = 0x4000_0000;
pub const DELETE: u32 = 0x1_0000;
pub const WAIT: u32 = 0x10_0000;
pub const READ_MARKS: u32 = 0x80;
pub const WRITE_MARKS: u32 = 0x100;
pub const ALL: u32 = 7;
pub const NO_DELETE: u32 = 3;
pub const BACKUP: u32 = 0x0200_0000;
pub const WITH_ITS_HANDLE: u32 = 0x0400_0000;
/// The numbers of `CreateFileW` for what to do with a file that is there, or isn't.
pub const NEW: u32 = 1;
pub const EMPTIED: u32 = 2;
pub const THERE: u32 = 3;
pub const OPENED: u32 = 4;
pub const TRUNCATED: u32 = 5;

/// What is news if somebody has written to a file, emptied it or given it another length.
const OF_BYTES: Kinds = Kinds::LENGTH.with(Kinds::WRITTEN);

/// What the status means as an error. 0 is none, also for a status that only says how it went well.
pub fn error(status: NtStatus) -> u32 {
    if status.is_success() {
        return 0;
    }
    Win32Error::of(status).map_or(0, Win32Error::as_u32)
}
fn index(nr: u64) -> usize {
    usize::try_from(nr).expect("a small file")
}
/// What a program wants to write: so many bytes, and those of them that get into the file.
#[derive(Clone, Copy)]
pub struct Buffer<'a> {
    pub asked: usize,
    pub bytes: &'a [u8],
}
impl Buffer<'_> {
    pub fn whole(bytes: &[u8]) -> Buffer<'_> {
        Buffer {
            asked: bytes.len(),
            bytes,
        }
    }
}
pub fn status(its: Result<(), NtStatus>) -> NtStatus {
    its.err().unwrap_or(NtStatus::STATUS_SUCCESS)
}
/// The error of a call, or 0.
pub fn why(its: Result<(), NtStatus>) -> u32 {
    error(status(its))
}

fn why_not(its: Result<(), Win32Error>) -> u32 {
    its.err().map_or(0, Win32Error::as_u32)
}

/// Which file, and which of its names. They aren't given out twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileNr(usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NameNr(usize);
/// The folder in which all is.
const OURS: FileNr = FileNr(0);
const OUR_NAME: NameNr = NameNr(0);

struct File {
    is_folder: bool,
    marks: FileMarks,
    times: Times,
    bytes: Vec<u8>,
    openers: Openers,
    /// Sections and views.
    maps: usize,
}
impl File {
    fn len(&self) -> FileLen {
        FileLen(self.bytes.len() as u64)
    }
    /// Shorter, or longer with zeros.
    fn is_so_long(&mut self, FileLen(len): FileLen) {
        self.bytes.resize(index(len), 0)
    }
}
struct Named {
    file: FileNr,
    folder: FileNr,
    letters: String,
    is: Name,
    /// How many have it open by this name.
    opens: usize,
}
struct Open {
    name: NameNr,
    rights: FileRights,
    claim: Option<Claim>,
    leaves: Leaves,
    keeps: Keeps,
    is_unsaved: bool,
    waits: Waits,
    /// Where its next read or write begins.
    place: FilePlace,
    /// Handles for this one open, in all programs.
    copies: usize,
}
/// One of the news, where it lies, and the way from the folder.
pub type Entry = (NewsLen, Action, String);
/// How a read of news has ended, and with what.
pub struct Told {
    pub ends: ReadEnds,
    pub news: Vec<Entry>,
}
/// Somebody who watches a folder by one open handle, or has done so.
struct Watcher {
    open: usize,
    watches: Watches,
    kept: Kept,
    news: Vec<Entry>,
    waits: Option<UserLength>,
    told: Option<Told>,
}
impl Watcher {
    fn ends(&mut self, ends: ReadEnds, news: Vec<Entry>) {
        self.waits = None;
        self.told = Some(Told { ends, news })
    }
    /// It ends in this way, if it waits.
    fn is_over(&mut self, ends: ReadEnds) -> bool {
        let waits = self.waits.is_some();
        if waits {
            self.ends(ends, Vec::new())
        }
        waits
    }
}
/// A name in a folder.
type At = (FileNr, String);
#[derive(Default)]
struct Sheet {
    watchers: Vec<Watcher>,
    files: Vec<File>,
    names: Vec<Named>,
    opens: Vec<Open>,
    clock: i64,
}
/// The clock begins here, and goes one step with each event.
pub const NOW: i64 = 130_000_000_000_000_000;

/// What a way leads to.
struct Way {
    folder: FileNr,
    letters: String,
    name: Option<NameNr>,
    /// There was a backslash behind the last name.
    is_a_folders: bool,
}
/// Why it leads nowhere.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lost {
    InNoFolder,
    InAFile,
    Goes,
}
impl From<Lost> for NtStatus {
    fn from(lost: Lost) -> NtStatus {
        match lost {
            Lost::InNoFolder | Lost::InAFile => NtStatus::STATUS_OBJECT_PATH_NOT_FOUND,
            Lost::Goes => NtStatus::STATUS_DELETE_PENDING,
        }
    }
}
impl Sheet {
    fn now(&mut self) -> FileTime {
        self.clock += 1;
        FileTime(NOW + self.clock)
    }
    fn file(&mut self, FileNr(nr): FileNr) -> &mut File {
        &mut self.files[nr]
    }
    fn name(&mut self, NameNr(nr): NameNr) -> &mut Named {
        &mut self.names[nr]
    }
    fn file_of(&self, NameNr(nr): NameNr) -> FileNr {
        self.names[nr].file
    }
    fn found(&self, folder: FileNr, letters: &str) -> Option<NameNr> {
        let mut all = self.names.iter().skip(1);
        let is_it = |its: &Named| {
            its.folder == folder
                && its.is != Name::Gone
                && its.letters.eq_ignore_ascii_case(letters)
        };
        all.position(is_it).map(|at| NameNr(at + 1))
    }
    fn way(&self, from: FileNr, path: &str) -> Result<Way, Lost> {
        let (path, is_a_folders) = match path.strip_suffix('\\') {
            Some(path) => (path, true),
            None => (path, false),
        };
        let mut folder = from;
        let (before, last) = path.rsplit_once('\\').unwrap_or(("", path));
        for step in before.split('\\').filter(|step| !step.is_empty()) {
            let NameNr(at) = self.found(folder, step).ok_or(Lost::InNoFolder)?;
            let its = &self.names[at];
            if its.is == Name::Going {
                return Err(Lost::Goes);
            }
            folder = its.file;
            if !self.files[folder.0].is_folder {
                return Err(Lost::InAFile);
            }
        }
        Ok(Way {
            folder,
            letters: last.to_owned(),
            name: self.found(folder, last),
            is_a_folders,
        })
    }
    fn what(&self, file: FileNr) -> What {
        if !self.files[file.0].is_folder {
            return What::File;
        }
        let is_in_it = |its: &Named| its.folder == file && its.is != Name::Gone;
        if self.names.iter().skip(1).any(is_in_it) {
            What::FullFolder
        } else {
            What::EmptyFolder
        }
    }
    fn mapped(&self, file: FileNr) -> Mapped {
        if self.files[file.0].maps == 0 {
            Mapped::No
        } else {
            Mapped::Yes
        }
    }
    /// Whether the file is in the folder, or in one that is in it, or is the folder.
    fn lies_in(&self, file: FileNr, folder: FileNr) -> bool {
        let parent = |file| {
            let mut all = self.names.iter().skip(1);
            all.find(|its| its.file == file && its.is != Name::Gone)
                .map(|its| its.folder)
        };
        file == folder || parent(file).is_some_and(|parent| self.lies_in(parent, folder))
    }
    fn below(&self, folder: FileNr) -> Below {
        let is_below =
            |its: &Named| its.opens > 0 && its.is != Name::Gone && self.lies_in(its.folder, folder);
        if self.names.iter().skip(1).any(is_below) {
            Below::SomethingIsOpen
        } else {
            Below::AllIsClosed
        }
    }
    /// By nobody's handle, or by this one.
    fn happens(&mut self, file: FileNr, event: Event, by: Option<usize>) {
        let touches = changes::touches(self.what(file), event);
        let keeps = by.map_or(Keeps::default(), |by| self.opens[by].keeps);
        let now = self.now();
        self.file(file).times.are(keeps.of(touches.times), now);
        match (touches.unsaved, by) {
            (Unsaved::AsBefore, _) => {}
            (Unsaved::WithTheHandle, Some(by)) => self.opens[by].is_unsaved = true,
            (Unsaved::WithTheHandle, None) | (Unsaved::Now, _) => self.is_unsaved(file),
        }
    }
    fn is_unsaved(&mut self, file: FileNr) {
        let none = FileMarks::NONE.as_u32();
        let marks = &mut self.file(file).marks;
        *marks = FileMarks::of(marks.as_u32() & !none).with(FileMarks::UNSAVED)
    }
    /// The handle has something to say, and what it has done is seen now.
    fn saves(&mut self, by: usize) {
        if std::mem::take(&mut self.opens[by].is_unsaved) {
            let file = self.file_of(self.opens[by].name);
            self.is_unsaved(file)
        }
    }
    fn at(&self, NameNr(nr): NameNr) -> At {
        (self.names[nr].folder, self.names[nr].letters.clone())
    }
    /// The name that the folder itself has. Ours has none here.
    fn at_of(&self, folder: FileNr) -> Option<At> {
        let mut all = self.names.iter().skip(1);
        let its = all.find(|its| its.file == folder && its.is != Name::Gone)?;
        Some((its.folder, its.letters.clone()))
    }
    /// Everybody hears of it who watches.
    fn says(&mut self, happens: Happens, its: &At, another: Option<&At>, there: Option<&At>) {
        for news in changes::says(happens) {
            let at = match news.called {
                Called::Its => Some(its.clone()),
                Called::ItsFolder => self.at_of(its.0),
                Called::AnotherName => another.cloned(),
                Called::AnotherFolder => another.and_then(|its| self.at_of(its.0)),
                Called::WhatWasThere => there.cloned(),
            };
            let Some((folder, name)) = at else {
                continue;
            };
            for nr in 0..self.watchers.len() {
                let watched = self.file_of(self.opens[self.watchers[nr].open].name);
                let stands = if folder == watched {
                    Stands::Here
                } else if self.lies_in(folder, watched) {
                    Stands::Below
                } else {
                    Stands::Elsewhere
                };
                if !self.watchers[nr].watches.hears(news, stands) {
                    continue;
                }
                let (mut way, mut from) = (name.clone(), folder);
                while from != watched {
                    let Some((above, its)) = self.at_of(from) else {
                        break;
                    };
                    way = format!("{its}\\{way}");
                    from = above
                }
                let who = &mut self.watchers[nr];
                match who.kept.comes(NewsLen::of(way.len()), who.waits) {
                    Comes::AreKept(at) => who.news.push((at, news.action, way)),
                    Comes::EndTheRead(ends) if ends == ReadEnds::WithoutNews => {
                        who.ends(ends, Vec::new())
                    }
                    Comes::EndTheRead(ends) => who.ends(ends, vec![(NewsLen(0), news.action, way)]),
                    Comes::AreLost => who.news.clear(),
                }
            }
        }
    }
    /// The name is this now. If it's gone, the file has one less, and its folder hears that too.
    fn is_now(&mut self, name: NameNr, is: Name) {
        let (was, at) = (self.names[name.0].is, self.at(name));
        let what = self.what(self.file_of(name));
        self.becomes(name, is);
        if is == Name::Gone && was != Name::Gone {
            self.says(Happens::Goes(what), &at, None, None)
        }
    }
    /// The same, and whoever asks says what has happened.
    fn becomes(&mut self, name: NameNr, is: Name) {
        if is != Name::There {
            let file = self.file_of(name);
            for nr in 0..self.watchers.len() {
                if self.file_of(self.opens[self.watchers[nr].open].name) == file {
                    self.watchers[nr].is_over(ReadEnds::TheFolderGoes);
                }
            }
        }
        let its = self.name(name);
        let was = std::mem::replace(&mut its.is, is);
        let (file, folder) = (its.file, its.folder);
        if is == Name::Gone && was != Name::Gone {
            self.happens(file, Event::HasOneNameLess, None);
            self.happens(folder, Event::ItsNamesChange, None)
        }
    }
    fn is_named(&mut self, file: FileNr, folder: FileNr, letters: &str) -> NameNr {
        self.names.push(Named {
            file,
            folder,
            letters: letters.to_owned(),
            is: Name::There,
            opens: 0,
        });
        self.happens(folder, Event::ItsNamesChange, None);
        let at = (folder, letters.to_owned());
        self.says(Happens::Comes(self.what(file)), &at, None, None);
        NameNr(self.names.len() - 1)
    }
    fn its(&self, name: NameNr) -> Its {
        let file = self.file_of(name);
        Its {
            what: self.what(file),
            marks: self.files[file.0].marks,
            mapped: self.mapped(file),
            name: self.names[name.0].is,
        }
    }

    fn opens(
        &mut self,
        from: FileNr,
        path: &str,
        asked: FileAsked,
    ) -> Result<(usize, FileDone), NtStatus> {
        asked.kinds_agree()?;
        let way = self.way(from, path)?;
        if let Some(NameNr(at)) = way.name {
            self.names[at].is.opens()?
        }
        self.comes_in(way, asked)
    }
    /// Whoever comes by a handle and not by a name doesn't ask what has become of that.
    fn comes_in(&mut self, way: Way, asked: FileAsked) -> Result<(usize, FileDone), NtStatus> {
        let there = way.name.map(|name| {
            let its = &self.files[self.file_of(name).0];
            if its.is_folder {
                There::Folder
            } else {
                There::File(its.marks)
            }
        });
        if way.is_a_folders && matches!(there, Some(There::File(_))) {
            return Err(NtStatus::STATUS_NOT_A_DIRECTORY);
        }
        let done = asked.finds(there)?;
        let goes = asked.options.has(OpenOptions::GOES_WITH_ITS_HANDLE);
        let claim = Claim::of(asked.rights, asked.shares);
        let name = match way.name {
            Some(name) => {
                let file = self.file_of(name);
                if goes {
                    changes::goes_with_its_handle(self.file(file).marks)?
                }
                let empties = done != FileDone::Opened;
                if empties {
                    changes::cuts(FileLen(0), self.files[file.0].len(), self.mapped(file))?;
                    self.file(file).openers.let_it_be_emptied()?
                }
                if let Some(claim) = claim {
                    self.file(file).openers.enters(claim)?
                }
                if empties {
                    let its = self.file(file);
                    its.marks = changes::written_over(its.marks, asked);
                    its.is_so_long(FileLen(0));
                    self.happens(file, Event::HasALength, None);
                    self.says(Happens::Changes(OF_BYTES), &self.at(name), None, None)
                }
                name
            }
            None => {
                let is_folder = asked.options.has(OpenOptions::A_FOLDER);
                let what = if is_folder {
                    What::EmptyFolder
                } else {
                    What::File
                };
                let marks = changes::new_marks(what, asked.marks());
                if goes {
                    changes::goes_with_its_handle(marks)?
                }
                let mut openers = Openers::default();
                if let Some(claim) = claim {
                    openers.enters(claim)?
                }
                let times = Times::new(self.now());
                self.files.push(File {
                    is_folder,
                    marks,
                    times,
                    bytes: Vec::new(),
                    openers,
                    maps: 0,
                });
                self.is_named(FileNr(self.files.len() - 1), way.folder, &way.letters)
            }
        };
        self.name(name).opens += 1;
        self.opens.push(Open {
            name,
            rights: asked.rights,
            claim,
            leaves: if goes {
                Leaves::SaysThatItGoes
            } else {
                Leaves::AsItIs
            },
            keeps: Keeps::default(),
            is_unsaved: false,
            waits: if asked.options.has(OpenOptions::WAITS) {
                Waits::Yes
            } else {
                Waits::No
            },
            place: FilePlace(0),
            copies: 1,
        });
        Ok((self.opens.len() - 1, done))
    }
    fn closes(&mut self, by: usize) {
        self.opens[by].copies -= 1;
        if self.opens[by].copies > 0 {
            return;
        }
        let mut all = self.watchers.iter_mut();
        if let Some(its) = all.find(|its| its.open == by) {
            its.is_over(ReadEnds::Closed);
        }
        self.saves(by);
        let Open {
            name,
            claim,
            leaves,
            ..
        } = self.opens[by];
        let file = self.file_of(name);
        if let Some(claim) = claim {
            self.file(file).openers.leaves(claim)
        }
        self.name(name).opens -= 1;
        let others = if self.name(name).opens == 0 {
            Others::Nobody
        } else {
            Others::HaveIt
        };
        let is = changes::closes(self.its(name), leaves, others);
        self.is_now(name, is)
    }

    /// What is there for somebody who shall have a new name.
    fn finds(&self, file: FileNr, way: &Result<Way, Lost>) -> New {
        let way = match way {
            Ok(way) => way,
            Err(Lost::InAFile) => return New::InAFile,
            Err(Lost::InNoFolder | Lost::Goes) => return New::InNoFolder,
        };
        if !self.files[way.folder.0].is_folder {
            return New::InAFile;
        }
        if self.lies_in(way.folder, file) {
            return New::InItself;
        }
        let Some(name) = way.name else {
            return New::Nothing;
        };
        let its = self.file_of(name);
        if its == file {
            return New::Itself;
        }
        New::Another(Another {
            what: self.what(its),
            marks: self.files[its.0].marks,
            by_this_name: if self.names[name.0].opens == 0 {
                ByThisName::Nobody
            } else {
                ByThisName::Somebody
            },
            openers: self.files[its.0].openers,
        })
    }
    fn renames(&mut self, by: usize, asks: &Asks<'_>) -> Result<(), NtStatus> {
        Sets::of(asks.class, asks.length())?.may(self.opens[by].rights)?;
        let asked = asks.is_read()?;
        let units: Vec<u16> = asks.name.encode_utf16().collect();
        let begins = asked.begins(units.get(..asked.units).expect("no longer than it is"))?;
        let name = self.opens[by].name;
        let from = match (begins, asks.root) {
            (Begins::AtTheRoot, Root::Open(root)) => self.file_of(self.opens[root].name),
            (Begins::AtTheRoot, _) => return Err(NtStatus::STATUS_INVALID_HANDLE),
            (Begins::Beside, _) => self.names[name.0].folder,
            (Begins::AtTheTop, _) => panic!("nobody asks for a whole path"),
        };
        let way = self.way(from, asks.name);
        let file = self.file_of(name);
        let old = Old {
            what: self.what(file),
            name: self.names[name.0].is,
            below: self.below(file),
        };
        let renamed = asked.finds(old, self.finds(file, &way))?;
        let Ok(way) = way else {
            panic!("the rules have found a folder that isn't there")
        };
        match (renamed, way.name) {
            (Renamed::Takes, None) => {}
            (Renamed::HasIt, Some(its)) if its == name => {}
            // The other name of the same file. That one goes, and this one takes its place.
            (Renamed::HasIt | Renamed::Replaces, Some(its)) => self.becomes(its, Name::Gone),
            (renamed, _) => panic!("it is {renamed:?}, and that can't be"),
        }
        let (was, there) = (self.at(name), way.name.map(|name| self.at(name)));
        let is = (way.folder, way.letters.clone());
        let left = self.name(name).folder;
        let its = self.name(name);
        its.folder = way.folder;
        its.letters = way.letters;
        for folder in [left, way.folder] {
            self.happens(folder, Event::ItsNamesChange, None)
        }
        self.happens(file, Event::HasANewName, None);
        let happens = Happens::Moves {
            what: old.what,
            renamed,
            to: if was.0 == is.0 {
                To::SameFolder
            } else {
                To::AnotherFolder
            },
        };
        self.says(happens, &was, Some(&is), there.as_ref());
        Ok(())
    }
}

/// The handle that a rename has for the folder of the new name.
#[derive(Clone, Copy)]
pub enum Root {
    None,
    /// The number of an open.
    Open(usize),
    /// A handle that nobody has.
    Nobodys,
}
/// `FILE_RENAME_INFORMATION`, and what the programs change in it.
#[derive(Clone, Copy)]
pub struct Asks<'a> {
    pub root: Root,
    pub name: &'a str,
    /// 10 or 65.
    pub class: u32,
    pub flags: u32,
    /// How long the name is said to be, in bytes, or as long as it is.
    pub len: Option<u32>,
    /// How many bytes the call has. The programs have room for 64 units, and tell of all of it.
    pub room: Option<u32>,
}
impl Asks<'_> {
    fn length(&self) -> UserLength {
        UserLength::new(self.room.unwrap_or(152))
    }
    fn is_read(&self) -> Result<Renames, NtStatus> {
        let len = u32::try_from(self.name.len() * 2).expect("a short name");
        let head = RenameHead {
            flags: RenameFlags(self.flags),
            unused: 0,
            root: NtHandle::from_raw(match self.root {
                Root::None => 0,
                Root::Open(nr) => nr as u64 * 4 + 4,
                Root::Nobodys => 0x7ff0,
            }),
            len: self.len.unwrap_or(len),
            begins: 0,
        };
        let length = self.length();
        match self.class {
            10 => Renames::of_the_old(length, head),
            _ => Renames::of(length, head),
        }
    }
}

/// The folder, for everybody who asks.
#[derive(Clone)]
pub struct Paper(Rc<RefCell<Sheet>>);
/// A handle. It's closed when it goes.
pub struct Handle {
    paper: Paper,
    pub nr: usize,
}
impl Drop for Handle {
    fn drop(&mut self) {
        self.paper.0.borrow_mut().closes(self.nr)
    }
}
/// A section, a view, or both.
pub struct Map {
    paper: Paper,
    file: FileNr,
}
impl Drop for Map {
    fn drop(&mut self) {
        self.paper.0.borrow_mut().file(self.file).maps -= 1
    }
}
impl Default for Paper {
    fn default() -> Paper {
        let mut sheet = Sheet::default();
        let times = Times::new(sheet.now());
        sheet.files.push(File {
            is_folder: true,
            marks: FileMarks::FOLDER,
            times,
            bytes: Vec::new(),
            openers: Openers::default(),
            maps: 0,
        });
        sheet.names.push(Named {
            file: OURS,
            folder: OURS,
            letters: String::new(),
            is: Name::There,
            opens: 0,
        });
        Paper(Rc::new(RefCell::new(sheet)))
    }
}
impl Paper {
    /// `CreateFileW` for a name in our folder.
    pub fn tries(
        &self,
        name: &str,
        rights: u32,
        shares: u32,
        how: u32,
        flags: u32,
    ) -> Result<Handle, u32> {
        let opening = Opening::of(rights, how, flags).map_err(Win32Error::as_u32)?;
        let asked = opening.of_a_file(shares).map_err(Win32Error::as_u32)?;
        self.opens(name, asked).map_err(|status| {
            let its = Win32Error::of(status).expect("an error");
            opening.is_refused(its).as_u32()
        })
    }
    fn opens(&self, name: &str, asked: FileAsked) -> Result<Handle, NtStatus> {
        let (nr, _) = self.0.borrow_mut().opens(OURS, name, asked)?;
        Ok(Handle {
            paper: self.clone(),
            nr,
        })
    }
    /// `CreateProcessW` and `LoadLibraryW`, as far as others can have the file open: each of them runs it, and lets others read and delete it.
    pub fn runs(&self, name: &str) -> u32 {
        let rights = FileRights::EXECUTE.with(FileRights::TO_ASK);
        let shares = FileShares::READING.with(FileShares::DELETING);
        let options = OpenOptions::WAITS.with(OpenOptions::NO_FOLDER);
        let asked = FileAsked::to_open(rights, shares, options);
        self.opens(name, asked).err().map_or(0, error)
    }
    /// The handle of a search in this folder.
    pub fn lists(&self, name: &str) -> Result<Handle, u32> {
        let asked = FileAsked::to_open(FileRights::TO_READ, FileShares::ALL, OpenOptions::WAITS);
        self.opens(name, asked).map_err(error)
    }
    /// The same by a status, below our folder's handle.
    pub fn opens_as(&self, name: &str, rights: u32, options: OpenOptions) -> NtStatus {
        let rights = FileRights::of(rights);
        let asked = FileAsked::to_open(rights, FileShares::ALL, options);
        self.opens(name, asked)
            .err()
            .unwrap_or(NtStatus::STATUS_SUCCESS)
    }
    /// A handle of our own folder.
    pub fn root(&self) -> Handle {
        let mut sheet = self.0.borrow_mut();
        sheet.name(OUR_NAME).opens += 1;
        sheet.opens.push(Open {
            name: OUR_NAME,
            rights: FileRights::TO_READ,
            claim: None,
            leaves: Leaves::AsItIs,
            keeps: Keeps::default(),
            is_unsaved: false,
            waits: Waits::Yes,
            place: FilePlace(0),
            copies: 1,
        });
        Handle {
            paper: self.clone(),
            nr: sheet.opens.len() - 1,
        }
    }
    pub fn sure(&self, name: &str, rights: u32, shares: u32, how: u32, flags: u32) -> Handle {
        let its = self.tries(name, rights, shares, how, flags);
        its.unwrap_or_else(|error| panic!("`{name}` can't be opened: {error}"))
    }
    /// Opened as it is, a file or a folder.
    pub fn holds(&self, name: &str, rights: u32, shares: u32) -> Handle {
        self.sure(name, rights, shares, THERE, BACKUP)
    }
    /// Makes a file with 5 bytes, or says why not.
    pub fn makes_file(&self, name: &str, marks: u32) -> u32 {
        match self.tries(name, WRITE, ALL, NEW, marks) {
            Ok(its) => its.writes(5),
            Err(error) => error,
        }
    }
    /// `CreateDirectoryW`.
    pub fn makes_folder(&self, name: &str) -> u32 {
        let (rights, how) = (FileRights::TO_ASK.as_u32(), 2);
        let options = OpenOptions::A_FOLDER.with(OpenOptions::WAITS).as_u32();
        let asked = FileAsked::of(rights, 0, ALL, how, options).expect("a good question");
        self.opens(name, asked).err().map_or(0, error)
    }
    fn goes(&self, name: &str, kind: OpenOptions) -> u32 {
        let rights = FileRights::DELETE.with(FileRights::TO_ASK);
        let asked = FileAsked::to_open(rights, FileShares::ALL, kind);
        why(self.opens(name, asked).and_then(|its| its.goes(64, 3)))
    }
    /// `DeleteFileW`.
    pub fn deletes(&self, name: &str) -> u32 {
        self.goes(name, OpenOptions::NO_FOLDER)
    }
    /// `RemoveDirectoryW`.
    pub fn removes(&self, name: &str) -> u32 {
        self.goes(name, OpenOptions::A_FOLDER)
    }
    /// `MoveFileExW` with these flags. 1 replaces.
    pub fn moves(&self, from: &str, to: &str, flags: u32) -> u32 {
        let its = match self.tries(from, DELETE | WAIT, ALL, THERE, BACKUP) {
            Ok(its) => its,
            Err(error) => return error,
        };
        let root = self.root();
        let asks = Asks {
            root: Root::Open(root.nr),
            name: to,
            class: 65,
            flags,
            len: None,
            room: None,
        };
        error(its.renames(&asks))
    }
    /// `CopyFileW`.
    pub fn copies(&self, from: &str, to: &str, how: Copies) -> u32 {
        why_not(self.is_copied(from, to, how))
    }
    fn is_copied(&self, from: &str, to: &str, how: Copies) -> Result<(), Win32Error> {
        let of = |status| Win32Error::of(status).expect("an error");
        let [alone, beside_a_writer] = changes::copies_from();
        let first = match self.opens(from, alone).map_err(of) {
            Err(Win32Error::SHARING_VIOLATION) => self.opens(from, beside_a_writer).map_err(of),
            its => its,
        }?;
        let (times, marks) = first.times();
        let (opening, asked) = how.onto(FileMarks::of(marks))?;
        let second = self.opens(to, asked);
        let second = second.map_err(|why| opening.is_refused(of(why)))?;
        second.writes(first.len());
        second.is_told(&BasicInfo {
            made: FileTime(0),
            read: FileTime(0),
            written: times.written,
            changed: FileTime(0),
            marks: 0,
            unused: 0,
        });
        Ok(())
    }
    /// `CreateHardLinkW`.
    pub fn links(&self, new: &str, old: &str) -> u32 {
        let its = match self.tries(old, READ_MARKS, ALL, THERE, BACKUP) {
            Ok(its) => its,
            Err(error) => return error,
        };
        let mut sheet = self.0.borrow_mut();
        let file = sheet.file_of(sheet.opens[its.nr].name);
        let way = sheet.way(OURS, new);
        if let Err(status) = changes::has_second_name(sheet.what(file), sheet.finds(file, &way)) {
            return error(status);
        }
        let Ok(way) = way else {
            panic!("the rules have found a folder that isn't there")
        };
        sheet.is_named(file, way.folder, &way.letters);
        sheet.happens(file, Event::HasOneMoreName, None);
        0
    }
    /// `GetFileAttributesW`.
    pub fn marks(&self, name: &str) -> Result<u32, u32> {
        let its = self.tries(name, READ_MARKS, ALL, THERE, BACKUP)?;
        Ok(its.file(|file| file.marks.as_u32()))
    }
    /// `SetFileAttributesW`.
    pub fn sets_marks(&self, name: &str, marks: u32) -> u32 {
        match self.tries(name, WRITE_MARKS, ALL, THERE, BACKUP) {
            Ok(its) => why(its.marks_are(By::ItsName, FileMarks::of(marks))),
            Err(error) => error,
        }
    }
    pub fn is_there(&self, name: &str) -> bool {
        self.marks(name).is_ok()
    }
    /// The number of what is called so.
    pub fn number(&self, name: &str) -> Result<FileNr, u32> {
        let its = self.tries(name, 0, ALL, THERE, BACKUP)?;
        Ok(its.number())
    }
    /// Whether a list of our folder has the name.
    pub fn is_listed(&self, name: &str) -> bool {
        self.0.borrow().found(OURS, name).is_some()
    }
    /// How the last read of news by this open has ended, if it has. It's told once.
    pub fn told(&self, open: usize) -> Option<Told> {
        let mut sheet = self.0.borrow_mut();
        let its = sheet.watchers.iter_mut().find(|its| its.open == open);
        its?.told.take()
    }
}
impl Handle {
    fn file<T>(&self, asks: impl FnOnce(&mut File) -> T) -> T {
        let mut sheet = self.paper.0.borrow_mut();
        let file = sheet.file_of(sheet.opens[self.nr].name);
        asks(sheet.file(file))
    }
    fn needs(&self, right: FileRights) -> Result<(), NtStatus> {
        let has = self.paper.0.borrow().opens[self.nr]
            .rights
            .has_one_of(right);
        has.then_some(()).ok_or(NtStatus::STATUS_ACCESS_DENIED)
    }
    /// `NtSetInformationFile` with a record of this length, as far as nobody has to look at the file.
    pub fn may_set(&self, class: u32, length: u32) -> Result<(), NtStatus> {
        let rights = self.paper.0.borrow().opens[self.nr].rights;
        Sets::of(class, UserLength::new(length))?.may(rights)
    }
    fn happens(&self, event: Event) {
        let mut sheet = self.paper.0.borrow_mut();
        let file = sheet.file_of(sheet.opens[self.nr].name);
        sheet.happens(file, event, Some(self.nr))
    }
    pub fn number(&self) -> FileNr {
        let sheet = self.paper.0.borrow();
        sheet.file_of(sheet.opens[self.nr].name)
    }
    pub fn paper(&self) -> &Paper {
        &self.paper
    }
    fn says(&self, kinds: Kinds) {
        let mut sheet = self.paper.0.borrow_mut();
        let at = sheet.at(sheet.opens[self.nr].name);
        sheet.says(Happens::Changes(kinds), &at, None, None)
    }
    /// `ReadDirectoryChangesW`. Its end is [told](Paper::told), at once or later.
    pub fn asks_for_news(
        &self,
        room: UserLength,
        kinds: u32,
        whole: Whole,
    ) -> Result<(), NtStatus> {
        let mut sheet = self.paper.0.borrow_mut();
        let Open { name, rights, .. } = sheet.opens[self.nr];
        let what = sheet.what(sheet.file_of(name));
        let watches = Watches::of(what, rights, kinds, whole)?;
        if sheet.names[name.0].is != Name::There {
            return Err(ReadEnds::TheFolderGoes.status());
        }
        let has_read = sheet.watchers.iter().position(|its| its.open == self.nr);
        let nr = has_read.unwrap_or(sheet.watchers.len());
        if has_read.is_none() {
            sheet.watchers.push(Watcher {
                open: self.nr,
                watches,
                kept: Kept::new(room),
                news: Vec::new(),
                waits: None,
                told: None,
            })
        }
        let its = &mut sheet.watchers[nr];
        let news = std::mem::take(&mut its.news);
        match its.kept.is_read(room) {
            Some(ReadEnds::WithoutNews) => its.ends(ReadEnds::WithoutNews, Vec::new()),
            Some(ends) => its.ends(ends, news),
            None => its.waits = Some(room),
        }
        Ok(())
    }
    /// `CancelIoEx` and `CancelIo`.
    pub fn takes_back(&self) -> Result<(), NtStatus> {
        let mut sheet = self.paper.0.borrow_mut();
        let its = sheet.watchers.iter_mut().find(|its| its.open == self.nr);
        let is_over = its.is_some_and(|its| its.is_over(ReadEnds::TakenBack));
        is_over.then_some(()).ok_or(NtStatus::STATUS_NOT_FOUND)
    }
    /// One more handle of the same open.
    pub fn copy(&self) -> Handle {
        self.paper.0.borrow_mut().opens[self.nr].copies += 1;
        Handle {
            paper: self.paper.clone(),
            nr: self.nr,
        }
    }
    /// Class 13 with one byte, or 64 with flags.
    pub fn goes(&self, class: u32, flags: u32) -> Result<(), NtStatus> {
        self.may_set(class, if class == 13 { 1 } else { 4 })?;
        let says = match class {
            13 => Deletes::of_the_old(DeleteFlags(flags)),
            _ => Deletes::of(DeleteFlags(flags))?,
        };
        let mut sheet = self.paper.0.borrow_mut();
        let Open { name, leaves, .. } = sheet.opens[self.nr];
        let (is, leaves) = sheet.its(name).after(says, leaves)?;
        sheet.opens[self.nr].leaves = leaves;
        sheet.is_now(name, is);
        Ok(())
    }
    pub fn renames(&self, asks: &Asks<'_>) -> NtStatus {
        status(self.paper.0.borrow_mut().renames(self.nr, asks))
    }
    /// The path from our folder.
    pub fn called(&self) -> String {
        let sheet = self.paper.0.borrow();
        let mut its = &sheet.names[sheet.opens[self.nr].name.0];
        if its.is == Name::Gone {
            return "somewhere else".to_owned();
        }
        let mut path = its.letters.clone();
        while its.folder != OURS {
            let mut all = sheet.names.iter().skip(1);
            its = all
                .find(|one| one.file == its.folder && one.is != Name::Gone)
                .expect("a folder has a name");
            path = format!("{}\\{path}", its.letters)
        }
        path
    }
    /// How many names the file has, and whether that of the handle goes or has gone.
    pub fn counts(&self) -> (usize, u32) {
        let sheet = self.paper.0.borrow();
        let name = sheet.opens[self.nr].name;
        let its = |one: &&Named| one.file == sheet.file_of(name) && one.is == Name::There;
        let names = sheet.names.iter().filter(its).count();
        (names, u32::from(sheet.names[name.0].is != Name::There))
    }
    pub fn len(&self) -> u64 {
        self.file(|file| file.len().0)
    }
    /// `ReOpenFile`.
    pub fn again(&self, rights: u32, shares: u32, flags: u32) -> Result<Handle, u32> {
        let asked = opens_again(rights, shares, flags).map_err(Win32Error::as_u32)?;
        let mut sheet = self.paper.0.borrow_mut();
        let nr = sheet.opens[self.nr].name;
        let its = sheet.name(nr);
        let way = Way {
            folder: its.folder,
            letters: its.letters.clone(),
            name: Some(nr),
            is_a_folders: false,
        };
        let (nr, _) = sheet.comes_in(way, asked).map_err(error)?;
        Ok(Handle {
            paper: self.paper.clone(),
            nr,
        })
    }
    /// The error of a read.
    pub fn reads(&self) -> u32 {
        why(self.needs(FileRights::READ))
    }
    /// The next byte. `None` at the file's end.
    pub fn reads_on(&self) -> Result<Option<char>, u32> {
        let its = self.reads_from(None, 1)?;
        Ok(its.first().copied().map(char::from))
    }
    /// So many bytes from the handle's place or from another one, and fewer at the end. Then the handle is behind them.
    pub fn reads_from(&self, from: Option<FilePlace>, count: usize) -> Result<Vec<u8>, u32> {
        match self.reads() {
            0 => {}
            error => return Err(error),
        }
        let from = index(from.unwrap_or(self.place()).0);
        let bytes: Vec<u8> = self.file(|file| {
            let its = file.bytes.iter().skip(from).take(count);
            its.copied().collect()
        });
        if !bytes.is_empty() {
            self.goes_to(FilePlace((from + bytes.len()) as u64))
        }
        Ok(bytes)
    }
    /// So many bytes at the beginning.
    pub fn writes(&self, bytes: u64) -> u32 {
        self.writes_at(0, bytes)
    }
    pub fn writes_at(&self, from: u64, count: u64) -> u32 {
        let bytes: Vec<u8> = b"hello"
            .iter()
            .copied()
            .cycle()
            .take(index(count))
            .collect();
        let place = SaidPlace(i64::try_from(from).expect("a small place"));
        why(self
            .writes_these(Buffer::whole(&bytes), Some(place))
            .map(drop))
    }
    /// `WriteFile`, with a place or without one. It says how many bytes are in.
    pub fn writes_these(
        &self,
        what: Buffer<'_>,
        says: Option<SaidPlace>,
    ) -> Result<usize, NtStatus> {
        let goes = self.may_write(what.asked, says)?;
        self.does(goes, what)
    }
    /// The first half of a write: where it goes. Somebody else can write before the second one.
    pub fn may_write(&self, count: usize, says: Option<SaidPlace>) -> Result<Writes, NtStatus> {
        let sheet = self.paper.0.borrow();
        let Open { rights, waits, .. } = sheet.opens[self.nr];
        Writes::of(rights, waits, says, FileLen(count as u64))
    }
    /// The second half. All of it is one turn.
    pub fn does(&self, goes: Writes, what: Buffer<'_>) -> Result<usize, NtStatus> {
        let end = self.len();
        let Open { place, waits, .. } = self.paper.0.borrow().opens[self.nr];
        let FilePlace(from) = match goes {
            Writes::Nothing => {
                self.happens(Event::Wrote(FileLen(0)));
                return Ok(0);
            }
            Writes::AtTheHandle => place,
            Writes::At(place) => place,
            Writes::AtTheEnd => FilePlace(end),
        };
        let behind = from + what.bytes.len() as u64;
        self.file(|file| {
            file.is_so_long(FileLen(end.max(behind)));
            file.bytes[index(from)..index(behind)].copy_from_slice(what.bytes)
        });
        let came = if what.bytes.len() == what.asked {
            Came::Whole
        } else {
            Came::InPart
        };
        let goes_to = changes::written(waits, came, FilePlace(behind));
        // In the same turn.
        let goes_to = goes_to.inspect_err(|_| self.file(|file| file.is_so_long(FileLen(end))))?;
        if let Some(place) = goes_to {
            self.goes_to(place)
        }
        self.happens(Event::Wrote(FileLen(what.bytes.len() as u64)));
        if !what.bytes.is_empty() {
            self.says(OF_BYTES)
        }
        Ok(what.bytes.len())
    }
    /// `SetEndOfFile` and `FileEndOfFileInfo`.
    pub fn has_length(&self, len: u64) -> u32 {
        why(self.is_cut(FileLen(len)))
    }
    /// The same, as `NtSetInformationFile` says it.
    pub fn is_cut(&self, len: FileLen) -> Result<(), NtStatus> {
        self.may_set(20, 8)?;
        self.cut(changes::new_length(len)?, Event::HasALength)
    }
    /// `FlushFileBuffers`.
    pub fn flushes(&self) -> u32 {
        why(changes::may_flush(
            self.paper.0.borrow().opens[self.nr].rights,
        ))
    }
    /// Where the handle is, and `SetFilePointerEx`.
    pub fn place(&self) -> FilePlace {
        self.paper.0.borrow().opens[self.nr].place
    }
    pub fn goes_to(&self, place: FilePlace) {
        self.paper.0.borrow_mut().opens[self.nr].place = place
    }
    fn cut(&self, len: FileLen, event: Event) -> Result<(), NtStatus> {
        self.may_set(20, 8)?;
        {
            let sheet = self.paper.0.borrow();
            let file = sheet.file_of(sheet.opens[self.nr].name);
            changes::cuts(len, sheet.files[file.0].len(), sheet.mapped(file))?
        }
        self.file(|file| file.is_so_long(len));
        self.happens(event);
        self.says(OF_BYTES);
        Ok(())
    }
    /// `FileAllocationInfo`.
    pub fn has_room(&self, room: u64) -> u32 {
        let now = FileLen(self.len());
        why(match changes::has_room(FileLen(room), now) {
            Some(len) => self.cut(len, Event::HasALength),
            None => self.cut(now, Event::HasMoreRoom),
        })
    }
    pub fn times(&self) -> (Times, u32) {
        self.file(|file| (file.times, file.marks.as_u32()))
    }
    /// `FileBasicInfo`, and `SetFileTime` with no marks.
    pub fn is_told(&self, info: &BasicInfo) -> u32 {
        why(self.told(info))
    }
    pub fn told(&self, info: &BasicInfo) -> Result<(), NtStatus> {
        self.may_set(4, 40)?;
        let says = SetTimes::of(info)?;
        self.marks_are(By::AHandle, FileMarks::of(info.marks))?;
        let mut sheet = self.paper.0.borrow_mut();
        let now = sheet.now();
        let Open {
            name, mut keeps, ..
        } = sheet.opens[self.nr];
        let file = sheet.file_of(name);
        says.sets(&mut keeps, &mut sheet.file(file).times, now);
        sheet.opens[self.nr].keeps = keeps;
        drop(sheet);
        // `ChangeTime` has no kind of its own.
        let all = [
            (info.made, Kinds::MADE),
            (info.read, Kinds::READ),
            (info.written, Kinds::WRITTEN),
        ];
        for (_, kind) in all.into_iter().filter(|(time, _)| *time != FileTime(0)) {
            self.says(kind)
        }
        Ok(())
    }
    fn marks_are(&self, by: By, said: FileMarks) -> Result<(), NtStatus> {
        let what = {
            let mut sheet = self.paper.0.borrow_mut();
            sheet.saves(self.nr);
            sheet.what(sheet.file_of(sheet.opens[self.nr].name))
        };
        if let Some(new) = changes::marks(what, by, said)? {
            let old = self.file(|file| std::mem::replace(&mut file.marks, new));
            self.happens(Event::HasMarks { old, new });
            if old != new {
                self.says(Kinds::MARKS)
            }
        }
        Ok(())
    }
    /// The file is in some program's memory from now on.
    pub fn is_mapped(&self) -> Map {
        self.file(|file| file.maps += 1);
        Map {
            paper: self.paper.clone(),
            file: self.number(),
        }
    }
}

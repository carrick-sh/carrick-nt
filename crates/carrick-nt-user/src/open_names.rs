//! Who has which file open, by which name, and what becomes of the name at the end.
//!
//! **Two locks, always in this order:** the tree's, which owns files and names, and then the table's. Whoever has the table takes no other lock. Nobody waits: a yes or a no comes at once.
//!
//! **A look runs in the very hold in which the tree makes its change,** and takes the table once in that, and a second time if somebody [watches](news) a folder and there is something to tell. So whatever it says is still so when the tree goes on. It looks up a few records by their
//! numbers and walks along nothing, and it takes no memory: the room for new records is there before. Records that go are dropped after the hold. A hold
//! may take 1,400 steps with as many opens as there may be, and a test in `carrick-guest-nt` counts them on the kernel's own lists.
//!
//! | Hold of the table | In the tree's hold | What it does |
//! |---|---|---|
//! | [`Opening::looks`] | yes | asks whether the name goes, for something new whether its folder goes, and whether the claim fits. Then it puts in an open, its name and its file, or nothing at all |
//! | [`is_emptied`] | no | the file has been emptied, and the open claims only what its program has asked for |
//! | [`says`] | yes | keeps what the name is now, and what the open takes along |
//! | [`Closing::begins`] | no | an open that takes nothing along leaves, unless it's the last one of a name that goes. That is almost every close |
//! | [`Closing::looks`] | yes | asks anew, keeps what the name is then, and the open leaves. The tree hears yes only if the name has gone |
//! | [`Closing::ends`], if there was no look | no | the name went earlier, and the open leaves |
//!
//! **Each open has a number, and whoever has it can leave once.** What is decided in between is [`changes`](crate::changes)' and [`Openers`]'. Here is only who has what.
//!
//! **An open that empties the file counts as one that writes until that is done.** The tree cuts a file in a hold of its own, after the look. So nobody who shares no writing can come in between, and have
//! the file emptied under its hands. They hear that the file is in use, and nobody waits. This is our own choice: Windows hasn't been asked who hears what in that time.
//!
//! How many steps the table's hold and the tree's take together is measured once the kernel calls this.
//!
//! # What is open below a folder
//!
//! A folder gets no other name while anything below it is open, however deep. Nobody walks along its names to find that out. Each record says in which folder its name is ([`NameRecord`]'s `above`), and a
//! folder's record counts how many of those right inside have something open. So there is a record for each folder between an open and the top.
//!
//! **Whoever goes along a path makes them** ([`Stands`]), one folder in each look, and holds the last one. That one holds all above it. Such a walker isn't an open: it stands in nobody's way, and a folder
//! with walkers in it gets another name as if they weren't there. They go on in it wherever it is then.
//!
//! **A way up takes one short hold for each folder,** because nobody says how deep a folder can be. An open goes up to the top (`tells`) before its call comes back, and doesn't stop at a folder that
//! counts already: whoever has counted there may still be on the way. An end goes up as long as nobody needs the record in which it has counted one less (`settles`). Each step sees only what is there
//! then. So it doesn't matter who comes in between, and a way that was never finished is taken back by the same rule.
//!
//! In a tree that nobody can change no name can go. An open there has no name here, and only its claim counts.
use crate::{
    Claim, Openers,
    changes::{
        Another, Below, ByThisName, Deletes, Its, Leaves, Mapped, Name, New, Old, Others, Renamed,
        Renames, What, closes_alone,
    },
};
use carrick_nt_abi::{FileMarks, NtStatus};
use carrick_wire::{check, wrong};
use core::mem;
use news::{HandsOver, Leaving, News};

#[cfg(test)]
mod model;
pub mod news;
pub mod watch;

/// A file or a folder, whatever its names are.
///
/// Bare: the numbers of its tree and in that, as the core has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TheFile {
    /// Its tree.
    pub tree: u64,
    /// The file in that.
    pub nr: u64,
}
/// A name in a folder. Nobody gets the number of one that has gone.
///
/// Bare: as the core has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry(pub u64);
/// A file, and the name by which it's meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TheName {
    /// What has the name.
    pub file: TheFile,
    /// The name.
    pub entry: Entry,
}
impl TheName {
    /// By what it's known here.
    fn key(self) -> TheName {
        let entry = if wrong!(ANameIsKnownByItsFile) {
            Entry(0)
        } else {
            self.entry
        };
        TheName { entry, ..self }
    }
}
/// One open, however many handles it has. Nobody gets the same one again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpenNr(u64);
#[cfg(test)]
impl OpenNr {
    /// Bare: a number for a test that has no table.
    pub(crate) fn nth(nr: u64) -> OpenNr {
        OpenNr(nr)
    }
}

/// A name that somebody has open.
///
/// Bare: a log of news, as the table [has it](news::Tells).
#[derive(Debug)]
pub struct NameRecord<G> {
    is: Name,
    /// How many have it open, also those that only ask.
    opens: u32,
    /// How many [stand](Stands) in it, if it's a folder's.
    walkers: u32,
    /// The record of the folder that it's in. `None` right below the top, and once the name has gone.
    above: Option<TheName>,
    /// How many records have this one above them.
    inside: u32,
    /// How many of those have something open, themselves or further down, and have [told](Told) it.
    busy: u32,
    /// How many have gone from here, and [their news aren't up yet](news::Leaving).
    leaving: u32,
    told: Told,
    /// What has happened to the names in it, if somebody wants to hear of that.
    news: News<G>,
}
/// Whether the folder above has counted this name among those with something open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    No,
    Yes,
}
/// What is known of an open.
#[derive(Clone, Copy, Debug)]
pub struct OpenRecord {
    file: TheFile,
    name: Option<TheName>,
    /// As it's counted with the file right now.
    claim: Option<Claim>,
    /// The same, or what it will be once the file is emptied.
    then: Option<Claim>,
    leaves: Leaves,
}
/// Records in order, by their keys. The kernel has such a list, and its steps are few also if it's full.
pub trait Records<K, V> {
    /// Room for one more, which is taken before the hold.
    type Room;
    /// What is left of one that is taken out. It's dropped after the hold.
    type Left;
    /// The one with this key.
    fn find(&mut self, key: &K) -> Option<&mut V>;
    /// The first one that isn't before this key.
    fn starting_at(&self, key: &K) -> Option<(&K, &V)>;
    /// A new one.
    fn put(&mut self, room: Self::Room, key: K, its: V);
    /// It goes.
    fn take(&mut self, key: &K) -> Option<Self::Left>;
}
/// Which lists a table is made of.
pub trait Lists: Sized + news::Tells {
    /// Who does what with a file. Only for one with an open that counts.
    type Files: Records<TheFile, Openers>;
    /// Each name that somebody has open.
    type Names: Records<TheName, NameRecord<Self::Log>>;
    /// Each open.
    type Opens: Records<OpenNr, OpenRecord>;
    /// Who watches which folder.
    type Watches: Records<news::WatchKey, Self::Watch>;
}
type Room<R, K, V> = <R as Records<K, V>>::Room;
type Left<R, K, V> = <R as Records<K, V>>::Left;
type NameRecordOf<L> = NameRecord<<L as news::Tells>::Log>;
type NameLeft<L> = Left<<L as Lists>::Names, TheName, NameRecordOf<L>>;
/// Room for one more open, its name and its file. What isn't needed is given back after the hold.
pub struct Rooms<L: Lists> {
    file: Option<Room<L::Files, TheFile, Openers>>,
    name: Option<Room<L::Names, TheName, NameRecordOf<L>>>,
    open: Option<Room<L::Opens, OpenNr, OpenRecord>>,
}
impl<L: Lists> Rooms<L> {
    /// One of each.
    pub fn of(
        file: Room<L::Files, TheFile, Openers>,
        name: Room<L::Names, TheName, NameRecordOf<L>>,
        open: Room<L::Opens, OpenNr, OpenRecord>,
    ) -> Rooms<L> {
        Rooms {
            file: Some(file),
            name: Some(name),
            open: Some(open),
        }
    }
}
/// Room for the record of one folder on a path.
pub struct NameRoom<L: Lists>(Option<Room<L::Names, TheName, NameRecordOf<L>>>);
impl<L: Lists> NameRoom<L> {
    /// It's used at most once.
    pub fn of(room: Room<L::Names, TheName, NameRecordOf<L>>) -> NameRoom<L> {
        NameRoom(Some(room))
    }
}
/// What an open leaves behind, for after the hold.
struct Rest<L: Lists> {
    _open: Option<Left<L::Opens, OpenNr, OpenRecord>>,
    _name: Option<NameLeft<L>>,
    _file: Option<Left<L::Files, TheFile, Openers>>,
    /// The folder that has heard of it in the hold, and is looked at next.
    above: Option<TheName>,
}
/// The table of one container. Whoever touches it has its lock.
pub struct OpenNames<L: Lists> {
    files: L::Files,
    names: L::Names,
    opens: L::Opens,
    /// How many opens there are, and how many there may be.
    count: u32,
    most: u32,
    /// How many there have ever been.
    ever: u64,
    /// The news of the top, which has no record.
    top: News<L::Log>,
    watched: news::Watched,
    watches: L::Watches,
}
/// The table and its lock, as whoever asks can have it at that moment.
pub trait Table {
    /// What the table is made of.
    type Lists: Lists;
    /// One hold.
    fn with<R>(&mut self, does: impl FnOnce(&mut OpenNames<Self::Lists>) -> R) -> R;
}

/// What the tree shows to a look, when somebody opens or makes something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meets {
    /// That is there. In a tree that nobody can change it has no entry.
    There(TheFile, Option<Entry>),
    /// Whoever has it open opens it once more, by this open. What has become of its name doesn't matter then (`copy_rules.json`), and the new open is by the same one.
    Again(OpenNr),
    /// The name is free, and something new gets these numbers after a yes. **After a no the entry's number goes to the next thing that is made.**
    New {
        /// The folder that it comes into.
        folder: TheFile,
        /// What will be made, and its name.
        name: TheName,
    },
    /// The name is free, and the tree can't say which numbers something new would get. So nothing is made there.
    Unknown,
}
/// Where somebody stands who looks for a name: in which folder.
#[derive(Debug)]
pub enum Stands {
    /// That one has no name here: it's the top of a tree, or the tree can't be changed.
    AtTheTop,
    /// In the folder of this open.
    By(OpenNr),
    /// In one on the way.
    Walks(Walker),
}
/// One who goes along a path, and the folder where that is. Whoever has it has to [end](Stands::ends) it, or the record stays for good.
#[must_use = "its folder's record stays until it ends"]
#[derive(Debug)]
pub struct Walker(TheName);
impl Stands {
    /// The record of that folder. The open of a handle may have left in the middle of a call.
    fn folder<L: Lists>(&self, all: &mut OpenNames<L>) -> Result<Option<TheName>, NtStatus> {
        match self {
            Stands::AtTheTop => Ok(None),
            Stands::By(open) => {
                let its = all.opens.find(open);
                its.map(|its| its.name)
                    .ok_or(NtStatus::STATUS_INVALID_HANDLE)
            }
            Stands::Walks(Walker(name)) => Ok(Some(*name)),
        }
    }
    /// The folder's name, for whoever tells of something in it. `None` at the top.
    pub fn is_in(&self, table: &mut impl Table) -> Result<Option<TheName>, NtStatus> {
        table.with(|all| self.folder(all))
    }
    /// The look of somebody who goes on to what has this name in the folder. After a no everybody stands where they stood.
    pub fn goes_on<L: Lists>(
        &mut self,
        table: &mut impl Table<Lists = L>,
        room: &mut NameRoom<L>,
        to: TheName,
    ) -> Result<(), NtStatus> {
        table.with(|all| {
            let from = self.folder(all)?;
            all.is_known(&mut room.0, to, from);
            if let Some(its) = all.names.find(&to.key()) {
                its.walkers = its.walkers.saturating_add(1)
            }
            // The new one is inside of the old one, so that one is still needed.
            if let Stands::Walks(Walker(name)) = self {
                all.walker_leaves(*name)
            }
            *self = Stands::Walks(Walker(to));
            Ok(())
        })
    }
    /// It stands nowhere any more. Nobody holds a lock.
    pub fn ends(self, table: &mut impl Table) {
        if let Stands::Walks(Walker(name)) = self
            && !wrong!(AWalkStaysWhereItEnds)
        {
            table.with(|all| all.walker_leaves(name));
            settles(table, Some(name))
        }
    }
}
/// The tree hears no, and has changed nothing. Why is kept here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;
/// An open that is in the table. Whoever has it has to [close](Closing) it.
#[must_use = "it stays in the table until somebody closes it"]
#[derive(Debug, PartialEq, Eq)]
pub struct IsOpen(OpenNr);
impl IsOpen {
    /// For whoever asks about it, and doesn't close it.
    pub fn nr(&self) -> OpenNr {
        self.0
    }
}

/// What a look has seen, in our records' words.
#[derive(Clone, Copy, Debug)]
struct Comes {
    /// Only if it's made.
    folder: Option<TheFile>,
    file: TheFile,
    name: Option<TheName>,
    /// The record of the folder where the name is.
    above: Option<TheName>,
    by: By,
}
/// By what somebody opens something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// The name has to be there, or has to be free.
    ItsName,
    /// That is open, and so its name has a record, also if it has gone.
    AnOpen,
}
impl Meets {
    fn comes<L: Lists>(self, all: &mut OpenNames<L>, stands: &Stands) -> Result<Comes, NtStatus> {
        match self {
            Meets::There(file, entry) => Ok(Comes {
                folder: None,
                file,
                name: entry.map(|entry| TheName { file, entry }),
                above: stands.folder(all)?,
                by: By::ItsName,
            }),
            Meets::Again(open) => {
                let its = all.opens.find(&open);
                // Another thread has closed it in the middle of the call. Without its record, nobody knows what has become of the name.
                let its = its.ok_or(NtStatus::STATUS_INVALID_HANDLE)?;
                Ok(Comes {
                    folder: None,
                    file: its.file,
                    name: its.name,
                    // The name has its record.
                    above: None,
                    by: By::AnOpen,
                })
            }
            Meets::New { folder, name } => Ok(Comes {
                folder: Some(folder),
                file: name.file,
                name: Some(name),
                above: stands.folder(all)?,
                by: By::ItsName,
            }),
            Meets::Unknown => Err(NtStatus::STATUS_NOT_SUPPORTED),
        }
    }
}
/// What an open does with the file, and what it takes along at its end.
type Brings = (Option<Claim>, Leaves);

/// Whether an open empties what it finds. Something new is empty anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empties {
    /// The bytes stay.
    No,
    /// They go, in a hold after the look. Whoever does that says so with [`is_emptied`], or closes the open if it can't be done.
    Yes,
}
/// What goes into the table with an open.
#[derive(Clone, Copy, Debug)]
struct Puts {
    /// Until the file is emptied, if it has to be.
    now: Option<Claim>,
    then: Option<Claim>,
    leaves: Leaves,
}
impl Puts {
    fn of((claim, leaves): Brings, empties: Empties, comes: Comes) -> Puts {
        let now = match empties {
            Empties::Yes if comes.folder.is_none() && !wrong!(WhoeverEmptiesIsAReader) => {
                Some(Claim::until_it_is_emptied(claim))
            }
            Empties::Yes | Empties::No => claim,
        };
        Puts {
            now,
            then: claim,
            leaves,
        }
    }
}

/// Somebody opens something, or makes it. All memory for that is there already.
pub struct Opening<L: Lists> {
    its: Brings,
    empties: Empties,
    /// What is left of it goes with this, after the tree's hold.
    rooms: Rooms<L>,
    said: Option<Result<IsOpen, NtStatus>>,
    /// Only a mistake keeps what the look has seen, and enters it later.
    #[cfg(carrick_planted)]
    late: Option<Comes>,
}
impl<L: Lists> Opening<L> {
    /// Nobody asks for a claim that is `None`: that open only looks at the file's facts.
    pub fn new(
        claim: Option<Claim>,
        leaves: Leaves,
        empties: Empties,
        rooms: Rooms<L>,
    ) -> Opening<L> {
        Opening {
            its: (claim, leaves),
            empties,
            rooms,
            said: None,
            #[cfg(carrick_planted)]
            late: None,
        }
    }
    /// The look. The tree asks it once, in the hold in which it finds or makes the file. After a no nothing is kept but the reason.
    pub fn looks(
        &mut self,
        table: &mut impl Table<Lists = L>,
        meets: Meets,
        stands: &Stands,
    ) -> Result<(), Refused> {
        if self.said.is_some() {
            // The tree asks once at most, and there is room for one.
            return Err(Refused);
        }
        let (brings, empties, rooms) = (self.its, self.empties, &mut self.rooms);
        #[cfg(carrick_planted)]
        let late = &mut self.late;
        let said = table.with(|all| {
            let comes = meets.comes(all, stands)?;
            let its = Puts::of(brings, empties, comes);
            #[cfg(carrick_planted)]
            if if comes.folder.is_some() {
                wrong!(ANewFileIsEnteredLate)
            } else {
                wrong!(TheLookIsNotTheEntry)
            } {
                *late = Some(comes);
                return all.fits(its, comes).map(|()| IsOpen(OpenNr(0)));
            }
            // Everything is asked first. From the first record on nothing can fail.
            let fits = all.fits(its, comes);
            if wrong!(ANoLeavesARecord) {
                let open = all.enters(rooms, its, comes);
                return fits.map(|()| open);
            }
            fits.map(|()| all.enters(rooms, its, comes))
        });
        let answer = said.as_ref().map(drop).map_err(|_| Refused);
        self.said = Some(said);
        answer
    }
    /// After the tree's hold. `None` if the tree has said no by itself, and there was no look.
    /// The open is told once, and all folders above know of it then.
    pub fn done(&mut self, table: &mut impl Table<Lists = L>) -> Option<Result<IsOpen, NtStatus>> {
        #[cfg(carrick_planted)]
        if let (Some(comes), Some(Ok(_))) = (self.late, &self.said) {
            let (its, rooms) = (Puts::of(self.its, self.empties, comes), &mut self.rooms);
            return Some(Ok(table.with(|all| all.enters(rooms, its, comes))));
        }
        let said = self.said.take();
        if let Some(Ok(IsOpen(open))) = &said {
            let name = table.with(|all| all.opens.find(open).and_then(|its| its.name));
            tells(table, name)
        }
        said
    }
}
impl<G> NameRecord<G> {
    /// Nobody has it open yet.
    const NEW: NameRecord<G> = NameRecord {
        is: Name::There,
        opens: 0,
        walkers: 0,
        above: None,
        inside: 0,
        busy: 0,
        leaving: 0,
        told: Told::No,
        news: News::Nothing,
    };
    /// It's open, or something further down is.
    fn has_an_open(&self) -> bool {
        (self.opens, self.busy, self.leaving) != (0, 0, 0)
    }
    fn is_nobodys(&self) -> bool {
        (self.opens, self.walkers, self.inside, self.leaving) == (0, 0, 0, 0)
    }
}
impl<L: Lists> OpenNames<L> {
    /// Nobody has anything open. There can be so many opens at once.
    ///
    /// Bare: a count.
    pub fn none(
        files: L::Files,
        names: L::Names,
        opens: L::Opens,
        watches: L::Watches,
        most: u32,
    ) -> OpenNames<L> {
        OpenNames {
            files,
            names,
            opens,
            count: 0,
            most,
            ever: 0,
            top: News::Nothing,
            watched: news::Watched::default(),
            watches,
        }
    }
    /// Nobody has anything open.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    /// What the folder's name is. The tree says which folder it is, and not by which name. That is enough, because a folder can't have a second name, on Windows neither.
    fn folder_is(&self, folder: TheFile) -> Name {
        let first = TheName {
            file: folder,
            entry: Entry(0),
        };
        #[cfg(carrick_planted)]
        if wrong!(ALookWalksAlongTheNames) {
            return self.walks_to(folder);
        }
        let its = self.names.starting_at(&first);
        let its = its.filter(|(name, _)| name.file == folder);
        its.map_or(Name::There, |(_, its)| its.is)
    }
    /// The mistake: one name after the other, until it's there.
    #[cfg(carrick_planted)]
    fn walks_to(&self, folder: TheFile) -> Name {
        let mut from = TheName {
            file: TheFile { tree: 0, nr: 0 },
            entry: Entry(0),
        };
        while let Some((name, its)) = self.names.starting_at(&from) {
            if name.file == folder {
                return its.is;
            }
            let entry = Entry(name.entry.0.saturating_add(1));
            from = TheName { entry, ..*name }
        }
        Name::There
    }
    /// Whether this may be opened now. Nothing changes.
    fn fits(&mut self, its: Puts, comes: Comes) -> Result<(), NtStatus> {
        if self.count >= self.most && !wrong!(AFullTableTakesOneMore) {
            return Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        }
        if let Some(folder) = comes.folder
            && !wrong!(NobodyAsksTheFolder)
        {
            self.folder_is(folder).opens()?
        }
        let name = comes.name.and_then(|name| self.names.find(&name.key()));
        if let Some(name) =
            name.filter(|_| comes.by == By::ItsName || wrong!(AnOpenAgainAsksItsName))
        {
            name.is.opens()?
        }
        let Some(claim) = its.now else {
            return Ok(());
        };
        let its = self.files.find(&comes.file).map(|its| *its);
        its.unwrap_or_default().enters(claim)
    }
    /// All of it goes in. It fits.
    fn enters(&mut self, rooms: &mut Rooms<L>, puts: Puts, comes: Comes) -> IsOpen {
        if let Some(name) = comes.name {
            self.is_known(&mut rooms.name, name, comes.above);
            if let Some(its) = self.names.find(&name.key()) {
                its.opens = its.opens.saturating_add(1)
            }
        }
        if let Some(claim) = puts.now {
            if self.files.find(&comes.file).is_none()
                && let Some(room) = rooms.file.take()
            {
                self.files.put(room, comes.file, Openers::default())
            }
            let its = self.files.find(&comes.file);
            let entered = its.map_or(Ok(()), |its| its.enters(claim));
            // A mistake looks, and enters later. Then it may not fit any more.
            check(
                entered.is_ok() || cfg!(carrick_planted),
                "it fits, and can't be entered",
            )
        }
        self.ever = self.ever.saturating_add(1);
        self.count = self.count.saturating_add(1);
        let nr = OpenNr(self.ever);
        let its = OpenRecord {
            file: comes.file,
            name: comes.name,
            claim: puts.now,
            then: puts.then,
            leaves: puts.leaves,
        };
        if let Some(room) = rooms.open.take() {
            self.opens.put(room, nr, its)
        }
        IsOpen(nr)
    }
    /// The name has a record, in this folder's.
    fn is_known(
        &mut self,
        room: &mut Option<Room<L::Names, TheName, NameRecordOf<L>>>,
        name: TheName,
        above: Option<TheName>,
    ) {
        if self.names.find(&name.key()).is_some() {
            return;
        }
        if let Some(room) = room.take() {
            self.names.put(room, name.key(), NameRecord::NEW);
            self.lies_in(name, above)
        }
    }
    /// It's in this folder from now on, and was in none. It hasn't told that one anything.
    fn lies_in(&mut self, name: TheName, above: Option<TheName>) {
        if let Some(its) = self.names.find(&name.key()) {
            its.above = above
        }
        if let Some(above) = above.and_then(|above| self.names.find(&above.key())) {
            above.inside = above.inside.saturating_add(1)
        }
    }
    /// It's in no folder any more. Whoever asks for that [settles](settles) the one that it was in after the hold.
    fn lies_nowhere(&mut self, name: TheName) -> Option<TheName> {
        let its = self.names.find(&name.key())?;
        let told = mem::replace(&mut its.told, Told::No);
        let from = its.above.take()?;
        if let Some(above) = self.names.find(&from.key()) {
            above.loses(told, Inside::No)
        }
        Some(from)
    }
    /// The same, and that folder keeps its name until the news are up.
    fn leaves_its_folder(&mut self, name: TheName) -> Option<Leaving> {
        let from = self.lies_nowhere(name)?;
        if let Some(folder) = self.names.find(&from.key())
            && !wrong!(AFolderForgetsWhoLeaves)
        {
            folder.leaving = folder.leaving.saturating_add(1)
        }
        Some(Leaving(from))
    }
    /// One step up for an open that has come: the folder hears that there is something open in it. `None` at the top.
    fn tells(&mut self, name: TheName) -> Option<TheName> {
        let its = self.names.find(&name.key())?;
        let above = its.above?;
        if its.told == Told::Yes && wrong!(AWayUpEndsWhereSomebodyWas) {
            return None;
        }
        // Maybe it isn't open any more, or another way up has told it.
        if its.has_an_open() && its.told == Told::No {
            its.told = Told::Yes;
            if let Some(above) = self.names.find(&above.key()) {
                above.busy = above.busy.saturating_add(1)
            }
        }
        Some(above)
    }
    /// One step up for somebody who has gone. A record that nobody needs goes, and the folder above counts one less. `None` if it has nothing to hear.
    fn settles(&mut self, name: TheName) -> (Option<NameLeft<L>>, Option<TheName>) {
        let Some(its) = self.names.find(&name.key()) else {
            return (None, None);
        };
        let told = if its.has_an_open() {
            Told::No
        } else {
            mem::replace(&mut its.told, Told::No)
        };
        let inside = if its.is_nobodys() || wrong!(WhoGoesUpLooksAtNothing) {
            Inside::No
        } else {
            Inside::Yes
        };
        let above = its.above;
        let left = match inside {
            Inside::No => self.names.take(&name.key()),
            Inside::Yes => None,
        };
        if (told, inside) == (Told::No, Inside::Yes) {
            return (left, None);
        }
        if let Some(above) = above.and_then(|above| self.names.find(&above.key())) {
            above.loses(told, inside)
        }
        (left, above)
    }
    fn walker_leaves(&mut self, name: TheName) {
        if let Some(its) = self.names.find(&name.key()) {
            its.walkers = its.walkers.saturating_sub(1)
        }
    }
    /// What the name of an open is now, what the open takes along, and whether others have the name too. `None` if it has no name here.
    fn stands(&mut self, nr: OpenNr) -> Option<(TheName, Name, Leaves, Others)> {
        let its = *self.opens.find(&nr)?;
        let name = its.name?;
        let record = self.names.find(&name.key())?;
        let others = if record.opens > 1 {
            Others::HaveIt
        } else {
            Others::Nobody
        };
        Some((name, record.is, its.leaves, others))
    }
    /// The name is this from now on.
    fn becomes(&mut self, name: TheName, is: Name) {
        if let Some(its) = self.names.find(&name.key()) {
            its.is = is
        }
    }
    /// The open claims only what its program has asked for. Its file's record goes if nobody claims anything any more.
    fn is_emptied(&mut self, IsOpen(nr): &IsOpen) -> Option<Left<L::Files, TheFile, Openers>> {
        let its = self.opens.find(nr)?;
        let before = its.claim.filter(|claim| Some(*claim) != its.then)?;
        its.claim = its.then;
        let (which, then) = (its.file, its.then);
        let file = self.files.find(&which)?;
        file.claims_less(before, then);
        file.is_empty().then(|| self.files.take(&which)).flatten()
    }
    /// The open goes, and so does each record that nobody needs without it.
    fn leaves(&mut self, IsOpen(nr): IsOpen) -> Option<Rest<L>> {
        let its = *self.opens.find(&nr)?;
        let mut rest = Rest {
            _open: self.opens.take(&nr),
            _name: None,
            _file: None,
            above: None,
        };
        self.count = self.count.saturating_sub(1);
        if let Some(key) = its.name.map(TheName::key)
            && let Some(name) = self.names.find(&key)
        {
            name.opens = name.opens.saturating_sub(1);
            (rest._name, rest.above) = self.settles(key)
        }
        let claim = if wrong!(ALeaverTakesWhatItWouldHave) {
            its.then
        } else {
            its.claim
        };
        if let Some(claim) = claim
            && let Some(file) = self.files.find(&its.file)
        {
            file.leaves(claim);
            if file.is_empty() {
                rest._file = self.files.take(&its.file)
            }
        }
        Some(rest)
    }
}
/// Whether a record is still inside of the one above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inside {
    No,
    Yes,
}
impl<G> NameRecord<G> {
    /// One of those inside goes, or has nothing open any more, or both. It may have told that.
    fn loses(&mut self, told: Told, inside: Inside) {
        if told == Told::Yes {
            self.busy = self.busy.saturating_sub(1)
        }
        if inside == Inside::No {
            self.inside = self.inside.saturating_sub(1)
        }
    }
}
/// Up to the top, one hold for each folder. Something is open there, or has just been.
fn tells(table: &mut impl Table, mut from: Option<TheName>) {
    while let Some(name) = from {
        from = table.with(|all| all.tells(name));
        if wrong!(OnlyItsOwnFolderHears) {
            return;
        }
    }
}
/// As far up as anything changes, one hold for each folder. Somebody has gone from the first one. What is left of a record is dropped after each hold.
fn settles(table: &mut impl Table, mut from: Option<TheName>) {
    while let Some(name) = from {
        let (_left, above) = table.with(|all| all.settles(name));
        from = above
    }
}
/// What the tree shows of something that is open. Its name is known here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// What it is, and whether there are names in it.
    pub what: What,
    /// Its marks.
    pub marks: FileMarks,
    /// Whether it's in some program's memory.
    pub mapped: Mapped,
}
impl Now {
    fn with(self, name: Name) -> Its {
        Its {
            what: self.what,
            marks: self.marks,
            mapped: self.mapped,
            name,
        }
    }
}
/// An open that [empties](Empties) its file has done that, and nobody holds a lock. If the file can't be emptied, the open is [closed](Closing) instead.
pub fn is_emptied(table: &mut impl Table, open: &IsOpen) {
    if !wrong!(WhoeverHasEmptiedStaysAWriter) {
        // What is left is dropped here, after the hold.
        drop(table.with(|all| all.is_emptied(open)))
    }
}
/// Whether anybody may open what has this name. A name that goes says so before anything else that is wrong: whoever wants a new one hears that, and not that there is one.
pub fn may_open(table: &mut impl Table, meets: Meets, stands: &Stands) -> Result<(), NtStatus> {
    table.with(|all| {
        let Some(key) = meets.comes(all, stands)?.name.map(TheName::key) else {
            return Ok(());
        };
        let its = all.names.find(&key).map(|its| its.is);
        its.unwrap_or(Name::There).opens()
    })
}
/// Whether the name of this open goes: then its file has one name less already. Once the name has gone the tree counts that itself.
pub fn goes(table: &mut impl Table, open: OpenNr) -> bool {
    table.with(|all| {
        let its = all.stands(open);
        its.is_some_and(|(_, is, ..)| is == Name::Going)
    })
}
/// The look for a program that says "it goes" or "it stays". The tree changes nothing, whatever the answer is.
pub fn says(table: &mut impl Table, open: OpenNr, now: Now, what: Deletes) -> Result<(), NtStatus> {
    table.with(|all| {
        // Without a name here nobody can remove it at all.
        let (name, is, leaves, _) = all.stands(open).ok_or(NtStatus::STATUS_CANNOT_DELETE)?;
        let (is, leaves) = now.with(is).after(what, leaves)?;
        all.becomes(name, is);
        if let Some(its) = all.opens.find(&open) {
            its.leaves = leaves
        }
        Ok(())
    })
}
/// What has the new name that an open shall get, as the tree shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum There {
    /// Nothing.
    Nothing,
    /// The very file that gets the name, by this name or by another one of it.
    Itself,
    /// Somebody else, with the name's own number.
    Another(TheName, Now),
}
/// Into which folder a name goes.
#[derive(Debug)]
pub enum To<'a> {
    /// The one where it is.
    Beside,
    /// The one where somebody stands.
    Where(&'a Stands),
}
/// A name has moved. Nobody holds a lock.
#[must_use = "the folders don't know it until this ends"]
#[derive(Debug)]
pub struct Moved {
    name: TheName,
    /// Where it was, if that is another folder.
    from: Option<Leaving>,
}
impl Moved {
    /// The folder that has lost the name, if it's in another one now.
    pub fn from(&self) -> Option<TheName> {
        self.from.as_ref().map(Leaving::folder)
    }
    /// The folders above the new name know it. From here on [its news](news::goes_up) may go up.
    pub fn is_told(&self, table: &mut impl Table) {
        tells(table, Some(self.name))
    }
    /// All folders above know it. Before that the call doesn't come back.
    pub fn ends(self, table: &mut impl Table) {
        tells(table, Some(self.name));
        if let Some(from) = self.from {
            from.ends(table)
        }
    }
}
/// What a move does with the records.
struct Goes {
    name: TheName,
    /// The folder where it is, and the one where it will be.
    from: Option<TheName>,
    to: Option<TheName>,
    /// Who loses the new name to it.
    loses: Option<TheName>,
}
impl<L: Lists> OpenNames<L> {
    /// Whether the name may move so. Nothing changes.
    #[inline(never)]
    fn may_move(
        &mut self,
        (open, now): (OpenNr, Now),
        (to, there): (To<'_>, There),
        asked: Renames,
    ) -> Result<Goes, NtStatus> {
        let refused = NtStatus::STATUS_ACCESS_DENIED;
        let (its, name, ..) = self.stands(open).ok_or(refused)?;
        let record = self.names.find(&its.key()).ok_or(refused)?;
        let from = record.above;
        let walkers_count = record.inside != 0 && wrong!(AWalkerCountsAsAnOpen);
        let below = if (record.busy, record.leaving) == (0, 0) && !walkers_count {
            Below::AllIsClosed
        } else {
            Below::SomethingIsOpen
        };
        let old = Old {
            what: now.what,
            name,
            below,
        };
        let (new, loses) = self.has_it(there)?;
        let renamed = asked.finds(old, new)?;
        Ok(Goes {
            name: its,
            from,
            to: match to {
                To::Beside => from,
                To::Where(stands) => stands.folder(self)?,
            },
            loses: loses.filter(|_| renamed == Renamed::Replaces),
        })
    }
    /// Who has the new name, in the words of the rules.
    #[inline(never)]
    fn has_it(&mut self, there: There) -> Result<(New, Option<TheName>), NtStatus> {
        let (its, now) = match there {
            There::Nothing => return Ok((New::Nothing, None)),
            There::Itself => return Ok((New::Itself, None)),
            There::Another(its, now) => (its, now),
        };
        // The one that goes isn't another one's any more, and nobody can have it before it's gone. Nobody has asked Windows.
        let record = self.names.find(&its.key()).map(|its| its.is);
        record.unwrap_or(Name::There).opens()?;
        let by_this_name = if record.is_some() {
            ByThisName::Somebody
        } else {
            ByThisName::Nobody
        };
        let openers = self.files.find(&its.file).map(|its| *its);
        let another = Another {
            what: now.what,
            marks: now.marks,
            by_this_name,
            openers: openers.unwrap_or_default(),
        };
        Ok((New::Another(another), Some(its)))
    }
    fn moves(&mut self, its: Goes) -> Moved {
        if let Some(loses) = its.loses
            && !wrong!(AReplacedNameIsStillThere)
        {
            self.becomes(loses, Name::Gone);
            // Its folder is the one that the other name comes into, so that one is still needed.
            let _: Option<TheName> = self.lies_nowhere(loses);
        }
        let from = if its.from == its.to || wrong!(AMoveStaysInItsOldFolder) {
            None
        } else {
            let from = self.leaves_its_folder(its.name);
            self.lies_in(its.name, its.to);
            from
        };
        Moved {
            name: its.name,
            from,
        }
    }
}
/// The look for a program that gives the name of an open other letters, or another folder. After a yes the tree does it, and whoever has lost the name to it has none any more.
pub fn renames(
    table: &mut impl Table,
    what: (OpenNr, Now),
    (folder, to, there): (TheFile, To<'_>, There),
    asked: Renames,
) -> Result<Moved, NtStatus> {
    table.with(|all| {
        let goes = all.may_move(what, (to, there), asked)?;
        if !wrong!(AFolderThatGoesTakesANewName) {
            all.folder_is(folder).opens()?
        }
        Ok(all.moves(goes))
    })
}
/// The last handle of an open has gone, and nobody holds a lock. **Once [`ends`](Self::ends) has come back, the open has left, and if it took the name along, the tree doesn't have it any more.**
///
/// Between the two whoever has this asks the tree to take away [this very name](Self::name), wherever it is by now, and never one that only looks the same. The tree asks the [look](Self::looks) in
/// its hold, or hasn't got the name and doesn't ask at all. Nothing here needs memory or waits for anybody, so a program's end does this too.
#[must_use = "the open stays in the table until this ends"]
pub struct Closing<L: Lists> {
    open: OpenNr,
    name: TheName,
    /// What the first hold has seen. Only a mistake decides by that.
    #[cfg(carrick_planted)]
    had: (Name, Others),
    has_looked: bool,
    rest: Option<Rest<L>>,
    /// The folder that has lost the name.
    above: Option<Leaving>,
}
impl<L: Lists> Closing<L> {
    /// The first hold, in the table alone. `None` if the open has left with that: almost always.
    pub fn begins(table: &mut impl Table<Lists = L>, open: IsOpen) -> Option<Closing<L>> {
        let IsOpen(nr) = open;
        let first = table.with(|all| match all.stands(nr) {
            Some((name, is, leaves, others)) if !closes_alone(is, leaves, others) => {
                Err((name, is, others))
            }
            _ => Ok(all.leaves(IsOpen(nr))),
        });
        match first {
            Ok(rest) => {
                // What is left is dropped here, after the hold.
                settles(table, rest.and_then(|rest| rest.above));
                None
            }
            Err((name, _is, _others)) => Some(Closing {
                open: nr,
                name,
                #[cfg(carrick_planted)]
                had: (_is, _others),
                has_looked: false,
                rest: None,
                above: None,
            }),
        }
    }
    /// What may go.
    pub fn name(&self) -> TheName {
        self.name
    }
    /// The folder that has lost the name after a yes. `None` at the top.
    pub fn folder(&self) -> Option<TheName> {
        self.above.as_ref().map(Leaving::folder)
    }
    /// The look, in the tree's hold. The name goes only after a yes. A folder's own news go up first. Without `news` only the word that some are lost does.
    pub fn looks(
        &mut self,
        table: &mut impl Table<Lists = L>,
        now: Now,
        news: Option<&mut HandsOver<L>>,
    ) -> Result<(), Refused> {
        self.has_looked = true;
        let (looked, _old) = table.with(|all| {
            let mut old = None;
            // Somebody may have said something, opened it or closed it meanwhile. So all is asked anew.
            let (_, is, leaves, others) = match all.stands(self.open) {
                Some(stands) => stands,
                None => return (Err(Refused), old),
            };
            #[cfg(carrick_planted)]
            let (is, others) = if wrong!(TheFirstLookDecides) {
                self.had
            } else {
                (is, others)
            };
            let after = crate::changes::closes(now.with(is), leaves, others);
            // Nothing can come into a folder that goes. If there is something all the same, the tree would say no, and so the folder stays as it is.
            let goes = after == Name::Gone && now.what != What::FullFolder;
            if goes || after != Name::Gone {
                all.becomes(self.name, after)
            }
            if goes {
                old = all.hands_over(self.name, news);
                self.above = all.leaves_its_folder(self.name)
            }
            if goes || !wrong!(OnlyWhoTakesTheNameLeaves) {
                self.rest = all.leaves(IsOpen(self.open))
            }
            (goes.then_some(()).ok_or(Refused), old)
        });
        looked
    }
    /// After the tree's hold, whatever it has said.
    pub fn ends(mut self, table: &mut impl Table<Lists = L>) {
        if !self.has_looked && !wrong!(OnlyWhoTakesTheNameLeaves) {
            // The tree doesn't have the name any more.
            self.rest = table.with(|all| all.leaves(IsOpen(self.open)))
        }
        let above = self.rest.and_then(|rest| rest.above);
        settles(table, above);
        if let Some(above) = self.above {
            above.ends(table)
        }
    }
}
/// Gives an open its handle. Without one the open is closed at once, in the same call: nobody else could do it.
pub fn gives_a_handle<H, E>(
    open: IsOpen,
    gives: impl FnOnce(&IsOpen) -> Result<H, E>,
    closes: impl FnOnce(IsOpen),
) -> Result<(H, IsOpen), E> {
    match gives(&open) {
        Ok(handle) => Ok((handle, open)),
        Err(why) => {
            if !wrong!(AnOpenWithoutAHandleStays) {
                closes(open)
            }
            Err(why)
        }
    }
}
/// A program ends. All that it has open is closed first, and then its end is told: whoever has waited for that can open each file at once.
pub fn ends(opens: impl Iterator<Item = IsOpen>, closes: impl FnMut(IsOpen), tells: impl FnOnce()) {
    let mut tells = Some(tells);
    if wrong!(TheEndIsToldFirst)
        && let Some(tells) = tells.take()
    {
        tells()
    }
    opens.for_each(closes);
    if let Some(tells) = tells {
        tells()
    }
}

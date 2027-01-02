//! Programs open, make, delete and close the same few names at once, in many orders, by loom. The table is the real one. The tree around it is a small one of our own with one lock, and it keeps the
//! core's rules: a look runs in the hold that makes the change, comes last, and hears the numbers that something new will get. After a no the file's number is lost, and the name's goes to the next one.
//!
//! Each row has few threads and few steps, and loom takes a thread off its CPU three times at most where it need not be. So this isn't every order that there is. All rows together take less than a second.
extern crate std;
use super::watch::model::{AWatch, Hears};
use super::*;
use crate::changes::{Deletes, Whole};
use carrick_nt_abi::{DeleteFlags, FileRights, FileShares, RenameFlags};
use loom::{
    model::Builder,
    sync::{Condvar, Mutex},
    thread,
};
use news::{HandsOver, Heard, IN_A_LOG, Reader, Tale, Written};
use std::{
    boxed::Box,
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    string::String,
    sync::{Arc, OnceLock},
    vec::Vec,
};

/// Records as the standard library has them. The kernel's own list is measured with the table in `carrick-guest-nt`.
#[derive(Debug)]
pub(super) struct Plain<K, V>(pub(super) BTreeMap<K, V>);
impl<K: Ord + Copy, V> Records<K, V> for Plain<K, V> {
    type Room = ();
    type Left = V;
    fn find(&mut self, key: &K) -> Option<&mut V> {
        self.0.get_mut(key)
    }
    fn starting_at(&self, key: &K) -> Option<(&K, &V)> {
        self.0.range(key..).next()
    }
    fn put(&mut self, (): (), key: K, its: V) {
        assert!(self.0.insert(key, its).is_none(), "a record is there twice")
    }
    fn take(&mut self, key: &K) -> Option<V> {
        self.0.remove(key)
    }
}
pub(super) struct Std;
impl Lists for Std {
    type Files = Plain<TheFile, Openers>;
    type Names = Plain<TheName, NameRecord<Box<news::Log<Story>>>>;
    type Opens = Plain<OpenNr, OpenRecord>;
    type Watches = Plain<news::WatchKey, AWatch>;
}

impl news::Tells for Std {
    type Watch = AWatch;
    type Tale = Story;
    type Log = Box<news::Log<Story>>;
}
/// What somebody hears who watches all from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Story {
    /// The folder, from the one in whose log this is.
    pub(super) way: String,
    pub(super) says: Says,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Says {
    New(char),
    Gone(char),
    Is { was: char, is: char },
}
/// How far somebody can follow the news.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Follows {
    All,
    /// Then some are missing, and the news say so.
    AsFarAsItIsWhole,
}
impl Tale for Story {
    type Link = char;
    fn inside(mut self, folder: char) -> Story {
        self.way.insert(0, folder);
        self
    }
}

/// A name in the tree, and where it is. The path of a folder is its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct There {
    folder: u64,
    called: char,
    name: TheName,
}
#[derive(Debug)]
struct Tree {
    all: Vec<There>,
    next_file: u64,
    next_entry: u64,
    /// What was said last of `a`, in the tree's hold. An end with the mark says it too.
    last_word: DeleteFlags,
    /// How often a file has been emptied.
    cuts: u32,
    /// All names as they were when somebody began to watch.
    watched: Option<(BTreeSet<String>, Reader)>,
}
const ROOT: u64 = 0;
/// The folder that is always there, and the one that [`deep`] puts into it, with a file `n`.
const D: u64 = 2;
const E: u64 = 12;
/// A folder in that, with the files `p` and `q`.
const F: u64 = 15;
fn file(nr: u64) -> TheFile {
    TheFile { tree: 1, nr }
}
impl Tree {
    fn folder(&self, nr: u64) -> Option<TheName> {
        let its = self.all.iter().find(|it| it.name.file.nr == nr)?;
        Some(its.name)
    }
    fn way_to(&self, its: &There) -> String {
        let above = self.all.iter().find(|it| it.name.file.nr == its.folder);
        let mut way = above.map_or_else(String::new, |above| self.way_to(above));
        way.push(its.called);
        way
    }
    fn ways(&self) -> BTreeSet<String> {
        self.all.iter().map(|its| self.way_to(its)).collect()
    }
    fn named(&self, folder: u64, called: char) -> Option<There> {
        let mut all = self.all.iter();
        all.find(|its| its.folder == folder && its.called == called)
            .copied()
    }
    /// `D`, `E`, `F` and `Z` are folders, and everything else is a file.
    fn now(&self, its: TheFile) -> Now {
        let is_folder = self
            .all
            .iter()
            .any(|it| it.name.file == its && "DEFZ".contains(it.called));
        let what = if !is_folder {
            What::File
        } else if self.all.iter().any(|it| it.folder == its.nr) {
            What::FullFolder
        } else {
            What::EmptyFolder
        };
        Now {
            what,
            marks: FileMarks::of(0x80),
            mapped: Mapped::No,
        }
    }
}
/// The machine: both locks, and who has ended.
struct World {
    tree: Mutex<Tree>,
    table: Mutex<OpenNames<Std>>,
    ended: Mutex<bool>,
    ends: Condvar,
    /// How many have something that one of them shares with nobody.
    inside: Mutex<u32>,
    /// The folder for whose log nobody gets memory, if there is one. A row says so before its threads begin.
    has_no_room: OnceLock<u64>,
}
/// The table, with the tree's hold or without.
struct Ours<'a>(&'a World);
impl Table for Ours<'_> {
    type Lists = Std;
    fn with<R>(&mut self, does: impl FnOnce(&mut OpenNames<Std>) -> R) -> R {
        does(&mut self.0.table.lock().expect("nobody fails"))
    }
}
/// Only whoever makes something new hears this.
#[derive(Debug, PartialEq, Eq)]
enum Made {
    New(IsOpen),
    WasThere(IsOpen),
}
fn claim(shares: FileShares) -> Option<Claim> {
    Claim::of(FileRights::READ.with(FileRights::DELETE), shares)
}
const ALL: FileShares = FileShares::READING
    .with(FileShares::WRITING)
    .with(FileShares::DELETING);
const NOBODY: FileShares = FileShares::NOTHING;
const MISSING: NtStatus = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
const PENDING: NtStatus = NtStatus::STATUS_DELETE_PENDING;
const LATER: DeleteFlags = DeleteFlags::GOES;
const AT_ONCE: DeleteFlags = DeleteFlags::GOES.with(DeleteFlags::AT_ONCE);
const STAYS: DeleteFlags = DeleteFlags::NOTHING;
impl World {
    /// The root has a file `a` and an empty folder `D`.
    fn new() -> World {
        World {
            tree: Mutex::new(Tree {
                all: [('a', 1, 1), ('D', 2, 2)]
                    .map(|(called, nr, entry)| There {
                        folder: ROOT,
                        called,
                        name: TheName {
                            file: file(nr),
                            entry: Entry(entry),
                        },
                    })
                    .to_vec(),
                next_file: 3,
                next_entry: 3,
                last_word: STAYS,
                cuts: 0,
                watched: None,
            }),
            table: Mutex::new(OpenNames::none(
                Plain(BTreeMap::new()),
                Plain(BTreeMap::new()),
                Plain(BTreeMap::new()),
                Plain(BTreeMap::new()),
                8,
            )),
            ended: Mutex::new(false),
            ends: Condvar::new(),
            inside: Mutex::new(0),
            has_no_room: OnceLock::new(),
        }
    }
    fn has_no_room_in(&self, folder: u64) {
        self.has_no_room.set(folder).expect("it's said once")
    }
    fn room_in(&self, folder: u64) -> Option<Box<news::Log<Story>>> {
        (self.has_no_room.get() != Some(&folder)).then(Box::default)
    }
    /// The bytes stay.
    fn asks(&self, whose: (u64, char), makes: bool, its: Brings) -> Result<Made, NtStatus> {
        self.opens_and(whose, makes, its, Empties::No)
    }
    /// From the top to this folder, one look for each name on the way.
    fn walks_to(&self, folder: u64) -> Result<Stands, NtStatus> {
        let path: &[char] = match folder {
            ROOT => &[],
            D => &['D'],
            E => &['D', 'E'],
            F => &['D', 'E', 'F'],
            other => unreachable!("nobody knows the way to {other}"),
        };
        let (mut stands, mut here) = (Stands::AtTheTop, ROOT);
        for called in path {
            let next = {
                let tree = self.tree.lock().expect("nobody fails");
                let next = tree.named(here, *called);
                if let Some(its) = next {
                    let mut room = NameRoom::of(());
                    let went = stands.goes_on(&mut Ours(self), &mut room, its.name);
                    went.expect("a walker has its folder")
                }
                next
            };
            let Some(next) = next else {
                stands.ends(&mut Ours(self));
                return Err(MISSING);
            };
            here = next.name.file.nr
        }
        Ok(stands)
    }
    /// The whole way, and then what has the last name or gets it.
    fn opens_and(
        &self,
        (folder, called): (u64, char),
        makes: bool,
        its: Brings,
        empties: Empties,
    ) -> Result<Made, NtStatus> {
        let stands = self.walks_to(folder)?;
        let made = self.opens_in(&stands, (folder, called), makes, (its, empties));
        stands.ends(&mut Ours(self));
        made
    }
    /// `make` of the tree, and its `ask` by a name: that one makes nothing.
    fn opens_in(
        &self,
        stands: &Stands,
        (folder, called): (u64, char),
        makes: bool,
        ((claim, leaves), empties): (Brings, Empties),
    ) -> Result<Made, NtStatus> {
        let mut opening = Opening::new(claim, leaves, empties, Rooms::of((), (), ()));
        let (mut is_new, mut written) = (false, None);
        {
            let mut tree = self.tree.lock().expect("nobody fails");
            let is_there = folder == ROOT || tree.all.iter().any(|it| it.name.file.nr == folder);
            if !is_there {
                return Err(MISSING);
            }
            match tree.named(folder, called) {
                Some(its) => {
                    let meets = Meets::There(its.name.file, Some(its.name.entry));
                    let _: Result<(), Refused> = opening.looks(&mut Ours(self), meets, stands);
                }
                None if makes => {
                    let name = TheName {
                        file: file(tree.next_file),
                        entry: Entry(tree.next_entry),
                    };
                    tree.next_file += 1;
                    let folder_is = file(folder);
                    let meets = Meets::New {
                        folder: folder_is,
                        name,
                    };
                    if opening.looks(&mut Ours(self), meets, stands).is_ok() {
                        is_new = true;
                        tree.next_entry += 1;
                        tree.all.push(There {
                            folder,
                            called,
                            name,
                        });
                        written =
                            self.writes([Some((tree.folder(folder), Says::New(called))), None])[0]
                    }
                }
                None => return Err(MISSING),
            }
        }
        let open = opening.done(&mut Ours(self)).expect("there was a look")?;
        self.go_up(written);
        Ok(if is_new {
            Made::New(open)
        } else {
            Made::WasThere(open)
        })
    }
    /// The tree's hold is there.
    fn writes(&self, halves: [Option<(Option<TheName>, Says)>; 2]) -> [Option<Written>; 2] {
        let way = String::new;
        let halves =
            halves.map(|half| half.map(|(folder, says)| (folder, Story { way: way(), says })));
        let rooms = halves.each_ref().map(|half| {
            let (folder, _) = half.as_ref()?;
            self.room_in(folder.map_or(ROOT, |its| its.file.nr))
        });
        news::writes(&mut Ours(self), rooms, halves)
    }
    fn go_up(&self, written: Option<Written>) {
        self.go_up_as_far(written, usize::MAX)
    }
    /// Its program is ended after so many folders. Then nobody gives it a name any more.
    fn go_up_as_far(&self, written: Option<Written>, mut names: usize) {
        let Some(written) = written else { return };
        let above = Cell::new(ROOT);
        // Whoever climbs looks at the whole way once, before the first step. All of its folders keep their names until the news are up.
        let way: Vec<There> = self.tree.lock().expect("nobody fails").all.clone();
        let called = |_: &mut Ours<'_>, of: TheName| {
            let its = way.iter().find(|it| it.name == of);
            above.set(its.map_or(ROOT, |it| it.folder));
            names = names.checked_sub(1)?;
            its.map(|it| it.called)
        };
        let room = |_: &mut Ours<'_>| self.room_in(above.get());
        news::goes_up(
            &mut Ours(self),
            written,
            called,
            room,
            |table, watch, its| watch.hears(table, its),
        )
    }
    /// From here on somebody hears of everything.
    fn is_watched(&self) {
        let mut tree = self.tree.lock().expect("nobody fails");
        let reader = Reader::begins(&mut Ours(self), None, Whole::Yes, Box::default());
        let before = tree.watched.take();
        tree.watched = Some((tree.ways(), reader.expect("there is room")));
        if let Some((_, before)) = before {
            before.ends(&mut Ours(self))
        }
    }
    /// Somebody watches this folder by a handle, and hears of whatever is new from here on.
    fn watches(&self, folder: u64, whole: Whole) -> Result<AWatch, NtStatus> {
        let of = self.tree.lock().expect("nobody fails").folder(folder);
        let reader = Reader::begins(&mut Ours(self), of, whole, Box::default())?;
        let key = reader.key();
        let watch = AWatch::new(reader, whole);
        let written = news::is_found(&mut Ours(self), key, (), watch.clone());
        if !wrong!(WhoeverComesDoesntLook) {
            watch.hears(&mut Ours(self), written.expect("the folder is there"))
        }
        Ok(watch)
    }
    /// Is something lost? Nobody watches any more then.
    fn hears(&self) -> Vec<Heard<Story>> {
        let watched = self.tree.lock().expect("nobody fails").watched.take();
        let (_, mut reader) = watched.expect("somebody watches");
        let all = std::iter::from_fn(|| reader.reads(&mut Ours(self))).collect();
        reader.ends(&mut Ours(self));
        all
    }
    /// Each of the news is true after those before it, and all together they lead to what is there now.
    fn all_is_told(&self) {
        let heard = self.follows();
        assert_eq!(heard, Follows::All, "news are lost, and there was room")
    }
    /// The same, or somebody says that some are missing.
    fn all_is_told_or_lost(&self) {
        let (Follows::All | Follows::AsFarAsItIsWhole) = self.follows();
    }
    fn follows(&self) -> Follows {
        let mut tree = self.tree.lock().expect("nobody fails");
        let (mut all, mut reader) = tree.watched.take().expect("somebody watches");
        while let Some(heard) = reader.reads(&mut Ours(self)) {
            let Heard::This(Story { way, says }) = heard else {
                reader.ends(&mut Ours(self));
                return Follows::AsFarAsItIsWhole;
            };
            let at = |called: char| {
                let mut at = way.clone();
                at.push(called);
                at
            };
            assert!(
                way.is_empty() || all.contains(&way),
                "{says:?} in {way:?}, and there is no such folder"
            );
            match says {
                Says::New(called) => {
                    assert!(all.insert(at(called)), "{says:?} in {way:?} is there twice")
                }
                Says::Gone(called) => {
                    let its = at(called);
                    assert!(all.remove(&its), "{says:?} in {way:?} wasn't there");
                    let is_empty = !all.iter().any(|it| it.starts_with(&its));
                    assert!(is_empty, "{its:?} has gone, and something is in it")
                }
                Says::Is { was, is } => {
                    let (was, is) = (at(was), at(is));
                    assert!(all.contains(&was), "{says:?} in {way:?} wasn't there");
                    let new = |it: String| match it.strip_prefix(was.as_str()) {
                        Some(rest) => [is.as_str(), rest].concat(),
                        None => it,
                    };
                    all = all.into_iter().map(new).collect()
                }
            }
        }
        reader.ends(&mut Ours(self));
        assert_eq!(all, tree.ways(), "the news are another story");
        Follows::All
    }
    fn opens(&self, called: char, its: Brings) -> Result<IsOpen, NtStatus> {
        match self.asks((ROOT, called), false, its)? {
            Made::WasThere(open) => Ok(open),
            Made::New(_) => unreachable!("it only opens"),
        }
    }
    /// Once more what this open has, as by its handle. The tree isn't asked.
    fn opens_again(&self, open: OpenNr) -> Result<IsOpen, NtStatus> {
        let rooms = Rooms::of((), (), ());
        let mut opening = Opening::new(claim(ALL), Leaves::AsItIs, Empties::No, rooms);
        let looked = opening.looks(&mut Ours(self), Meets::Again(open), &Stands::AtTheTop);
        let open = opening.done(&mut Ours(self)).expect("there was a look");
        assert_eq!(looked.is_ok(), open.is_ok(), "two answers");
        open
    }
    /// For the beginning, when everybody lets everybody.
    fn has_open(&self, called: char, leaves: Leaves) -> IsOpen {
        self.opens(called, (claim(ALL), leaves)).expect("it's free")
    }
    fn says(&self, open: &IsOpen, what: DeleteFlags) -> Result<(), NtStatus> {
        let mut tree = self.tree.lock().expect("nobody fails");
        // The tree knows it by what the program has in its hand.
        let its = self.open(open).file;
        let word = Deletes::of(what).expect("a right word");
        says(&mut Ours(self), open.nr(), tree.now(its), word)?;
        tree.last_word = what;
        Ok(())
    }
    fn open(&self, IsOpen(nr): &IsOpen) -> OpenRecord {
        self.table.lock().expect("nobody fails").opens.0[nr]
    }
    fn closes(&self, open: IsOpen) {
        let has_the_mark = self.open(&open).leaves == Leaves::SaysThatItGoes;
        let Some(mut closing) = Closing::begins(&mut Ours(self), open) else {
            return;
        };
        let written = self.removes(&mut closing, has_the_mark);
        self.go_up(written);
        closing.ends(&mut Ours(self))
    }
    fn removes(&self, closing: &mut Closing<Std>, has_the_mark: bool) -> Option<Written> {
        let name = closing.name();
        let mut tree = self.tree.lock().expect("nobody fails");
        let whose = tree.all.iter().find(|it| it.name == name).copied();
        // In the tree only the entry counts, whatever is called so by now.
        let whose = if wrong!(TheTreeRemovesWhatIsCalledSo) {
            tree.named(ROOT, 'a')
        } else {
            whose
        };
        let its = whose?;
        let now = tree.now(its.name.file);
        if has_the_mark {
            tree.last_word = LATER
        }
        let mut hands_over = None;
        // Whoever has no memory for the folder's own log has none for this either.
        if now.what == What::EmptyFolder && self.room_in(its.name.file.nr).is_some() {
            hands_over = Some(HandsOver::of(
                self.room_in(its.folder),
                [Some(its.called); IN_A_LOG],
            ))
        }
        if closing
            .looks(&mut Ours(self), now, hands_over.as_mut())
            .is_err()
        {
            return None;
        }
        assert_ne!(now.what, What::FullFolder, "the tree says no after a yes");
        tree.all.retain(|it| it.name != its.name);
        let [written, _] = self.writes([Some((closing.folder(), Says::Gone(its.called))), None]);
        written
    }
    /// `rename` of the tree, by the whole way to the new name.
    fn renames(
        &self,
        open: &IsOpen,
        (folder, called): (u64, char),
        flags: RenameFlags,
    ) -> Result<(), NtStatus> {
        let stands = self.walks_to(folder)?;
        let moved = self.moves(open, (folder, called), To::Where(&stands), flags);
        stands.ends(&mut Ours(self));
        moved.map(|moved| self.has_moved(moved))
    }
    fn has_moved(&self, (moved, written): (Moved, [Option<Written>; 2])) {
        moved.is_told(&mut Ours(self));
        for written in written {
            self.go_up(written)
        }
        moved.ends(&mut Ours(self))
    }
    /// The same, for a new name beside the old one.
    fn is_called(&self, open: &IsOpen, called: char) -> Result<(), NtStatus> {
        let flags = RenameFlags::NOTHING;
        let moved = self.moves(open, (ROOT, called), To::Beside, flags);
        moved.map(|moved| self.has_moved(moved))
    }
    fn moves(
        &self,
        open: &IsOpen,
        (folder, called): (u64, char),
        way: To<'_>,
        flags: RenameFlags,
    ) -> Result<(Moved, [Option<Written>; 2]), NtStatus> {
        let mut tree = self.tree.lock().expect("nobody fails");
        let old = self.open(open).name.expect("this tree can be changed");
        let is_there = folder == ROOT || tree.all.iter().any(|it| it.name.file.nr == folder);
        if !is_there {
            return Err(MISSING);
        }
        let was = tree.all.iter().find(|it| it.name == old).copied();
        let was = was.ok_or(NtStatus::STATUS_ACCESS_DENIED)?;
        let there = tree.named(folder, called);
        let seen = match there {
            None => super::There::Nothing,
            Some(its) if its.name.file == old.file => super::There::Itself,
            Some(its) => super::There::Another(its.name, tree.now(its.name.file)),
        };
        let asked = Renames {
            flags,
            root: None,
            units: 1,
        };
        let now = tree.now(old.file);
        let to = (file(folder), way, seen);
        let moved = renames(&mut Ours(self), (open.nr(), now), to, asked)?;
        let goes = there.map(|its| its.name).filter(|its| *its != old);
        tree.all.retain(|it| Some(it.name) != goes);
        for its in tree.all.iter_mut().filter(|it| it.name == old) {
            (its.folder, its.called) = (folder, called)
        }
        let to = tree.folder(folder);
        let written = if folder == was.folder {
            let says = Says::Is {
                was: was.called,
                is: called,
            };
            self.writes([Some((to, says)), None])
        } else {
            let gone = (moved.from(), Says::Gone(was.called));
            self.writes([Some(gone), Some((to, Says::New(called)))])
        };
        Ok((moved, written))
    }
    fn is_there(&self, folder: u64, called: char) -> Option<TheName> {
        let tree = self.tree.lock().expect("nobody fails");
        tree.named(folder, called).map(|its| its.name)
    }
    /// At any moment: each name is counted as often as it's open, it has gone here exactly if it has gone in the tree, and nobody has a record for nothing.
    fn agrees(&self) {
        let tree = self.tree.lock().expect("nobody fails");
        let table = self.table.lock().expect("nobody fails");
        for (name, its) in &table.names.0 {
            let is_there = tree.all.iter().any(|it| it.name.key() == *name);
            assert_eq!(
                is_there,
                its.is != Name::Gone,
                "the table and the tree don't agree about a name"
            );
            let opens = table.opens.0.values();
            let opens = opens.filter(|it| it.name.map(TheName::key) == Some(*name));
            assert_eq!(opens.count(), its.opens as usize, "a name has other opens");
            let it_is = tree.all.iter().find(|it| it.name.key() == *name);
            let folder = it_is.map_or(ROOT, |it| it.folder);
            let above = its.above.map_or(ROOT, |above| above.file.nr);
            assert_eq!(above, folder, "a name is in another folder");
            let has_one = its
                .above
                .is_none_or(|it| table.names.0.contains_key(&it.key()));
            assert!(has_one, "the folder of a name has no record");
            let inside = table.names.0.values();
            let inside = inside.filter(|it| it.above.map(TheName::key) == Some(*name));
            let told = inside.clone().filter(|it| it.told == Told::Yes).count();
            let counted = (its.inside as usize, its.busy as usize);
            assert_eq!(
                counted,
                (inside.count(), told),
                "a folder counts its names wrongly"
            )
        }
        for its in table.opens.0.values() {
            let name = its.name.expect("this tree can be changed").key();
            assert!(table.names.0.contains_key(&name), "an open has no name");
            let counts = table.files.0.contains_key(&its.file);
            assert!(counts || its.claim.is_none(), "an open has no file")
        }
        for (file, its) in &table.files.0 {
            assert!(!its.is_empty(), "a file is open for nobody");
            let opens = table.opens.0.values().filter(|it| it.file == *file);
            let mut counted = Openers::default();
            for claim in opens.filter_map(|it| it.claim) {
                counted.enters(claim).expect("they have entered before")
            }
            assert_eq!(*its, counted, "a file has other opens")
        }
        assert_eq!(table.opens.0.len(), table.count as usize, "a wrong count")
    }
    /// All programs have closed all they had.
    fn is_empty(&self) {
        self.agrees();
        let table = self.table.lock().expect("nobody fails");
        assert!(table.is_empty(), "somebody has left, and is in the table");
        assert!(table.names.0.is_empty() && table.files.0.is_empty())
    }
    /// It has something, and is the only one, as one of the two wants it.
    fn is_alone_with(&self, open: IsOpen) {
        let alone = {
            let mut inside = self.inside.lock().expect("nobody fails");
            *inside += 1;
            *inside == 1
        };
        assert!(alone, "two have it, and one of them shares it with nobody");
        *self.inside.lock().expect("nobody fails") -= 1;
        self.closes(open)
    }
    fn end_is_told(&self) {
        *self.ended.lock().expect("nobody fails") = true;
        self.ends.notify_all()
    }
    fn waits_for_the_end(&self) {
        let mut ended = self.ended.lock().expect("nobody fails");
        while !*ended {
            ended = self.ends.wait(ended).expect("nobody fails")
        }
    }
}
/// Two programs, and what each of them has open at the beginning. At the end nobody has anything.
fn models<A: Send + 'static, B: 'static>(
    begins: fn(&World) -> (A, B),
    other: fn(&World, A),
    first: fn(&World, B),
    then: fn(&World),
) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(3);
    builder.check(move || {
        let world = Arc::new(World::new());
        let (theirs, ours) = begins(&world);
        let there = {
            let world = world.clone();
            thread::spawn(move || {
                other(&world, theirs);
                world.agrees()
            })
        };
        first(&world, ours);
        world.agrees();
        there.join().expect("it ends");
        then(&world);
        world.is_empty()
    })
}

/// `D` has a file `k` and a folder `E`, and that has the files `n` and `m` and a folder `F`.
fn deep(world: &World) {
    let all = [
        (D, 'E', E),
        (D, 'k', 18),
        (E, 'n', 13),
        (E, 'm', 14),
        (E, 'F', F),
        (F, 'p', 16),
        (F, 'q', 17),
    ];
    let all = all.map(|(folder, called, nr)| There {
        folder,
        called,
        name: TheName {
            file: file(nr),
            entry: Entry(nr),
        },
    });
    world.tree.lock().expect("nobody fails").all.extend(all)
}
fn in_e(world: &World, called: char) -> Result<IsOpen, NtStatus> {
    opens_in(world, E, called)
}
fn opens_in(world: &World, folder: u64, called: char) -> Result<IsOpen, NtStatus> {
    match world.asks((folder, called), false, (claim(ALL), Leaves::AsItIs))? {
        Made::WasThere(open) => Ok(open),
        Made::New(_) => unreachable!("it only opens"),
    }
}
/// `D` gets another name and its old one back, and nothing below it is open any more.
fn moves_at_last(world: &World) {
    let called = if world.is_there(ROOT, 'D').is_some() {
        'D'
    } else {
        'Z'
    };
    let open = world.has_open(called, Leaves::AsItIs);
    let moved = world.is_called(&open, 'Y');
    assert_eq!(moved, Ok(()), "a folder is held, and nothing in it is open");
    world.closes(open)
}
/// Somebody goes deep into a folder and opens a file there, and the folder gets another name. Whoever has the file before that begins holds the folder until it closes.
#[test]
fn a_way_down_meets_a_folder_that_moves() {
    models(
        |world| {
            deep(world);
            ((), world.has_open('D', Leaves::AsItIs))
        },
        |world, ()| match in_e(world, 'n') {
            Ok(open) => {
                *world.inside.lock().expect("nobody fails") += 1;
                world.agrees();
                *world.inside.lock().expect("nobody fails") += 1;
                world.closes(open)
            }
            Err(why) => assert_eq!(why, MISSING),
        },
        |world, folder| {
            let has = || *world.inside.lock().expect("nobody fails");
            let before = has();
            let moved = world.is_called(&folder, 'Z');
            if (before, has()) == (1, 1) {
                let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
                assert_eq!(moved, refused, "a file in it is open")
            }
            world.closes(folder)
        },
        moves_at_last,
    )
}
/// Somebody goes deep into a folder and finds nothing there. That holds the folder at no moment.
#[test]
fn a_way_to_nothing_holds_no_folder() {
    models(
        |world| {
            deep(world);
            ((), world.has_open('D', Leaves::AsItIs))
        },
        |world, ()| assert_eq!(in_e(world, 'x').map(drop), Err(MISSING)),
        |world, folder| {
            let moved = world.is_called(&folder, 'Z');
            assert_eq!(moved, Ok(()), "somebody only goes through it");
            world.closes(folder)
        },
        moves_at_last,
    )
}
/// The last file below a folder closes, and the folder gets another name. Either can be first.
#[test]
fn the_last_close_deep_down_lets_a_folder_move() {
    models(
        |world| {
            deep(world);
            let file = in_e(world, 'n').expect("it's there");
            (file, world.has_open('D', Leaves::AsItIs))
        },
        World::closes,
        |world, folder| {
            let moved = world.is_called(&folder, 'Z');
            let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
            assert!(moved == Ok(()) || moved == refused, "{moved:?}");
            world.closes(folder)
        },
        moves_at_last,
    )
}
/// Two files in one folder close, and each goes up as far as nobody needs the records.
#[test]
fn two_ways_up_take_each_record_once() {
    fn begins(world: &World) -> (IsOpen, IsOpen) {
        deep(world);
        let [one, other] = ['n', 'm'].map(|its| in_e(world, its).expect("it's there"));
        (one, other)
    }
    models(begins, World::closes, World::closes, moves_at_last);
}
/// Two open files in one folder. Whoever has opened one holds the folder three above, also if it was the other one who counted there first and is still on the way.
#[test]
fn whoever_has_opened_holds_the_folder() {
    models(
        |world| {
            deep(world);
            ((), world.has_open('D', Leaves::AsItIs))
        },
        |world, ()| {
            let open = opens_in(world, F, 'q');
            if let Ok(open) = open {
                world.closes(open)
            }
        },
        |world, folder| {
            let open = opens_in(world, F, 'p').expect("nobody else moves it");
            let moved = world.is_called(&folder, 'Z');
            let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
            assert_eq!(moved, refused, "its own file is open");
            world.closes(open);
            world.closes(folder)
        },
        moves_at_last,
    )
}
/// An open file leaves a folder, or comes into one, and the folder gets another name.
#[test]
fn an_open_file_takes_its_count_along() {
    models(
        |world| {
            deep(world);
            let file = in_e(world, 'n').expect("it's there");
            (file, world.has_open('D', Leaves::AsItIs))
        },
        |world, file| {
            let moved = world.renames(&file, (ROOT, 'n'), RenameFlags::NOTHING);
            assert_eq!(moved, Ok(()));
            moves_at_last_but_one(world);
            world.closes(file)
        },
        |world, folder| {
            let _: Result<(), NtStatus> = world.is_called(&folder, 'Z');
            world.closes(folder)
        },
        moves_at_last,
    );
    models(
        |world| {
            deep(world);
            (
                world.has_open('a', Leaves::AsItIs),
                world.has_open('D', Leaves::AsItIs),
            )
        },
        |world, file| {
            let moved = world.renames(&file, (E, 'a'), RenameFlags::NOTHING);
            if moved.is_ok() {
                *world.inside.lock().expect("nobody fails") += 1;
                world.agrees();
                *world.inside.lock().expect("nobody fails") += 1;
            }
            world.closes(file)
        },
        |world, folder| {
            let has = || *world.inside.lock().expect("nobody fails");
            let before = has();
            let moved = world.is_called(&folder, 'Z');
            if (before, has()) == (1, 1) {
                let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
                assert_eq!(moved, refused, "a file in it is open")
            }
            world.closes(folder)
        },
        moves_at_last,
    )
}
/// Nobody else has anything open in `D`, but maybe the folder itself.
fn moves_at_last_but_one(world: &World) {
    let called = ['D', 'Z'].into_iter().find_map(|called| {
        let its = (claim(ALL), Leaves::AsItIs);
        world.opens(called, its).ok()
    });
    if let Some(open) = called {
        let moved = world.is_called(&open, 'X');
        assert_eq!(moved, Ok(()), "a folder is held, and nothing in it is open");
        assert_eq!(world.is_called(&open, 'D'), Ok(()));
        world.closes(open)
    }
}
/// A file is opened below a folder's handle, and another thread closes that handle. It's open in that folder, or the handle has gone.
#[test]
fn an_open_below_a_handle_meets_its_close() {
    models(
        |world| {
            deep(world);
            let folder = world.has_open('D', Leaves::AsItIs);
            let nr = folder.nr();
            (folder, nr)
        },
        World::closes,
        |world, nr| {
            let stands = Stands::By(nr);
            let its = ((claim(ALL), Leaves::AsItIs), Empties::No);
            match world.opens_in(&stands, (D, 'E'), false, its) {
                Ok(Made::WasThere(open)) => {
                    world.agrees();
                    let folder = world.has_open('D', Leaves::AsItIs);
                    let moved = world.is_called(&folder, 'Z');
                    let refused = Err(NtStatus::STATUS_ACCESS_DENIED);
                    assert_eq!(moved, refused, "a folder in it is open");
                    world.closes(folder);
                    world.closes(open)
                }
                Ok(Made::New(_)) => unreachable!("it only opens"),
                Err(why) => assert_eq!(why, NtStatus::STATUS_INVALID_HANDLE),
            }
        },
        moves_at_last,
    )
}
/// Somebody opens a name, and the last one who has it closes, which takes the name along. It was said before, or the open had the mark.
#[test]
fn an_open_meets_the_last_close() {
    fn opens(world: &World, goes_already: bool) {
        match world.opens('a', (claim(ALL), Leaves::AsItIs)) {
            Ok(open) => {
                assert!(!goes_already, "it has opened a name that goes");
                let is_there = world.is_there(ROOT, 'a').is_some();
                assert!(is_there, "the name has gone under somebody's hands");
                world.closes(open)
            }
            Err(why) => assert!(why == MISSING || why == PENDING, "{why:?}"),
        }
    }
    let nobody_has_it =
        |world: &World| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name");
    models(
        |world| {
            let open = world.has_open('a', Leaves::AsItIs);
            world.says(&open, LATER).expect("it goes");
            (open, true)
        },
        World::closes,
        opens,
        nobody_has_it,
    );
    models(
        |world| (world.has_open('a', Leaves::SaysThatItGoes), false),
        World::closes,
        opens,
        nobody_has_it,
    )
}
/// A name goes, and whoever has it open opens it once more. The name stays until that one is closed too, and nobody else holds it back.
#[test]
fn an_open_again_holds_a_name_that_goes() {
    models(
        |world| {
            let both = [(); 2].map(|()| world.has_open('a', Leaves::AsItIs));
            world.says(&both[0], LATER).expect("it goes");
            let [other, open] = both;
            (other, open)
        },
        World::closes,
        |world, open| {
            let again = world.opens_again(open.nr());
            let again = again.expect("whoever has it open opens it again");
            world.closes(open);
            let is_there = world.is_there(ROOT, 'a').is_some();
            assert!(is_there, "the name has gone under somebody's hands");
            world.closes(again)
        },
        |world| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name"),
    )
}
/// One thread opens something once more by its handle, and another one closes that. It's open again, or it hears that the handle has gone.
#[test]
fn an_open_again_meets_the_close_of_its_handle() {
    models(
        |world| {
            let open = world.has_open('a', Leaves::SaysThatItGoes);
            let nr = open.nr();
            (open, nr)
        },
        World::closes,
        |world, nr| match world.opens_again(nr) {
            Ok(open) => world.closes(open),
            Err(why) => assert_eq!(why, NtStatus::STATUS_INVALID_HANDLE),
        },
        |world| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name"),
    )
}
/// Two close a name that goes, and one of them takes it at once.
#[test]
fn two_last_closes_remove_a_name_once() {
    models(
        |world| {
            let both = [(); 2].map(|()| world.has_open('a', Leaves::AsItIs));
            for open in &both {
                world.says(open, AT_ONCE).expect("it goes")
            }
            let [one, other] = both;
            (one, other)
        },
        World::closes,
        World::closes,
        |world| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name"),
    )
}
/// One says that the name goes, and another one that it stays. The last word before the last close counts, also of the same handle: first "at once", then only "it goes".
#[test]
fn the_last_word_counts() {
    models(
        |world| {
            (
                world.has_open('a', Leaves::AsItIs),
                world.has_open('a', Leaves::AsItIs),
            )
        },
        |world, open| {
            let said = world.says(&open, STAYS);
            assert_eq!(said, Ok(()), "the name goes, and somebody has it open");
            world.closes(open)
        },
        |world, open| {
            world.says(&open, AT_ONCE).expect("it goes");
            world.says(&open, LATER).expect("and not at once");
            world.closes(open)
        },
        the_last_word_has_counted,
    )
}
fn the_last_word_has_counted(world: &World) {
    let last = world.tree.lock().expect("nobody fails").last_word;
    let is_there = world.is_there(ROOT, 'a').is_some();
    assert_eq!(is_there, last == STAYS, "the last word doesn't count")
}
/// Two make the same name, and one of them shares it with nobody.
#[test]
fn two_who_share_nothing_make_one_name() {
    fn makes(world: &World, shares: FileShares) {
        match world.asks((ROOT, 'n'), true, (claim(shares), Leaves::AsItIs)) {
            Ok(Made::New(open) | Made::WasThere(open)) => world.is_alone_with(open),
            Err(why) => assert_eq!(why, NtStatus::STATUS_SHARING_VIOLATION),
        }
    }
    models(
        |_| (NOBODY, ALL),
        makes,
        makes,
        |world| assert!(world.is_there(ROOT, 'n').is_some(), "nobody has made it"),
    )
}
/// A folder goes, and somebody hears no who makes something in it. Then the folder stays after all, and the next one gets the number of the name that wasn't made.
#[test]
fn a_no_leaves_nothing_under_the_next_number() {
    const FOLDER: u64 = 2;
    fn makes(world: &World, called: char) -> Result<(), NtStatus> {
        let its = (claim(NOBODY), Leaves::AsItIs);
        match world.asks((FOLDER, called), true, its)? {
            Made::New(open) => world.closes(open),
            Made::WasThere(_) => unreachable!("nobody else makes it"),
        }
        Ok(())
    }
    models(
        |world| {
            let open = world.has_open('D', Leaves::AsItIs);
            world.says(&open, LATER).expect("it's empty");
            (open, ())
        },
        |world, open| {
            world.says(&open, STAYS).expect("somebody has it open");
            assert_eq!(makes(world, 'm'), Ok(()), "the folder stays");
            world.closes(open)
        },
        |world, ()| {
            let made = makes(world, 'n');
            assert!(made == Ok(()) || made == Err(PENDING), "{made:?}")
        },
        |world| assert!(world.is_there(FOLDER, 'm').is_some()),
    )
}
/// Somebody makes a file in a folder, and the last one who has the folder closes it, which takes it along: it was said before, or the open had the mark.
#[test]
fn a_new_file_meets_the_folders_last_close() {
    const FOLDER: u64 = 2;
    fn makes(world: &World, goes_already: bool) {
        let its = (claim(ALL), Leaves::AsItIs);
        match world.asks((FOLDER, 'n'), true, its) {
            Ok(Made::New(open)) => {
                assert!(!goes_already, "something new is in a folder that goes");
                world.closes(open)
            }
            Ok(Made::WasThere(_)) => unreachable!("nobody else makes it"),
            Err(why) => assert!(why == MISSING || why == PENDING, "{why:?}"),
        }
    }
    let has_a_folder = |world: &World| {
        let is_made = world.is_there(FOLDER, 'n').is_some();
        let is_there = world.is_there(ROOT, 'D').is_some();
        assert_eq!(
            is_there, is_made,
            "a file without a folder, or a folder that should go"
        )
    };
    models(
        |world| {
            let open = world.has_open('D', Leaves::AsItIs);
            world.says(&open, LATER).expect("it's empty");
            (open, true)
        },
        World::closes,
        makes,
        has_a_folder,
    );
    models(
        |world| (world.has_open('D', Leaves::SaysThatItGoes), false),
        World::closes,
        makes,
        has_a_folder,
    )
}
/// A file gets a name in a folder, and the last one who has the folder closes it, which takes it along.
#[test]
fn a_file_moves_into_the_folder_that_goes() {
    const FOLDER: u64 = 2;
    fn moves(world: &World, (open, goes_already): (IsOpen, bool)) {
        match world.renames(&open, (FOLDER, 'n'), RenameFlags::NOTHING) {
            Ok(()) => assert!(!goes_already, "a file is in a folder that goes"),
            Err(why) => assert!(why == MISSING || why == PENDING, "{why:?}"),
        }
        world.closes(open)
    }
    let is_somewhere = |world: &World| {
        let has_moved = world.is_there(FOLDER, 'n').is_some();
        assert_eq!(world.is_there(ROOT, 'D').is_some(), has_moved);
        assert_eq!(world.is_there(ROOT, 'a').is_some(), !has_moved)
    };
    models(
        |world| {
            let folder = world.has_open('D', Leaves::AsItIs);
            world.says(&folder, LATER).expect("it's empty");
            (folder, (world.has_open('a', Leaves::AsItIs), true))
        },
        World::closes,
        moves,
        is_somewhere,
    );
    models(
        |world| {
            let folder = world.has_open('D', Leaves::SaysThatItGoes);
            (folder, (world.has_open('a', Leaves::AsItIs), false))
        },
        World::closes,
        moves,
        is_somewhere,
    )
}
/// A file takes the name of another one, and somebody opens that one by it. Whoever has it open keeps it, also if it has no name any more, and nobody gets it afterwards.
#[test]
fn a_replaced_file_meets_an_open() {
    fn replaces(world: &World, flags: RenameFlags) {
        let open = world.has_open('a', Leaves::AsItIs);
        let its = world.open(&open).file;
        match world.renames(&open, (ROOT, 'b'), flags) {
            Ok(()) => assert_eq!(world.is_there(ROOT, 'b').map(|it| it.file), Some(its)),
            Err(why) => {
                assert_eq!(why, NtStatus::STATUS_ACCESS_DENIED);
                assert!(!flags.has(RenameFlags::AT_ONCE), "the other one shares it")
            }
        }
        world.closes(open)
    }
    fn opens(world: &World, (): ()) {
        let open = world.has_open('b', Leaves::AsItIs);
        world.agrees();
        world.closes(open)
    }
    fn begins(world: &World) {
        let made = world.asks((ROOT, 'b'), true, (claim(ALL), Leaves::AsItIs));
        let Ok(Made::New(open)) = made else {
            unreachable!("nobody has it")
        };
        world.closes(open)
    }
    let b_is_there = |world: &World| assert!(world.is_there(ROOT, 'b').is_some());
    models(
        |world| {
            begins(world);
            ((), RenameFlags::REPLACES)
        },
        opens,
        replaces,
        b_is_there,
    );
    models(
        |world| {
            begins(world);
            ((), RenameFlags::REPLACES.with(RenameFlags::AT_ONCE))
        },
        opens,
        replaces,
        b_is_there,
    )
}
/// A program ends, and another one closes the same name. Each of them takes it at once.
#[test]
fn a_programs_end_meets_a_close() {
    models(
        |world| {
            let all = [(); 3].map(|()| world.has_open('a', Leaves::AsItIs));
            for open in &all {
                world.says(open, AT_ONCE).expect("it goes")
            }
            let [one, two, other] = all;
            ([one, two], other)
        },
        |world, its| ends(its.into_iter(), |open| world.closes(open), || {}),
        World::closes,
        |world| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name"),
    )
}
/// Whoever has waited for a program's end opens its file at once.
#[test]
fn a_file_is_free_once_the_end_is_told() {
    models(
        |world| {
            let alone = world.opens('a', (claim(NOBODY), Leaves::AsItIs));
            (alone.expect("it's free"), ())
        },
        |world, its| {
            let its = [its].into_iter();
            ends(its, |open| world.closes(open), || world.end_is_told())
        },
        |world, ()| {
            world.waits_for_the_end();
            let open = world.opens('a', (claim(NOBODY), Leaves::AsItIs));
            world.closes(open.expect("the program has ended, and its file isn't free"))
        },
        |_| (),
    )
}
/// Somebody opens a name and gets no handle, and another one who has the name takes it along. Either can be the last one.
#[test]
fn an_open_without_a_handle_is_closed() {
    models(
        |world| (world.has_open('a', Leaves::SaysThatItGoes), ()),
        World::closes,
        |world, ()| match world.opens('a', (claim(ALL), Leaves::AsItIs)) {
            Ok(open) => {
                let full = gives_a_handle(
                    open,
                    |_| Err::<(), _>(NtStatus::STATUS_INSUFFICIENT_RESOURCES),
                    |open| world.closes(open),
                );
                assert_eq!(full, Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES))
            }
            Err(why) => assert!(why == MISSING || why == PENDING, "{why:?}"),
        },
        |world| assert_eq!(world.is_there(ROOT, 'a'), None, "nobody takes the name"),
    )
}
/// An open with the mark ends, and another one says that the name stays. Before that end it changes nothing, and after it the name stays.
#[test]
fn a_mark_counts_at_its_end() {
    models(
        |world| {
            let marked = world.has_open('a', Leaves::SaysThatItGoes);
            (marked, world.has_open('a', Leaves::AsItIs))
        },
        World::closes,
        |world, open| {
            world.says(&open, STAYS).expect("somebody has it open");
            world.closes(open)
        },
        the_last_word_has_counted,
    )
}
/// An open has said "at once" and ends, and another one says that the name stays. Before that end the name stays, and after it it's too late.
#[test]
fn at_once_is_taken_back_in_time() {
    models(
        |world| {
            let ends = world.has_open('a', Leaves::AsItIs);
            let other = world.has_open('a', Leaves::AsItIs);
            world.says(&ends, AT_ONCE).expect("it goes");
            (ends, other)
        },
        World::closes,
        |world, open| {
            let said = world.says(&open, STAYS);
            let is_there = world.is_there(ROOT, 'a').is_some();
            match said {
                Ok(()) => assert!(is_there || said.is_err(), "it stays, and has gone"),
                Err(why) => assert_eq!(why, NtStatus::STATUS_FILE_DELETED),
            }
            world.closes(open);
            let still = world.is_there(ROOT, 'a').is_some();
            assert_eq!(still, said.is_ok(), "it stays, and has gone")
        },
        |_| (),
    )
}
/// A file has two names, and one of them goes. Who shares the file with whom is asked for both together, and the other name stays.
#[test]
fn one_of_two_names_goes() {
    models(
        |world| {
            let second = There {
                folder: ROOT,
                called: 'b',
                name: TheName {
                    file: file(1),
                    entry: Entry(9),
                },
            };
            world.tree.lock().expect("nobody fails").all.push(second);
            let open = world.has_open('a', Leaves::AsItIs);
            world.says(&open, LATER).expect("it goes");
            *world.inside.lock().expect("nobody fails") += 1;
            (open, ())
        },
        |world, open| {
            *world.inside.lock().expect("nobody fails") -= 1;
            world.closes(open)
        },
        |world, ()| match world.opens('b', (claim(NOBODY), Leaves::AsItIs)) {
            Ok(open) => world.is_alone_with(open),
            Err(why) => {
                let refused = NtStatus::STATUS_SHARING_VIOLATION;
                assert_eq!(why, refused, "the other name goes too")
            }
        },
        |world| {
            let there = ['a', 'b'].map(|its| world.is_there(ROOT, its).is_some());
            assert_eq!(there, [false, true], "the wrong name has gone")
        },
    )
}
/// A name is removed and somebody makes it anew, while an old open of it ends. Both old ones take the name along at once, and the new one stays.
#[test]
fn an_old_open_leaves_the_new_name() {
    models(
        |world| {
            let both = [(); 2].map(|()| world.has_open('a', Leaves::AsItIs));
            for open in &both {
                world.says(open, AT_ONCE).expect("it goes")
            }
            let [one, other] = both;
            (one, other)
        },
        World::closes,
        |world, open| {
            world.closes(open);
            let made = world.asks((ROOT, 'a'), true, (claim(NOBODY), Leaves::AsItIs));
            let Ok(Made::New(new)) = made else {
                panic!("the old name is still there: {made:?}")
            };
            world.closes(new)
        },
        |world| {
            let its = world.is_there(ROOT, 'a').map(|its| its.file);
            assert_eq!(its, Some(file(3)), "the new name has gone")
        },
    )
}
/// What an open that empties `a` finds.
#[derive(Clone, Copy)]
enum Cut {
    Done,
    /// The file is in some program's memory.
    Refused,
}
/// An open empties the file, and another one shares it with nobody who writes. Whoever has come with that never sees the file emptied. The one that empties may only read, or only ask, and the file
/// may refuse to be emptied.
#[test]
fn nobodys_file_is_emptied_under_its_hands() {
    const NO_WRITER: FileShares = FileShares::READING.with(FileShares::DELETING);
    fn empties(world: &World, (claim, cut): (Option<Claim>, Cut)) {
        let open = match world.opens_and((ROOT, 'a'), false, (claim, Leaves::AsItIs), Empties::Yes)
        {
            Ok(Made::WasThere(open)) => open,
            Ok(Made::New(_)) => unreachable!("it only opens"),
            Err(why) => return assert_eq!(why, NtStatus::STATUS_SHARING_VIOLATION),
        };
        world.agrees();
        if matches!(cut, Cut::Done) {
            world.tree.lock().expect("nobody fails").cuts += 1;
            is_emptied(&mut Ours(world), &open);
            world.agrees();
            let other = world.opens('a', (self::claim(NO_WRITER), Leaves::AsItIs));
            world.closes(
                other.expect("it has emptied the file, and still counts as one that writes"),
            )
        }
        world.closes(open)
    }
    fn has_it(world: &World, (): ()) {
        let cuts = || world.tree.lock().expect("nobody fails").cuts;
        match world.opens('a', (claim(NO_WRITER), Leaves::AsItIs)) {
            Ok(open) => {
                let before = cuts();
                world.agrees();
                assert_eq!(cuts(), before, "the file was emptied under its hands");
                world.closes(open)
            }
            Err(why) => assert_eq!(why, NtStatus::STATUS_SHARING_VIOLATION),
        }
    }
    models(|_| ((claim(ALL), Cut::Done), ()), empties, has_it, |_| ());
    models(|_| ((None, Cut::Done), ()), empties, has_it, |_| ());
    models(
        |_| ((claim(ALL), Cut::Refused), ()),
        empties,
        has_it,
        |_| (),
    );
    models(|_| ((None, Cut::Refused), ()), empties, has_it, |_| ())
}
/// Until the file is emptied an open claims exactly what both rules ask for: its own claim, and that everybody lets the file be emptied.
#[test]
fn whoever_empties_claims_what_both_rules_ask() {
    let claims = || {
        let bits = |n: u8, all: [FileRights; 3]| {
            let has = (0..3).filter(move |bit| n & (1 << bit) != 0);
            has.fold(FileRights::TO_ASK, |sum, bit| sum.with(all[bit]))
        };
        (0..64_u8).map(move |n| {
            let does = bits(
                n & 7,
                [FileRights::READ, FileRights::WRITE, FileRights::DELETE],
            );
            let each = [
                FileShares::READING,
                FileShares::WRITING,
                FileShares::DELETING,
            ];
            let shares = (0..3).filter(|bit| n & (8 << bit) != 0);
            let shares = shares.fold(NOBODY, |sum, bit| sum.with(each[bit]));
            Claim::of(does, shares)
        })
    };
    for theirs in claims().flatten() {
        let mut others = Openers::default();
        others.enters(theirs).expect("it's the first one");
        for ours in claims() {
            let by_both = others.let_it_be_emptied().and_then(|()| {
                let mut all = others;
                ours.map_or(Ok(()), |ours| all.enters(ours))
            });
            let mut all = others;
            let at_once = all.enters(Claim::until_it_is_emptied(ours));
            assert_eq!(at_once, by_both, "{theirs:?} {ours:?}");
            if at_once.is_ok() {
                all.claims_less(Claim::until_it_is_emptied(ours), ours);
                let mut then = others;
                if let Some(ours) = ours {
                    then.enters(ours).expect("it fits")
                }
                assert_eq!(all, then, "{theirs:?} {ours:?}: another count")
            }
        }
    }
}
/// There is room for eight opens. The next one hears no, and nothing of it stays.
#[test]
fn a_full_table_says_no() {
    loom::model(|| {
        let world = World::new();
        let all = [(); 8].map(|()| world.has_open('a', Leaves::AsItIs));
        let one_more = world.asks((ROOT, 'n'), true, (claim(ALL), Leaves::AsItIs));
        let full = Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        assert_eq!(one_more, full, "it has no end");
        assert_eq!(world.is_there(ROOT, 'n'), None);
        world.agrees();
        for open in all {
            world.closes(open)
        }
        world.is_empty()
    })
}
/// Whoever leaves without a look at the file changes nothing about the name, whatever the file is like. And a close that looks can change something, unless it has a word of its own to take back.
#[test]
fn a_close_alone_changes_no_name() {
    let marks = [0x80, 1].map(FileMarks::of);
    let whats = [What::File, What::EmptyFolder, What::FullFolder];
    let all = [Leaves::AsItIs, Leaves::SaysThatItGoes, Leaves::TakesTheName];
    for name in [Name::There, Name::Going, Name::Gone] {
        for (leaves, others) in all
            .into_iter()
            .flat_map(|leaves| [Others::Nobody, Others::HaveIt].map(|others| (leaves, others)))
        {
            let mut changes = false;
            for what in whats {
                for (marks, mapped) in marks
                    .into_iter()
                    .flat_map(|marks| [Mapped::No, Mapped::Yes].map(|mapped| (marks, mapped)))
                {
                    let now = Now {
                        what,
                        marks,
                        mapped,
                    };
                    changes |= crate::changes::closes(now.with(name), leaves, others) != name
                }
            }
            if closes_alone(name, leaves, others) {
                assert!(
                    !changes,
                    "{name:?} {leaves:?} {others:?}: nobody takes the name"
                )
            } else {
                // Only such a one may ask for nothing: somebody has taken back what it said, or has said it already.
                let may = leaves != Leaves::AsItIs;
                assert!(
                    changes || may,
                    "{name:?} {leaves:?} {others:?} needs no look"
                )
            }
        }
    }
}
/// A file goes, and somebody gives its folder another name. Whoever watches from the top hears of both, and each name is right at its place in the story.
#[test]
fn news_of_a_file_that_goes_meet_a_folder_that_moves() {
    models(
        |world| {
            deep(world);
            let open = opens_in(world, D, 'k').expect("it's free");
            world.says(&open, LATER).expect("it goes");
            let folder = world.has_open('D', Leaves::AsItIs);
            world.is_watched();
            (open, folder)
        },
        World::closes,
        |world, folder| {
            let moved = world.is_called(&folder, 'Z');
            assert!(matches!(
                moved,
                Ok(()) | Err(NtStatus::STATUS_ACCESS_DENIED)
            ));
            world.closes(folder)
        },
        World::all_is_told,
    )
}
/// The same with a file that is new.
#[test]
fn news_of_a_new_file_meet_a_folder_that_moves() {
    models(
        |world| {
            deep(world);
            let folder = world.has_open('D', Leaves::AsItIs);
            world.is_watched();
            ((), folder)
        },
        |world, ()| match world.asks((D, 'x'), true, (claim(ALL), Leaves::AsItIs)) {
            Ok(Made::New(open)) => world.closes(open),
            // The folder has its other name already.
            other => assert_eq!(other, Err(MISSING)),
        },
        |world, folder| {
            let moved = world.is_called(&folder, 'Z');
            assert!(matches!(
                moved,
                Ok(()) | Err(NtStatus::STATUS_ACCESS_DENIED)
            ));
            world.closes(folder)
        },
        World::all_is_told,
    )
}
/// Two make a file in the same folder, and one of them goes again. Each takes up what the other one has written, and a file is never gone before it was new.
#[test]
fn two_take_news_up_in_order() {
    fn makes(world: &World, called: char, leaves: Leaves) {
        let made = world.asks((D, called), true, (claim(ALL), leaves));
        let Ok(Made::New(open)) = made else {
            panic!("the name isn't free: {made:?}")
        };
        world.closes(open)
    }
    models(
        |world| {
            world.is_watched();
            ((), ())
        },
        |world, ()| makes(world, 'x', Leaves::SaysThatItGoes),
        |world, ()| makes(world, 'y', Leaves::AsItIs),
        World::all_is_told,
    )
}
/// The last file in a folder goes, and then the folder, before the news of the file are up.
#[test]
fn a_folder_that_goes_takes_its_news_up() {
    models(
        |world| {
            let made = world.asks((D, 'x'), true, (claim(ALL), Leaves::SaysThatItGoes));
            let Ok(Made::New(open)) = made else {
                panic!("the name is free: {made:?}")
            };
            world.is_watched();
            (open, ())
        },
        World::closes,
        |world, ()| {
            let folder = world.has_open('D', Leaves::AsItIs);
            let said = world.says(&folder, LATER);
            assert!(matches!(
                said,
                Ok(()) | Err(NtStatus::STATUS_DIRECTORY_NOT_EMPTY)
            ));
            world.closes(folder)
        },
        World::all_is_told,
    )
}
/// A file moves into another folder, and the one that it leaves gets another name at the same time.
#[test]
fn news_of_a_file_that_moves_out_meet_its_old_folder() {
    models(
        |world| {
            deep(world);
            let open = opens_in(world, D, 'k').expect("it's free");
            let folder = world.has_open('D', Leaves::AsItIs);
            world.is_watched();
            (open, folder)
        },
        |world, open| {
            let moved = world.renames(&open, (ROOT, 'x'), RenameFlags::NOTHING);
            assert_eq!(moved, Ok(()));
            world.closes(open)
        },
        |world, folder| {
            let moved = world.is_called(&folder, 'Z');
            assert!(matches!(
                moved,
                Ok(()) | Err(NtStatus::STATUS_ACCESS_DENIED)
            ));
            world.closes(folder)
        },
        World::all_is_told,
    )
}
/// A file moves out of a deep folder, and somebody begins to watch from the top while half of those news are still on their way. They hear of the whole move or of nothing.
#[test]
fn a_watch_never_hears_half_a_move() {
    models(
        |world| {
            deep(world);
            // Somebody watches already, so the news are written.
            world.is_watched();
            (in_e(world, 'n').expect("it's free"), ())
        },
        |world, open| {
            let moved = world.renames(&open, (ROOT, 'x'), RenameFlags::NOTHING);
            assert_eq!(moved, Ok(()));
            world.closes(open)
        },
        |world, ()| world.is_watched(),
        World::all_is_told,
    )
}
/// A program is ended while its news are on their way up. They still go to the top, though only as the word that some are lost, and no folder is held for it.
#[test]
fn an_ended_program_leaves_no_folder_behind() {
    fn ends_after(names: usize) {
        loom::model(move || {
            let world = World::new();
            deep(&world);
            let open = in_e(&world, 'n').expect("it's free");
            world.says(&open, LATER).expect("it goes");
            world.is_watched();
            let has_the_mark = true;
            let closing = Closing::begins(&mut Ours(&world), open);
            let mut closing = closing.expect("it takes the name along");
            let written = world.removes(&mut closing, has_the_mark);
            world.go_up_as_far(written, names);
            closing.ends(&mut Ours(&world));
            world.agrees();
            moves_at_last(&world);
            let heard = world.hears();
            let is_whole = matches!(&heard[0], Heard::This(its) if its.way == "DE");
            let is_lost = heard[0] == Heard::SomeAreLost;
            assert!(
                if names >= 2 { is_whole } else { is_lost },
                "nobody hears what an ended program has done: {heard:?}"
            );
            world.is_empty()
        })
    }
    (0..3).for_each(ends_after)
}
/// Whoever reads a log too late hears once that some news are lost, and then all that are still there.
#[test]
fn a_late_reader_hears_that_news_are_lost() {
    loom::model(|| {
        let world = World::new();
        world.is_watched();
        let called: Vec<char> = ('a'..).take(IN_A_LOG + 2).collect();
        for called in &called {
            let [written, _] = world.writes([Some((None, Says::New(*called))), None]);
            assert!(written.is_some())
        }
        let mut heard = world.hears().into_iter();
        assert_eq!(
            heard.next(),
            Some(Heard::SomeAreLost),
            "nobody has said that news are lost"
        );
        for called in &called[2..] {
            let its = Story {
                way: String::new(),
                says: Says::New(*called),
            };
            assert_eq!(heard.next(), Some(Heard::This(its)))
        }
        assert_eq!(heard.next(), None)
    })
}
fn makes_and_closes(world: &World, folder: u64, called: char) {
    let made = world.asks((folder, called), true, (claim(ALL), Leaves::AsItIs));
    let Ok(Made::New(open)) = made else {
        panic!("the name isn't free: {made:?}")
    };
    world.closes(open)
}
/// A file is new far down, and one of the folders above it gets no memory for a log. Whoever watches from the top hears that something is missing.
#[test]
fn without_memory_some_news_are_lost_and_that_is_told() {
    fn is_made(has_no_room: u64, heard: &'static [Heard<&'static str>]) {
        loom::model(move || {
            let world = World::new();
            deep(&world);
            world.has_no_room_in(has_no_room);
            world.is_watched();
            makes_and_closes(&world, F, 'x');
            world.agrees();
            let all: Vec<_> = world.hears();
            let all: Vec<_> = all
                .iter()
                .map(|heard| match heard {
                    Heard::This(its) => Heard::This(its.way.as_str()),
                    Heard::SomeAreLost => Heard::SomeAreLost,
                })
                .collect();
            assert_eq!(
                all, heard,
                "nobody has said what is missing without memory in {has_no_room}"
            );
            world.is_empty()
        })
    }
    for folder in [F, E, D] {
        is_made(folder, &[Heard::SomeAreLost])
    }
    // The top has its log from whoever watches it.
    is_made(ROOT, &[Heard::This("DEF")])
}
/// Two make a file in the same folder, and one on the way has no memory. One may take up what both have lost.
#[test]
fn two_who_lose_their_news_say_so() {
    fn rows<const HAS_NO_ROOM: u64>() {
        models(
            |world| {
                deep(world);
                world.has_no_room_in(HAS_NO_ROOM);
                world.is_watched();
                ((), ())
            },
            |world, ()| makes_and_closes(world, E, 'x'),
            |world, ()| makes_and_closes(world, E, 'y'),
            |world| {
                let heard = world.hears();
                let all_are_lost = heard.iter().all(|it| *it == Heard::SomeAreLost);
                assert!(
                    all_are_lost && !heard.is_empty(),
                    "nobody has said what is missing: {heard:?}"
                )
            },
        )
    }
    rows::<E>();
    rows::<D>()
}
/// A folder goes while the news of its last file are in it, and there is no memory for its own log or for that of the folder above.
#[test]
fn a_folder_that_goes_without_memory_says_that_news_are_lost() {
    fn rows<const HAS_NO_ROOM: u64>() {
        models(
            |world| {
                world.tree.lock().expect("nobody fails").all.push(There {
                    folder: D,
                    called: 'E',
                    name: TheName {
                        file: file(E),
                        entry: Entry(E),
                    },
                });
                let made = world.asks((E, 'x'), true, (claim(ALL), Leaves::SaysThatItGoes));
                let Ok(Made::New(open)) = made else {
                    panic!("the name is free: {made:?}")
                };
                world.has_no_room_in(HAS_NO_ROOM);
                world.is_watched();
                (open, ())
            },
            World::closes,
            |world, ()| {
                let folder = opens_in(world, D, 'E').expect("it's free");
                let said = world.says(&folder, LATER);
                assert!(matches!(
                    said,
                    Ok(()) | Err(NtStatus::STATUS_DIRECTORY_NOT_EMPTY)
                ));
                world.closes(folder)
            },
            World::all_is_told_or_lost,
        )
    }
    rows::<E>();
    rows::<D>()
}
/// There was no memory for a folder's log, and there is some for the next one who writes. What was lost comes first.
#[test]
fn a_log_that_comes_later_begins_with_the_loss() {
    loom::model(|| {
        let world = World::new();
        deep(&world);
        let open = opens_in(&world, D, 'k').expect("it's free");
        world.is_watched();
        let folder = world.tree.lock().expect("nobody fails").folder(D);
        let writes = |room, called| {
            let way = String::new();
            let says = Says::New(called);
            let half = (folder, Story { way, says });
            news::writes(&mut Ours(&world), [room, None], [Some(half), None])[0]
        };
        let (lost, next) = (writes(None, 'x'), writes(Some(Box::default()), 'y'));
        world.go_up(lost);
        world.go_up(next);
        let heard = world.hears();
        assert_eq!(
            heard.first(),
            Some(&Heard::SomeAreLost),
            "the loss comes first"
        );
        assert!(
            matches!(&heard[1..], [Heard::This(its)] if its.says == Says::New('y')),
            "{heard:?}"
        );
        world.closes(open);
        world.is_empty()
    })
}
/// Somebody else takes up what was lost, and then the folder gets a log in which nothing is yet. Whoever comes late with the old news goes on to the top.
#[test]
fn a_log_that_begins_anew_stops_nobody() {
    loom::model(|| {
        let world = World::new();
        deep(&world);
        let open = opens_in(&world, D, 'k').expect("it's free");
        world.is_watched();
        let folder = world.tree.lock().expect("nobody fails").folder(D);
        let way = String::new();
        let says = Says::New('x');
        let half = Some((folder, Story { way, says }));
        let [lost, _] = news::writes(&mut Ours(&world), [None, None], [half, None]);
        world.go_up(lost);
        let reader = Reader::begins(&mut Ours(&world), folder, Whole::No, Box::default());
        world.go_up(lost);
        reader.expect("there is room").ends(&mut Ours(&world));
        assert_eq!(world.hears(), [Heard::SomeAreLost]);
        world.closes(open);
        world.is_empty()
    })
}
/// Three watch: all from the top, only the names in `E`, and only those in `D`. Each hears of a new file in `E` by the way from their folder, or not at all.
#[test]
fn each_watch_hears_of_its_own_folder() {
    loom::model(|| {
        let world = World::new();
        deep(&world);
        let held = [D, E].map(|folder| match folder {
            D => opens_in(&world, ROOT, 'D').expect("it's free"),
            _ => opens_in(&world, D, 'E').expect("it's free"),
        });
        let near = world.watches(E, Whole::No).expect("there is room");
        makes_and_closes(&world, E, 'x');
        let all = world.watches(ROOT, Whole::Yes).expect("there is room");
        let other = world.watches(D, Whole::No).expect("there is room");
        makes_and_closes(&world, E, 'y');
        makes_and_closes(&world, F, 'z');
        assert_eq!(near.hears_of(2), ["x", "y"]);
        assert_eq!(all.hears_of(2), ["DEy", "DEFz"]);
        for watch in [near, all, other] {
            watch.has_no_news();
            watch.closes(&mut Ours(&world))
        }
        held.into_iter().for_each(|open| world.closes(open));
        world.is_empty()
    })
}
/// Somebody begins to watch as a file is new. If the file isn't there yet when they look, a read hears of it. And no news lie there until the next change.
#[test]
fn whoever_begins_to_watch_misses_nothing() {
    models(
        |world| ((), world.has_open('D', Leaves::AsItIs)),
        |world, ()| makes_and_closes(world, D, 'x'),
        |world, folder| {
            let watch = world.watches(D, Whole::No).expect("there is room");
            let is_there = {
                let tree = world.tree.lock().expect("nobody fails");
                tree.named(D, 'x').is_some()
            };
            if !is_there {
                assert_eq!(watch.reads(), Hears::These(["x".into()].to_vec()))
            }
            // It stays open until all is over.
            let IsOpen(_) = folder;
        },
        |world| {
            let found = |all: &mut OpenNames<Std>| {
                all.watches.0.first_key_value().map(|(_, its)| its.clone())
            };
            let watch = Ours(world).with(found).expect("it's there");
            let folder = world.tree.lock().expect("nobody fails").folder(D);
            assert!(
                watch.has_all(&mut Ours(world), folder),
                "news lie in the log, and nobody brings them"
            );
            watch.closes(&mut Ours(world));
            let open =
                Ours(world).with(|all| all.opens.0.first_key_value().map(|(nr, _)| IsOpen(*nr)));
            world.closes(open.expect("the folder is open"))
        },
    )
}
/// The last handle of a watch goes as a file is new. Nobody finds it after that, and nobody counts it.
#[test]
fn a_watch_goes_as_news_come() {
    models(
        |world| {
            let folder = world.has_open('D', Leaves::AsItIs);
            let watch = world.watches(D, Whole::Yes).expect("there is room");
            ((), (folder, watch))
        },
        |world, ()| makes_and_closes(world, D, 'x'),
        |world, (folder, watch)| {
            watch.closes(&mut Ours(world));
            world.closes(folder)
        },
        |world| {
            assert!(
                world
                    .table
                    .lock()
                    .expect("nobody fails")
                    .watches
                    .0
                    .is_empty()
            )
        },
    )
}
/// As many as may be watch a folder, and all below folders. One more hears that it's too many, and after one has gone there is room again.
#[test]
fn no_more_watch_than_may() {
    let mut builder = Builder::new();
    // One thread with many steps.
    builder.max_branches = 10_000;
    builder.check(|| {
        let world = World::new();
        let folder = opens_in(&world, ROOT, 'D').expect("it's free");
        let is_watched = || news::anybody_watches(&mut Ours(&world));
        assert!(!is_watched(), "nobody has begun yet");
        let full = |of, whole, most: u32| {
            let all: Result<Vec<AWatch>, _> = (0..most).map(|_| world.watches(of, whole)).collect();
            let mut all = all.expect("there is room");
            let said = world.watches(of, whole).err();
            let no = Some(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
            assert_eq!(said, no, "one more than may be watches");
            let last = all.pop().expect("there are some");
            last.closes(&mut Ours(&world));
            all.push(world.watches(of, whole).expect("there is room again"));
            all
        };
        let near = full(D, Whole::No, news::OF_A_FOLDER);
        let all = full(ROOT, Whole::Yes, news::OF_ALL_BELOW);
        // Another folder has room, but not for one more who watches all below.
        let said = world.watches(D, Whole::Yes).err();
        assert!(said.is_some(), "one more than may be watches");
        for watch in near.into_iter().chain(all) {
            assert!(is_watched(), "some are left");
            watch.closes(&mut Ours(&world))
        }
        assert!(!is_watched(), "all have ended");
        world.closes(folder);
        world.is_empty()
    })
}
/// Only the folder itself is watched, and more is new there than its log has room for. Then somebody watches from the top. They hear of what is new after that, and not that older news are lost.
#[test]
fn old_news_dont_go_up_later() {
    loom::model(|| {
        let world = World::new();
        let folder = opens_in(&world, ROOT, 'D').expect("it's free");
        let near = world.watches(D, Whole::No).expect("there is room");
        for called in ('a'..).take(IN_A_LOG + 1) {
            makes_and_closes(&world, D, called)
        }
        let all = world.watches(ROOT, Whole::Yes).expect("there is room");
        makes_and_closes(&world, D, 'z');
        assert_eq!(
            all.reads(),
            Hears::These(["Dz".into()].to_vec()),
            "only this is new"
        );
        near.closes(&mut Ours(&world));
        all.closes(&mut Ours(&world));
        world.closes(folder);
        world.is_empty()
    })
}

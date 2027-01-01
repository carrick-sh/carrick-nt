//! What happens to a list and to a search while names come and go. No image does that, so here are trees that do: one in memory, and one in which some
//! names go at once, each between the list that has it and the look at the file itself.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, nobody_stops, plenty},
    memory::{self, Kept, Kind as Region, Regions},
    nt::Nt,
    objects,
};
use carrick_arch::{Pages, UserVa, VaRange};
use carrick_files::{
    Asker, Asks, Can, ChangeEnd, Custody, Each, FileId, IfThere, Keeps, Key, Lasts, Limits,
    Listed as OneListed, Look, Made, MayWrite, MemoryTrees, New, NewKind, NewTimes, NewTree,
    OwnerBytes, RowNr, SameNames, Stamps, Takes, Target, Times, Tree, TreeId, TreeSize, What,
    Which as InTree, Whose,
};
use carrick_kernel::{Kinds, Secret};
use carrick_ladder::alone::alone;
use carrick_mem::{Bytes, MemObject, Pool, TakeError, Tally, as_dyn};
use carrick_nt_abi::{FileShares, OpenOptions, PageKind, Protection};
use carrick_sync::{SizeL, Top};
use carrick_wire::{StartError, WallTime};
use std::{format, string::String, vec, vec::Vec};

const PLACE: u64 = 0x5000_0000;
static TREES: MemoryTrees<S> = MemoryTrees::new();

fn name(its: &str) -> Name<'_> {
    Name::new(its.as_bytes()).expect("a name")
}
/// What becomes of a name right after a list has it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    Stays,
    /// Nobody finds it any more.
    NameGoes,
    /// Somebody finds it, and then it goes.
    FileGoes,
}
/// Its names never change, and what is behind them does.
struct Hasty(&'static [(&'static str, Then)]);
impl Pooled for Hasty {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl Hasty {
    /// 0 is the root.
    fn nr(of: &InTree) -> usize {
        index(of.key().row.get().into())
    }
    fn key(nr: usize) -> InTree {
        Key::row(RowNr::new(low_half(nr as u64))).into()
    }
    fn attr(&self, of: &InTree) -> Attr {
        Attr {
            id: self.id(of),
            kind: if Hasty::nr(of) == 0 {
                Kind::Folder
            } else {
                Kind::File
            },
            size: 0,
            links: 1,
            times: Times::all(WallTime(0)),
            runnable: false,
            owner: OwnerBytes::ZERO,
        }
    }
    fn id(&self, of: &InTree) -> FileId {
        FileId {
            tree: TreeId::new(9300),
            nr: Hasty::nr(of) as u64,
        }
    }
}
impl Tree<S> for Hasty {
    fn wanted_soon(&self, _: &mut At<'_, Top>, _: &InTree, _: u64, _: usize) {
        unreachable!("nobody reads")
    }
    fn can(&self) -> Can {
        Can::READ
    }
    fn custody(&self) -> Custody {
        Custody::Shared
    }
    fn id(&self, of: &InTree) -> FileId {
        self.id(of)
    }
    fn lasts(&self, _: &InTree) -> Lasts {
        Lasts::MayGo
    }
    fn space(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: Until,
    ) -> Result<TreeSize, FileEnd> {
        unreachable!("nobody asks")
    }
    fn attr(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        of: &InTree,
        _: Until,
    ) -> Result<Attr, FileEnd> {
        let its = Hasty::nr(of).checked_sub(1).map(|nth| self.0[nth].1);
        match its {
            Some(Then::FileGoes) => Err(FileEnd::Gone),
            Some(Then::Stays | Then::NameGoes) | None => Ok(self.attr(of)),
        }
    }
    fn alive(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        _: Asks,
    ) -> Result<(), FileEnd> {
        unreachable!("nobody asks")
    }
    fn find(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        wanted: Name<'_>,
        _: Until,
    ) -> Result<Option<InTree>, FileEnd> {
        let its = |(its, then): &(&str, Then)| {
            its.as_bytes() == wanted.bytes() && *then != Then::NameGoes
        };
        Ok(self.0.iter().position(its).map(|nth| Hasty::key(nth + 1)))
    }
    fn parent(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        _: Until,
    ) -> Result<InTree, FileEnd> {
        unreachable!("nobody asks")
    }
    fn above(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        _: Until,
    ) -> Result<Option<(InTree, Bytes<S>)>, FileEnd> {
        unreachable!("nobody asks")
    }
    fn list(
        &self,
        at: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        after: Mark,
        _: Until,
        each: &mut Each<'_>,
    ) -> Result<ListedEnd<()>, FileEnd> {
        for (nth, (its, _)) in self.0.iter().enumerate().skip(index(after.get())) {
            let one = OneListed {
                name: name(its),
                nr: nth as u64 + 1,
                kind: Kind::File,
                owner: OwnerBytes::ZERO,
                mark: Mark::at(nth as u64 + 1),
            };
            if each(at, one).is_break() {
                return Ok(ListedEnd::Break(()));
            }
        }
        Ok(ListedEnd::Done)
    }
    fn target(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        _: Until,
    ) -> Result<Bytes<S>, FileEnd> {
        unreachable!("nobody asks")
    }
    fn read(
        &self,
        _: &mut At<'_, SizeL>,
        _: &Current<'_, S>,
        _: &InTree,
        _: u64,
        _: &mut dyn Takes<S>,
        _: Until,
    ) -> Result<usize, ReadEnd> {
        unreachable!("nobody asks")
    }
    fn object(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: &InTree,
        _: MayWrite,
        _: Until,
    ) -> Result<Ref<MemObject<S>>, ChangeEnd> {
        unreachable!("nobody asks")
    }
    fn ask(
        &self,
        _: &mut At<'_, PositionL>,
        _: &Asker<'_, S>,
        _: (What<'_>, Keeps),
        _: Until,
        _: &mut Look<'_>,
    ) -> Result<InTree, ChangeEnd> {
        unreachable!("nobody asks")
    }
}

/// So many bytes of a program's memory are there for a list.
const ROOM: usize = 4096;
struct InAFolder {
    nt: Nt<S>,
    hasty: Pool<Hasty>,
}
impl InAFolder {
    fn hasty(
        &'static self,
        cx: &mut Cx<'_, S>,
        names: &'static [(&'static str, Then)],
    ) -> Result<Node<S>, TakeError> {
        let its = Ref::new(&mut cx.at, &self.hasty, Hasty(names))?;
        Ok(Node::of(as_dyn!(its, dyn Tree<S>), Hasty::key(0)))
    }
    /// A program has the root open to list it, and closes it again.
    fn open<R>(
        &'static self,
        cx: &mut Cx<'_, S>,
        node: Node<S>,
        body: impl FnOnce(&mut Cx<'_, S>, &File<S>) -> R,
    ) -> Result<R, StartError> {
        let session = Session::new(&self.nt, &mut cx.at)?;
        let wants = (FileRights::TO_READ, FileShares::READING);
        let asked = FileAsked::to_open(wants.0, wants.1, OpenOptions::WAITS);
        let its =
            begins_at(cx, &nobody_stops(), node, None).unwrap_or_else(|_| unreachable!("a root"));
        let file = asked::is_open(cx, (&self.nt, &session), &its, (wants.0, asked));
        let file = file.unwrap_or_else(|_| unreachable!("nobody else has it"));
        let handle = Object::File(file.clone());
        handle.one_more(&mut cx.at).expect("its first handle");
        let done = body(cx, &file);
        assert!(objects::let_go(cx, handle).is_ok(), "it closes");
        Ok(done)
    }
    /// A name that goes isn't damage, and those beside it are still there.
    fn names_go(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        const SOME: &[(&str, Then)] = &[
            ("first", Then::Stays),
            ("goes", Then::NameGoes),
            ("ends", Then::FileGoes),
            ("last", Then::Stays),
        ];
        let root = self.hasty(cx, SOME)?;
        let its = self.open(cx, root, |cx, file| names(cx, file, Lists::ON, ROOM))?;
        assert_eq!(
            its,
            Ok(vec!["first".into(), "last".into()]),
            "a name has gone while the folder was listed"
        );
        Ok(())
    }
    /// Somebody makes large letters of a small one, and the search for it is between the two names.
    fn a_search_goes_on(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        const SOME: &[(&str, Then)] = &[("a", Then::NameGoes), ("A", Then::Stays)];
        let root = self.hasty(cx, SOME)?;
        let found = inside(cx, &nobody_stops(), &root, &[u16::from(b'a')], &mut 0);
        let Ok(found) = found else {
            unreachable!("nothing is wrong with the folder")
        };
        let nr = found.map(|(its, _)| its.id().nr);
        assert_eq!(nr, Some(2), "the file has been there all the time");
        Ok(())
    }
    /// `SetFilePointerEx` takes any place, for a folder too.
    fn a_far_place(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let root = self.hasty(cx, &[("only", Then::Stays)])?;
        self.open(cx, root, |cx, file| {
            for far in [3, Mark::LAST.get(), Mark::LAST.get() + 3, i64::MAX as u64] {
                let moved = (file.next).in_turn(cx, &nobody_stops(), |place, _| place.next = far);
                assert!(moved.is_ok(), "nobody ends it");
                let its = names(cx, file, Lists::ON, ROOM);
                assert_eq!(its, Ok(vec![]), "nothing is behind {far}");
            }
        })
    }
}
/// A tree in memory, in which files come, go and move.
struct InMemory(Node<S>);
impl InMemory {
    fn new(cx: &mut Cx<'_, S>, same: SameNames) -> Result<InMemory, StartError> {
        let by = Tally::new(&mut cx.at)?;
        let new = NewTree {
            id: TreeId::new(9200),
            limits: Limits {
                files: None,
                bytes: None,
            },
            by,
            secret: Secret::new([1, 2]),
            same,
            owner: (Whose::Second, OwnerBytes::ZERO),
            times: NewTimes::default(),
        };
        Ok(InMemory(TREES.grow(&mut cx.at, new)?))
    }
    fn makes(&self, cx: &mut Cx<'_, S>, its: &str) -> Made<Node<S>> {
        let new = New {
            name: name(its),
            kind: NewKind::File,
            runnable: false,
            owner: OwnerBytes::ZERO,
            stamps: Stamps::default(),
        };
        let by = &Asker::nobody(&cx.me);
        let until = Until::default();
        let made = (self.0).make(&mut cx.at, by, new, until, &mut |_, _| Ok(()));
        made.expect("it may be there")
    }
    fn renames(&self, cx: &mut Cx<'_, S>, from: &str, to: &str) {
        let to = Target {
            folder: &self.0,
            name: name(to),
            there: IfThere::Refuse,
            stamps: Stamps::default(),
        };
        let by = &Asker::nobody(&cx.me);
        let (from, until) = (Some(name(from)), Until::default());
        let done = (self.0).rename(&mut cx.at, by, from, to, until, &mut |_, _| Ok(()));
        done.expect("nobody is in the way")
    }
}
impl InAFolder {
    /// It gives each name that it gets another one, and that one is the newest in the folder.
    fn renames_all(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        const MANY: usize = 20;
        /// For one name of three letters, and not for two.
        const LEN: usize = 72;
        let tree = InMemory::new(cx, SameNames::Bytes)?;
        for nth in 0..MANY {
            tree.makes(cx, &format!("a{nth:02}"));
        }
        let old =
            |letter: &str| -> Vec<_> { (0..MANY).map(|nth| format!("{letter}{nth:02}")).collect() };
        self.open(cx, tree.0.clone(), |cx, file| {
            for (how, from, to) in [(Lists::ON, "a", "b"), (Lists::ANEW, "b", "c")] {
                let (mut got, mut how) = (Vec::new(), how);
                while let Ok(some) = names(cx, file, how, LEN)
                    && let [one] = &some[..]
                {
                    assert!(got.len() < MANY, "the list comes to no end: {one}");
                    tree.renames(cx, one, &one.replace(from, to));
                    got.extend(some);
                    how = Lists::ON
                }
                assert_eq!(got, old(from), "what was there as the list began")
            }
        })
    }
    /// Two programs make `a` and `A`, and both have the same file. Its name is the one that it got first, until somebody changes the letters.
    fn letters(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let tree = InMemory::new(cx, SameNames::Letters(made::letter))?;
        for (one, other, and) in [
            ("a", "A", "b"),
            ("Stra\u{df}e.\u{e4}", "sTRA\u{df}E.\u{c4}", "STRASSE.\u{e4}"),
        ] {
            let Made::New(first) = tree.makes(cx, one) else {
                unreachable!("nobody has made it")
            };
            let Made::There(second) = tree.makes(cx, other) else {
                unreachable!("{one} and {other} are two files")
            };
            assert!(first.same(&second), "{one} and {other} are two files");
            let Made::New(_) = tree.makes(cx, and) else {
                unreachable!("{one} and {and} are one file")
            };
            let all = |cx: &mut Cx<'_, S>| -> Result<_, StartError> {
                let its = self.open(cx, tree.0.clone(), |cx, file| {
                    names(cx, file, Lists::ON, ROOM)
                })?;
                let mut its = its.expect("nothing is wrong");
                its.retain(|its| is_same_name(its.encode_utf16(), one.encode_utf16()));
                Ok(its)
            };
            assert_eq!(all(cx)?, [one], "a list has each name as it was made");
            tree.renames(cx, one, other);
            assert_eq!(all(cx)?, [other], "and as somebody has written it since");
            let found = tree.makes(cx, one);
            let its = matches!(&found, Made::There(its) if its.same(&first));
            assert!(its, "other letters are another file")
        }
        Ok(())
    }
}
/// What one call gives, or that there was no room.
fn names(
    cx: &mut Cx<'_, S>,
    file: &File<S>,
    how: Lists,
    len: usize,
) -> Result<Vec<String>, NtStatus> {
    let mut room = Room {
        to: PLACE,
        len,
        used: 0,
        last: None,
        how: how.with(Lists::PLAIN),
    };
    match goes_on(cx, &nobody_stops(), file, &mut room) {
        Ok(_) => {}
        Err(Early::Refused(why)) => return Err(why),
        Err(_) => unreachable!("nobody ends it"),
    }
    let mut all = vec![0u8; room.used];
    if !all.is_empty() {
        let from = range(PLACE, all.len()).expect("a place");
        let mut from = Transfer::new(&cx.space, from);
        let got = from.get(&mut cx.at, &cx.me, &Racy::of(&mut all));
        got.expect("it's there")
    }
    let (mut names, mut at) = (Vec::new(), 0);
    while let Some(mut from) = Cursor::starting(&all, at) {
        let (Some(entry), Some(end)) = (from.take::<Entry>(), from.take::<EntryEnd>()) else {
            break;
        };
        let letters = from.bytes(index(end.name_len.into())).expect("a name");
        let mut letters = Cursor::new(letters);
        let units: Vec<u16> = iter::from_fn(|| letters.take()).collect();
        names.push(String::from_utf16(&units).expect("a test's own"));
        if entry.next == 0 {
            break;
        }
        at += index(entry.next.into())
    }
    Ok(names)
}
impl Shared for InAFolder {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(InAFolder {
            nt: Nt::new(kinds, at)?,
            hasty: Pool::new::<S>(),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let start = UserVa::new(PLACE).expect("a place");
        let pages = Pages(ROOM / 4096);
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        let regions = Kept::new(plenty(&mut cx.at)?);
        memory::put(cx, &regions, there, Some(Region::Own)).expect("there is room");
        let done = match what {
            b"names go" => self.names_go(cx),
            b"a search goes on" => self.a_search_goes_on(cx),
            b"a far place" => self.a_far_place(cx),
            b"renames all" => self.renames_all(cx),
            b"letters" => self.letters(cx),
            _ => unreachable!("no such test"),
        };
        regions.with(&mut cx.at, |all, _| *all = Regions::none());
        done
    }
}
fn does(test: &str, what: &str) {
    alone(test, || {
        let mut all = Processes::of::<InAFolder>(1);
        all.start(what.as_bytes());
        all.stop()
    })
}
#[test]
fn a_name_that_goes_is_left_out() {
    does("files::lists::a_name_that_goes_is_left_out", "names go")
}
#[test]
fn a_search_goes_on_behind_a_name_that_goes() {
    let test = "files::lists::a_search_goes_on_behind_a_name_that_goes";
    does(test, "a search goes on")
}
#[test]
fn nothing_is_behind_a_far_place() {
    does("files::lists::nothing_is_behind_a_far_place", "a far place")
}
/// A program that gives each file of a folder another name as it lists them.
#[test]
fn a_list_ends_while_its_names_change() {
    let test = "files::lists::a_list_ends_while_its_names_change";
    does(test, "renames all")
}
#[test]
fn a_small_letter_is_a_large_one_in_memory() {
    let test = "files::lists::a_small_letter_is_a_large_one_in_memory";
    does(test, "letters")
}

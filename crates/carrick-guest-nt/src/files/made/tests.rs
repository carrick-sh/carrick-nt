//! What no program can make happen yet, or not for certain: a file that goes to another folder while it's open, somebody who ends in the middle of a long search for a name, and how much all of it takes.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, nobody_stops, plenty},
    memory::{self, Kept as KeptPages, Kind as Region, Regions},
};
use carrick_arch::{Pages, UserVa, VaRange};
use carrick_files::{IfThere, Target};
use carrick_kernel::{Kill, Kinds};
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_nt_abi::{PageKind, Protection};
use std::{format, string::String, vec, vec::Vec};

const AT: u64 = 0x5000_0000;
const PATH: PathOf = PathOf {
    letter: b'a' as u16,
    names: 5,
    deep: 1,
};
struct Names(Nt<S>);
impl Names {
    fn tree(&'static self, cx: &mut Cx<'_, S>) -> Result<Node<S>, StartError> {
        grown(
            cx,
            &self.0,
            Limits {
                files: None,
                bytes: None,
            },
        )
    }
    fn makes(cx: &mut Cx<'_, S>, folder: &Node<S>, its: &str, kind: NewKind<'_>) -> Node<S> {
        let new = New {
            name: Name::new(its.as_bytes()).expect("a name"),
            kind,
            runnable: false,
            owner: OwnerBytes::ZERO,
            stamps: Stamps::default(),
        };
        let by = &us(&cx.me);
        let made = folder.make(&mut cx.at, by, new, Until::default(), &mut |_, _| Ok(()));
        match made {
            Ok(Made::New(its)) => its,
            _ => unreachable!("nobody has made {its}"),
        }
    }
    /// The path of an open file, or why there is none.
    fn path(cx: &mut Cx<'_, S>, file: &Node<S>, above: &Node<S>) -> Result<String, Early> {
        let listed = Listed {
            above: above.clone(),
            place: Lies::ByItsNumber,
        };
        let len = PATH.names as usize * 2;
        let to = range(AT, len).expect("a place");
        goes_up(cx, &nobody_stops(), (file, Some(&listed), None), PATH, to)?;
        let mut all = vec![0u8; len];
        let mut from = Transfer::new(&cx.space, range(AT, len).expect("a place"));
        let got = from.get(&mut cx.at, &cx.me, &Racy::of(&mut all));
        got.expect("it's there");
        let mut units = Cursor::new(&all);
        let units: Vec<_> = iter::from_fn(|| units.take::<u16>()).collect();
        Ok(String::from_utf16(&units).expect("a text"))
    }
    /// Its name is found wherever it lies in the list, and as it's called now.
    fn moves(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let root = self.tree(cx)?;
        let other = Self::makes(cx, &root, "other", NewKind::Folder);
        for nth in 0..3 * IN_ONE_STRETCH {
            Self::makes(cx, &root, &format!("n{nth}"), NewKind::File);
        }
        let file = Self::makes(cx, &root, "last", NewKind::File);
        let path = Self::path(cx, &file, &root);
        assert_eq!(path.ok().as_deref(), Some(r"\last"), "behind all others");
        let goes = |cx: &mut Cx<'_, S>, folder: &Node<S>, from: &str, to: &str| {
            let to = Target {
                folder,
                name: Name::new(to.as_bytes()).expect("a name"),
                there: IfThere::Refuse,
                stamps: Stamps::default(),
            };
            let from = Name::new(from.as_bytes()).ok();
            let by = &us(&cx.me);
            let done = root.rename(&mut cx.at, by, from, to, Until::default(), &mut |_, _| {
                Ok(())
            });
            done.expect("nobody is in the way")
        };
        goes(cx, &root, "last", "news");
        let path = Self::path(cx, &file, &root);
        assert_eq!(path.ok().as_deref(), Some(r"\news"), "its new name");
        Self::makes(cx, &root, "last", NewKind::File);
        goes(cx, &other, "news", "away");
        let path = Self::path(cx, &file, &root);
        let gone = Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND);
        let is = path.map_err(|why| match why {
            Early::Refused(why) => why,
            Early::Unwritten | Early::Dying | Early::Moved => unreachable!("nobody ends it"),
        });
        assert_eq!(
            is, gone,
            "it lies in another folder, and hears of a name in this one"
        );
        cx.process().end(&mut cx.at, Kill::Asked);
        let over = matches!(Self::path(cx, &file, &root), Err(Early::Dying));
        assert!(over, "it has looked at all names, and nobody wants one");
        Ok(())
    }
    /// What a container has of names and files is its own memory, and goes with them.
    fn counts(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let held = |cx: &Cx<'_, S>| cx.process().container().tally().held();
        let before = held(cx);
        let root = self.tree(cx)?;
        for nth in 0..200 {
            Self::makes(cx, &root, &format!("{nth:0200}"), NewKind::File);
        }
        let now = held(cx).0 - before.0;
        // Each name alone has 200 bytes.
        assert!(
            now >= 200 * 200 / 4096,
            "200 files take {now} pages of the container"
        );
        drop(root);
        // It goes in parts, as at the end of each call.
        carrick_kernel::finishes::<S>(&mut cx.at.lend());
        assert_eq!(held(cx), before, "a folder has gone, and still counts");
        Ok(())
    }
}
impl Shared for Names {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Names(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let start = UserVa::new(AT).expect("a place");
        let pages = Pages(1);
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        let regions = KeptPages::new(plenty(&mut cx.at)?);
        memory::put(cx, &regions, there, Some(Region::Own))?;
        let end = match what {
            b"moves" => self.moves(cx),
            _ => self.counts(cx),
        };
        regions.with(&mut cx.at, |all, _| *all = Regions::none());
        end
    }
}
fn does(what: &[u8]) {
    let mut all = Processes::of::<Names>(1);
    all.start(what);
    all.stop();
}
/// Nobody can rename anything yet. Whoever builds that reads here what an open file says of its name then: the truth or nothing.
#[test]
fn a_file_that_has_moved_says_no_wrong_name() {
    let name = "files::made::tests::a_file_that_has_moved_says_no_wrong_name";
    alone(name, || does(b"moves"))
}
#[test]
fn names_count_for_their_container() {
    let name = "files::made::tests::names_count_for_their_container";
    alone(name, || does(b"counts"))
}
/// A name of a program is a text for the core, and not longer than any there.
#[test]
fn a_name_is_a_text() {
    let units = |its: &str| -> Vec<u16> { its.encode_utf16().collect() };
    let mut to = [0; Name::LONGEST];
    let long = "n".repeat(255);
    // Three bytes each.
    let wide = "\u{20ac}".repeat(85);
    for its in ["a", "\u{e4}\u{20ac}\u{1f600}", &long, &wide] {
        let name = in_bytes(&units(its), &mut to);
        assert_eq!(name.map(|its| its.bytes()), Some(its.as_bytes()), "{its}")
    }
    for its in [
        units(&format!("{long}n")),
        units(&format!("{wide}n")),
        vec![0xd83d],
        vec![0xde00, 0x61],
        vec![],
    ] {
        assert!(in_bytes(&its, &mut to).is_none(), "{its:x?}")
    }
}

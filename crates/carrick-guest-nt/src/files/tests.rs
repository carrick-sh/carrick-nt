//! What no program can make happen for certain: somebody ends it in the middle of a long folder, or of a long read. It has to be ended already as that
//! begins, so whoever never pauses comes to the end of it.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, nobody_stops, plenty},
    memory::{self, Kept, Kind as Region, Regions},
};
use carrick_arch::{Pages, UserVa, VaRange};
use carrick_kernel::{Kill, Kinds};
use carrick_ladder::{
    alone::alone,
    run::{image_of, runs},
};
use carrick_mem::{ImageBytes, TakeError};
use carrick_nt_abi::{PageKind, Protection};
use carrick_sync::At;
use carrick_wire::StartError;
use std::{format, vec, vec::Vec};

const PLACE: u64 = 0x5000_0000;
const LONG: usize = 2 * BYTES_IN_ONE_STRETCH;

struct Asks;
impl Shared for Asks {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Asks)
    }
    fn does(&'static self, _: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        unreachable!("it comes with an image")
    }
    /// The first byte says what it does, and the rest is a path in ASCII.
    fn does_with(
        &'static self,
        cx: &mut Cx<'_, S>,
        what: &[u8],
        image: Option<ImageBytes>,
    ) -> Result<(), StartError> {
        let payload: Vec<u8> = what.to_vec();
        let (kind, path) = payload.split_first().expect("a word");
        let start = UserVa::new(PLACE).expect("a place");
        let pages = Pages(LONG / 4096);
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        let regions = Kept::new(plenty(&mut cx.at)?);
        memory::put(cx, &regions, there, Some(Region::Own)).expect("there is room");
        let units: Vec<u8> = path.iter().flat_map(|letter| [*letter, 0]).collect();
        let to = range(PLACE, units.len()).expect("a place");
        let mut to = Transfer::new(&cx.space, to);
        to.put_bytes(&mut cx.at, &cx.me, &units)
            .expect("it's there");

        let root = Node::root_of(image.expect("an image")).expect("a root");
        let mine = nobody_stops();
        let path = range(PLACE, units.len()).expect("a place");
        if *kind == b'k' {
            cx.process().end(&mut cx.at, Kill::Asked)
        }
        let found = goes_down(cx, &mine, root.clone(), path);
        let end = match (kind, found) {
            (b'u', Ok(its)) => {
                cx.process().end(&mut cx.at, Kill::Asked);
                let to = range(PLACE, 2 * its.path.letters() as usize).expect("a place");
                let end = goes_up(cx, &mine, (&its.node, its.listed.as_ref()), its.path, to);
                let is_over = matches!(end, Err(Early::Dying));
                assert!(is_over, "all names are there, and nobody wants them");
                Err(StartError::Killed)
            }
            (b'k', found) => {
                let is_over = matches!(found, Err(Early::Dying));
                assert!(is_over, "it has looked at all names, and nobody wants it");
                Err(StartError::Killed)
            }
            (_, Err(Early::Refused(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND))) => {
                Err(StartError::NotFound)
            }
            (_, Err(_)) => Err(StartError::BadProgram),
            (_, Ok(its)) if its.attr.size == LONG as u64 => {
                cx.process().end(&mut cx.at, Kill::Asked);
                let end = copy(
                    cx,
                    &mine,
                    &its.node,
                    0,
                    range(PLACE, LONG).expect("a place"),
                );
                let is_over = matches!(end, Err(Early::Dying));
                assert!(is_over, "all bytes have come, and nobody wants them");
                Err(StartError::Killed)
            }
            (_, Ok(_)) => Ok(()),
        };
        regions.with(&mut cx.at, |all, _| *all = Regions::none());
        end
    }
}
/// What a program hears that asks for this path, where these files are.
fn asks_for(kind: u8, path: &str, files: &[(&str, usize)]) -> Option<StartError> {
    let files = files.iter().flat_map(|(name, many)| {
        // Each folder has as many files as it says, and the last name of the path comes behind all of them.
        (0..*many).map(move |nth| runs(&format!("{name}{nth:03}"), vec![1]))
    });
    let mut files: Vec<_> = files.collect();
    // A folder has to be there before the one inside it.
    files.push(runs("x/w", vec![1]));
    files.push(runs("x/y/z", vec![1]));
    for deep in 0..=path.matches('d').count() {
        files.push(runs(&format!("{}w", "d/".repeat(deep)), vec![1]));
    }
    files.push(runs("long", vec![7; LONG]));
    let image = image_of(files);
    let mut all = Processes::of::<Asks>(1);
    let mut what = vec![kind];
    what.extend(path.bytes());
    let end = all.start_with(image.file(), &what);
    all.stop();
    end
}
#[test]
fn a_long_folder_can_be_left() {
    alone("files::tests::a_long_folder_can_be_left", || {
        let files = [("a", IN_ONE_STRETCH as usize)];
        let end = asks_for(b'k', "nobody", &files);
        assert_eq!(end, Some(StartError::Killed))
    })
}
/// None of these folders is long. Together they are.
#[test]
fn many_short_folders_are_a_long_one() {
    alone("files::tests::many_short_folders_are_a_long_one", || {
        let some = IN_ONE_STRETCH as usize / 2;
        let files = [("a", some), ("x/a", some)];
        assert_eq!(asks_for(b'k', r"x\y\z", &files), Some(StartError::Killed))
    })
}
#[test]
fn a_long_way_up_can_be_left() {
    alone("files::tests::a_long_way_up_can_be_left", || {
        let path = format!("{}w", r"d\".repeat(IN_ONE_STRETCH as usize));
        assert_eq!(asks_for(b'u', &path, &[]), Some(StartError::Killed))
    })
}
#[test]
fn a_long_read_can_be_left() {
    alone("files::tests::a_long_read_can_be_left", || {
        assert_eq!(asks_for(b'r', "LONG", &[]), Some(StartError::Killed))
    })
}

//! What no program can make happen for certain: somebody ends it in the middle of a long folder, or of a long read. It has to be ended already as that
//! begins, so whoever never pauses comes to the end of it.
extern crate std;
use super::{
    bytes::{BYTES_IN_ONE_STRETCH, copy},
    *,
};
use crate::{
    fake::{Processes, S, Shared, nobody_stops, plenty},
    memory::{self, Kept, Kind as Region, Regions},
    nt::Nt,
    objects,
};
use carrick_arch::{Pages, UserVa, VaRange};
use carrick_kernel::{Kill, Kinds};
use carrick_ladder::{
    alone::alone,
    run::{image_of, runs},
};
use carrick_mem::{ImageBytes, TakeError};
use carrick_nt_abi::{FileShares, OpenOptions, PageKind, Protection};
use carrick_nt_user::FileAsked;
use carrick_sync::{At, Top};
use carrick_wire::StartError;
use std::{format, vec, vec::Vec};

const PLACE: u64 = 0x5000_0000;
const LONG: usize = 2 * BYTES_IN_ONE_STRETCH;

struct Asks(Nt<S>);
impl Asks {
    /// One thread is in the middle of a read, and another one closes the file's last handle. What a read has in hand is all that keeps the file then.
    fn reads_and_closes(
        &'static self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        its: Here<S>,
    ) -> Result<(), StartError> {
        let session = Session::new(&self.0, &mut cx.at)?;
        let wants = (FileRights::TO_READ, FileShares::NOTHING);
        let asked = FileAsked::to_open(wants.0, wants.1, OpenOptions::WAITS);
        let file = asked::is_open(cx, (&self.0, &session), &its, (wants.0, asked));
        let Ok(file) = file else {
            unreachable!("nobody else has it")
        };
        let handle = Object::File(file.clone());
        handle.one_more(&mut cx.at).expect("its first handle");
        let of = (&its.node, its.attr.id);
        let comes = |cx: &mut Cx<'_, S>| session.may_come(cx, of, wants);
        assert_eq!(comes(cx), Err(NtStatus::STATUS_SHARING_VIOLATION));
        let part = |nth: usize| {
            let from = nth * BYTES_IN_ONE_STRETCH;
            let to = range(PLACE + from as u64, BYTES_IN_ONE_STRETCH);
            (from as u64, to.expect("a place"))
        };
        let (from, to) = part(0);
        let first = copy(cx, mine, &file.node, from, to);
        assert!(first.is_ok(), "the first half of the read");
        assert!(objects::let_go(cx, handle).is_ok(), "it closes");
        assert_eq!(comes(cx), Ok(()), "a read that is under way keeps the file");
        let again = file.one_more(&mut cx.at);
        let gone = Err(NtStatus::STATUS_INVALID_HANDLE);
        assert_eq!(again, gone, "a closed file has a new handle");
        let (from, to) = part(1);
        let second = copy(cx, mine, &file.node, from, to);
        assert!(second.is_ok(), "the second half of the read");
        // Somebody else has it now, and the end of the read takes nothing from that one.
        let another = asked::is_open(cx, (&self.0, &session), &its, (wants.0, asked));
        let Ok(another) = another else {
            unreachable!("nobody has it any more")
        };
        let another = Object::File(another);
        another.one_more(&mut cx.at).expect("its first handle");
        drop(file);
        let sharing = Err(NtStatus::STATUS_SHARING_VIOLATION);
        assert_eq!(
            comes(cx),
            sharing,
            "the end of the read takes another one's place"
        );
        assert!(objects::let_go(cx, another).is_ok(), "it closes");
        assert_eq!(comes(cx), Ok(()), "all of them have closed it");
        Ok(())
    }
}
impl Shared for Asks {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Asks(Nt::new(kinds, at)?))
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
        let found = begins_at(cx, &mine, root.clone(), None).and_then(|mut here| {
            let refused = NtStatus::STATUS_OBJECT_NAME_INVALID;
            let mut name = OneName::NONE;
            let session = Session::new(&self.0, &mut cx.at)?;
            walks(cx, (&session, &mine), (&mut here, &mut name), path, refused)?;
            Ok(here)
        });
        let end = match (kind, found) {
            (b'u', Ok(its)) => {
                cx.process().end(&mut cx.at, Kill::Asked);
                let to = range(PLACE, 2 * its.path.letters() as usize).expect("a place");
                let from = (&its.node, its.listed.as_ref(), None);
                let end = goes_up(cx, &mine, from, its.path, to);
                let is_over = matches!(end, Err(Early::Dying));
                assert!(is_over, "all names are there, and nobody wants them");
                Err(StartError::Killed)
            }
            (b'o', Ok(its)) => {
                self.reads_and_closes(cx, &mine, its)?;
                // There is no program to begin after it.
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
/// The last handle closes a file, and not the last use of it.
#[test]
fn a_read_keeps_nobody_away() {
    alone("files::tests::a_read_keeps_nobody_away", || {
        assert_eq!(asks_for(b'o', "LONG", &[]), Some(StartError::Killed))
    })
}

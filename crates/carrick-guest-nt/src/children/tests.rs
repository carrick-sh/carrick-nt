//! What the copy of a list counts for, and that it goes back. And that a null in a list of handles counts as a step like any other.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty},
    memory::{Kept, Kind, Regions, put},
};
use carrick_arch::{PAGE, Pages, VaRange};
use carrick_kernel::{Kill, Kinds};
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_nt_abi::{GuestVa, PageKind, Protection};
use carrick_nt_payload::{Lie, Part, Region, Start, Stretch};
use carrick_sync::{At, Locked, Top};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::{vec, vec::Vec};

/// Where the caller has its list.
const AT: u64 = 0x10_0000;
/// How many have come to the end of their looks.
static DONE: AtomicU32 = AtomicU32::new(0);
struct Lists;
/// Many parts without a byte, so the list alone has several pages.
fn long() -> Vec<u8> {
    let at = UserVa::LOWEST;
    let start = Start {
        pc: at,
        sp: at,
        entry: at,
        thread: at,
        exceptions: at,
    };
    let parts: Vec<_> = (0..1000)
        .map(|nth| Part {
            pages: VaRange {
                start: UserVa::new(at.get() + nth * PAGE as u64).expect("in a program's half"),
                pages: Pages(1),
            },
            rights: None,
            begins: Some(Region::Own),
            bytes: Stretch::NOTHING,
            lie: Lie::InTheFile,
        })
        .collect();
    let mut all = vec![0; Image::len(&parts, &[]).expect("a length")];
    Image::write(start, &parts, &[], &mut all).expect("it has room");
    all
}
impl Shared for Lists {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Lists)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let all = long();
        let its = Bytes::<S>::pages_of(all.len());
        assert!(its >= Pages(8), "it isn't long");
        let pages = VaRange {
            start: UserVa::new(AT).expect("in a program's half"),
            pages: its,
        };
        let write = Protection::of(PageKind::Write);
        let regions = Kept::new(plenty(&mut cx.at)?);
        put(cx, &regions, (pages, write), Some(Kind::Own))?;
        let list = range(AT, all.len()).expect("in a program's half");
        let mut to = Transfer::new(&cx.space, list);
        let done = to.put_bytes(&mut cx.at, &cx.me, &all);
        done.unwrap_or_else(|_| panic!("there is memory"));
        let held = |cx: &Cx<'_, S>| cx.process().container().tally().held();
        let before = held(cx);
        let copy = copied(cx, list).unwrap_or_else(|_| panic!("it's a good list"));
        assert_eq!(copy.bytes.len(), all.len());
        assert_eq!(
            held(cx).0 - before.0,
            its.0,
            "the copy of a list counts for its container"
        );
        drop(copy);
        assert_eq!(held(cx), before, "a copy has gone, and still counts");
        // The same for one that is refused.
        let less = range(AT, all.len() - 1).expect("in a program's half");
        assert!(copied(cx, less).is_err(), "half of the last part is a part");
        assert_eq!(held(cx), before, "a refused copy still counts");
        // Nobody else gives back what the table of regions has.
        let last = regions.with(&mut cx.at, |its, _| {
            core::mem::replace(its, Regions::none())
        });
        drop(last);
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn a_copy_counts_for_its_container() {
    alone("children::tests::a_copy_counts_for_its_container", || {
        let mut all = Processes::of::<Lists>(1);
        all.start(&[]);
        assert_eq!(DONE.load(SeqCst), 1, "nobody looked");
        all.stop()
    })
}
/// It has been ended already, and then goes through a list of handles for a new program that has only nulls.
struct Nulls;
impl Shared for Nulls {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Nulls)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let pages = VaRange {
            start: UserVa::new(AT).expect("in a program's half"),
            pages: Pages(1),
        };
        let write = Protection::of(PageKind::Write);
        // Nobody has written there, so all of it is null.
        let regions = Kept::new(plenty(&mut cx.at)?);
        put(cx, &regions, (pages, write), Some(Kind::Own))?;
        let list = GuestVa::new(AT);
        let goes = |cx: &mut Cx<'_, S>, count| {
            let (ours, mut its) = (Locked::new(Handles::none()), Handles::none());
            let among = plenty(&mut cx.at)?;
            handles(cx, &ours, Along::Only { list, count }, (&mut its, &among))
        };
        assert!(goes(cx, 2).is_ok(), "null in a list means nothing");
        cx.process().end(&mut cx.at, Kill::Asked);
        for count in [1, 2] {
            let is_heard = matches!(goes(cx, count), Err(Early::Dying));
            assert!(is_heard, "a null in the list is a step like any other")
        }
        let last = regions.with(&mut cx.at, |its, _| {
            core::mem::replace(its, Regions::none())
        });
        drop(last);
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn a_null_is_a_step_like_any_other() {
    alone("children::tests::a_null_is_a_step_like_any_other", || {
        let mut all = Processes::of::<Nulls>(1);
        all.start(&[]);
        assert_eq!(DONE.load(SeqCst), 1, "nobody looked");
        all.stop()
    })
}

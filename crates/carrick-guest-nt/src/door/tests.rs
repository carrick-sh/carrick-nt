//! What no program can make happen for certain: there is no memory for a page of its buffer.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty},
    memory::{self, Kept, Kind, Regions},
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::{NoAccess, TakeError};
use carrick_nt_abi::{PageKind, Protection};
use carrick_sync::{At, Top};
use carrick_wire::StartError;
use std::vec::Vec;

const PLACE: u64 = 0x5000_0000;

struct Writes;
impl Shared for Writes {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Writes)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let (start, pages) = (UserVa::new(PLACE).expect("a place"), Pages(1));
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        let regions = Kept::new(plenty(&mut cx.at)?);
        memory::put(cx, &regions, there, Some(Kind::Own)).expect("there is room");
        let mut frames = Vec::new();
        while let Ok(frame) = <S as Sys>::memory().frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let room = has_room(cx, PLACE, 1);
        assert!(room.is_ok(), "nothing has come, and it needs memory");
        drop(frames);

        // Nobody has touched it, so it may be read, and there is nothing.
        let end = may_try_again(cx, start, Access::Read, TouchError::NoMemory);
        assert!(
            matches!(end, Err(Early::Dying)),
            "it looks again, and nothing has changed"
        );
        // That has ended the process. Had another thread changed the page in the meantime, this one could go on.
        let end = may_try_again(
            cx,
            start,
            Access::Read,
            TouchError::Fault(NoAccess::NotAllowed),
        );
        assert!(
            matches!(end, Err(Early::Dying)),
            "a thread that has been ended goes round"
        );

        let mut frames = Vec::new();
        while let Ok(frame) = <S as Sys>::memory().frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let end = probe(cx, PLACE, 1);
        assert!(matches!(end, Err(Early::Dying)), "the whole way");
        drop(frames);
        regions.with(&mut cx.at, |all, _| *all = Regions::none());
        Ok(())
    }
}
#[test]
fn a_buffer_without_memory() {
    alone("door::tests::a_buffer_without_memory", || {
        let mut all = Processes::of::<Writes>(1);
        all.start(&[]);
        all.stop()
    })
}
/// Whoever started the programs lets them have only so many threads and processes. One more is refused, and the program goes on.
#[test]
fn one_too_many_is_told_so() {
    for why in [Early::from(NoFork::TooMany), Early::from(NoThread::TooMany)] {
        let Early::Refused(why) = why else {
            panic!("the program doesn't hear of it")
        };
        assert_eq!(why.as_u32(), 0xc000_0044);
        let told = carrick_nt_abi::Win32Error::told_for(why);
        assert_eq!(told.as_u32(), 1816)
    }
}

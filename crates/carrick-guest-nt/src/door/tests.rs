//! What no program can make happen for certain: there is no memory for a page of its buffer.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    memory::{self, Kept, Kind, Regions},
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::{NoAccess, TakeError};
use carrick_nt_abi::{PageKind, Protection};
use carrick_sync::{At, Locked, Top};
use carrick_wire::StartError;
use std::vec::Vec;

const PLACE: u64 = 0x5000_0000;

/// One process, so its regions may as well be here.
struct Writes(Kept<S>);
impl Shared for Writes {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Writes(Locked::new(Regions::none())))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let (start, pages) = (UserVa::new(PLACE).expect("a place"), Pages(1));
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        memory::put(cx, &self.0, there, Some(Kind::Own)).expect("there is room");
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
        self.0.with(&mut cx.at, |all, _| *all = Regions::none());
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

//! A count that is small, and what no program can make happen for certain: there is room for a record, and no memory.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    nt::Nt,
    objects::Room,
};
use carrick_kernel::{Cx, Kinds};
use carrick_ladder::alone::alone;
use carrick_sync::Top;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::vec::Vec;

const COUNTS: u8 = 0;
const FINDS_NO_MEMORY: u8 = 1;
/// How many have come to the end of their looks.
static DONE: AtomicU32 = AtomicU32::new(0);

struct OneCount(Nt<S>);
fn now(its: &Budget<S>) -> u64 {
    its.taken.load(Relaxed)
}
impl OneCount {
    fn new_one(&'static self, cx: &mut Cx<'_, S>, most: u32) -> Result<Ref<Budget<S>>, TakeError> {
        let its = Budget::new(Amount::of(most));
        Ref::new(&mut cx.at, &self.0.budgets, its)
    }
    fn counts(&'static self, cx: &mut Cx<'_, S>) -> Result<(), TakeError> {
        let its = self.new_one(cx, 4)?;
        let [two, one, last] =
            [2, 1, 1].map(|some| Budget::takes(&its, Amount::of(some)).expect("there is room"));
        assert_eq!(now(&its), 4);
        assert!(Budget::takes(&its, Amount::ONE).is_err(), "it's full");
        assert!(Budget::takes(&its, Amount::NONE).is_ok(), "that is nothing");
        drop(one);
        assert_eq!(now(&its), 3, "one has gone");
        let more = Budget::takes(&its, Amount::of(2));
        assert!(more.is_err(), "there is room for one of two");
        assert_eq!(now(&its), 3, "it's all of them or none");
        let one = Budget::takes(&its, Amount::ONE);
        assert!(one.is_ok(), "the place of one that has gone");
        let too_many = Budget::takes(&its, Amount(u64::MAX));
        assert!(too_many.is_err(), "more than there are numbers");
        drop((two, one, last));
        assert_eq!(now(&its), 0, "all have gone");
        Ok(())
    }
    fn finds_no_memory(&'static self, cx: &mut Cx<'_, S>) -> Result<(), TakeError> {
        let its = self.new_one(cx, 1 << 20)?;
        let mut frames = Vec::new();
        while let Ok(frame) = <S as Sys>::memory().frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let mut rooms = Vec::new();
        let why = loop {
            match Room::<S>::new(&mut cx.at, &its) {
                Ok(room) => rooms.push(room),
                Err(why) => break why,
            }
        };
        assert!(matches!(why, NoRecord::Take(TakeError::NoMemory)));
        assert_eq!(now(&its), rooms.len() as u64, "one that never was counts");
        drop((rooms, frames));
        assert_eq!(now(&its), 0, "all have gone");
        Ok(())
    }
}
impl Shared for OneCount {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at).map(OneCount)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        match what {
            [COUNTS] => self.counts(cx)?,
            [FINDS_NO_MEMORY] => self.finds_no_memory(cx)?,
            _ => unreachable!("no such byte"),
        }
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn a_count_is_exact() {
    alone("budget::tests::a_count_is_exact", || {
        let mut all = Processes::of::<OneCount>(1);
        all.start(&[COUNTS]);
        all.start(&[FINDS_NO_MEMORY]);
        assert_eq!(DONE.load(SeqCst), 2, "nobody looked");
        all.stop()
    })
}

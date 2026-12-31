//! Sleeps on an address that meet something else: a stop, and another program. Each process does one thing, and the next one starts once all others sleep or have gone. So
//! a test decides every order.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty},
    memory::{self, Kept, Kind, Regions},
    regs::Parts,
    stops::{Question, Starts, Wish},
};
use carrick_arch::{Pages, VaRange};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::{Pool, Ref, TakeError};
use carrick_nt_abi::{PageKind, Protection};
use carrick_sync::{Locked, ObjectL};
use carrick_wire::StartError;
use core::slice::from_ref;
use std::{sync::Mutex, vec::Vec};

const SLEEPS: u8 = 0;
const SUSPENDS: u8 = 1;
const WAKES_THAT_ONE: u8 = 2;
const LETS_GO: u8 = 3;
/// It wakes whoever sleeps at the same address in its own memory.
const WAKES_ITS_OWN: u8 = 4;
/// It wants to know the registers of the one that sleeps.
const ASKS: u8 = 5;
/// The same, but the one that sleeps is woken before it can run.
const ASKS_AND_WAKES: u8 = 6;
/// It's suspended too, before it's asked.
const SUSPENDS_ASKS_AND_WAKES: u8 = 7;
const PLACE: u64 = 0x5000_0000;

struct Sleep {
    watchers: Watchers<S>,
    /// The one that sleeps.
    its: Stops<S>,
    place: Locked<Sleeps, ObjectL, S>,
    questions: Pool<Question<S>>,
}
/// Where it does.
struct Sleeps(Option<Place>);
impl carrick_sync::Law for Sleeps {
    fn settle<L: carrick_sync::Level>(&mut self, _: &mut At<'_, L>) {}
}
/// Those that have come to their end.
static DONE: Mutex<Vec<u8>> = Mutex::new(Vec::new());
fn done() -> Vec<u8> {
    core::mem::take(&mut *DONE.lock().expect("nobody failed"))
}
impl Shared for Sleep {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Sleep {
            watchers: Watchers::new(kinds, at)?,
            its: Stops::new(Starts::AtOnce),
            place: Locked::new(Sleeps(None)),
            questions: Pool::new::<S>(),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [what] = what else {
            return Err(StartError::BadProgram);
        };
        let at = UserVa::new(PLACE).expect("a place");
        let its_own = Place::of(cx, at);
        let that_one = self.place.with(&mut cx.at, |its, _| its.0);
        match *what {
            SLEEPS => {
                self.place.with(&mut cx.at, |its, _| its.0 = Some(its_own));
                self.sleeps(cx, at)
            }
            SUSPENDS => {
                let before = self.its.stop(&mut cx.at);
                assert!(before.is_ok(), "nobody can suspend it")
            }
            LETS_GO => {
                let _: crate::stops::Count = self.its.let_go(&mut cx.at);
            }
            WAKES_THAT_ONE => {
                let place = that_one.expect("somebody sleeps");
                self.watchers.wake(cx, place, HowMany::ONE)
            }
            ASKS => {
                let mine = Stops::new(Starts::AtOnce);
                let thread = cx.thread();
                mine.runs(&mut cx.at, thread);
                let new = || Question::new(Wish::Tell, Parts::ALL);
                let question = Ref::made(&mut cx.at, &self.questions, new, |_| ());
                let question = question.expect("room for a question");
                let answer = self.its.asks(cx, &mine, &question);
                assert!(answer.is_ok(), "it doesn't answer");
                mine.has_ended(&mut cx.at)
            }
            ASKS_AND_WAKES | SUSPENDS_ASKS_AND_WAKES => {
                let mine = Stops::new(Starts::AtOnce);
                let thread = cx.thread();
                mine.runs(&mut cx.at, thread);
                let new = || Question::new(Wish::Tell, Parts::ALL);
                let question = Ref::made(&mut cx.at, &self.questions, new, |_| ());
                let question = question.expect("room for a question");
                if *what == SUSPENDS_ASKS_AND_WAKES {
                    assert!(self.its.stop(&mut cx.at).is_ok(), "nobody can suspend it")
                }
                // There is one CPU, and it's this process's until it waits for the answer.
                let is_asked = self.its.is_asked(cx, &mine, &question);
                assert!(is_asked.is_ok(), "nobody can ask it");
                let place = that_one.expect("somebody sleeps");
                self.watchers.wake(cx, place, HowMany::ONE);
                let answer = self.its.hears(cx, &mine, &question);
                assert!(answer.is_ok(), "it never answers");
                mine.has_ended(&mut cx.at)
            }
            WAKES_ITS_OWN => self.watchers.wake(cx, its_own, HowMany::ALL),
            _ => unreachable!("no such byte"),
        }
        DONE.lock().expect("nobody failed").push(*what);
        Ok(())
    }
}
impl Sleep {
    fn sleeps(&self, cx: &mut Cx<'_, S>, at: UserVa) {
        let regions: Kept<S> = Kept::new(plenty(&mut cx.at).expect("there is memory"));
        let (start, pages) = (at, Pages(1));
        let there = (VaRange { start, pages }, Protection::of(PageKind::Write));
        memory::put(cx, &regions, there, Some(Kind::Own)).expect("there is room");
        let thread = cx.thread();
        self.its.runs(&mut cx.at, thread);
        let width = Width::of(4).expect("a width");
        let value = Value::new(PLACE, 0, width).expect("a place");
        let slept = self.watchers.watch(cx, &self.its, &value, Limit::Never);
        assert!(slept.is_ok(), "nobody has killed it");
        self.its.has_ended(&mut cx.at);
        regions.with(&mut cx.at, |all, _| *all = Regions::none())
    }
}
#[test]
fn a_wake_stays_in_its_program() {
    alone("watches::tests::a_wake_stays_in_its_program", || {
        let mut all = Processes::of::<Sleep>(1);
        all.start(from_ref(&SLEEPS));
        assert!(done().is_empty(), "it doesn't sleep");
        all.start(from_ref(&WAKES_ITS_OWN));
        assert_eq!(done(), [WAKES_ITS_OWN], "somebody else has woken it");
        all.start(from_ref(&WAKES_THAT_ONE));
        assert_eq!(done().len(), 2, "nobody has woken it");
        all.stop()
    })
}
/// A thread that is suspended sleeps on in its place, so the wake is its own.
#[test]
fn a_suspended_thread_misses_no_wake() {
    alone("watches::tests::a_suspended_thread_misses_no_wake", || {
        let mut all = Processes::of::<Sleep>(1);
        all.start(from_ref(&SLEEPS));
        all.start(from_ref(&SUSPENDS));
        all.start(from_ref(&WAKES_THAT_ONE));
        assert_eq!(
            done(),
            [SUSPENDS, WAKES_THAT_ONE],
            "it runs, and is suspended"
        );
        all.start(from_ref(&LETS_GO));
        let mut done = done();
        done.sort_unstable();
        assert_eq!(done, [SLEEPS, LETS_GO], "its wake is lost");
        all.stop()
    })
}
/// To answer, a thread has to leave the queue, and a wake may pass it then. So it comes back without one, and whoever has called looks again.
#[test]
fn who_is_asked_misses_no_wake() {
    alone("watches::tests::who_is_asked_misses_no_wake", || {
        let mut all = Processes::of::<Sleep>(1);
        all.start(from_ref(&SLEEPS));
        all.start(from_ref(&ASKS));
        let mut done = done();
        done.sort_unstable();
        assert_eq!(done, [SLEEPS, ASKS], "its wake is lost");
        all.stop()
    })
}
/// The wake is there as the thread leaves the queue to answer. It takes that, and answers all the same.
#[test]
fn a_wake_hides_no_question() {
    alone("watches::tests::a_wake_hides_no_question", || {
        let mut all = Processes::of::<Sleep>(1);
        all.start(from_ref(&SLEEPS));
        all.start(from_ref(&ASKS_AND_WAKES));
        let mut done = done();
        done.sort_unstable();
        assert_eq!(done, [SLEEPS, ASKS_AND_WAKES], "one of them never ends");
        all.stop()
    })
}
/// The same with a thread that is suspended. It answers, and stands still until somebody lets it go on.
#[test]
fn a_wake_hides_no_stop() {
    alone("watches::tests::a_wake_hides_no_stop", || {
        let mut all = Processes::of::<Sleep>(1);
        all.start(from_ref(&SLEEPS));
        all.start(from_ref(&SUSPENDS_ASKS_AND_WAKES));
        let before = done();
        assert_eq!(
            before,
            [SUSPENDS_ASKS_AND_WAKES],
            "a suspended thread runs on"
        );
        all.start(from_ref(&LETS_GO));
        let mut done = done();
        done.sort_unstable();
        assert_eq!(done, [SLEEPS, LETS_GO], "it stands still for good");
        all.stop()
    })
}

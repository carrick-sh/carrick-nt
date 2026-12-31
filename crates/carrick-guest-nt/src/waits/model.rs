//! A semaphore and a mutex, taken through the orders in which a few threads can use them, by loom. Its lock is loom's.
//!
//! The core's gate can't be used under loom from outside carrick. So there is one here that does what a gate promises: whoever may go does so in the hold
//! that lets them, the first ones first, and it asks nobody once the state says that it's over. After each hold it looks at all who wait.
extern crate std;
use super::*;
use crate::{
    mutexes::{GotWith, MutexWith},
    semaphores::{Holds, gives, is_all_there},
};
use loom::{
    model::Builder,
    sync::{Condvar, Mutex as Lock},
    thread,
};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    vec::Vec,
};

/// What the gate asks of a state, as [`State`] has it.
trait Rule: Send + 'static {
    type Got: Send;
    /// So many go in one hold at most.
    const MOST: usize;
    fn ready(&self, who: ThreadNr) -> bool;
    fn is_over(&self) -> bool;
    fn take(&mut self, who: ThreadNr) -> Self::Got;
}
impl Rule for Counts {
    type Got = ();
    const MOST: usize = Counts::IN_ONE_HOLD as usize;
    fn ready(&self, _: ThreadNr) -> bool {
        self.lets_go()
    }
    fn is_over(&self) -> bool {
        Counts::is_over(self)
    }
    fn take(&mut self, _: ThreadNr) {
        self.takes_one()
    }
}
type AMutex = MutexWith<()>;
impl Rule for AMutex {
    type Got = GotWith<()>;
    const MOST: usize = 1;
    fn ready(&self, who: ThreadNr) -> bool {
        self.may_have(who)
    }
    fn is_over(&self) -> bool {
        MutexWith::is_over(self)
    }
    fn take(&mut self, who: ThreadNr) -> GotWith<()> {
        self.goes_to(who)
    }
}
struct Gate<T: Rule> {
    its: Lock<Line<T>>,
    wakes: Condvar,
}
struct Line<T: Rule> {
    state: T,
    sleep: VecDeque<ThreadNr>,
    awake: BTreeMap<ThreadNr, T::Got>,
}
impl<T: Rule> Line<T> {
    fn settle(&mut self) {
        let mut gone = 0;
        while !self.state.is_over()
            && let Some(nth) = self.sleep.iter().position(|who| self.state.ready(*who))
        {
            assert_eq!(nth, 0, "somebody passes the first one");
            let who = self.sleep.pop_front().expect("it's the first");
            let got = self.state.take(who);
            self.awake.insert(who, got);
            gone += 1
        }
        assert!(gone <= T::MOST, "too many go in one hold");
        let overlooked = self.sleep.iter().any(|who| self.state.ready(*who));
        assert!(!overlooked, "somebody waits for what is there")
    }
}
impl<T: Rule> Gate<T> {
    fn new(state: T, sleep: &[ThreadNr]) -> Arc<Self> {
        let its = Line {
            state,
            sleep: sleep.iter().copied().collect(),
            awake: BTreeMap::new(),
        };
        Arc::new(Gate {
            its: Lock::new(its),
            wakes: Condvar::new(),
        })
    }
    fn hold<R>(&self, run: impl FnOnce(&mut T) -> R) -> R {
        let mut line = self.its.lock().expect("nobody fails");
        let its = run(&mut line.state);
        line.settle();
        self.wakes.notify_all();
        its
    }
    fn looks(&self, who: ThreadNr) -> Option<T::Got> {
        let mut line = self.its.lock().expect("nobody fails");
        line.state.ready(who).then(|| line.state.take(who))
    }
    /// Until it's let go. It may stand in the queue already.
    fn waits(&self, who: ThreadNr) -> T::Got {
        let mut line = self.its.lock().expect("nobody fails");
        let stands = line.sleep.contains(&who) || line.awake.contains_key(&who);
        if !stands {
            if line.state.ready(who) {
                return line.state.take(who);
            }
            line.sleep.push_back(who)
        }
        loop {
            if let Some(got) = line.awake.remove(&who) {
                return got;
            }
            line = self.wakes.wait(line).expect("nobody fails")
        }
    }
}
/// A thread at a semaphore. It may have been killed already.
struct At<'a>(&'a Gate<Counts>, Result<(), Killed>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Killed;
impl Holds for At<'_> {
    type Dying = Killed;
    fn with<R>(&mut self, run: impl FnOnce(&mut Counts) -> R) -> R {
        self.0.hold(run)
    }
    fn pauses(&mut self) -> Result<(), Killed> {
        thread::yield_now();
        self.1
    }
}
impl Gate<Counts> {
    fn gives(&self, more: i32) -> Result<u32, Unsaid<Killed>> {
        gives(&mut At(self, Ok(())), more)
    }
    /// As `waits` begins.
    fn helps(&self) {
        assert_eq!(is_all_there(&mut At(self, Ok(()))), Ok(()))
    }
    /// How many are left, once nobody gives any more.
    fn left(&self) -> usize {
        (0..).take_while(|_| self.looks(who(9)).is_some()).count()
    }
}
fn who(nth: usize) -> ThreadNr {
    (0..nth)
        .try_fold(ThreadNr::FIRST, |nr, _| carrick_wire::InARow::after(nr))
        .expect("there are more")
}
fn none_of(most: i32) -> Counts {
    Counts::of(0, most).expect("none is left")
}
/// With so many switches between threads at most.
fn in_every_order(run: impl Fn() + Send + Sync + 'static) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(4);
    builder.check(run)
}
/// One sleeps, two give, and one more comes. All that was given is there in the end, and nobody has passed the first.
#[test]
fn two_give_while_somebody_comes() {
    in_every_order(|| {
        let gate = Gate::new(none_of(4), &[who(1)]);
        let others = [2, 1].map(|more| {
            let its = gate.clone();
            thread::spawn(move || its.gives(more))
        });
        gate.helps();
        gate.waits(who(2));
        gate.waits(who(1));
        for other in others {
            let heard = other.join().expect("it hasn't failed");
            assert!(
                heard.is_ok_and(|before| before <= 2),
                "there is room for all"
            )
        }
        assert_eq!(gate.left(), 1, "three were given, and two went")
    })
}
/// Two sleep, and two threads give as many as there may be. After the first gift nobody waits and nothing is left, so there is room for the second.
#[test]
fn a_gift_on_its_way_takes_no_room() {
    in_every_order(|| {
        let gate = Gate::new(none_of(2), &[who(1), who(2)]);
        let other = thread::spawn({
            let gate = gate.clone();
            move || gate.gives(2)
        });
        let both = [gate.gives(2), other.join().expect("it hasn't failed")];
        assert_eq!(both, [Ok(0); 2], "there was room for both");
        for nth in [1, 2] {
            gate.waits(who(nth))
        }
        assert_eq!(gate.left(), 2, "the second gift is there")
    })
}
/// The same with one that sleeps: there is no room for the second gift, whoever gives it.
#[test]
fn a_gift_on_its_way_counts() {
    in_every_order(|| {
        let gate = Gate::new(none_of(2), &[who(1)]);
        let other = thread::spawn({
            let gate = gate.clone();
            move || gate.gives(2)
        });
        let both = [gate.gives(2), other.join().expect("it hasn't failed")];
        let too_many = Err(Unsaid::Refused(NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED));
        assert!(
            both.contains(&Ok(0)) && both.contains(&too_many),
            "{both:?}"
        );
        gate.waits(who(1));
        assert_eq!(gate.left(), 1, "one gift is there")
    })
}
/// Whoever gives is killed at its first pause. All who sleep go all the same.
#[test]
fn a_killed_thread_gives_all_of_it() {
    in_every_order(|| {
        let gate = Gate::new(none_of(3), &[who(1), who(2)]);
        let other = thread::spawn({
            let gate = gate.clone();
            move || gives(&mut At(&gate, Err(Killed)), 3)
        });
        gate.waits(who(1));
        let heard = other.join().expect("it hasn't failed");
        assert_eq!(heard, Err(Unsaid::Dying(Killed)), "it was killed");
        assert_eq!(gate.left(), 1, "some never came")
    })
}
/// A thread was let go, so it knows that somebody has given more. It looks for the next one, and that is there.
#[test]
fn whoever_was_let_go_finds_the_rest() {
    in_every_order(|| {
        let gate = Gate::new(none_of(2), &[who(1)]);
        let other = thread::spawn({
            let gate = gate.clone();
            move || gate.gives(2)
        });
        gate.waits(who(1));
        gate.helps();
        assert!(gate.looks(who(1)).is_some(), "the second one is missing");
        let heard = other.join().expect("it hasn't failed");
        assert_eq!(heard, Ok(0));
        assert_eq!(gate.left(), 0)
    })
}
/// The owner ends while two sleep and a third one comes. Each gets the mutex once, and only the first one hears of the end.
#[test]
fn an_owner_ends_while_somebody_comes() {
    in_every_order(|| {
        let (mutex, entry) = AMutex::new((), Some(who(0)));
        assert_eq!(entry, Some(()));
        let gate = Gate::new(mutex, &[who(1), who(2)]);
        let others = [2, 3].map(|nth| {
            let gate = gate.clone();
            thread::spawn(move || has_it_once(&gate, who(nth)))
        });
        gate.hold(|its| its.is_free((), LastOwner::HasEnded));
        assert_eq!(
            has_it_once(&gate, who(1)),
            LastOwner::HasEnded,
            "nobody told the first one"
        );
        let heard: Vec<_> = others
            .into_iter()
            .map(|other| other.join().expect("it hasn't failed"))
            .collect();
        assert_eq!(heard, [LastOwner::LetItGo; 2], "only one hears it")
    })
}
fn has_it_once(gate: &Gate<AMutex>, me: ThreadNr) -> LastOwner {
    let GotWith::Mutex((), last) = gate.waits(me) else {
        panic!("it didn't have it before")
    };
    assert_eq!(gate.hold(|its| its.lets_go_once(me)), Ok(true));
    gate.hold(|its| its.is_free((), LastOwner::LetItGo));
    last
}

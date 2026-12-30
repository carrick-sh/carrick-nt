//! All three, taken through the orders in which a few threads can use them, by loom. The words are loom's, and so is the place where threads sleep.
extern crate std;
use super::*;
use loom::{
    model::Builder,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
    sync::{Condvar, Mutex},
    thread,
};
use std::{sync::Arc, vec::Vec};

/// No model has more threads.
const MOST: usize = 4;
/// The kernel's queue for one address. Who came first is woken first, and a thread looks at the word in the same hold that puts it there.
pub(crate) struct Queue {
    hold: Mutex<State>,
    sleepers: [Condvar; MOST],
}
#[derive(Default)]
struct State {
    sleeping: Vec<usize>,
    out: [Option<Awake>; MOST],
    /// Whose time is over. That stays so, whether it sleeps already or not.
    over: [bool; MOST],
}
impl Queue {
    pub(crate) fn new() -> Queue {
        Queue {
            hold: Mutex::new(State::default()),
            sleepers: [(); MOST].map(|_| Condvar::new()),
        }
    }
    /// Goes on once somebody sleeps here.
    pub(crate) fn waits_for_a_sleeper(&self) {
        while self.hold.lock().expect("nobody fails").sleeping.is_empty() {
            thread::yield_now()
        }
    }
    /// Those come out who are among the first `most` and for whom `whom` says so.
    fn comes_out(&self, most: usize, how: Awake, whom: impl Fn(usize) -> bool) {
        let mut hold = self.hold.lock().expect("nobody fails");
        let State { sleeping, out, .. } = &mut *hold;
        let mut left = most;
        sleeping.retain(|&one| {
            let goes = left != 0 && whom(one);
            if goes {
                left -= 1;
                out[one] = Some(how);
                self.sleepers[one].notify_one()
            }
            !goes
        })
    }
    /// The time of this one is over.
    fn is_late(&self, one: usize) {
        self.hold.lock().expect("nobody fails").over[one] = true;
        self.comes_out(1, Awake::IsLate, |its| its == one)
    }
}
/// A thread, as the kernel knows it.
pub(crate) struct Its<'a>(pub(crate) usize, pub(crate) &'a Queue);
impl Naps<AtomicU64> for Its<'_> {
    fn naps(&self, at: &AtomicU64, was: u32, _: Patience) -> Awake {
        let Its(me, queue) = *self;
        let mut hold = queue.hold.lock().expect("nobody fails");
        if low_half(at.now()) != was {
            return Awake::LooksAgain;
        }
        if hold.over[me] {
            return Awake::IsLate;
        }
        hold.sleeping.push(me);
        loop {
            if let Some(how) = hold.out[me].take() {
                return how;
            }
            hold = queue.sleepers[me].wait(hold).expect("nobody fails")
        }
    }
    fn wakes(&self, _: &AtomicU64, whom: Wakes) {
        let most = match whom {
            Wakes::One => 1,
            Wakes::All => MOST,
        };
        self.1.comes_out(most, Awake::LooksAgain, |_| true)
    }
}
struct Shared {
    lock: SmallLock<AtomicU64>,
    condition: Condition<AtomicU64>,
    once: Once<AtomicU64>,
    /// One for each of the three: they have three addresses.
    queues: [Queue; 3],
    /// Only whoever has the lock alone writes it, and never in one step.
    count: AtomicU32,
}
impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared {
            lock: SmallLock::default(),
            condition: Condition::default(),
            once: Once::default(),
            queues: [(); 3].map(|_| Queue::new()),
            count: AtomicU32::new(0),
        })
    }
    fn at_the_lock(&self, me: usize) -> Its<'_> {
        Its(me, &self.queues[0])
    }
    fn at_the_condition(&self, me: usize) -> Its<'_> {
        Its(me, &self.queues[1])
    }
    fn at_the_work(&self, me: usize) -> Its<'_> {
        Its(me, &self.queues[2])
    }
    fn alone<R>(&self, me: usize, does: impl FnOnce() -> R) -> R {
        self.lock.takes_alone(&self.at_the_lock(me));
        let its = does();
        self.lock.gives_alone(&self.at_the_lock(me));
        its
    }
    fn counts(&self) {
        let was = self.count.load(Relaxed);
        self.count.store(was + 1, Relaxed)
    }
    fn sleeps(&self, me: usize) -> Awake {
        let lock = self.at_the_lock(me);
        let lock = Alone(&self.lock, &lock);
        let kernel = self.at_the_condition(me);
        self.condition.sleeps(&lock, Patience::FOR_EVER, &kernel)
    }
    /// Until the count is so high.
    fn waits_for(&self, me: usize, count: u32) {
        self.alone(me, || {
            while self.count.load(Relaxed) < count {
                self.sleeps(me);
            }
        })
    }
    fn wakes(&self, me: usize, whom: Wakes) {
        self.condition.wakes(whom, &self.at_the_condition(me))
    }
    fn is_as_new(&self) {
        assert_eq!(self.lock.0.now(), 0, "the lock isn't as at the beginning");
        let left = self.condition.0.now();
        assert_eq!(left, 0, "the condition isn't as at the beginning")
    }
}
/// The first thread does the last of `each` itself.
fn threads(preemptions: usize, each: &'static [fn(usize, &Shared)], ends: fn(&Shared)) {
    threads_after(|_| (), preemptions, each, ends)
}
/// The same, and something happens before the first of them comes.
fn threads_after(
    begins: fn(&Shared),
    preemptions: usize,
    each: &'static [fn(usize, &Shared)],
    ends: fn(&Shared),
) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(preemptions);
    builder.check(move || {
        let all = Shared::new();
        begins(&all);
        let (last, others) = each.split_last().expect("there is one");
        let others: Vec<_> = (1..)
            .zip(others)
            .map(|(me, does)| {
                let all = all.clone();
                thread::spawn(move || does(me, &all))
            })
            .collect();
        last(0, &all);
        for other in others {
            other.join().expect("it ends")
        }
        ends(&all)
    })
}
fn has_it_alone(me: usize, all: &Shared) {
    all.alone(me, || all.counts())
}
/// While it shares the lock, nobody changes the count.
fn shares_it(me: usize, all: &Shared) {
    all.lock.takes_shared(&all.at_the_lock(me));
    let before = all.count.load(Relaxed);
    thread::yield_now();
    let after = all.count.load(Relaxed);
    all.lock.gives_shared(&all.at_the_lock(me));
    assert_eq!(before, after, "somebody has it alone, and it's shared")
}
#[test]
fn one_has_a_lock_alone_or_all_share_it() {
    threads(2, &[has_it_alone, shares_it, has_it_alone], |all| {
        assert_eq!(all.count.load(Relaxed), 2, "two had it alone");
        all.is_as_new()
    })
}
/// Two share it, and a third one that wants it alone waits until both have given it back. Then two wait at once.
#[test]
fn the_last_one_wakes_all_that_wait() {
    threads(2, &[shares_it, shares_it, has_it_alone], Shared::is_as_new)
}
/// So many have come to wait that the count begins again with the next one. The bits below it say the same as before, and nobody sleeps on.
#[test]
fn the_count_of_those_who_wait_begins_again() {
    /// The count has all its bits, and one shares the lock.
    fn is_full(all: &Shared) {
        all.lock.takes_shared(&all.at_the_lock(0));
        let its = all.lock.0.now();
        all.lock.0.is(its | u64::from(u32::MAX) << 32)
    }
    fn gives_it_back(me: usize, all: &Shared) {
        all.lock.gives_shared(&all.at_the_lock(me))
    }
    let each = &[has_it_alone, shares_it, gives_it_back];
    threads_after(is_full, 2, each, Shared::is_as_new)
}

fn waits_for_one(me: usize, all: &Shared) {
    all.waits_for(me, 1)
}
/// The wake comes after the change, and nobody has the lock then. The other one can be anywhere between giving back the lock and its sleep.
#[test]
fn a_wake_before_the_sleep_isnt_lost() {
    fn changes(me: usize, all: &Shared) {
        all.alone(me, || all.counts());
        all.wakes(me, Wakes::One)
    }
    threads(3, &[waits_for_one, changes], Shared::is_as_new)
}
/// It waits once. If it was woken, or came too late to wait, it says so to the next one.
fn waits_a_while(me: usize, all: &Shared) {
    let how = all.alone(me, || {
        (all.count.load(Relaxed) == 0).then(|| all.sleeps(me))
    });
    if how != Some(Awake::IsLate) {
        all.wakes(me, Wakes::One)
    }
}
/// Two wait, and the time of the first one is over before a wake comes. If it says that it was late, it took no wake. So the one wake that comes is for the other one.
#[test]
fn a_wake_isnt_for_one_that_is_late() {
    fn is_late_and_wakes(me: usize, all: &Shared) {
        let late = &all.queues[1];
        all.alone(me, || all.counts());
        late.is_late(1);
        all.wakes(me, Wakes::One)
    }
    let each = &[waits_a_while, waits_for_one, is_late_and_wakes];
    threads(2, each, Shared::is_as_new)
}
/// The same, and its time is over at any moment: also between a wake's new number and its call of the kernel.
#[test]
fn a_time_that_ends_meets_a_wake() {
    fn is_late(_: usize, all: &Shared) {
        all.queues[1].is_late(1)
    }
    fn changes(me: usize, all: &Shared) {
        all.alone(me, || all.counts());
        all.wakes(me, Wakes::One)
    }
    let each = &[waits_a_while, waits_for_one, is_late, changes];
    threads(1, each, Shared::is_as_new)
}
/// Two share the lock and sleep. One wake for all lets both look again.
#[test]
fn a_wake_for_all_is_for_those_who_share_too() {
    fn waits(me: usize, all: &Shared) {
        let (lock, kernel) = (all.at_the_lock(me), all.at_the_condition(me));
        all.lock.takes_shared(&lock);
        while all.count.load(Relaxed) == 0 {
            let lock = Shares(&all.lock, &lock);
            all.condition.sleeps(&lock, Patience::FOR_EVER, &kernel);
        }
        all.lock.gives_shared(&lock)
    }
    fn changes(me: usize, all: &Shared) {
        all.alone(me, || all.counts());
        all.wakes(me, Wakes::All)
    }
    threads(2, &[waits, waits, changes], Shared::is_as_new)
}
/// One comes out as the last one, and the other one comes in for the next round. The condition is empty between the two, or it isn't.
#[test]
fn the_last_of_a_round_meets_the_first_of_the_next() {
    fn changes(me: usize, all: &Shared) {
        all.alone(me, || all.counts());
        all.wakes(me, Wakes::All)
    }
    fn changes_and_waits(me: usize, all: &Shared) {
        changes(me, all);
        all.waits_for(me, 2)
    }
    let each = &[waits_for_one, changes, changes_and_waits];
    threads(1, each, Shared::is_as_new)
}

const RESULT: u64 = 0x40;
/// The first one that does it says that it has failed. It wants it done all the same, and begins again like all others.
fn wants_it_done(me: usize, all: &Shared) {
    let kernel = all.at_the_work(me);
    loop {
        match all.once.begins(Flags::NONE, &kernel) {
            Ok(Begins::IsDone(result)) => return assert_eq!(result, RESULT, "nobody has done it"),
            Ok(Begins::Itself) => {
                all.counts();
                let has_failed = all.count.load(Relaxed) == 1;
                let (how, result) = if has_failed {
                    (Flags::FAILED, 0)
                } else {
                    (Flags::NONE, RESULT)
                };
                let done = all.once.ends(how, result, &kernel);
                assert_eq!(done, Ok(()), "nobody else can end it")
            }
            Err(_) => unreachable!("nobody has a flag"),
        }
    }
}
#[test]
fn work_is_done_once() {
    threads(1, &[wants_it_done, wants_it_done, wants_it_done], |all| {
        assert_eq!(all.count.load(Relaxed), 2, "it was done more than once")
    })
}

/// Two threads add an entry each while a third one takes all there are. Whoever is taken leads to the one that was there before it.
#[test]
fn no_entry_is_lost_and_none_comes_twice() {
    Builder::new().check(|| {
        let list = Arc::new(Chain::<AtomicU64>::default());
        // The entries 1 and 2 have their next one here.
        const NOWHERE: u64 = 99;
        let next = Arc::new([(); 3].map(|()| AtomicU64::new(NOWHERE)));
        let both = [1u64, 2].map(|new| {
            let (list, next) = (list.clone(), next.clone());
            thread::spawn(move || list.adds(new, |to| next[new as usize].store(to, Relaxed)))
        });
        let all_from = |mut at: u64| {
            let mut all = Vec::new();
            while at != 0 {
                all.push(at);
                at = next[at as usize].load(Relaxed);
                assert_ne!(at, NOWHERE, "an entry leads nowhere yet");
            }
            all
        };
        let mut found = all_from(list.takes_all());
        for one in both {
            one.join().expect("it adds one");
        }
        found.extend(all_from(list.takes_all()));
        found.sort_unstable();
        assert_eq!(found, [1, 2], "each comes once");
    })
}

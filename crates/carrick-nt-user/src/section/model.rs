//! The lock itself, taken through every order in which a few threads can use it, by loom. The words are loom's, and so is the place where threads sleep.
extern crate std;
use super::*;
use loom::{
    model::Builder,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
    sync::{Condvar, Mutex},
    thread,
};
use std::{sync::Arc, vec::Vec};

type Its = Section<AtomicU32, AtomicU64>;
/// The kernel's queue for this one address: who came first is woken first. A thread looks at the word in the same hold that puts it there.
struct Queue {
    /// Whether the next sleeper comes back for no reason.
    hold: Mutex<bool>,
    sleepers: Condvar,
}
impl Sleeps<AtomicU64> for Queue {
    fn sleeps(&self, at: &AtomicU64, was: u64) {
        let mut hold = self.hold.lock().expect("nobody fails");
        if at.now() == was && !core::mem::take(&mut *hold) {
            drop(self.sleepers.wait(hold).expect("nobody fails"))
        }
    }
    fn wakes_one(&self, _: &AtomicU64) {
        let _hold = self.hold.lock().expect("nobody fails");
        self.sleepers.notify_one()
    }
}
struct Shared {
    section: Its,
    queue: Queue,
    /// Only whoever has the section touches it, and never in one step.
    count: AtomicU32,
}
impl Shared {
    fn new() -> Arc<Shared> {
        let section = Its::default();
        section.is_made(Spins::NONE);
        Arc::new(Shared {
            section,
            queue: Queue {
                hold: Mutex::new(true),
                sleepers: Condvar::new(),
            },
            count: AtomicU32::new(0),
        })
    }
    fn counts(&self) {
        let was = self.count.load(Relaxed);
        self.count.store(was + 1, Relaxed)
    }
    fn enters_and_leaves(&self, me: u64, times: u32) {
        for _ in 0..times {
            self.section.enters(me, &self.queue)
        }
        // It has the section until the last time that it leaves.
        for _ in 0..times {
            self.counts();
            self.section.leaves(&self.queue)
        }
    }
    /// Nobody has it, nobody waits, and nobody is on its way.
    fn is_as_new(&self, counted: u32) {
        assert_eq!(self.count.load(Relaxed), counted, "two had it at once");
        let left = self.section.count.now();
        assert_eq!(left, u32::MAX, "the count isn't as at the beginning");
        assert_eq!(self.section.semaphore.now() & !USED, 0, "a wake is left")
    }
}
fn check(preemptions: usize, what: impl Fn() + Sync + Send + 'static) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(preemptions);
    builder.check(what)
}
/// Each thread enters so many times one in the other, and does all of it so many rounds.
fn threads(preemptions: usize, each: &'static [(u32, u32)]) {
    check(preemptions, move || {
        let all = Shared::new();
        let others: Vec<_> = (1u64..)
            .zip(each)
            .map(|(me, (times, rounds))| {
                let all = all.clone();
                thread::spawn(move || {
                    for _ in 0..*rounds {
                        all.enters_and_leaves(me, *times)
                    }
                })
            })
            .collect();
        for other in others {
            other.join().expect("it ends")
        }
        let counted = each.iter().map(|(times, rounds)| times * rounds);
        all.is_as_new(counted.sum())
    })
}
#[test]
fn two_threads_never_have_one_section() {
    threads(2, &[(2, 1), (1, 2)])
}
/// Two want it, and the one that has it leaves twice before anybody has looked. Whoever was woken finds it taken, or comes between.
#[test]
fn whoever_finds_it_taken_waits_again() {
    check(1, || {
        let all = Shared::new();
        all.section.enters(9, &all.queue);
        let others = [1, 2].map(|me| {
            let all = all.clone();
            thread::spawn(move || {
                all.section.enters(me, &all.queue);
                all.section.leaves(&all.queue)
            })
        });
        all.section.leaves(&all.queue);
        if all.section.tries(9) {
            all.section.leaves(&all.queue)
        }
        for other in others {
            other.join().expect("it ends")
        }
        all.is_as_new(0)
    })
}
/// The last one gives the memory back. By then nobody who has left may touch it.
#[test]
fn nobody_touches_a_section_that_is_gone() {
    const GONE: u64 = 0x99;
    check(3, || {
        let all = Shared::new();
        let ends = |all: &Shared, me| {
            all.section.enters(me, &all.queue);
            all.counts();
            let is_last = all.count.load(Relaxed) == 2;
            all.section.leaves(&all.queue);
            if is_last {
                all.section.is_gone();
                all.section.semaphore.is(GONE)
            }
        };
        // Nobody waits, or the one that waits is the last.
        let other = {
            let all = all.clone();
            thread::spawn(move || ends(&all, 1))
        };
        ends(&all, 2);
        other.join().expect("it ends");
        assert_eq!(all.section.semaphore.now(), GONE, "somebody has touched it");
        assert_eq!(all.section.count.now(), 0, "somebody has counted there");
    })
}
/// What the count says while one that was woken hasn't looked yet: `section_waits-stops.json`. Two wait, and the first is suspended.
#[test]
fn a_count_says_that_one_is_on_its_way() {
    /// Whoever would sleep doesn't come back, as if it slept for good.
    struct Asleep;
    impl Sleeps<Shared64> for Asleep {
        fn sleeps(&self, _: &Shared64, _: u64) {
            std::panic::resume_unwind(std::boxed::Box::new("it sleeps"))
        }
        fn wakes_one(&self, _: &Shared64) {}
    }
    let its = Section::<Shared32, Shared64>::default();
    its.is_made(Spins::NONE);
    let says = || its.count.now().cast_signed();
    let sleeps = |me| {
        let enters = std::panic::AssertUnwindSafe(|| its.enters(me, &Asleep));
        assert!(std::panic::catch_unwind(enters).is_err(), "it doesn't wait")
    };
    its.enters(1, &Asleep);
    sleeps(2);
    sleeps(3);
    assert_eq!(says(), -10, "one has it, and two wait");
    its.leaves(&Asleep);
    assert_eq!(
        says(),
        -7,
        "nobody has it, one waits, and one is on its way"
    );
    assert!(its.tries(1));
    assert_eq!(says(), -8, "the same, and one has it");
    its.leaves(&Asleep);
    assert_eq!(says(), -7, "nobody else is woken");
    // The one that was woken looks.
    assert!(its.may_look() && its.takes_or_waits(Count::has_come));
    its.is_mine(2);
    assert_eq!(says(), -6, "it has it, and one waits");
    its.leaves(&Asleep);
    assert_eq!(says(), -3, "nobody has it or waits, and one is on its way")
}

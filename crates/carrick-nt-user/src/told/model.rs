//! Threads end while others give slots back, in many orders, by loom. The words are loom's, and so is the place where threads sleep.
extern crate std;
use super::*;
use crate::small::model::{Its, Queue};
use loom::{
    model::Builder,
    sync::{
        Notify,
        atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    },
    thread,
};
use std::{sync::Arc, vec::Vec};

const N: usize = 3;
type Slots = FiberSlots<AtomicU64, N>;
type Row = FiberValues<AtomicU64, N>;
const SEVEN: u64 = 7;
const FUNCTION: GuestVa = GuestVa::new(0x1000);
const ANOTHER: GuestVa = GuestVa::new(0x2000);
struct Shared {
    slots: Slots,
    /// The first thread's. It's the only one.
    row: Row,
    sleeps: Queue,
    slot: usize,
    other: usize,
    /// How often a value was told, how many threads are in the slot's function, and whether somebody has given the slot back.
    told: AtomicU32,
    run: AtomicU32,
    is_back: AtomicU32,
    goes_on: Notify,
}
impl Shared {
    /// Two slots with a function. The first thread has a value in the first one.
    fn new() -> Shared {
        let word = || AtomicU64::new(0);
        let slots = Slots::new([(); N].map(|_| FiberSlot::new(word(), word())));
        let function = Some(FUNCTION);
        let slot = slots.takes(function).expect("one is free");
        let other = slots.takes(function).expect("another one is free");
        let row = Row::default();
        assert!(row.is_mine_now(), "nobody has it");
        row.is_set(slot, SEVEN);
        Shared {
            slots,
            row,
            sleeps: Queue::new(),
            slot,
            other,
            told: AtomicU32::new(0),
            run: AtomicU32::new(0),
            is_back: AtomicU32::new(0),
            goes_on: Notify::new(),
        }
    }
    fn hears(&self, value: u64) {
        assert_eq!(value, SEVEN);
        self.told.fetch_add(1, SeqCst);
    }
    /// The slot's function at the end of the first thread.
    fn runs(&self, value: u64) {
        assert_eq!(
            self.row.value(self.slot),
            value,
            "its own slot doesn't say it"
        );
        self.run.fetch_add(1, SeqCst);
        let is_back = self.is_back.load(SeqCst);
        assert_eq!(
            is_back, 0,
            "the function runs, and its slot is back already"
        );
        self.run.fetch_sub(1, SeqCst);
    }
    fn ends(&self, me: usize, tells: impl FnMut(GuestVa, u64)) {
        let kernel = Its(me, &self.sleeps);
        self.slots.ends(&self.row, &kernel, tells)
    }
    /// The first thread begins to end ([`FiberSlots::ends`]), and never comes back from the slot's function.
    fn never_comes_back(&self) {
        self.row.comes_to(self.slot);
        let value = self.row.loses(self.slot);
        if value != 0 {
            self.row.shows(value);
            self.runs(value)
        }
    }
    /// Afterwards the thread's end begins anew.
    fn ends_anew(&self, me: usize) {
        self.ends(me, |function, value| {
            assert_eq!(function, FUNCTION, "the slot's next owner hears it");
            self.runs(value)
        })
    }
    /// Its thread is gone.
    fn is_gone(&self, me: usize) {
        self.row.is_free_again(&Its(me, &self.sleeps))
    }
    fn goes_back(&self, me: usize, slot: usize, tells: impl FnMut(GuestVa, u64)) -> bool {
        let rows = [&self.row].into_iter();
        let kernel = Its(me, &self.sleeps);
        self.slots.goes_back(slot, rows, &kernel, tells)
    }
}
/// The first thread does the last of `each` itself.
fn threads(preemptions: Option<usize>, each: &'static [fn(usize, &Shared)], ends: fn(&Shared)) {
    let mut builder = Builder::new();
    builder.preemption_bound = preemptions;
    builder.check(move || {
        let all = Arc::new(Shared::new());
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
fn thread_ends(me: usize, all: &Shared) {
    all.ends(me, |_, value| {
        all.hears(value);
        all.runs(value)
    });
    all.is_gone(me)
}
fn gives_back(me: usize, all: &Shared) {
    let done = all.goes_back(me, all.slot, |_, value| all.hears(value));
    assert!(done, "nobody has it");
    let run = all.run.load(SeqCst);
    assert_eq!(run, 0, "the function runs, and its slot is back already");
    all.is_back.store(1, SeqCst)
}
/// Whoever takes the slot next has another function.
fn gives_back_and_takes_anew(me: usize, all: &Shared) {
    gives_back(me, all);
    assert_eq!(all.slots.takes(Some(ANOTHER)), Some(all.slot))
}
/// Whoever gives the slot back comes back when the function runs no more, and it never begins after that. This has every order of the two threads' steps.
#[test]
fn a_value_is_told_once() {
    threads(None, &[thread_ends, gives_back], |all| {
        assert_eq!(all.told.load(SeqCst), 1, "a value is told so often");
        assert_eq!(all.row.value(all.slot), 0, "it's still there");
        assert_eq!(all.slots.takes(None), Some(all.slot), "the slot isn't free")
    })
}
/// A thread stands in one slot's function, and won't leave it before another slot is back whose value it hasn't told yet. So exactly one of the two tells that value, and it's whoever gives the slot back.
#[test]
fn another_slots_function_is_not_waited_for() {
    fn stands(me: usize, all: &Shared) {
        all.row.is_set(all.other, 21);
        all.run.store(1, SeqCst);
        all.ends(me, |_, value| {
            assert_eq!(value, SEVEN, "it was told already");
            while all.is_back.load(SeqCst) == 0 {
                thread::yield_now()
            }
        });
        all.is_gone(me)
    }
    fn gives_the_other_back(me: usize, all: &Shared) {
        while all.run.load(SeqCst) == 0 {
            thread::yield_now()
        }
        let done = all.goes_back(me, all.other, |_, value| {
            assert_eq!(value, 21);
            all.told.fetch_add(1, SeqCst);
        });
        assert!(done, "nobody has it");
        all.is_back.store(1, SeqCst)
    }
    threads(Some(3), &[stands, gives_the_other_back], |all| {
        assert_eq!(all.told.load(SeqCst), 1, "a value is told so often")
    })
}
/// The function ends its thread, the thread's end begins anew, and the function hears the value again. Whoever gives the slot back comes at any moment, and waits for that too. Then somebody else gets the slot, and that one's function hears nothing of the old value.
#[test]
fn nobody_misses_a_function_that_begins_anew() {
    fn ends_twice(me: usize, all: &Shared) {
        all.never_comes_back();
        all.ends_anew(me);
        all.is_gone(me)
    }
    threads(Some(3), &[ends_twice, gives_back_and_takes_anew], |_| ())
}
/// The function ends its thread, and the thread is gone without telling the value again. Whoever gives the slot back doesn't wait for good, whether it comes before that, meanwhile or later.
#[test]
fn nobody_waits_for_a_thread_that_is_gone() {
    fn never_comes_back(me: usize, all: &Shared) {
        all.never_comes_back();
        all.is_gone(me)
    }
    let nothing_is_left = |all: &Shared| assert_eq!(all.row.value(all.slot), 0, "it's still there");
    let each = &[never_comes_back, gives_back_and_takes_anew];
    threads(Some(4), each, nothing_is_left)
}
/// Two give the slot back, and a thread ends. Whoever comes while the other one is at it waits until that is done. Both come back after the function.
#[test]
fn two_give_one_slot_back() {
    fn tries(me: usize, all: &Shared) {
        if all.goes_back(me, all.slot, |_, value| all.hears(value)) {
            assert_eq!(all.run.load(SeqCst), 0, "the function still runs");
            all.is_back.fetch_add(1, SeqCst);
        }
    }
    threads(Some(2), &[thread_ends, tries, tries], |all| {
        assert_ne!(all.is_back.load(SeqCst), 0, "nobody has given it back");
        assert_eq!(all.told.load(SeqCst), 1, "a value is told so often")
    })
}
/// One gives the slot back, and its function goes on until the second one sleeps for that. Then another slot comes back, and all that sleep anywhere wake. The second one sleeps on until its own slot is back.
#[test]
fn another_slot_comes_back_meanwhile() {
    fn first(me: usize, all: &Shared) {
        all.goes_back(me, all.slot, |_, _| {
            all.run.store(1, SeqCst);
            all.sleeps.waits_for_a_sleeper();
            assert!(all.goes_back(me, all.other, |_, _| ()));
            Its(me, &all.sleeps).wakes(&all.row.next, Wakes::All);
            all.run.store(0, SeqCst)
        });
    }
    fn second(me: usize, all: &Shared) {
        while all.run.load(SeqCst) == 0 {
            thread::yield_now()
        }
        all.goes_back(me, all.slot, |_, _| ());
        assert_eq!(all.run.load(SeqCst), 0, "it's back too early")
    }
    threads(Some(3), &[first, second], |_| ())
}
/// The same, and then the first one gets the slot anew and gives it back again. It isn't done with that before the second one is back.
#[test]
fn the_same_slot_goes_back_again_meanwhile() {
    fn first(me: usize, all: &Shared) {
        all.goes_back(me, all.slot, |_, _| {
            all.run.store(1, SeqCst);
            all.sleeps.waits_for_a_sleeper()
        });
        let anew = all.slots.takes(Some(GuestVa::new(0x1000)));
        assert_eq!(anew, Some(all.slot), "it's the lowest one");
        all.row.is_set(all.slot, SEVEN);
        all.goes_back(me, all.slot, |_, _| all.goes_on.wait());
    }
    fn second(me: usize, all: &Shared) {
        while all.run.load(SeqCst) == 0 {
            thread::yield_now()
        }
        all.goes_back(me, all.slot, |_, _| ());
        all.goes_on.notify()
    }
    threads(Some(3), &[first, second], |_| ())
}
/// The slot's function sets another slot late. The next thread wants a row at any moment, and the slot goes back at any moment. Whoever gets the row finds nothing in it.
#[test]
fn the_next_thread_finds_an_empty_row() {
    fn sets_another(me: usize, all: &Shared) {
        all.ends(me, |_, value| {
            if value == SEVEN {
                all.runs(value);
                all.row.is_set(all.other, 8)
            }
        });
        all.is_gone(me)
    }
    fn comes_next(_: usize, all: &Shared) {
        if all.row.is_mine_now() {
            let finds = [all.slot, all.other].map(|its| all.row.value(its));
            assert_eq!(finds, [0, 0], "it finds what a dead thread has left")
        }
    }
    threads(Some(2), &[sets_another, comes_next, gives_back], |_| ())
}

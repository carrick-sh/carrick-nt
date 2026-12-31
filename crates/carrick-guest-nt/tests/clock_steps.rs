//! How many steps a clock's queue takes while the kernel's one spinlock is held, with as many timers as there may be.
//!
//! The kernel counts its steps itself, but not those from one place in a queue to the next. So the clock and the timers' places here are the
//! core's own, on a machine that counts each place that somebody goes to.
//!
//! A thread that waits with a limit of time is in the same queue, and none is here.
use carrick_guest_nt::MOST_TIMERS;
use carrick_mem::STEPS_IN_ONE_HOLD;
use carrick_sync::*;
use std::{
    cell::{Cell, UnsafeCell},
    ops::Deref,
    ptr::{self, NonNull},
    sync::{
        Arc,
        atomic::{AtomicPtr, AtomicU64},
    },
};

thread_local! {
    static LIST: DrainList = const { DrainList::new() };
    static STEPS: Cell<Steps> = const { Cell::new(Steps { taken: 0, last: ptr::null() }) };
}
#[derive(Clone, Copy)]
struct Steps {
    taken: u32,
    last: *const (),
}
/// What a lock guards, and each timer's place in the queue. Going to another one than the last is a step.
struct Counted<T>(UnsafeCell<T>);
impl<T> Counted<T> {
    fn goes_here(&self) -> *mut T {
        let here = self.0.get();
        let Steps { taken, last } = STEPS.get();
        let last_was_other = !ptr::eq(last, here.cast());
        STEPS.set(Steps {
            taken: taken + u32::from(last_was_other),
            last: here.cast(),
        });
        here
    }
}
impl<T> Slot<T> for Counted<T> {
    fn new(v: T) -> Self {
        Counted(UnsafeCell::new(v))
    }
    fn with<R>(&self, f: impl FnOnce(*mut T) -> R) -> R {
        f(self.goes_here())
    }
    fn read<R>(&self, f: impl FnOnce(*const T) -> R) -> R {
        f(self.goes_here())
    }
}
struct Lock;
impl RawLock for Lock {
    const ONE: bool = false;
    fn new() -> Self {
        Lock
    }
    unsafe fn hold<R>(&self, f: impl FnOnce() -> R) -> R {
        f()
    }
    fn has_a_line(&self) -> bool {
        false
    }
}
struct Counts;
// SAFETY: each test has one thread, with objects and a list of its own, and nobody sleeps.
unsafe impl Platform for Counts {
    type U64 = AtomicU64;
    type Ptr<T> = AtomicPtr<T>;
    type Cell<T> = Counted<T>;
    type Lock<L: Spin> = Lock;
    type Seat = ();
    unsafe fn switch_away<H: MaySleep>(_: &(), _: &mut At<'_, H>, _: impl FnOnce() -> bool) {
        unreachable!("nobody sleeps")
    }
    unsafe fn queue(_: *const (), _: &mut At<'_, Drain>) {
        unreachable!("nobody sleeps")
    }
    fn pauses_in_a_wait(_: &mut At<'_, ChangeL>) {}
    fn nudge(_: &()) {
        unreachable!("nobody sleeps")
    }
    unsafe fn drain_list<R>(f: impl FnOnce(&DrainList) -> R) -> R {
        LIST.with(f)
    }
    fn clock() -> &'static Timers<Self> {
        unreachable!("the test says which")
    }
    fn time_was_set(_: &Timers<Self>, _: AlarmIs) {}
    fn try_again(_: u32) -> bool {
        unreachable!("nobody wants a sleeping lock")
    }
}
#[expect(clippy::disallowed_methods, reason = "each call is a CPU of its own")]
fn top() -> At<'static, Top> {
    // SAFETY: no thread here holds a lock between two calls.
    unsafe { At::enter() }
}

struct Timer {
    node: Node<Clock, TimerL, Counts>,
}
impl Timed for Timer {
    type P = Counts;
    type Ref = Shared;
    fn owed(&self) -> Option<&Owed<Counts>> {
        None
    }
    fn time_is_over(_: &Shared, _: &mut At<'_, Drain>, _: Ticks) {}
}
#[derive(Clone)]
struct Shared(Arc<Timer>);
impl Deref for Shared {
    type Target = Timer;
    fn deref(&self) -> &Timer {
        &self.0
    }
}
// SAFETY: an `Arc`'s value stays where it is until the last count has gone.
unsafe impl Keep<Timer> for Shared {
    fn into_raw(self) -> NonNull<Timer> {
        NonNull::new(Arc::into_raw(self.0).cast_mut()).expect("an `Arc` is never null")
    }
    unsafe fn from_raw(raw: NonNull<Timer>) -> Self {
        // SAFETY: the caller's.
        Shared(unsafe { Arc::from_raw(raw.as_ptr()) })
    }
}

/// How many steps that takes.
fn steps(what: &str, does: impl FnOnce()) -> u32 {
    STEPS.set(Steps {
        taken: 0,
        last: ptr::null(),
    });
    does();
    let Steps { taken, .. } = STEPS.get();
    println!("{what}: {taken} steps");
    taken
}
/// What the core's own check takes at the end of a hold: it compares a clock's queue with its tree, place by place, and is only in builds with
/// debug assertions (`Inner::audit` in `carrick-sync`). So this is a hold that changes nothing, with the queue as the one before has left it. Without
/// that check nothing is taken off.
fn of_the_check(clock: &Timers<Counts>) -> u32 {
    let nobodys = Timer { node: Node::new() };
    let nothing = steps("nothing changes", || {
        assert!(clock.withdraw(&mut top(), &nobodys.node).is_none())
    });
    if cfg!(debug_assertions) { nothing } else { 0 }
}
/// The longest hold with so many timers in one clock, without the core's check.
fn longest(timers: u32) -> u32 {
    let clock = Timers::<Counts>::new(Clock::new(Ticks(0)));
    let joins = |timer: &Shared, at| {
        clock.enrol_timer(&mut top(), timer, |its: &Timer| &its.node, Ticks(at))
    };
    let all: Vec<_> = (0..timers)
        .map(|_| Shared(Arc::new(Timer { node: Node::new() })))
        .collect();
    let (first, later) = all.split_first().expect("there are some");
    let last = later.last().expect("there are two");
    joins(first, 1);
    later.iter().for_each(|timer| joins(timer, 3));
    // It's the last one, and all but the first come after its new time. A timer does both in one hold, when a program sets it and when a
    // clock calls it.
    let again = steps("set again", || {
        assert!(clock.withdraw(&mut top(), &last.node).is_none());
        joins(last, 2)
    });
    // Two holds, and each has its check.
    let check = of_the_check(&clock);
    let again = again.saturating_sub(check.saturating_mul(2));
    assert!(again > 0, "the check is all that it does");
    // The clock lets so many go in one hold, and says that there's a rest.
    let mut come = 0;
    let mut next = NextTime::ARest;
    while next == NextTime::ARest {
        let some = steps("some come", || next = clock.tick(&mut top(), Ticks(3)));
        come = come.max(some.saturating_sub(of_the_check(&clock)))
    }
    assert_eq!(next, NextTime::Nobody, "each of them has come");
    LIST.with(|list| list.run(&mut top().lend()));
    again.max(come)
}

#[test]
fn as_many_timers_as_there_may_be_fit_into_one_hold() {
    let most = longest(MOST_TIMERS);
    assert!(most > MOST_TIMERS, "it doesn't count: {most}");
    assert!(
        most <= STEPS_IN_ONE_HOLD,
        "too many steps in one hold: {most}"
    );
}

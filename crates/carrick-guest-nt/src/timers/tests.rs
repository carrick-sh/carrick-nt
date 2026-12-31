//! Timers in a real kernel on the fake CPU, whose time passes only when a test says so.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, one_of_plenty, somebody},
    waits::{Came, Limit, Waitable, waits},
};
use carrick_kernel::{Cx, Finding, Kinds};
use carrick_ladder::{alone::alone, fake_cpu::FakeCpu};
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use core::slice::from_ref;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    vec::Vec,
};

/// How often a clock has called a timer.
pub(super) static CALLS: AtomicU32 = AtomicU32::new(0);
fn calls() -> u32 {
    CALLS.load(SeqCst)
}
const MILLISECOND: Ticks = Ticks(FakeCpu::HZ / 1000);
fn milliseconds(n: u64) -> Ticks {
    Ticks(MILLISECOND.0 * n)
}

/// What a process does with the timers, by the first byte.
const MAKES: u8 = 0;
/// It comes after so many milliseconds, and then every so many.
const SETS: u8 = 1;
const STOPS: u8 = 2;
const LOOKS: u8 = 3;
const LETS_GO: u8 = 4;
/// It comes when the wall clock is so many milliseconds further.
const SETS_BY_THE_WALL: u8 = 5;
/// Makes as many as there may be, all for the same time, and then one more.
const MAKES_ALL: u8 = 6;
/// Fills the memory, asks for as many timers as there may be, and lets go of everything.
const FINDS_NO_MEMORY: u8 = 7;
static CAME: Mutex<Vec<Came>> = Mutex::new(Vec::new());

struct OurTimers {
    nt: Nt<S>,
    its: Mutex<Vec<Ref<Waitable<S>>>>,
}
impl Shared for OurTimers {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(OurTimers {
            nt: Nt::new(kinds, at)?,
            its: Mutex::new(Vec::new()),
        })
    }
    fn audit(&self, idle: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        self.nt.shows(idle)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let &[does, first, every] = what else {
            return Err(StartError::BadProgram);
        };
        let new = |cx: &mut Cx<'_, S>| {
            let container = cx.process().container().clone();
            let taken = one_of_plenty(&mut cx.at)?;
            let new = Timer::new(&self.nt, &mut cx.at, container, After::IsReset)?;
            let new =
                new.map(|its| Ref::new(&mut cx.at, &self.nt.waitables, Waitable::of(its, taken)));
            new.transpose()
        };
        let [first, every] = [first, every].map(|its| Duration::from_millis(its.into()));
        let its = || self.its.lock().expect("nobody failed").clone();
        let set = |cx: &mut Cx<'_, S>, its: &Ref<Waitable<S>>, first| {
            let due = Due::new(cx.kernel(), first, every).expect("it comes one day");
            let timer = its.timer().expect("it's a timer");
            Timer::sets(timer, &mut cx.at, To::Come(due))
        };
        match does {
            MAKES => {
                let new = new(cx)?.expect("there is room for one");
                self.its.lock().expect("nobody failed").push(new)
            }
            SETS => set(cx, &its()[0], cx.kernel().moment_after(first)),
            SETS_BY_THE_WALL => {
                let wall = cx.kernel().now().wall.saturating_add(first);
                set(cx, &its()[0], cx.kernel().moment_on_the_wall(wall))
            }
            STOPS => {
                let its = its();
                let timer = its[0].timer().expect("it's a timer");
                Timer::sets(timer, &mut cx.at, To::Stop)
            }
            LOOKS => {
                for one in its() {
                    let came = waits(cx, &somebody(), from_ref(&one), Limit::Now);
                    let came = came.map_err(|_| StartError::BadProgram)?;
                    CAME.lock().expect("nobody failed").push(came)
                }
            }
            LETS_GO => {
                let all = std::mem::take(&mut *self.its.lock().expect("nobody failed"));
                drop(all)
            }
            MAKES_ALL => {
                let first = cx.kernel().moment_after(first);
                for _ in 0..MOST_TIMERS {
                    let new = new(cx)?.expect("there is room for so many");
                    set(cx, &new, first);
                    self.its.lock().expect("nobody failed").push(new)
                }
                assert!(new(cx)?.is_none(), "there is no limit");
            }
            FINDS_NO_MEMORY => {
                let memory = <S as Sys>::memory();
                let mut frames = Vec::new();
                while let Ok(frame) = memory.frames.take(&mut cx.at) {
                    frames.push(frame)
                }
                let container = cx.process().container().clone();
                let asks = || Timer::new(&self.nt, &mut cx.at, container.clone(), After::IsReset);
                let asked = std::iter::repeat_with(asks).take(MOST_TIMERS as usize);
                let asked: Vec<_> = asked.collect();
                let refused = asked.iter().filter(|made| made.is_err()).count();
                assert!(refused > 0, "there was memory for each");
            }
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
fn looks(all: &mut Processes) -> Vec<Came> {
    all.start(&[LOOKS, 0, 0]);
    std::mem::take(&mut *CAME.lock().expect("nobody failed"))
}
const IS_SET: [Came; 1] = [Came::Object(0)];
const ISNT: [Came; 1] = [Came::TimeOver];
fn with_a_timer(name: &str, test: impl FnOnce(&mut Processes)) {
    alone(name, || {
        let mut all = Processes::of::<OurTimers>(2);
        all.stop_the_clock();
        all.start(&[MAKES, 0, 0]);
        test(&mut all);
        all.start(&[LETS_GO, 0, 0]);
        all.stop()
    })
}
/// Time passes, and every CPU hears of it.
fn passes(all: &mut Processes, by: u64) {
    all.time_passes(milliseconds(by));
    all.alarms()
}

#[test]
fn a_timer_comes_at_its_time() {
    with_a_timer("timers::tests::a_timer_comes_at_its_time", |all| {
        assert_eq!(looks(all), ISNT, "nobody has set it");
        all.start(&[SETS, 10, 0]);
        passes(all, 9);
        assert_eq!(looks(all), ISNT, "it comes too early");
        passes(all, 1);
        assert_eq!(looks(all), IS_SET, "it doesn't come");
        assert_eq!(looks(all), ISNT, "one wait takes it");
        passes(all, 100);
        assert_eq!(looks(all), ISNT, "it has no period");
        // Set again before its time, the old time is nothing any more.
        all.start(&[SETS, 10, 0]);
        all.start(&[SETS, 30, 0]);
        passes(all, 20);
        assert_eq!(looks(all), ISNT, "it comes at the old time");
        passes(all, 10);
        assert_eq!(looks(all), IS_SET);
        // Stopped before its time, and after it.
        all.start(&[SETS, 10, 10]);
        all.start(&[STOPS, 0, 0]);
        passes(all, 50);
        assert_eq!(looks(all), ISNT, "it was stopped");
        all.start(&[SETS, 10, 0]);
        passes(all, 10);
        all.start(&[STOPS, 0, 0]);
        assert_eq!(looks(all), IS_SET, "its time had come");
        // Setting it takes that back.
        all.start(&[SETS, 10, 0]);
        passes(all, 10);
        all.start(&[SETS, 10, 0]);
        assert_eq!(looks(all), ISNT, "it was set again");
    })
}
/// A period of a millisecond, and the machine is ten seconds late.
#[test]
fn a_late_timer_comes_once() {
    with_a_timer("timers::tests::a_late_timer_comes_once", |all| {
        all.start(&[SETS, 1, 1]);
        let before = calls();
        passes(all, 10_000);
        assert_eq!(looks(all), IS_SET);
        assert_eq!(looks(all), ISNT);
        assert_eq!(calls() - before, 1, "each time that it has missed comes");
        // The next one is where it would have been anyway.
        all.time_passes(Ticks(MILLISECOND.0 / 2));
        all.alarms();
        assert_eq!(looks(all), ISNT);
        passes(all, 1);
        assert_eq!(looks(all), IS_SET);
        all.time_passes(Ticks(MILLISECOND.0 / 2 - 1));
        all.alarms();
        assert_eq!(looks(all), ISNT, "a late one has made the next one late");
        all.time_passes(Ticks(1));
        all.alarms();
        assert_eq!(looks(all), IS_SET, "a late one has made the next one late");
    })
}
#[test]
fn a_timer_ends_with_its_last_handle() {
    with_a_timer("timers::tests::a_timer_ends_with_its_last_handle", |all| {
        all.start(&[SETS, 1, 1]);
        passes(all, 1);
        assert_eq!(looks(all), IS_SET);
        all.start(&[LETS_GO, 0, 0]);
        let before = calls();
        passes(all, 1);
        assert_eq!(calls(), before, "nobody can hear of it, and it runs");
    })
}
/// `docs/windows.md` says so: such a time is worked out once, when the timer is set.
#[test]
fn a_timer_doesnt_follow_the_wall_clock() {
    let name = "timers::tests::a_timer_doesnt_follow_the_wall_clock";
    with_a_timer(name, |all| {
        all.set_wall(WallTime(1_000_000_000));
        all.start(&[SETS_BY_THE_WALL, 10, 0]);
        all.set_wall(WallTime(3_600_000_000_000));
        passes(all, 9);
        assert_eq!(looks(all), ISNT, "it follows the wall clock");
        passes(all, 1);
        assert_eq!(looks(all), IS_SET);
    })
}
#[test]
fn as_many_timers_as_there_may_be() {
    alone("timers::tests::as_many_timers_as_there_may_be", || {
        let mut all = Processes::of::<OurTimers>(1);
        all.stop_the_clock();
        for _ in 0..2 {
            all.start(&[MAKES_ALL, 10, 0]);
            let before = calls();
            passes(&mut all, 10);
            assert_eq!(calls() - before, MOST_TIMERS, "each comes once");
            let came = looks(&mut all);
            assert_eq!(came.len(), MOST_TIMERS as usize);
            assert!(came.iter().all(|came| *came == Came::Object(0)));
            // Then there is room again.
            all.start(&[LETS_GO, 0, 0]);
        }
        all.stop()
    })
}
/// A timer that found no memory never was one, so it takes nobody's place.
#[test]
fn a_timer_that_never_was_doesnt_count() {
    let name = "timers::tests::a_timer_that_never_was_doesnt_count";
    alone(name, || {
        let mut all = Processes::of::<OurTimers>(1);
        all.stop_the_clock();
        all.start(&[FINDS_NO_MEMORY, 0, 0]);
        all.start(&[MAKES_ALL, 10, 0]);
        all.start(&[LETS_GO, 0, 0]);
        all.stop()
    })
}

/// Windows' clock and ours begin at different times.
#[test]
fn a_time_as_a_program_says_it() {
    let of = |time: i64| match First::of(time.cast_unsigned()) {
        First::In(time) => (Some(time), None),
        First::At(wall) => (None, Some(wall)),
    };
    assert_eq!(of(-1), (Some(Duration::from_nanos(100)), None));
    let longest = Duration::from_nanos_u128((1u128 << 63) * 100);
    assert_eq!(of(i64::MIN), (Some(longest), None));
    assert_eq!(of(First::TO_1970), (None, Some(WallTime(0))));
    // 2020-09-13, 12:26:40 UTC.
    let then = 132_444_736_000_000_000;
    let ours = WallTime(1_600_000_000_000_000_000);
    assert_eq!(of(then), (None, Some(ours)));
    assert_eq!(of(0), (None, Some(WallTime(i64::MIN))));
    assert_eq!(of(i64::MAX), (None, Some(WallTime(i64::MAX))));
}

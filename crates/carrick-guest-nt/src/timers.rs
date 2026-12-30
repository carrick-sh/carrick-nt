//! Timers, which a program makes and then waits for.
//!
//! **A timer has two objects.** Handles and waits hold a [`Waitable`]. That one holds a [`Timer`], and a CPU's clock holds the timer too, for as
//! long as it runs. So once nobody can hear of it any more, the `Waitable` goes, and takes the timer out of the clock. Otherwise one with a period
//! would run for ever.
//!
//! [`Setting`] has the rules, and knows nothing of the kernel. So a test takes it through every order of what two CPUs can do at once.
use crate::{
    clock::Times,
    nt::Nt,
    regs::NtRegs,
    shares::Share,
    waits::{After, Is, Signal},
};
use carrick_arch::Arch;
use carrick_kernel::{AllIdle, Container, Cx, Finding, Kernel, Moment};
use carrick_mem::{Pooled, Ref, Sys, TakeError};
use carrick_sync::{
    At, Clock, Drain, Gate, Law, Level, Locked, MayWaitForever, MembersL, Node, ObjectL, Owed,
    Ticks, Timed, TimerL, Timers,
};
use carrick_wire::{WallTime, wrong};
use core::{num::NonZeroU64, time::Duration};

/// When a timer comes, and how often after that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(PartialOrd, Ord))]
pub(crate) struct Due {
    at: Ticks,
    /// Bare: ticks from one time to the next.
    every: Option<NonZeroU64>,
}
impl Due {
    /// `None` if the machine's counter never gets there.
    pub(crate) fn new<S: Sys>(kernel: &Kernel<S>, first: Moment, period: Duration) -> Option<Due> {
        let Ticks(every) = kernel.deadline(Moment::since_zero(period))?;
        let at = kernel.deadline(first)?;
        let every = NonZeroU64::new(every);
        Some(Due { at, every })
    }
    /// The first time after `now`, counted from the first one, so a late one doesn't make the others late. All that were missed count as one:
    /// a timer is only set or not set. `None` if it doesn't come again.
    fn after(self, now: Ticks) -> Option<Due> {
        let every = self.every?;
        let missed = if wrong!(EachMissedTimeComes) {
            0
        } else {
            now.0.checked_sub(self.at.0)? / every
        };
        let further = missed.checked_add(1)?.checked_mul(every.get())?;
        let at = Ticks(self.at.0.checked_add(further)?);
        Some(Due { at, ..self })
    }
}

/// What a program wants from a timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum To {
    Come(Due),
    /// The machine's counter doesn't get that far.
    Never,
    Stop,
}
/// When a timer comes first, as a program says it.
pub(crate) enum First {
    /// So much later than now.
    In(Duration),
    At(WallTime),
}
impl First {
    /// From 1601, where Windows' clock begins, to 1970. "The time is in 100 nanosecond intervals."
    ///
    /// Bare: a count of those.
    pub(crate) const TO_1970: i64 = 116_444_736_000_000_000;
    /// "Positive values indicate absolute time. Negative values indicate relative time."
    ///
    /// Bare: a signed number, as it was in a register.
    pub(crate) fn of(time: u64) -> First {
        let time = time.cast_signed();
        if time < 0 {
            // It has 292 years at most.
            First::In(Duration::from_nanos_u128(
                u128::from(time.unsigned_abs()).saturating_mul(100),
            ))
        } else {
            First::At(WallTime(
                time.saturating_sub(First::TO_1970).saturating_mul(100),
            ))
        }
    }
}

/// Our two clocks, in units of 100 ns: the machine's counter since it was 0, and what is on the wall since 1601.
pub(crate) fn tell<S: Sys>(cx: &mut Cx<'_, S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let Times { run, wall } = cx.kernel().now().into();
    cx.regs().gives([run, wall])
}

/// A timer's place in a clock. Each CPU has a clock of its own.
pub(crate) trait Place {
    type Clock: Copy;
    /// This CPU's.
    fn here(&self) -> Self::Clock;
    /// Into this CPU's clock, which is `here`. It must be in none.
    fn joins(&mut self, here: Self::Clock, at: Ticks);
    /// Out of that one, whether or not its time has come there already.
    fn leaves(&mut self, clock: Self::Clock);
}
/// What a timer is set to. Whoever changes it has it alone meanwhile, but the clocks go on.
#[cfg_attr(test, derive(Clone, PartialEq, Eq, PartialOrd, Ord))]
pub(crate) struct Setting<C> {
    next: Option<Due>,
    /// Where it went last. It may have come there already.
    clock: Option<C>,
}
impl<C: Copy> Setting<C> {
    pub(crate) const NOT_SET: Setting<C> = Setting {
        next: None,
        clock: None,
    };
    /// Whatever it was set to before is over. `None` only stops it.
    pub(crate) fn sets(&mut self, place: &mut impl Place<Clock = C>, due: Option<Due>) {
        self.next = due;
        self.moves(place)
    }
    /// It leaves a clock before it joins one, each time. A call may still be on its way for the time before, and by then the timer may have come
    /// once more. So it isn't known whether it's in the clock.
    fn moves(&mut self, place: &mut impl Place<Clock = C>) {
        if let Some(clock) = self.clock.take()
            && !(wrong!(ATimerJoinsTwice) && self.next.is_some())
        {
            let clock = if wrong!(ATimerAsksThisClock) {
                place.here()
            } else {
                clock
            };
            place.leaves(clock)
        }
        self.clock = self.next.map(|due| {
            let here = place.here();
            place.joins(here, due.at);
            here
        });
    }
    /// A clock calls. Whether the timer's time has come: the call may be for a time before it was set again.
    #[must_use]
    pub(crate) fn has_come(&mut self, place: &mut impl Place<Clock = C>, now: Ticks) -> bool {
        let Some(due) = self.next else { return false };
        if now < due.at && !wrong!(AnOldCallCounts) {
            return false;
        }
        // This time is used up, so another call for it finds a later one.
        self.next = due.after(now);
        if wrong!(TheLastTimeLeavesNoClock) && self.next.is_none() {
            self.clock = None
        }
        self.moves(place);
        true
    }
}
impl<C> Law for Setting<C> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}

pub(crate) struct Timer<S: Sys> {
    /// What others wait for.
    pub(crate) signal: Gate<Signal<S>, ObjectL, S>,
    set: Locked<Setting<&'static Timers<S>>, MembersL, S>,
    node: Node<Clock, TimerL, S>,
    /// Whose programs hear of it.
    container: Ref<Container<S>>,
    /// Its place among those that there may be.
    _share: Ref<Share<S>>,
}
/// How many timers there are in the whole machine.
///
/// Bare: a count.
pub(crate) struct There(u32);
impl There {
    pub(crate) const NONE: There = There(0);
    /// Whether there may be one more. Then there is.
    #[must_use]
    pub(crate) fn one_more(&mut self) -> bool {
        let has_room = self.0 < MOST_TIMERS || wrong!(TimersHaveNoLimit);
        self.0 = self.0.saturating_add(has_room.into());
        has_room
    }
    pub(crate) fn one_less(&mut self) {
        self.0 = self.0.saturating_sub(1)
    }
}
/// All of them may come at the same moment on one CPU, and then it lets all of them go in one hold. So there is a limit, and the number is our
/// own.
pub const MOST_TIMERS: u32 = 1024;
impl Law for There {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
struct Within<'a, 'c, S: Sys, L: Level> {
    timer: &'a Ref<Timer<S>>,
    at: &'a mut At<'c, L>,
}
impl<S: Sys, L: Level> Place for Within<'_, '_, S, L> {
    type Clock = &'static Timers<S>;
    /// Whoever is here holds a spinlock, so it stays on this CPU.
    fn here(&self) -> Self::Clock {
        S::clock()
    }
    fn joins(&mut self, here: Self::Clock, at: Ticks) {
        here.enrol_timer(self.at, self.timer, |its: &Timer<S>| &its.node, at)
    }
    fn leaves(&mut self, clock: Self::Clock) {
        // What its time has brought already doesn't count any more.
        let (Some(_) | None) = clock.withdraw(self.at, &self.timer.node);
    }
}
impl<S: Sys> Timer<S> {
    /// One that isn't set. `None` if the machine has too many.
    pub(crate) fn new<H: MayWaitForever>(
        kind: &'static Nt<S>,
        at: &mut At<'_, H>,
        container: Ref<Container<S>>,
        after: After,
    ) -> Result<Option<Ref<Timer<S>>>, TakeError> {
        let Some(share) = kind.new_place(at)? else {
            return Ok(None);
        };
        let its = Timer {
            signal: Gate::new(Signal::new(Is::NotSet, after)),
            set: Locked::new(Setting::NOT_SET),
            node: Node::new(),
            container,
            _share: share,
        };
        Ref::new(at, &kind.timers, its).map(Some)
    }
    /// Until its time comes, nobody is let go. If it only stops, and its time has come already, that stays so.
    pub(crate) fn sets<H: Level>(this: &Ref<Self>, at: &mut At<'_, H>, to: To) {
        this.set.with(at, |set, at| {
            if to != To::Stop {
                this.signal.with(at, |signal, _| signal.is = Is::NotSet)
            }
            let due = match to {
                To::Come(due) => Some(due),
                To::Never | To::Stop => None,
            };
            set.sets(&mut Within { timer: this, at }, due)
        })
    }
    /// For the look at everything that waits while all CPUs sleep.
    pub(crate) fn shows(&self, idle: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        let clock = self.set.with(&mut idle.at(), |set, _| set.clock);
        clock.map_or(Ok(()), |clock| idle.look(clock, &self.node))
    }
}
impl<S: Sys> Timed for Timer<S> {
    type P = S;
    type Ref = Ref<Self>;
    /// Its container's. Whoever waited for it may read the time from its page next, and must find nothing earlier there.
    fn owed(&self) -> Option<&Owed<S>> {
        (!wrong!(ATimersTimeIsNotNoted)).then(|| self.container.owed())
    }
    fn time_is_over(this: &Ref<Self>, at: &mut At<'_, Drain>, now: Ticks) {
        this.set.with(at, |set, at| {
            #[cfg(test)]
            tests::CALLS.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
            if set.has_come(&mut Within { timer: this, at }, now) {
                this.signal.with(at, |signal, _| signal.is = Is::Set)
            }
        })
    }
}
impl<S: Sys> Pooled for Timer<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}

#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;

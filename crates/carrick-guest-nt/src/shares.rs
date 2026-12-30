//! What a thread, a process or a timer takes from the whole machine: a number that nobody else has, or a place among those that there may be.
//!
//! **A share gives itself back.** Whoever has one drops it, wherever that is, and nobody has to think of it. An object that found no memory never
//! was one, and nobody calls its `last`. So a number that only `last` gives back is lost there. A share is an object already before it takes
//! anything.
use crate::{nt::Nt, threads::ThreadNr};
use carrick_mem::{NoMemory, Pooled, Ref, Sys, TakeError, Vacant};
use carrick_sync::{At, Drain, Law, Level, Locked, MayWaitForever, ObjectL};
use carrick_wire::wrong;

#[derive(Clone, Copy)]
enum Took {
    Nothing,
    Number(ThreadNr),
    /// A place among the [timers](crate::timers::MOST_TIMERS).
    Timer,
}
impl Law for Took {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
pub(crate) struct Share<S: Sys> {
    kind: &'static Nt<S>,
    took: Locked<Took, ObjectL, S>,
}
impl<S: Sys> Pooled for Share<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        match self.took.with(at, |took, _| *took) {
            Took::Nothing => {}
            Took::Number(_) if wrong!(ANumberNeverComesBack) => {}
            Took::Number(number) => {
                // Its memory goes after the hold.
                drop(self.kind.numbers.with(at, |all, _| all.back(number)))
            }
            Took::Timer if wrong!(ATimerCountsForEver) => {}
            Took::Timer => self.kind.timers_there.with(at, |there, _| there.one_less()),
        }
    }
}
impl<S: Sys> Nt<S> {
    /// It has nothing yet. If it finds nothing to take, it goes as it came.
    fn new_share<H: MayWaitForever>(
        &'static self,
        at: &mut At<'_, H>,
    ) -> Result<Ref<Share<S>>, TakeError> {
        let took = Locked::new(Took::Nothing);
        Ref::new(at, &self.shares, Share { kind: self, took })
    }
    /// For a thread or a process: no two of them have the same one, for as long as somebody has the share.
    pub(crate) fn new_number<H: MayWaitForever>(
        &'static self,
        at: &mut At<'_, H>,
    ) -> Result<(ThreadNr, Ref<Share<S>>), TakeError> {
        let share = self.new_share(at)?;
        let room = Vacant::new(at)?;
        // A thousand million of them don't fit into any machine.
        let number = self.numbers.with(at, |all, _| all.take(room));
        let number = number.ok_or(NoMemory)?;
        share.took.with(at, |took, _| *took = Took::Number(number));
        Ok((number, share))
    }
    /// For a timer. `None` if the machine has too many.
    pub(crate) fn new_place<H: MayWaitForever>(
        &'static self,
        at: &mut At<'_, H>,
    ) -> Result<Option<Ref<Share<S>>>, TakeError> {
        let share = self.new_share(at)?;
        let has_room = self.timers_there.with(at, |there, _| there.one_more());
        Ok(has_room.then(|| {
            share.took.with(at, |took, _| *took = Took::Timer);
            share
        }))
    }
}

#[cfg(test)]
mod tests;

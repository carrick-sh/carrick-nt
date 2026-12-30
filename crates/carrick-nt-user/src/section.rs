//! Critical sections: a lock in the program's own memory, that one thread has as often as it likes (`first_calls.json`, `section_waits.json`).
//!
//! **One word says all, and one compare-and-swap at a time changes it** ([`Count`]). Whether the section is free, how many threads wait, and whether one of them has been woken and
//! hasn't looked yet. Microsoft's page "Displaying a Critical Section" describes these bits. `times` and `owner` belong to whoever has the section.
//!
//! **Whoever leaves gives nobody the section. It lets one of those who wait look.** That one is off the count from then on. If it finds the section taken again, it counts itself once more.
//! Until it has looked, nobody else is woken, also if it's suspended meanwhile (`section_waits-stops.json`).
//!
//! **The one that may look is told by a word of its own,** the field that has a semaphore in winnt.h. A thread may come out of its sleep for no reason, and there it sees whether somebody has
//! meant it. Which one of them takes that word doesn't matter: each has been counted once.
//!
//! **After its last leave a thread never touches the section again, unless somebody still waits.** The program may have given the memory back by then.
//!
//! Nobody turns around waiting. How often somebody should is only kept, for whoever reads the field.
use crate::heap::{Shared32, Shared64, Word};
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// `CRITICAL_SECTION`, as winnt.h has it.
#[repr(C)]
#[derive(Debug, Default)]
pub struct Section<C, W> {
    /// Something for debuggers.
    ///
    /// Bare: here it's no place where anybody can read.
    pub debug: W,
    count: C,
    times: C,
    owner: W,
    semaphore: W,
    spins: W,
}
const _: () = carrick_wire::laid_out(size_of::<Section<Shared32, Shared64>>() == 40);
/// Where its threads sleep.
pub trait Sleeps<W> {
    /// Until somebody wakes it, or for no reason. It doesn't sleep if the word isn't `was`, and that is asked in the same step that makes it one that can be woken.
    ///
    /// Bare: what the word was.
    fn sleeps(&self, at: &W, was: u64);
    /// One that sleeps there is woken, if there is any. The word needn't be there any more.
    fn wakes_one(&self, at: &W);
}

/// `LockCount`. All bits are 1 if nobody has the section and nobody waits. Bit 0 says that it's free, bit 1 that nobody has been woken and is on its way, and the others, all turned round,
/// say how many wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Count(u32);
impl Count {
    const NOTHING: Count = Count(u32::MAX);
    const FREE: u32 = 1;
    const NOBODY_COMES: u32 = 2;
    const ONE: u32 = 4;
    fn is_free(self) -> bool {
        self.0 & Count::FREE != 0
    }
    fn somebody_waits(self) -> bool {
        self.0 >> 2 != Count::NOTHING.0 >> 2
    }
    fn somebody_comes(self) -> bool {
        self.0 & Count::NOBODY_COMES == 0
    }
    fn taken(self) -> Count {
        Count(self.0 & !Count::FREE)
    }
    fn free(self) -> Count {
        Count(self.0 | Count::FREE)
    }
    fn one_more(self) -> Count {
        Count(self.0.wrapping_sub(Count::ONE))
    }
    fn one_comes(self) -> Count {
        Count(self.0.wrapping_add(Count::ONE) & !Count::NOBODY_COMES)
    }
    /// The one that was woken has looked.
    fn has_come(self) -> Count {
        if wrong!(WhoComesIsntForgotten) {
            return self;
        }
        Count(self.0 | Count::NOBODY_COMES)
    }
}

/// Somebody has waited here once.
const USED: u64 = 1;
/// One of those who wait may look.
const ONE_MAY_LOOK: u64 = 3;

impl<C: Word<u32>, W: Word> Section<C, W> {
    /// `InitializeCriticalSection` and the others. The section needn't have been one before.
    pub fn is_made(&self, Spins(spins): Spins) {
        self.debug.is(u64::MAX);
        self.count.is(Count::NOTHING.0);
        self.times.is(0);
        self.owner.is(0);
        self.semaphore.is(0);
        self.spins.is(spins)
    }
    /// `DeleteCriticalSection`.
    pub fn is_gone(&self) {
        for its in [&self.debug, &self.owner, &self.semaphore, &self.spins] {
            its.is(0)
        }
        self.count.is(0);
        self.times.is(0)
    }
    /// If this thread has it already, it has it once more. Nobody else makes this thread the owner, so nobody can come between.
    fn again(&self, me: u64) -> bool {
        let is_its_own = self.owner.now() == me && !wrong!(AnOwnerWaitsForItself);
        if is_its_own {
            self.times.is(self.times.now().saturating_add(1))
        }
        is_its_own
    }
    fn is_mine(&self, me: u64) {
        self.owner.is(me);
        self.times.is(1)
    }
    /// The word goes from what it was to what `to` makes of it. If somebody else was faster, `to` is asked again.
    fn count_goes(&self, to: impl Fn(Count) -> Option<Count>) -> bool {
        let mut was = self.count.now();
        loop {
            let Some(Count(next)) = to(Count(was)) else {
                return false;
            };
            match self.count.goes(was, next) {
                Ok(()) => return true,
                Err(now) => was = now,
            }
        }
    }
    /// `TryEnterCriticalSection`.
    ///
    /// Bare: the number of this thread. It isn't 0.
    pub fn tries(&self, me: u64) -> bool {
        let taken = |was: Count| (was.is_free() || wrong!(TwoHaveOneSection)).then(|| was.taken());
        self.again(me) || {
            let done = self.count_goes(taken);
            if done {
                self.is_mine(me)
            }
            done
        }
    }
    /// `EnterCriticalSection`.
    ///
    /// Bare: the number of this thread. It isn't 0.
    pub fn enters(&self, me: u64, kernel: &impl Sleeps<W>) {
        if self.tries(me) {
            return;
        }
        // It comes before the count. Whoever sees one more in the count finds that somebody has waited here.
        let (Ok(()) | Err(_)) = self.semaphore.goes(0, USED);
        if self.takes_or_waits(|was| was) {
            return self.is_mine(me);
        }
        loop {
            while !self.may_look() {
                kernel.sleeps(&self.semaphore, USED)
            }
            // Nobody else is woken before this has happened.
            if self.takes_or_waits(Count::has_come) {
                return self.is_mine(me);
            }
        }
    }
    /// Either it has the section now, or it's counted.
    fn takes_or_waits(&self, before: impl Fn(Count) -> Count) -> bool {
        let mut was = Count(self.count.now());
        loop {
            let is_free = was.is_free();
            let from = before(was);
            let Count(to) = if is_free {
                from.taken()
            } else {
                from.one_more()
            };
            match self.count.goes(was.0, to) {
                Ok(()) => return is_free,
                Err(now) => was = Count(now),
            }
        }
    }
    fn may_look(&self) -> bool {
        self.semaphore.goes(ONE_MAY_LOOK, USED).is_ok()
    }
    /// `LeaveCriticalSection`. Only for the thread that has it.
    pub fn leaves(&self, kernel: &impl Sleeps<W>) {
        let left = self.times.now().saturating_sub(1);
        self.times.is(left);
        if left != 0 && !wrong!(AnInnerLeaveFreesASection) {
            return;
        }
        self.owner.is(0);
        let wakes = |was: Count| {
            was.somebody_waits() && (!was.somebody_comes() || wrong!(EachLeaveWakesOne))
        };
        let mut was = Count(self.count.now());
        loop {
            let next = if wakes(was) { was.one_comes() } else { was };
            match self.count.goes(was.0, next.free().0) {
                Ok(()) => break,
                Err(now) => was = Count(now),
            }
        }
        if wrong!(WhoLeavesTouchesItLater) {
            self.semaphore.is(USED)
        }
        if wakes(was) {
            // The one that waits is still there until it has taken this word.
            let (Ok(()) | Err(_)) = self.semaphore.goes(USED, ONE_MAY_LOOK);
            kernel.wakes_one(&self.semaphore)
        }
    }
}

/// What a section keeps of how often a thread should turn around before it sleeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spins(u64);
impl Spins {
    /// `CRITICAL_SECTION_NO_DEBUG_INFO`.
    const NO_DEBUG: u32 = 0x0100_0000;
    /// This one has no name, and Windows takes it and does nothing with it (`runtime_calls.json`).
    const NO_FLAG: u32 = 0x1000;
    /// The other bits of the field have other meanings.
    const MOST: u32 = 0x00ff_ffff;
    /// What Windows says by itself.
    pub const NONE: Spins = Spins(0x0200_07d0);
    /// `InitializeCriticalSectionAndSpinCount`: only the lower bits count.
    ///
    /// Bare: a count, as a program says it.
    pub fn of(wanted: u32) -> Spins {
        match wanted & Spins::MOST {
            0 => Spins::NONE,
            its => Spins(its.into()),
        }
    }
    /// `InitializeCriticalSectionEx`: with flags.
    ///
    /// Bare: a count and bits, as a program says them.
    pub fn with(wanted: u32, flags: u32) -> Result<Spins, Win32Error> {
        if wanted > Spins::MOST {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        if flags & !(Spins::NO_DEBUG | Spins::NO_FLAG) != 0 {
            // Nobody has asked what these do.
            return Err(Win32Error::CALL_NOT_IMPLEMENTED);
        }
        let Spins(its) = Spins::of(wanted);
        Ok(Spins(its | u64::from(flags & Spins::NO_DEBUG)))
    }
}

#[cfg(test)]
mod model;

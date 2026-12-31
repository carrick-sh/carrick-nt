//! A condition: threads that have a lock sleep, without it, until somebody says that they may look again.
use super::*;

/// `CONDITION_VARIABLE`. The upper half counts those who wait. The lower one is a number that each wake changes, and they sleep on it.
///
/// **A wake while nobody waits changes nothing,** and the next one that comes doesn't hear of it. Whoever is the last to come out sets both halves to 0. A new one that comes just then
/// is counted before, and then the other one isn't the last, or it's the first of a new round. Nobody still has a number from the old round then: whoever has one is counted.
///
/// The number begins again after 2^32 wakes. A thread that has been counted, and doesn't sleep before exactly so many have passed, would sleep then.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct Condition<W>(pub(super) W);
/// One that waits.
const ONE: u64 = 1 << 32;
/// The lock that a thread gives back while it sleeps, and has again afterwards.
pub trait Holds {
    /// Gives it back.
    fn lets_go(&self);
    /// Waits until this thread has it again.
    fn has_again(&self);
}
/// One lock, the way in which this thread has it, and where threads sleep.
#[derive(Clone, Copy, Debug)]
pub struct Alone<'a, W, K>(pub &'a SmallLock<W>, pub &'a K);
impl<W: Word, K: Naps<W>> Holds for Alone<'_, W, K> {
    fn lets_go(&self) {
        self.0.gives_alone(self.1)
    }
    fn has_again(&self) {
        self.0.takes_alone(self.1)
    }
}
/// The same for a thread that shares it.
#[derive(Clone, Copy, Debug)]
pub struct Shares<'a, W, K>(pub &'a SmallLock<W>, pub &'a K);
impl<W: Word, K: Naps<W>> Holds for Shares<'_, W, K> {
    fn lets_go(&self) {
        self.0.gives_shared(self.1)
    }
    fn has_again(&self) {
        self.0.takes_shared(self.1)
    }
}
impl<W> Condition<W> {
    /// The word has to be 0.
    pub const fn new(word: W) -> Self {
        Condition(word)
    }
}
impl<W: Word> Condition<W> {
    /// `InitializeConditionVariable`. It needn't have been one before.
    pub fn is_made(&self) {
        self.0.is(0)
    }
    /// `WakeConditionVariable` and `WakeAllConditionVariable`.
    ///
    /// **The kernel finds the one that is woken, and only among those who sleep there at that moment.** So a wake is never for somebody whose time is over already, while another one
    /// sleeps on.
    pub fn wakes(&self, whom: Wakes, kernel: &impl Naps<W>) {
        let next = |was: u64| {
            if wrong!(AWakeLeavesTheNumber) {
                return (was >= ONE).then_some(was);
            }
            let number = u64::from(low_half(was).wrapping_add(1));
            (was >= ONE).then_some(was & !u64::from(u32::MAX) | number)
        };
        if goes(&self.0, next).is_ok() {
            let whom = if wrong!(AWakeForAllIsForOne) {
                Wakes::One
            } else {
                whom
            };
            kernel.wakes(&self.0, whom)
        }
    }
    /// `SleepConditionVariableSRW` and `SleepConditionVariableCS`: gives the lock back and sleeps, and has the lock again when it's awake, also if it's late.
    pub fn sleeps(&self, lock: &impl Holds, patience: Patience, kernel: &impl Naps<W>) -> Awake {
        // There are never so many threads.
        let counted = goes(&self.0, |was| was.checked_add(ONE));
        let (Ok((_, seen)) | Err(seen)) = counted;
        lock.lets_go();
        let how = kernel.naps(&self.0, low_half(seen), patience);
        let less = |was: u64| {
            let left = was.saturating_sub(ONE);
            let is_last = left < ONE || wrong!(WhoIsLateGoesAsTheLast) && how == Awake::IsLate;
            Some(if is_last && !wrong!(AConditionStaysUsed) {
                0
            } else {
                left
            })
        };
        let (Ok(_) | Err(_)) = goes(&self.0, less);
        lock.has_again();
        how
    }
}

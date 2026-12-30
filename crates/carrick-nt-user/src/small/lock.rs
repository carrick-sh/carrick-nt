//! A small lock: one thread has it alone, or any number share it.
use super::*;

/// `SRWLOCK`. **Nobody has a turn.** Whoever gives back the last of it wakes all that wait, and they try again.
///
/// While somebody waits to have it alone, nobody new shares it. So those who share it can't keep that one out for good.
/// A small lock has no time that could be over, so nobody who waits gives up, and no sharer waits for one that isn't there any more.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct SmallLock<W>(pub(super) W);
/// One has it alone.
const ALONE: u64 = 1;
/// Somebody sleeps, or is about to.
const SOMEBODY_WAITS: u64 = 2;
/// One of them wants it alone.
const WANTS_ALONE: u64 = 4;
/// One that shares it. The bits from here on count them.
const ONE: u64 = 8;
/// The upper half counts how often a thread has come to wait, and only programs look at it. On Windows the word is another one with each thread that waits, and `runtime_calls.exe` sees by that how many there are.
const ONE_MORE_WAITS: u64 = 1 << 32;
/// How a thread wants it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wants {
    Alone,
    Shared,
}
impl Wants {
    /// What the word is once this thread has it. `None` if it has to wait.
    fn takes(self, was: u64) -> Option<u64> {
        match self {
            Wants::Alone if was == 0 || wrong!(ALockIsNeverTaken) => Some(was | ALONE),
            Wants::Alone => None,
            Wants::Shared if was & ALONE != 0 => None,
            Wants::Shared if was & WANTS_ALONE != 0 && !wrong!(ASharerPassesWhoWaits) => None,
            // This never comes to the upper half: nobody has so many threads.
            Wants::Shared => was.checked_add(ONE),
        }
    }
    /// What the word is while this thread waits.
    fn waits(self, was: u64) -> u64 {
        let says = match self {
            Wants::Alone => SOMEBODY_WAITS | WANTS_ALONE,
            Wants::Shared => SOMEBODY_WAITS,
        };
        // The lower half stays as it is when the count begins again.
        was.wrapping_add(ONE_MORE_WAITS) | says
    }
}
impl<W: Word> SmallLock<W> {
    /// One of our own. All zeros is a lock that nobody has.
    pub const fn new(word: W) -> SmallLock<W> {
        SmallLock(word)
    }
    /// `InitializeSRWLock`. It needn't have been a lock before.
    pub fn is_made(&self) {
        self.0.is(0)
    }
    fn tries(&self, how: Wants) -> bool {
        goes(&self.0, |was| how.takes(was)).is_ok()
    }
    /// `TryAcquireSRWLockExclusive`.
    pub fn tries_alone(&self) -> bool {
        self.tries(Wants::Alone)
    }
    /// `TryAcquireSRWLockShared`.
    pub fn tries_shared(&self) -> bool {
        self.tries(Wants::Shared)
    }
    fn takes(&self, how: Wants, kernel: &impl Naps<W>) {
        loop {
            // Either it has the lock, or the word says that it waits. The word isn't 0 then, so somebody will give it back and see that.
            let done = goes(&self.0, |was| {
                how.takes(was).or_else(|| Some(how.waits(was)))
            });
            let (Ok((was, now)) | Err((was, now))) = done.map_err(|was| (was, was));
            if how.takes(was).is_some() {
                return;
            }
            // Its time is never over.
            let (Awake::LooksAgain | Awake::IsLate) =
                kernel.naps(&self.0, low_half(now), Patience::FOR_EVER);
        }
    }
    /// `AcquireSRWLockExclusive`.
    pub fn takes_alone(&self, kernel: &impl Naps<W>) {
        self.takes(Wants::Alone, kernel)
    }
    /// `AcquireSRWLockShared`.
    pub fn takes_shared(&self, kernel: &impl Naps<W>) {
        self.takes(Wants::Shared, kernel)
    }
    /// `ReleaseSRWLockExclusive`. Only for the thread that has it.
    pub fn gives_alone(&self, kernel: &impl Naps<W>) {
        self.gives(|_| 0, kernel)
    }
    /// `ReleaseSRWLockShared`. Only for one of those that share it.
    pub fn gives_shared(&self, kernel: &impl Naps<W>) {
        let one_less = |was: u64| {
            let left = was.saturating_sub(ONE);
            let sharers = if wrong!(ACountKeepsALock) {
                left
            } else {
                low_half(left).into()
            };
            if sharers < ONE { 0 } else { left }
        };
        self.gives(one_less, kernel)
    }
    fn gives(&self, left: impl Fn(u64) -> u64, kernel: &impl Naps<W>) {
        let done = goes(&self.0, |was| Some(left(was)));
        let (Ok((was, now)) | Err((was, now))) = done.map_err(|was| (was, was));
        if now == 0 && was & SOMEBODY_WAITS != 0 && !wrong!(ALockIsGivenBackInSilence) {
            kernel.wakes(&self.0, Wakes::All)
        }
    }
}

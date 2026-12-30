//! Small locks (`SRWLOCK`), conditions, and work that is done once (`runtime_calls.json`).
//!
//! **Each has 8 bytes in the program's own memory, and they are all that there is of it.** Nobody lists them, and nobody has to give one back. All 8 are 0 while nobody has or
//! wants anything.
//!
//! **Whoever has to wait sleeps on the lower half of its word, and only for as long as that is what it has seen** ([`Naps`]). Whoever wakes has changed that half before. So a thread
//! that has looked and doesn't sleep yet finds another value, and doesn't sleep at all. A sleep may end for no reason, so everybody looks again.
//!
//! **After a thread has let go of one of these it only names the address, and never touches the word again.** The program may have given the memory back by then.
use crate::{Shared64, heap::Word};
use carrick_nt_abi::Win32Error;
use carrick_wire::{low_half, wrong};

mod condition;
mod list;
mod lock;
#[cfg(test)]
pub(crate) mod model;
mod once;
pub use condition::{Alone, Condition, Holds, Shares};
pub use list::Chain;
pub use lock::SmallLock;
pub use once::{After, Begins, Flags, Once};

/// Who is woken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wakes {
    /// The one that has slept there for the longest time.
    One,
    /// All that sleep there.
    All,
}
/// Why somebody is awake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Awake {
    /// Somebody has woken it, or the word was another one already, or for no reason.
    LooksAgain,
    /// Its time is over.
    IsLate,
}
/// How long somebody sleeps at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience(u32);
impl Patience {
    /// As long as it takes: `INFINITE`.
    pub const FOR_EVER: Patience = Patience(u32::MAX);
    /// Bare: a count of milliseconds, or `INFINITE`, as a program says it.
    pub const fn of(milliseconds: u32) -> Patience {
        Patience(milliseconds)
    }
    /// Bare: the same.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}
/// Where threads sleep on the lower half of a word.
pub trait Naps<W> {
    /// It doesn't sleep if that half isn't `was`, and that is asked in the same step that makes it one that can be woken.
    ///
    /// Bare: what the half was.
    fn naps(&self, at: &W, was: u32, patience: Patience) -> Awake;
    /// The word needn't be there any more.
    fn wakes(&self, at: &W, whom: Wakes);
}
/// Goes from what the word was to what `to` makes of it, and gives back both. If somebody else was faster, `to` is asked again. If it says nothing, nothing happens, and what the
/// word was is the error.
pub(crate) fn goes<W: Word>(word: &W, to: impl Fn(u64) -> Option<u64>) -> Result<(u64, u64), u64> {
    let mut was = word.now();
    loop {
        let next = to(was).ok_or(was)?;
        match word.goes(was, next) {
            Ok(()) => return Ok((was, next)),
            Err(now) => was = now,
        }
    }
}
const _: () = {
    carrick_wire::laid_out(size_of::<SmallLock<Shared64>>() == 8);
    carrick_wire::laid_out(size_of::<Condition<Shared64>>() == 8);
    carrick_wire::laid_out(size_of::<Once<Shared64>>() == 8);
    carrick_wire::laid_out(size_of::<Chain<Shared64>>() == 8);
};

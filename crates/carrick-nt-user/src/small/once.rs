//! Work that one thread does, and all others wait for.
use super::*;

/// `INIT_ONCE`. Its lower two bits say how far the work is, and the others are its result: "The low-order INIT_ONCE_CTX_RESERVED_BITS of lpContext must be zero", and that is 2.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct Once<W>(W);
/// One thread does it.
const BEGUN: u64 = 1;
/// The same, and somebody waits for it.
const IS_AWAITED: u64 = 3;
const DONE: u64 = 2;
const HOW_FAR: u64 = 3;
/// What a program wants when it begins (`INIT_ONCE_CHECK_ONLY` and `INIT_ONCE_ASYNC`), or as it says how the work ended (`INIT_ONCE_ASYNC` and `INIT_ONCE_INIT_FAILED`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(u32);
impl Flags {
    /// None of them.
    pub const NONE: Flags = Flags(0);
    /// It only wants to know whether the work is done.
    pub const LOOKS: Flags = Flags(1);
    /// Others may do the same work beside it.
    pub const BESIDE_OTHERS: Flags = Flags(2);
    /// It couldn't be done.
    pub const FAILED: Flags = Flags(4);
    /// Bare: bits, as a program says them.
    pub const fn of(bits: u32) -> Flags {
        Flags(bits)
    }
}
/// What a thread that wants the work done hears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begins {
    /// It has to do it now, and say how it ended.
    Itself,
    /// It's done. Bare: the result, as the program has said it.
    IsDone(u64),
}
impl<W: Word> Once<W> {
    /// `InitOnceBeginInitialize`. It waits if another thread is at it.
    pub fn begins(&self, flags: Flags, kernel: &impl Naps<W>) -> Result<Begins, Win32Error> {
        if ![Flags::NONE, Flags::LOOKS, Flags::BESIDE_OTHERS].contains(&flags) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        loop {
            let was = self.0.now();
            if was & HOW_FAR == DONE {
                return Ok(Begins::IsDone(was & !HOW_FAR));
            }
            if flags == Flags::LOOKS {
                return Err(Win32Error::GEN_FAILURE);
            }
            if flags == Flags::BESIDE_OTHERS {
                // Nobody on our way does that. One thread alone and several beside each other don't go together.
                let is_free = was == 0;
                let why = [
                    Win32Error::INVALID_PARAMETER,
                    Win32Error::CALL_NOT_IMPLEMENTED,
                ];
                return Err(why[usize::from(is_free)]);
            }
            if was == 0 || wrong!(TwoDoTheWork) {
                if self.0.goes(was, BEGUN).is_ok() {
                    return Ok(Begins::Itself);
                }
                continue;
            }
            if self.0.goes(was, IS_AWAITED).is_ok() {
                // Its time is never over.
                let (Awake::LooksAgain | Awake::IsLate) =
                    kernel.naps(&self.0, low_half(IS_AWAITED), Patience::FOR_EVER);
            }
        }
    }
    /// `InitOnceComplete`.
    ///
    /// Bare: the result, as the program says it.
    pub fn ends(&self, flags: Flags, result: u64, kernel: &impl Naps<W>) -> Result<(), Win32Error> {
        let next = match flags {
            Flags::NONE if result & HOW_FAR == 0 => result | DONE,
            Flags::FAILED if result == 0 && !wrong!(FailedWorkIsDone) => 0,
            Flags::FAILED if result == 0 => DONE,
            Flags::BESIDE_OTHERS => return Err(Win32Error::CALL_NOT_IMPLEMENTED),
            _ => return Err(Win32Error::INVALID_PARAMETER),
        };
        let is_begun = |was: u64| was == BEGUN || was == IS_AWAITED;
        let done = goes(&self.0, |was| is_begun(was).then_some(next));
        let (was, _) = done.map_err(|_| Win32Error::GEN_FAILURE)?;
        if was == IS_AWAITED && !wrong!(WorkEndsInSilence) {
            kernel.wakes(&self.0, Wakes::All)
        }
        Ok(())
    }
}

//! A semaphore: how many waits it lets through, and how it gets more.
//!
//! **Whoever gives it more holds its lock for a few of those who wait, and then pauses.** So a big number comes in portions, and what isn't there yet is
//! *coming*. Whoever gives goes on until all of it is there, also if it's killed meanwhile.
//!
//! **Nobody sees that.** After each hold either somebody waits and nothing is left, or nobody waits. So whoever comes while others wait stands behind
//! them. And whoever wants to know how many are left, because it waits, looks or gives more, first helps to bring what is coming. Then all numbers are as
//! if everything had come in one hold.
//!
//! The rules are written once, for any lock. The kernel runs them with the object's own, and `waits::model` with loom's.
use carrick_nt_abi::NtStatus;
use carrick_wire::wrong;

/// How many waits a semaphore lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Counts {
    /// Bare: a count of waits.
    left: u32,
    /// Nobody ever gives it more than so many.
    ///
    /// Bare: a count of waits.
    most: u32,
    /// Somebody has given it so many more, and is on the way with them.
    ///
    /// Bare: a count of waits.
    coming: u32,
    gift: Gift,
}
/// Which time it is that somebody has given it more.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gift(u64);
/// What a hold leaves to do.
#[must_use = "nobody else brings the rest"]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    Nothing,
    /// Some of this one is still coming.
    Of(Gift),
}
/// How a gift begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begun {
    /// Another one is on its way, and this hold has helped with that.
    NotYet(Rest),
    /// It would have let so many through before.
    ///
    /// Bare: a count of waits.
    Yes(u32, Rest),
}
impl Counts {
    /// Bare: a count of waits. A test is over sooner with few.
    pub(crate) const IN_ONE_HOLD: u32 = if cfg!(test) { 1 } else { 64 };
    /// "This value must be greater than or equal to zero and less than or equal to lMaximumCount", and that one "must be greater than zero".
    ///
    /// Bare: two counts, as a program says them.
    pub(crate) fn of(left: i32, most: i32) -> Result<Counts, NtStatus> {
        let is_right = 0 <= left && left <= most && most > 0;
        if !is_right && !wrong!(ASemaphoreCanBeAnything) {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        let [left, most] = [left, most].map(i32::cast_unsigned);
        Ok(Counts {
            left,
            most,
            coming: 0,
            gift: Gift(0),
        })
    }
    pub(crate) fn lets_go(&self) -> bool {
        self.left > 0
    }
    /// As [`State::is_over`](carrick_sync::State::is_over).
    pub(crate) fn is_over(&self) -> bool {
        self.left == 0 || wrong!(TheLastOneIsForNobody) && self.left == 1
    }
    /// Somebody goes through.
    pub(crate) fn takes_one(&mut self) {
        if !wrong!(ASemaphoreCountsNobody) {
            self.left = self.left.saturating_sub(1)
        }
    }
    /// More, or nothing if that is more than there may be.
    ///
    /// Bare: a count of waits, as a program says it.
    fn begins(&mut self, more: i32) -> Result<Begun, NtStatus> {
        if more <= 0 && !wrong!(ASemaphoreTakesNothing) {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        if self.coming > 0 && !wrong!(AGiftEndsTheLastOne) {
            return Ok(Begun::NotYet(self.brings_some()));
        }
        let more = more.cast_unsigned();
        if self.left.saturating_add(more) > self.most && !wrong!(ASemaphoreHasNoMost) {
            return Err(NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED);
        }
        let before = self.left;
        self.coming = more;
        self.gift = Gift(self.gift.0.wrapping_add(1));
        Ok(Begun::Yes(before, self.brings_some()))
    }
    /// The next portion. If something is left at the beginning of a hold, nobody waits, and then all of it is one.
    fn brings_some(&mut self) -> Rest {
        let some = if self.left > 0 || wrong!(AGiftComesAtOnce) {
            self.coming
        } else {
            self.coming.min(Self::IN_ONE_HOLD)
        };
        self.left = self.left.saturating_add(some);
        self.coming = self.coming.saturating_sub(some);
        self.rest()
    }
    fn rest(&self) -> Rest {
        if self.coming > 0 {
            Rest::Of(self.gift)
        } else {
            Rest::Nothing
        }
    }
    /// The next portion of this one, unless others have brought all of it.
    fn goes_on(&mut self, gift: Gift) -> Rest {
        if self.rest() == Rest::Of(gift) {
            self.brings_some()
        } else {
            Rest::Nothing
        }
    }
}

/// The lock of a semaphore, for one thread. After each hold as many of those who wait go as it lets through, the first ones first.
pub(crate) trait Holds {
    /// Why a thread doesn't go on.
    type Dying;
    fn with<R>(&mut self, run: impl FnOnce(&mut Counts) -> R) -> R;
    /// Others may do something. It can be called again after it has said that the thread is dying.
    fn pauses(&mut self) -> Result<(), Self::Dying>;
}
/// Why nobody has given anything, or why nobody hears that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unsaid<D> {
    Refused(NtStatus),
    /// If it had begun, all of it has come.
    Dying(D),
}
/// Lets so many more through. The answer is how many it would have let through before.
///
/// Bare: counts of waits, the first one as a program says it.
pub(crate) fn gives<H: Holds>(its: &mut H, more: i32) -> Result<u32, Unsaid<H::Dying>> {
    let (before, mut rest) = loop {
        match its.with(|counts| counts.begins(more)) {
            Err(why) => return Err(Unsaid::Refused(why)),
            Ok(Begun::Yes(before, rest)) => break (before, rest),
            Ok(Begun::NotYet(Rest::Nothing)) => {}
            Ok(Begun::NotYet(Rest::Of(_))) => its.pauses().map_err(Unsaid::Dying)?,
        }
    };
    let mut end = Ok(());
    while let Rest::Of(gift) = rest {
        end = end.and(its.pauses());
        if end.is_err() && wrong!(AKilledGiverKeepsTheRest) {
            break;
        }
        rest = its.with(|counts| counts.goes_on(gift))
    }
    end.map(|()| before).map_err(Unsaid::Dying)
}
/// Before somebody waits or looks: all that was given before is there. If this thread is killed meanwhile, whoever gave it goes on.
pub(crate) fn is_all_there<H: Holds>(its: &mut H) -> Result<(), H::Dying> {
    if wrong!(NobodyHelpsAGiver) {
        return Ok(());
    }
    let mut rest = its.with(|counts| counts.rest());
    while let Rest::Of(gift) = rest {
        rest = its.with(|counts| counts.goes_on(gift));
        if rest != Rest::Nothing {
            its.pauses()?
        }
    }
    Ok(())
}

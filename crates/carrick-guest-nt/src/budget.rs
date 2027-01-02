//! How many records some programs may have in the kernel's memory, all of them together, and who has them.
//!
//! **Whoever makes a record asks first, and the answer lies in the record.** It gives itself back when the record goes, wherever that is: when a handle
//! is closed, when the making fails half way, when a program is killed or a container ends. So nobody has to think of it.
//!
//! **Nobody waits here.** If there is no room, that is an answer, and the caller says so to its program. A record that goes makes room at once.
//!
//! Nothing here knows what the records are. The count is one number that nobody finds anything else by, so it needs no lock and no order.
use carrick_mem::{Pooled, Ref, Sys, TakeError};
use carrick_sync::{At, AtomU64, Drain};
use carrick_wire::{StartError, check, wrong};
use core::sync::atomic::Ordering::Relaxed;

/// So many records.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Amount(u64);
impl Amount {
    pub(crate) const NONE: Amount = Amount(0);
    pub(crate) const ONE: Amount = Amount(1);
    /// Bare: a count.
    pub(crate) const fn of(records: u32) -> Amount {
        Amount(records as u64)
    }
    /// What a program has chosen the length of: one for each KiB that it has begun, and one if it's empty.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn of_bytes(bytes: usize) -> Amount {
        if wrong!(LongNewsAreOneRecord) {
            return Amount::ONE;
        }
        Amount(bytes.div_ceil(1024).max(1) as u64)
    }
}
/// There are as many as there may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Full;
/// Why there is no new record.
#[derive(Debug)]
pub(crate) enum NoRecord {
    Full,
    Take(TakeError),
}
impl From<Full> for NoRecord {
    fn from(_: Full) -> Self {
        NoRecord::Full
    }
}
impl From<TakeError> for NoRecord {
    fn from(why: TakeError) -> Self {
        NoRecord::Take(why)
    }
}
impl From<NoRecord> for StartError {
    fn from(why: NoRecord) -> Self {
        match why {
            NoRecord::Full => StartError::NoMemory,
            NoRecord::Take(why) => why.into(),
        }
    }
}

/// One count, and how far it may go.
pub(crate) struct Budget<S: Sys> {
    taken: S::U64,
    most: Amount,
}
impl<S: Sys> Budget<S> {
    pub(crate) fn new(most: Amount) -> Budget<S> {
        let taken = S::U64::new(0);
        Budget { taken, most }
    }
    /// Bare: a count.
    #[cfg(test)]
    pub(crate) fn now(&self) -> u64 {
        self.taken.load(Relaxed)
    }
    /// Room for so many more, before anybody makes them. It's all of them or none.
    pub(crate) fn takes(this: &Ref<Self>, amount: Amount) -> Result<Taken<S>, Full> {
        let mut now = this.taken.load(Relaxed);
        loop {
            let with = now.checked_add(amount.0).ok_or(Full)?;
            if with > this.most.0 {
                return Err(Full);
            }
            // If somebody else was faster, there is another number now, and it's looked at like the first one.
            match this.taken.cas(now, with, Relaxed, Relaxed) {
                Ok(_) => break,
                Err(other) => now = other,
            }
        }
        let by = this.clone();
        Ok(Taken { by, amount })
    }
}
impl<S: Sys> Pooled for Budget<S> {
    /// Everybody who has taken something keeps it alive.
    fn last(&mut self, _: &mut At<'_, Drain>) {
        let left = self.taken.load(Relaxed);
        check(left == 0, "records have gone, and still count")
    }
}
/// Room for some records. It counts for as long as it's there.
#[must_use]
pub(crate) struct Taken<S: Sys> {
    by: Ref<Budget<S>>,
    amount: Amount,
}
impl<S: Sys> Drop for Taken<S> {
    fn drop(&mut self) {
        if !wrong!(ARecordCountsForEver) {
            self.by.taken.sub(self.amount.0, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests;

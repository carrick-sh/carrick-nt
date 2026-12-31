//! A name that a program has given to something, as a key in a list of names. It never changes.
use carrick_mem::{Bytes, Ref, Sys, TakeError};
use carrick_sync::{At, MayWaitForever};
use core::{cmp::Ordering, marker::PhantomData};

/// The name of an `Of`. A name of one kind is never looked for among those of another.
///
/// Whoever makes it brings the letters into the form in which two names are the same if all of their bytes are.
pub(crate) struct Letters<Of, S: Sys>(Ref<Bytes<S>>, PhantomData<fn() -> Of>);
impl<Of, S: Sys> Letters<Of, S> {
    /// Bare: a name's bytes.
    pub(crate) fn new<H: MayWaitForever>(
        at: &mut At<'_, H>,
        all: &[u8],
    ) -> Result<Letters<Of, S>, TakeError> {
        let its = Bytes::new(at, all)?;
        Ok(Letters(its.share(at)?, PhantomData))
    }
    /// Bare: as [`new`](Self::new) has got them.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}
impl<Of, S: Sys> Clone for Letters<Of, S> {
    fn clone(&self) -> Self {
        Letters(self.0.clone(), PhantomData)
    }
}
impl<Of, S: Sys> PartialEq for Letters<Of, S> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl<Of, S: Sys> Eq for Letters<Of, S> {}
impl<Of, S: Sys> PartialOrd for Letters<Of, S> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<Of, S: Sys> Ord for Letters<Of, S> {
    fn cmp(&self, other: &Self) -> Ordering {
        let bytes: &[u8] = &self.0;
        bytes.cmp(&other.0)
    }
}

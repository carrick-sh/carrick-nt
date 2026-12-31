//! Whether what goes on after its call is over, and how it went (`GetOverlappedResult`).
//!
//! The kernel writes the count, and behind it the status. **So whoever asks reads the status first and the count behind that,** and the count only if the status says that it's over. The other
//! way round, a program would hear that all is well, with the count from before.
use carrick_nt_abi::{IoStatusBlock, NtStatus};
use carrick_wire::wrong;

#[cfg(test)]
mod model;

/// A status block that somebody else may write to just now.
pub trait StatusBlock {
    /// One look at the first word.
    fn status(&self) -> NtStatus;
    /// Nothing that is read after this comes from before the last [`status`](Self::status).
    fn fence(&self);
    /// One look at the second word.
    ///
    /// Bare: a count of bytes.
    fn count(&self) -> u64;
}
/// `None` while it goes on.
pub fn is_over(block: &impl StatusBlock) -> Option<IoStatusBlock> {
    let early = wrong!(TheCountIsReadFirst).then(|| block.count());
    let status = block.status();
    if status == NtStatus::STATUS_PENDING {
        return None;
    }
    if !wrong!(TheCountIsntBehindItsStatus) {
        block.fence()
    }
    Some(IoStatusBlock {
        status,
        information: early.unwrap_or_else(|| block.count()),
        ..IoStatusBlock::default()
    })
}

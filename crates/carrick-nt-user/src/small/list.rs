//! A list to which any thread adds an entry at its front, and from which one takes all of them.
use super::*;

/// The part of an `SLIST_HEADER` that says where the first entry is, or 0. The entries lie in the program's memory, and each begins with the address of the next one.
///
/// Nobody takes one entry alone here. That would have to read an entry that another thread may have taken already, and no program on our way asks for it.
///
/// An entry that has been taken may come again while another thread adds one that shall lead to it. The list then begins with the same address as before, and that is
/// still the right one to lead to. So nobody counts how often the list has changed.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct Chain<W>(W);
impl<W: Word> Chain<W> {
    /// `InterlockedPushEntrySList`. It gives back which entry was the first one. `leads_to` writes into the new entry which one comes next, and is asked again if another thread was faster.
    ///
    /// Bare: addresses, as the program says them.
    pub fn adds(&self, new: u64, leads_to: impl Fn(u64)) -> u64 {
        let done = goes(&self.0, |first| {
            if !wrong!(AnEntryIsSeenTooEarly) {
                leads_to(first)
            }
            Some(new)
        });
        // It always goes, so both say the same.
        let (Ok((first, _)) | Err(first)) = done;
        if wrong!(AnEntryIsSeenTooEarly) {
            leads_to(first)
        }
        first
    }
    /// `InterlockedFlushSList`: the list is empty now, and this was its first entry.
    ///
    /// Bare: as above.
    pub fn takes_all(&self) -> u64 {
        let (Ok((first, _)) | Err(first)) = goes(&self.0, |_| Some(0));
        first
    }
}

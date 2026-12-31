//! Functions that a program gives away to run (`QueueUserWorkItem`): each has a thread of its own, up to a limit.
//!
//! **One lock guards how many threads there are, and a line.** An item goes into the line only while there are as many threads as there may be. A thread that is done with one takes the first from
//! the line, and if there is none it counts itself out and ends, both in one hold. So as long as something is in line, all threads are busy, and nothing is left behind.
//!
//! **Nobody waits, and nobody is woken.** No thread is there without an item. No function of the program's runs with the lock held.
//!
//! **If a thread can't be made, whoever wants it hears so at once,** also if others run. One item must never wait for another as long as there may be more threads.
use carrick_wire::wrong;

/// How many threads a program has for its items at most ("By default, the thread pool has a maximum of 512 threads per process").
///
/// Bare: a count.
pub const ITEMS_AT_ONCE: u32 = 512;

/// How many threads there are, and the line. Whoever touches it has its lock.
#[derive(Debug)]
pub struct Items<I> {
    /// How many there may be.
    limit: u32,
    threads: u32,
    /// The first in line, and the last one.
    line: Option<(I, I)>,
}
impl<I: Copy> Items<I> {
    /// There is no thread yet, and nobody is in line.
    ///
    /// Bare: a count.
    pub const fn new(limit: u32) -> Self {
        Items {
            limit,
            threads: 0,
            line: None,
        }
    }
    fn takes<K: Keeps<Item = I>>(&mut self, keeps: &K, item: I) -> Result<(), K::Failed> {
        if self.threads < self.limit {
            if wrong!(TheFailedOneStaysCounted) {
                self.threads = self.threads.saturating_add(1);
                return keeps.makes_a_thread(item);
            }
            keeps.makes_a_thread(item)?;
            self.threads = self.threads.saturating_add(1);
            return Ok(());
        }
        let first = match self.line {
            Some((first, last)) => {
                keeps.puts_behind(last, item);
                first
            }
            None => item,
        };
        self.line = Some((first, item));
        Ok(())
    }
    fn first<K: Keeps<Item = I>>(&mut self, keeps: &K) -> Option<I> {
        let (first, last) = self.line?;
        self.line = keeps.behind(first).map(|next| (next, last));
        Some(first)
    }
    fn is_left(&mut self) {
        self.threads = self.threads.saturating_sub(1)
    }
}
/// What the items live in: their lock, their memory and the kernel.
pub trait Keeps {
    /// One item. Nothing is behind a new one.
    type Item: Copy;
    /// Why there is no thread.
    type Failed;
    /// With the lock held.
    fn with<R>(&self, does: impl FnOnce(&mut Items<Self::Item>) -> R) -> R;
    /// A new thread runs [`works`] with this item. The lock is held, so nobody ever counts a thread that isn't there.
    fn makes_a_thread(&self, item: Self::Item) -> Result<(), Self::Failed>;
    /// Remembers which one comes behind another. The lock is held.
    fn puts_behind(&self, item: Self::Item, next: Self::Item);
    /// Which one that is. The lock is held.
    fn behind(&self, item: Self::Item) -> Option<Self::Item>;
    /// Gives the item's memory back, and then calls the program's function.
    fn runs(&self, item: Self::Item);
}
/// `QueueUserWorkItem`. If it fails, the item stays the caller's.
pub fn queues<K: Keeps>(keeps: &K, item: K::Item) -> Result<(), K::Failed> {
    keeps.with(|all| all.takes(keeps, item))
}
/// What a new thread does, from its first item to its end.
pub fn works<K: Keeps>(keeps: &K, first: K::Item) {
    let mut item = first;
    loop {
        keeps.runs(item);
        let next = if wrong!(AThreadLooksAndThenLeaves) {
            let next = keeps.with(|all| all.first(keeps));
            if next.is_none() {
                keeps.with(Items::is_left)
            }
            next
        } else {
            keeps.with(|all| {
                let next = all.first(keeps);
                if next.is_none() {
                    all.is_left()
                }
                next
            })
        };
        let Some(next) = next else {
            return;
        };
        item = next
    }
}

#[cfg(test)]
mod model;

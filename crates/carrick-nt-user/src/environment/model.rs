//! The lists taken through every order in which threads can use them, by loom. Only the words are loom's.
extern crate std;
use super::*;
use loom::{
    model,
    model::Builder,
    sync::Arc,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    thread,
};
use std::vec::Vec;

/// A list has a word for its readers, and how often its memory was given back.
struct Memory {
    newest: Newest<AtomicU64>,
    lists: Vec<(AtomicU64, AtomicU32)>,
}
impl Memory {
    /// The one with this number is `Which(number)`. The first one is number 0, and nobody ever gives it back.
    fn with(lists: u64) -> Arc<Memory> {
        Arc::new(Memory {
            newest: Newest::new(AtomicU64::new(0)),
            lists: (0..=lists)
                .map(|_| (AtomicU64::new(0), AtomicU32::new(0)))
                .collect(),
        })
    }
    fn list(&self, which: Which) -> &(AtomicU64, AtomicU32) {
        &self.lists[usize::try_from(which.0).expect("a number")]
    }
    fn left(&self, which: Which) -> Option<&AtomicU64> {
        (which != Which::FIRST).then(|| &self.list(which).0)
    }
    /// How often its memory was given back.
    fn gone(&self, which: Which) -> u32 {
        self.list(which).1.load(SeqCst)
    }
    fn then(&self, which: Which, then: Then) {
        if then == Then::Goes {
            self.list(which).1.fetch_add(1, SeqCst);
        }
    }
    /// A list that has gone never comes back. So it's enough to look once, right before this thread is done.
    fn reads(&self) {
        let its = self.newest.take();
        assert_eq!(self.gone(its), 0, "somebody still reads it");
        self.then(its, self.newest.back(its, self.left(its)))
    }
    /// Says how often another thread was faster.
    fn makes(&self, new: Which) -> u32 {
        for nth in 0.. {
            let was = self.newest.take();
            assert_eq!(self.gone(was), 0, "somebody still reads it");
            if let Some(then) = self.newest.becomes(was, self.left(was), new) {
                self.then(was, then);
                return nth;
            }
            self.then(was, self.newest.back(was, self.left(was)));
        }
        unreachable!("it counts for ever")
    }
    /// All are gone once but the newest one, and nobody reads that.
    fn at_the_end(&self) {
        let now = Now::of(self.newest.0.now());
        assert_eq!(now.readers, 0, "nobody reads any more");
        for which in (1..self.lists.len() as u64).map(Which) {
            let gone = u32::from(which != now.which);
            assert_eq!(self.gone(which), gone, "how often list {} went", which.0);
        }
    }
}

/// Meanwhile two new lists come, one after the other.
#[test]
fn a_list_stays_while_somebody_reads_it() {
    model(|| {
        let memory = Memory::with(2);
        let other = {
            let memory = memory.clone();
            thread::spawn(move || memory.reads())
        };
        for new in [1, 2] {
            assert_eq!(memory.makes(Which(new)), 0, "nobody else makes one");
        }
        other.join().expect("it ends");
        memory.at_the_end();
    })
}
/// With three threads there are too many orders for a test. So the CPU changes from one thread to another at most twice where it needn't.
#[test]
fn two_threads_read_one_list() {
    let mut few = Builder::new();
    few.preemption_bound = Some(2);
    few.check(|| {
        let memory = Memory::with(2);
        assert_eq!(memory.makes(Which(1)), 0, "it's alone");
        let others = [(); 2].map(|()| {
            let memory = memory.clone();
            thread::spawn(move || memory.reads())
        });
        assert_eq!(memory.makes(Which(2)), 0, "nobody else makes one");
        for other in others {
            other.join().expect("it ends")
        }
        memory.at_the_end();
    })
}
/// Each makes its list from the one that counts then. So one of them is made from the other one, and no word is lost.
#[test]
fn two_threads_make_a_list_each() {
    model(|| {
        let memory = Memory::with(2);
        let other = {
            let memory = memory.clone();
            thread::spawn(move || {
                let was = memory.newest.take();
                let its = memory.newest.becomes(was, memory.left(was), Which(1));
                match its {
                    Some(then) => memory.then(was, then),
                    None => memory.then(was, memory.newest.back(was, memory.left(was))),
                }
                (was, its.is_some())
            })
        };
        let was = memory.newest.take();
        let its = memory.newest.becomes(was, memory.left(was), Which(2));
        match its {
            Some(then) => memory.then(was, then),
            None => memory.then(was, memory.newest.back(was, memory.left(was))),
        }
        let (others, other_did) = other.join().expect("it ends");
        let both = its.is_some() && other_did;
        assert!(!both || was != others, "a word of one of them is lost");
        assert!(its.is_some() || other_did, "one of them is always faster");
    })
}
/// So many threads were ended while they read that nobody can count them. The list stays for ever, and the next one is as any other.
#[test]
fn a_list_with_too_many_readers_stays() {
    model(|| {
        let memory = Memory::with(2);
        let full = Now {
            which: Which(1),
            readers: Now::MANY - 1,
        };
        memory.newest.0.is(full.word());
        assert_eq!(memory.newest.take(), Which(1));
        assert_eq!(
            memory.newest.take(),
            Which(1),
            "the count runs into the list's place"
        );
        let back = memory.newest.back(Which(1), memory.left(Which(1)));
        assert_eq!(back, Then::Stays);
        assert!(
            memory.newest.0.now()
                == Now {
                    readers: Now::MANY,
                    ..full
                }
                .word(),
            "nobody counts any more"
        );
        let then = memory
            .newest
            .becomes(Which(1), memory.left(Which(1)), Which(2));
        assert_eq!(then, Some(Then::Stays));
        assert_eq!(memory.newest.take(), Which(2));
    })
}

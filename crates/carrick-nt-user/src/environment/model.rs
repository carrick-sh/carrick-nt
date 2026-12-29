//! The lists taken through every order in which threads can use them, by loom. The threads run [`Newest::reads`] and [`Newest::sets`], as a
//! program does. Only the words that they share are loom's.
extern crate std;
use super::*;
use loom::{
    model,
    model::Builder,
    sync::Arc,
    sync::atomic::{
        AtomicU32, AtomicU64,
        Ordering::{Relaxed, SeqCst},
    },
    thread,
};
use std::{string::String, sync::OnceLock, vec::Vec};

struct List {
    left: AtomicU64,
    /// How often its memory was given back.
    gone: AtomicU32,
    units: OnceLock<Vec<u16>>,
    /// Whether `units` are written. Only what the threads do with the newest list lets another thread see that, as with a program's memory.
    is_written: AtomicU32,
}
struct Memory {
    newest: Newest<AtomicU64>,
    lists: Vec<List>,
}
impl Lists<AtomicU64> for Memory {
    fn words(&self, which: Which) -> Words<'_> {
        if which == Which::FIRST {
            return Words::of(&[]);
        }
        assert_eq!(self.gone(which), 0, "a list is read after it has gone");
        let its = self.list(which);
        assert_eq!(its.is_written.load(Relaxed), 1, "its words aren't there");
        Words::of(its.units.get().expect("a list that somebody has made"))
    }
    fn left(&self, which: Which) -> Option<&AtomicU64> {
        (which != Which::FIRST).then(|| &self.list(which).left)
    }
    fn makes(&self, units: impl Iterator<Item = u16> + Clone) -> Result<Which, Win32Error> {
        let mut free = (1..).map(Which);
        let which = free.find(|which| self.list(*which).units.set(units.clone().collect()).is_ok());
        let which = which.expect("a free one");
        self.list(which).is_written.store(1, Relaxed);
        Ok(which)
    }
    fn gives_back(&self, which: Which) {
        assert!(which != Which::FIRST, "nobody made the first one");
        self.list(which).gone.fetch_add(1, SeqCst);
    }
}
impl Memory {
    /// With room for so many lists. The first one is number 0, and nobody ever gives it back.
    fn with(lists: u64) -> Arc<Memory> {
        let list = |_| List {
            left: AtomicU64::new(0),
            gone: AtomicU32::new(0),
            units: OnceLock::new(),
            is_written: AtomicU32::new(0),
        };
        Arc::new(Memory {
            newest: Newest::new(AtomicU64::new(0)),
            lists: (0..=lists).map(list).collect(),
        })
    }
    fn list(&self, which: Which) -> &List {
        &self.lists[usize::try_from(which.0).expect("a number")]
    }
    /// How often its memory was given back.
    fn gone(&self, which: Which) -> u32 {
        self.list(which).gone.load(SeqCst)
    }
    /// Sets a word whose name is one letter.
    fn sets(&self, name: u8) {
        let its = self.newest.sets(self, &[name.into()], Some(&[]));
        assert_eq!(its, Ok(()), "there is room")
    }
    /// The names of all words, in their order.
    fn reads(&self) -> String {
        self.newest.reads(self, |words| {
            let names = words.each().flat_map(|(_, word)| word.name);
            let names = char::decode_utf16(names.copied()).map(|one| one.expect("a letter"));
            let names = names.collect();
            // A list that has gone never comes back. So it's enough to look once, right before this thread is done.
            let is_this = |list: &&List| {
                let units = list.units.get();
                units.is_some_and(|units| core::ptr::eq(units.as_ptr(), words.0.as_ptr()))
            };
            if let Some(its) = self.lists.iter().find(is_this) {
                assert_eq!(its.gone.load(SeqCst), 0, "somebody still reads it");
            }
            names
        })
    }
    /// All are gone once but the newest one, and nobody reads that.
    fn at_the_end(&self) {
        let now = Now::of(self.newest.0.now());
        assert_eq!(now.readers, 0, "nobody reads any more");
        for which in (1..self.lists.len() as u64).map(Which) {
            let is_made = self.list(which).units.get().is_some();
            let gone = u32::from(is_made && which != now.which);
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
        memory.sets(b'A');
        memory.sets(b'B');
        let names = other.join().expect("it ends");
        assert!(["", "A", "AB"].contains(&&*names), "it has read {names}");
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
        memory.sets(b'A');
        let others = [(); 2].map(|()| {
            let memory = memory.clone();
            thread::spawn(move || memory.reads())
        });
        memory.sets(b'B');
        for other in others {
            let names = other.join().expect("it ends");
            assert!(["A", "AB"].contains(&&*names), "it has read {names}");
        }
        memory.at_the_end();
    })
}
/// Whoever is slower makes its list once more, from the other one's. So no word is lost.
#[test]
fn two_threads_make_a_list_each() {
    // Nobody gives back the first list, and any other one has to go in the end. So they also begin with one that somebody has made.
    for (made, says) in [(None, "AB"), (Some(b'C'), "ABC")] {
        model(move || {
            let memory = Memory::with(4);
            if let Some(name) = made {
                memory.sets(name)
            }
            let other = {
                let memory = memory.clone();
                thread::spawn(move || memory.sets(b'A'))
            };
            memory.sets(b'B');
            other.join().expect("it ends");
            assert_eq!(memory.reads(), says, "a word of one of them is lost");
            memory.at_the_end();
        })
    }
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
        let left = memory.list(Which(1)).left.now();
        assert_eq!(left, 0, "nobody knows how many read it");
        assert_eq!(memory.newest.take(), Which(2));
        let first = Now {
            which: Which(2),
            readers: 1,
        };
        let now = memory.newest.0.now();
        assert!(
            now == first.word(),
            "the next one begins with its own count"
        );
    })
}

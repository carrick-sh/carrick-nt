//! The lists themselves, taken through every order in which threads can use them, by loom. Only the words are loom's.
extern crate std;
use super::*;
use loom::{model, sync::Arc, sync::atomic::AtomicU64, thread};
use std::vec::Vec;

word!(AtomicU64);

/// A heap with room for a few of the smallest blocks. Each takes two steps, one for its head and one for its bytes.
struct Heap {
    blocks: Blocks<AtomicU64>,
    heads: Vec<[AtomicU64; 2]>,
    /// The region has so many steps.
    end: u64,
}
impl Region for Heap {
    type Word = AtomicU64;
    fn head(&self, at: Place) -> &[AtomicU64; 2] {
        &self.heads[usize::try_from(at.0.get()).expect("a number")]
    }
}
impl Heap {
    fn with_room_for(blocks: usize) -> Heap {
        let end = 1 + 2 * blocks;
        // Behind the region there is memory for one more, so a block that lies outside is seen as one.
        let heads = (0..end + 2).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]);
        Heap {
            blocks: Blocks::new(AtomicU64::new),
            heads: heads.collect(),
            end: u64::try_from(end).expect("a small number"),
        }
    }
    fn take(&self) -> Option<Place> {
        let class = Class::of(8).expect("a short one");
        let its = self.blocks.take(self, class, 8, self.end);
        its.expect("nobody has written over a head")
    }
    fn back(&self, its: Place) -> Result<(), Broken> {
        self.blocks.back(self, its)
    }
    /// All that nobody has, whether somebody had it before or not.
    fn rest(&self) -> Vec<Place> {
        let mut all: Vec<Place> = Vec::new();
        while let Some(one) = self.take() {
            assert!(!all.contains(&one), "a block is in the list twice");
            all.push(one)
        }
        all
    }
}

/// One thread looks at the front of the list and at what is behind it. Meanwhile another one takes both, and gives the first one back. So the
/// front is the same block as before, and what was behind it belongs to somebody.
#[test]
fn a_block_comes_back_while_another_looks() {
    model(|| {
        let heap = Arc::new(Heap::with_room_for(3));
        let [one, two] = [(); 2].map(|()| heap.take().expect("there is room"));
        for its in [two, one] {
            heap.back(its).expect("it's the program's")
        }
        let other = {
            let heap = heap.clone();
            thread::spawn(move || {
                let first = heap.take().expect("there is room");
                let second = heap.take().expect("there is room");
                heap.back(first).expect("it's the program's");
                second
            })
        };
        let mut all = std::vec![heap.take().expect("there is room")];
        all.push(other.join().expect("it ends"));
        all.extend(heap.rest());
        all.sort();
        let len = all.len();
        all.dedup();
        assert_eq!(all.len(), len, "two have the same block");
        assert_eq!(len, 3, "a block is lost");
    })
}
/// It's the program's mistake, and one of the two threads hears of it. The block is there once.
#[test]
fn two_give_back_one_block() {
    model(|| {
        let heap = Arc::new(Heap::with_room_for(2));
        let its = heap.take().expect("there is room");
        let other = {
            let heap = heap.clone();
            thread::spawn(move || heap.back(its))
        };
        let both = [heap.back(its), other.join().expect("it ends")];
        let done = both.iter().filter(|done| done.is_ok()).count();
        assert_eq!(done, 1, "one of them has to hear that it's wrong");
        assert_eq!(heap.rest().len(), 2);
    })
}
/// Two threads want a new one, and there is room for one.
#[test]
fn the_last_block_of_the_region() {
    model(|| {
        let heap = Arc::new(Heap::with_room_for(1));
        let other = {
            let heap = heap.clone();
            thread::spawn(move || heap.take())
        };
        let both = [heap.take(), other.join().expect("it ends")];
        assert_eq!(both.iter().flatten().count(), 1, "there is room for one");
        assert_eq!(heap.rest(), [], "refused ones have moved the front");
    })
}
/// One gives a block back while another one takes one, so that what the first has written there is what the second finds.
#[test]
fn a_block_goes_from_one_to_the_other() {
    model(|| {
        let heap = Arc::new(Heap::with_room_for(2));
        let its = heap.take().expect("there is room");
        let other = {
            let heap = heap.clone();
            thread::spawn(move || heap.back(its).expect("it's the program's"))
        };
        let got = heap.take().expect("there is room");
        let head = heap.blocks.head(&*heap, got).expect("a block");
        assert_eq!(head.wanted(), Ok(8), "its head isn't there yet");
        other.join().expect("it ends");
        assert_eq!(heap.rest().len(), 1);
    })
}

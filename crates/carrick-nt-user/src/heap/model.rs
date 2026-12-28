//! The lists themselves, taken through every order in which threads can use them, by loom. Only the words are loom's.
extern crate std;
use super::*;
use loom::{model, model::Builder, sync::Arc, sync::atomic::AtomicU64, thread};
use std::vec::Vec;

word!(AtomicU64);

const LEN: u64 = 8;
/// A heap with room for a few of the smallest blocks. Each takes two steps, one for its head and one for its bytes.
struct Heap {
    blocks: Blocks<AtomicU64>,
    heads: Vec<[AtomicU64; 2]>,
    /// The region has so many steps.
    end: Place,
}
impl Region for Heap {
    type Word = AtomicU64;
    fn head(&self, at: Place) -> &[AtomicU64; 2] {
        &self.heads[usize::try_from(at.0.get()).expect("a number")]
    }
    fn end(&self) -> Place {
        self.end
    }
}
impl Heap {
    fn with_room_for(blocks: usize) -> Heap {
        let end = 1 + 2 * blocks;
        // Behind the region there is memory for one more, so a block that lies outside is seen as one.
        let heads = (0..end + 2).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]);
        Heap {
            blocks: Blocks {
                lists: core::array::from_fn(|_| AtomicU64::new(0)),
                used: AtomicU64::new(0),
            },
            heads: heads.collect(),
            end: Place::at(end as u64 * STEP).expect("a place"),
        }
    }
    fn take(&self) -> Option<Place> {
        let its = self.blocks.take(self, Short::of(LEN).expect("a short one"));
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
        assert_eq!(head.wanted(), Ok(LEN), "its head isn't there yet");
        other.join().expect("it ends");
        assert_eq!(heap.rest().len(), 1);
    })
}

/// All orders in which nobody is interrupted more often than that. With all others it would take minutes.
fn model_with(switches: usize, test: impl Fn() + Sync + Send + 'static) {
    let mut some = Builder::new();
    some.preemption_bound = Some(switches);
    some.check(test)
}
/// The same, once for each of these threads, and what each of them says.
fn each<const N: usize, T: 'static>(does: [fn(&Heap) -> T; N], heap: &Arc<Heap>) -> Vec<T> {
    let all = does.map(|does| {
        let heap = heap.clone();
        thread::spawn(move || does(&heap))
    });
    let all = all.into_iter();
    all.map(|one| one.join().expect("it ends")).collect()
}
fn takes(heap: &Heap) -> Place {
    heap.take().expect("there is room")
}
fn first() -> Place {
    Place::at(STEP).expect("a place")
}
/// One takes a block, gives it back and takes it again while another one looks. The lists' count begins right before it comes round.
#[test]
fn the_count_comes_round() {
    for before in 0..3 {
        model_with(3, move || {
            let heap = Arc::new(Heap::with_room_for(2));
            for its in [takes(&heap), takes(&heap)] {
                heap.back(its).expect("it's the program's")
            }
            let list = &heap.blocks.lists[0];
            let mut front = Front::of(list.now());
            front.count = u32::MAX - before;
            list.is(front.word());
            let again = |heap: &Heap| {
                heap.back(takes(heap)).expect("it's the program's");
                takes(heap)
            };
            let all = each([again, takes], &heap);
            assert_ne!(all[0], all[1], "two have the same block");
        })
    }
}
#[test]
fn three_take_and_give_back() {
    model_with(1, || {
        let heap = Arc::new(Heap::with_room_for(3));
        for its in [takes(&heap), takes(&heap)] {
            heap.back(its).expect("it's the program's")
        }
        let does = |heap: &Heap| heap.back(takes(heap)).expect("it's the program's");
        each([does; 3], &heap);
        assert_eq!(heap.rest().len(), 3, "a block is lost");
    })
}
#[test]
fn three_give_back_one_block() {
    model_with(3, || {
        let heap = Arc::new(Heap::with_room_for(2));
        assert_eq!(takes(&heap), first());
        let all = each([|heap: &Heap| heap.back(first()); 3], &heap);
        let done = all.iter().filter(|done| done.is_ok()).count();
        assert_eq!(done, 1, "one of them has to hear that it's right");
        assert_eq!(heap.rest().len(), 2);
    })
}
#[test]
fn two_give_back_and_a_third_takes() {
    model_with(3, || {
        let heap = Arc::new(Heap::with_room_for(2));
        assert_eq!(takes(&heap), first());
        let gives = |heap: &Heap| heap.back(first()).is_ok();
        let its = |heap: &Heap| heap.take().is_some();
        let all = each([gives, gives, its], &heap);
        assert!(all[2], "there was room");
        // If the third one got the block from the list, the slower one of the two may have given it back once more. That is right by then.
        assert!(all[0] || all[1], "nobody has given it back");
        let left = heap.rest().len();
        assert_eq!(left, if all[0] && all[1] { 2 } else { 1 });
    })
}
/// One of them comes first. If the block has gone, nobody makes it longer.
#[test]
fn a_block_becomes_longer_and_goes() {
    model(|| {
        let heap = Arc::new(Heap::with_room_for(1));
        assert_eq!(takes(&heap), first());
        let gives = |heap: &Heap| heap.back(first()).is_ok();
        let becomes = |heap: &Heap| {
            let head = heap.blocks.head(heap, first()).expect("a block");
            head.becomes(16, Moves::ItHasNoRoom).is_ok()
        };
        let all = each([gives, becomes], &heap);
        assert!(all[0] || all[1], "neither of them");
        assert_eq!(
            heap.rest().len(),
            all[0].into(),
            "it's lost, or there twice"
        );
    })
}

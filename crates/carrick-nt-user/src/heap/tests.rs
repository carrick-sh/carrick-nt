//! Lengths, places, and what one thread alone can do wrong.
extern crate std;
use super::*;
use core::sync::atomic::AtomicU64;
use std::vec::Vec;

struct Heads(Vec<[AtomicU64; 2]>);
impl Region for Heads {
    type Word = AtomicU64;
    fn head(&self, at: Place) -> &[AtomicU64; 2] {
        &self.0[usize::try_from(at.0.get()).expect("a number")]
    }
    fn end(&self) -> Place {
        Place::at(STEPS * STEP).expect("a place")
    }
}
const STEPS: u64 = 1 << 12;
fn heap() -> (Blocks<AtomicU64>, Heads) {
    let heads = (0..STEPS).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]);
    (Blocks::new(), Heads(heads.collect()))
}
fn class(len: u64) -> Class {
    Class::of(len).expect("a short one")
}

fn short(len: u64) -> Short {
    Short::of(len).expect("a short one")
}

/// Each length has the smallest class with room for it, and never more than a quarter of that is empty, but for the shortest ones.
#[test]
fn every_length_has_its_class() {
    let rooms: Vec<_> = (0..=u8::MAX).map_while(|nth| Class(nth).room()).collect();
    assert_eq!(rooms.len(), Class::ALL);
    assert!(rooms.is_sorted_by(|one, next| one < next), "{rooms:?}");
    assert_eq!(rooms.last(), Some(&Class::MOST));
    assert!(rooms.iter().all(|room| room.is_multiple_of(STEP)));
    for len in 0..=Class::MOST {
        let smallest = rooms.iter().find(|room| **room >= len).expect("a room");
        assert_eq!(class(len).room(), Some(*smallest), "a block of {len}");
        assert!(len < 64 || smallest - len <= smallest / 4, "{len}");
    }
    assert_eq!(Class::of(Class::MOST + 1), None);
    assert_eq!(Class::LONG.room(), None);
}
#[test]
fn a_place_is_a_multiple_of_16() {
    assert_eq!(Place::at(0), None, "that means that there is none");
    assert_eq!(Place::at(8), None);
    assert_eq!(Place::at(16).map(Place::bytes), Some(16));
    let last = (1 << 36) - 16;
    assert_eq!(Place::at(last).map(Place::bytes), Some(last));
    assert_eq!(Place::at(1 << 36), None);
}
/// No two blocks have a byte in common, and the last one that was given back is the first one that comes again.
#[test]
fn blocks_lie_beside_each_other() {
    let (blocks, heads) = heap();
    let mut all = Vec::new();
    for len in [0, 1, 16, 17, 100, 5000, 40] {
        let its = blocks.take(&heads, short(len));
        let its = its.expect("a whole heap").expect("there is room");
        assert_eq!(
            blocks.head(&heads, its).and_then(|its| its.wanted()),
            Ok(len)
        );
        all.push((
            its.bytes(),
            its.bytes() + STEP + class(len).room().expect("short"),
        ))
    }
    assert!(
        all.is_sorted_by(|(_, end), (next, _)| end <= next),
        "{all:?}"
    );
    let of = |nth: usize| Place::at(all[nth].0).expect("a place");
    for nth in [0, 2, 1] {
        assert_eq!(blocks.back(&heads, of(nth)), Ok(()))
    }
    let again = |len| blocks.take(&heads, short(len));
    assert_eq!(again(16), Ok(Some(of(1))));
    assert_eq!(again(5000).map(|its| its != Some(of(5))), Ok(true));
    assert_eq!([again(0), again(9)], [Ok(Some(of(2))), Ok(Some(of(0)))]);
}
#[test]
fn what_the_program_doesnt_have_is_refused() {
    let (blocks, heads) = heap();
    let take = |len| {
        let its = blocks.take(&heads, short(len));
        its.expect("a whole heap").expect("there is room")
    };
    let [its, beside] = [take(100), take(100)];
    let inside = Place::at(its.bytes() + 16).expect("a place");
    assert_eq!(
        blocks.back(&heads, inside),
        Err(Broken),
        "no block begins there"
    );
    let behind = Place::at(STEPS * 16 - 16).expect("a place");
    assert_eq!(
        blocks.back(&heads, behind),
        Err(Broken),
        "nobody ever had it"
    );
    assert_eq!(blocks.back(&heads, its), Ok(()));
    assert_eq!(blocks.back(&heads, its), Err(Broken), "it has gone already");
    // The program has written over the end of a block, and over the head behind it.
    let [first, _] = heads.head(beside);
    first.store(
        first.load(core::sync::atomic::Ordering::Relaxed) ^ 1,
        core::sync::atomic::Ordering::Relaxed,
    );
    assert_eq!(blocks.back(&heads, beside), Err(Broken), "another length");
}
/// A program has written over the head of a block that nobody has. What stands there would be the address of the next block.
#[test]
fn a_list_that_goes_nowhere() {
    let (blocks, heads) = heap();
    let its = blocks.take(&heads, short(1));
    let its = its.expect("a whole heap").expect("there is room");
    assert_eq!(blocks.back(&heads, its), Ok(()));
    let [_, second] = heads.head(its);
    second.store(0x4141_4141, core::sync::atomic::Ordering::Relaxed);
    let next = blocks.take(&heads, short(1));
    assert_eq!(next, Err(Broken), "somebody would get a block outside");
}
#[test]
fn a_block_becomes_longer_where_it_is() {
    let words = [AtomicU64::new(0), AtomicU64::new(0)];
    let (blocks, heads) = heap();
    let its = blocks.take(&heads, short(100));
    let its = its.expect("a whole heap").expect("there is room");
    let short = blocks.head(&heads, its).expect("a block");
    assert_eq!(
        short.becomes(112, Moves::ItFitsBetter),
        Ok(true),
        "it has room for 112"
    );
    assert_eq!(short.becomes(113, Moves::ItHasNoRoom), Ok(false));
    assert_eq!(
        short.becomes(16, Moves::ItFitsBetter),
        Ok(false),
        "a shorter one is better"
    );
    assert_eq!(short.wanted(), Ok(112));
    assert_eq!(
        (short.becomes(16, Moves::ItHasNoRoom), short.wanted()),
        (Ok(true), Ok(16))
    );
    // It still has all of its room.
    assert_eq!(short.becomes(112, Moves::ItFitsBetter), Ok(true));

    let long = Head::new(&words, Lies::Alone(GuestVa::new(0x5000_0000)));
    long.is_a_long_one(Class::MOST + 1);
    assert_eq!(long.is_long(), Ok(true));
    assert_eq!(
        long.becomes(Class::MOST + 4096 - 16, Moves::ItFitsBetter),
        Ok(true)
    );
    assert_eq!(
        long.becomes(Class::MOST + 4096, Moves::ItHasNoRoom),
        Ok(false)
    );
    assert_eq!(long.becomes(1 << 40, Moves::ItHasNoRoom), Ok(false));
    assert_eq!(long.becomes(7, Moves::ItFitsBetter), Ok(false));
    assert_eq!(
        (long.becomes(7, Moves::ItHasNoRoom), long.wanted()),
        (Ok(true), Ok(7))
    );
    assert_eq!(long.ends_as_a_long_one(), Ok(()));
    assert_eq!(long.ends_as_a_long_one(), Err(Broken));
}

/// A program has written over the head of a block that nobody has. The next one in the list is another one now: a block that the program has, a
/// place in the middle of that, or the same block once more. Nobody gets two for one.
#[test]
fn a_list_with_a_block_of_somebody() {
    const LEN: u64 = 48;
    for nth in 0..3 {
        let (blocks, heads) = heap();
        let take = || blocks.take(&heads, short(LEN));
        let new = || take().expect("a whole heap").expect("there is room");
        let [has, free] = [new(), new()];
        assert_eq!(blocks.back(&heads, free), Ok(()));
        let middle = Place::at(has.bytes() + 2 * STEP).expect("a place");
        let next = [has, middle, free][nth];
        let [_, second] = heads.head(free);
        let class = u64::from(class(LEN).0) << 32;
        second.is(class | u64::from(next.0.get()));
        assert_eq!(take(), Ok(Some(free)));
        assert_eq!(take(), Err(Broken), "somebody has it already ({nth})");
    }
}
/// The place at 0 is no block, and the last one ends where the region does.
#[test]
fn the_region_is_used_up_to_its_end() {
    let (blocks, heads) = heap();
    let mut all = 0;
    let mut last = 0;
    while let Some(its) = blocks.take(&heads, short(1)).expect("a whole heap") {
        (all, last) = (all + 1, its.bytes())
    }
    assert_eq!((all, last), ((STEPS - 1) / 2, (STEPS - 3) * STEP));
}

#[test]
fn a_block_says_where_its_head_is() {
    let region = GuestVa::new(0x7fe0_0000_0000);
    let last = Place::at(REGION - 32).expect("a place");
    for lies in [
        Lies::At(first_place()),
        Lies::At(last),
        Lies::Alone(GuestVa::new(0x1_0000)),
        Lies::Alone(GuestVa::new(region.as_u64() + REGION)),
    ] {
        assert_eq!(Lies::before(region, lies.block(region)), Ok(lies));
    }
    let of = |at: u64| Lies::before(region, GuestVa::new(at));
    assert_eq!(of(region.as_u64() + 16), Err(Broken), "there is none at 0");
    assert_eq!(of(region.as_u64() + 40), Err(Broken), "no multiple of 16");
    assert_eq!([of(0), of(8), of(16)], [Err(Broken); 3]);
    assert_eq!(of(0x1_0020), Err(Broken), "in the middle of a long one");
}
fn first_place() -> Place {
    Place::at(STEP).expect("a place")
}
/// What everybody has given back is enough for the next round.
#[test]
fn a_program_that_goes_on_needs_no_more() {
    let (blocks, heads) = heap();
    let mut need = Vec::new();
    for round in 0..2_000u64 {
        let all: Vec<_> = (0..20)
            .map(|nth| {
                let len = (round * 7 + nth * 37) % 500;
                let its = blocks.take(&heads, short(len));
                its.expect("a whole heap").expect("there is room")
            })
            .collect();
        for its in all {
            blocks.back(&heads, its).expect("it's the program's")
        }
        need.push(blocks.used.now())
    }
    assert_eq!(need[1_999], need[999], "it needs more in each round");
}

//! A thread ends while another one gives a slot back, in every order, by loom.
extern crate std;
use super::*;
use loom::{
    model,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst},
    thread,
};
use std::sync::Arc;

const N: usize = 2;
fn word() -> AtomicU64 {
    AtomicU64::new(0)
}
#[test]
fn a_value_is_told_once() {
    model(|| {
        let all = Arc::new((
            FiberSlots::new([(); N].map(|_| word())),
            FiberValues::<AtomicU64, N>::default(),
            AtomicU32::new(0),
        ));
        let (slots, row, told) = &*all;
        let function = Some(GuestVa::new(0x1000));
        let slot = slots.takes(function).expect("one is free");
        assert!(row.is_mine_now(), "nobody has it");
        row.is_set(slot, 7);
        let ends = {
            let all = all.clone();
            thread::spawn(move || {
                let (slots, row, told) = &*all;
                slots.ends(row, |_, value| {
                    assert_eq!(row.value(slot), value, "its own slot doesn't say it");
                    told.fetch_add(1, SeqCst);
                });
                row.is_free_again()
            })
        };
        let back = slots.goes_back(slot, [row].into_iter(), |_, value| {
            assert_eq!(value, 7);
            told.fetch_add(1, SeqCst);
        });
        assert!(back, "nobody else gives it back");
        ends.join().expect("it ends");
        assert_eq!(told.load(SeqCst), 1, "a value is told so often");
        assert_eq!(row.value(slot), 0, "it's still there");
        assert_eq!(slots.takes(None), Some(slot), "the slot isn't free")
    })
}

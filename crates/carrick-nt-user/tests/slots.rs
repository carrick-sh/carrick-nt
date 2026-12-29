//! Slots for thread-local data. What a program sees of them, `thread_rules.exe` compares with real Windows.
use carrick_nt_abi::ThreadSlots;
use carrick_nt_user::{Change, Slots};

const NEW: Change = Change::of(0);

#[test]
fn each_slot_is_given_out_once() {
    let slots = Slots::new();
    let all: Vec<_> = std::iter::from_fn(|| slots.take()).collect();
    assert_eq!(all, (0..ThreadSlots::ALL as u32).collect::<Vec<_>>());
    assert!(slots.back(70));
    assert_eq!([slots.take(), slots.take()], [Some(70), None]);
}
#[test]
fn a_slot_is_taken_back_once() {
    let slots = Slots::new();
    assert!(!slots.back(0), "nobody has it");
    assert_eq!(slots.take(), Some(0));
    assert!(slots.back(0));
    assert!(!slots.back(0), "nobody has it");
    let none = ThreadSlots::ALL as u32;
    assert!(!slots.back(none) && slots.change(none).is_none());
}
/// One thread sets a value and goes on. The slot is taken back and given out again, and then this thread looks into it.
#[test]
fn an_old_value_is_gone() {
    let slots = Slots::new();
    let now = |index| slots.change(index).expect("a slot");
    let its = slots.take().expect("the first one");
    assert_eq!(now(its).value_of(NEW, 0), 0, "nobody has set it");
    let noted = now(its);
    assert_eq!(now(its).value_of(noted, 7), 7);
    assert!(slots.back(its));
    assert_eq!(now(its).value_of(noted, 7), 0, "an old value");
    assert_eq!(slots.take(), Some(its));
    assert_eq!(now(its).value_of(noted, 7), 0, "an old value");
}

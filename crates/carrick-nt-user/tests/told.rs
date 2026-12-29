//! Slots with a function, as `runtime_calls.json` and `left_behind.json` have them, without threads.
use carrick_nt_abi::GuestVa;
use carrick_nt_user::{FiberSlots, FiberValues, Shared64, hides, shows};
use std::cell::RefCell;

const N: usize = 4;
type Slots = FiberSlots<Shared64, N>;
type Row = FiberValues<Shared64, N>;
fn slots() -> Slots {
    Slots::new([const { Shared64::new(0) }; N])
}
const FIRST: GuestVa = GuestVa::new(0x1000);
const SECOND: GuestVa = GuestVa::new(0x2000);

#[test]
fn a_slot_is_given_out_and_back() {
    let slots = slots();
    let row = Row::default();
    let nobody = |_: GuestVa, _: u64| panic!("somebody is told");
    let plain = slots.takes(None).expect("one is free");
    row.is_set(plain, 11);
    assert!(slots.goes_back(plain, [&row].into_iter(), nobody));
    assert_eq!(row.value(plain), 0, "given back");
    let twice = slots.goes_back(plain, [&row].into_iter(), nobody);
    assert!(!twice, "given back twice");
    // Whoever sets a slot that nobody has finds that later.
    row.is_set(plain, 12);
    assert_eq!(slots.takes(None), Some(plain), "the lowest one comes first");
    assert_eq!(row.value(plain), 12);
    assert_eq!(slots.number(0), None);
    let more = std::iter::from_fn(|| slots.takes(None)).count();
    assert_eq!(more, N - 2, "all others, and there is no slot 0");
}
/// A thread ends. Both functions hear of its values, in the order of the slots, and each slot says its value to its own function.
#[test]
fn a_thread_tells_its_values() {
    let slots = slots();
    let row = Row::default();
    let first = slots.takes(Some(FIRST)).expect("one is free");
    let second = slots.takes(Some(SECOND)).expect("one is free");
    row.is_set(second, 111);
    row.is_set(first, 11);
    assert!(slots.has_somebody_for(&row));
    let told = RefCell::new(Vec::new());
    slots.ends(&row, |function, value| {
        let says = (row.value(first), row.value(second));
        told.borrow_mut().push((function, value, says));
        if function == FIRST {
            row.is_set(first, 12)
        }
    });
    let expected = [(FIRST, 11, (11, 111)), (SECOND, 111, (0, 111))];
    assert_eq!(told.into_inner(), expected, "who is told what");
    assert!(!slots.has_somebody_for(&row), "something is left");
}
/// A slot goes back, and each thread has a value there. Its function gives it back once more.
#[test]
fn a_slot_tells_the_values_of_all() {
    let slots = slots();
    let rows = [(); 3].map(|()| Row::default());
    let slot = slots.takes(Some(FIRST)).expect("one is free");
    for (row, value) in rows.iter().zip([21, 0, 23]) {
        row.is_set(slot, value)
    }
    let mut told = Vec::new();
    let done = slots.goes_back(slot, rows.iter(), |_, value| {
        let again = slots.goes_back(slot, rows.iter(), |_, _| panic!("told twice"));
        told.push((value, again, rows.each_ref().map(|its| its.value(slot))))
    });
    assert!(done);
    let expected = [(21, false, [0, 0, 23]), (23, false, [0, 0, 0])];
    assert_eq!(told, expected, "who is told what");
}
/// Null is hidden too, and each pointer comes back.
#[test]
fn a_hidden_pointer_comes_back() {
    const SECRET: u64 = 0x1234_5678_9abc_def1;
    for its in [0, 0x1000, 0x7fff_ffff_f123, u64::MAX].map(GuestVa::new) {
        let hidden = hides(its, SECRET);
        assert_ne!(hidden, its, "anybody can see it");
        assert!(!hidden.is_null());
        assert_eq!(shows(hidden, SECRET), its, "it leads somewhere else")
    }
}

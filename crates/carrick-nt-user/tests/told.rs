//! Slots with a function, as `runtime_calls.json` and `left_behind.json` have them, without threads.
use carrick_nt_abi::GuestVa;
use carrick_nt_user::{
    Awake, FiberSlot, FiberSlots, FiberValues, Naps, Patience, Shared64, Wakes, hides, shows,
};
use std::cell::RefCell;

const N: usize = 4;
type Slots = FiberSlots<Shared64, N>;
type Row = FiberValues<Shared64, N>;
fn slots() -> Slots {
    Slots::new([const { FiberSlot::new(Shared64::new(0), Shared64::new(0)) }; N])
}
/// Whoever sleeps here would sleep for good: there is no other thread.
struct Nobody;
impl Naps<Shared64> for Nobody {
    fn naps(&self, _: &Shared64, _: u32, _: Patience) -> Awake {
        panic!("it waits for good")
    }
    fn wakes(&self, _: &Shared64, _: Wakes) {
        panic!("nobody sleeps")
    }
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
    assert!(slots.goes_back(plain, [&row].into_iter(), &Nobody, nobody));
    assert_eq!(row.value(plain), 0, "given back");
    let twice = slots.goes_back(plain, [&row].into_iter(), &Nobody, nobody);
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
    slots.ends(&row, &Nobody, |function, value| {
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
/// A slot goes back, and each thread has a value there.
#[test]
fn a_slot_tells_the_values_of_all() {
    let slots = slots();
    let rows = [(); 3].map(|()| Row::default());
    let slot = slots.takes(Some(FIRST)).expect("one is free");
    for (row, value) in rows.iter().zip([21, 0, 23]) {
        row.is_set(slot, value)
    }
    let mut told = Vec::new();
    let done = slots.goes_back(slot, rows.iter(), &Nobody, |_, value| {
        told.push((value, rows.each_ref().map(|its| its.value(slot))))
    });
    assert!(done);
    let expected = [(21, [0, 0, 23]), (23, [0, 0, 0])];
    assert_eq!(told, expected, "who is told what");
}
/// While the function hears a value, somebody else sets another one. The function hears that one too, and nothing is left for the slot's next owner (`slot_sets.json`).
#[test]
fn a_value_that_is_set_meanwhile_is_told_too() {
    let slots = slots();
    let row = Row::default();
    let slot = slots.takes(Some(FIRST)).expect("one is free");
    row.is_set(slot, 11);
    let mut told = Vec::new();
    let done = slots.goes_back(slot, [&row].into_iter(), &Nobody, |_, value| {
        told.push(value);
        if value == 11 {
            row.is_set(slot, 12)
        }
    });
    assert!(done);
    assert_eq!(told, [11, 12], "what the function hears");
    assert_eq!(row.value(slot), 0, "the next owner finds it");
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
/// Calls the function once, and never comes back from there.
fn never_comes_back(slots: &Slots, row: &Row, meanwhile: impl Fn()) {
    let once = std::panic::AssertUnwindSafe(|| {
        slots.ends(row, &Nobody, |_, _| {
            meanwhile();
            std::panic::resume_unwind(Box::new(()))
        })
    });
    assert!(std::panic::catch_unwind(once).is_err());
}
/// The function ends its thread, and never comes back. The end begins once more, and the value is told again, also behind an earlier slot that was set late. The next thread that gets the row finds nothing.
#[test]
fn a_function_that_never_comes_back() {
    let slots = slots();
    let row = Row::default();
    let first = slots.takes(Some(FIRST)).expect("one is free");
    let second = slots.takes(Some(SECOND)).expect("one is free");
    assert!(row.is_mine_now());
    row.is_set(second, 11);
    never_comes_back(&slots, &row, || row.is_set(first, 5));
    let told = RefCell::new(Vec::new());
    slots.ends(&row, &Nobody, |function, value| {
        told.borrow_mut().push((function, value))
    });
    let expected = [(FIRST, 5), (SECOND, 11)];
    assert_eq!(told.into_inner(), expected, "who is told what");
    row.is_set(second, 11);
    never_comes_back(&slots, &row, || ());
    row.is_free_again(&Nobody);
    assert!(row.is_mine_now(), "the next thread");
    assert_eq!(
        row.value(second),
        0,
        "the next thread finds the value of one that is gone"
    );
}
/// The first slot has been told when the second one's function sets it.
#[test]
fn a_later_function_sets_an_earlier_slot() {
    let slots = slots();
    let row = Row::default();
    let first = slots.takes(Some(FIRST)).expect("one is free");
    let second = slots.takes(Some(SECOND)).expect("one is free");
    row.is_set(first, 11);
    row.is_set(second, 111);
    slots.ends(&row, &Nobody, |function, _| {
        if function == SECOND {
            row.is_set(first, 12)
        }
    });
    assert_eq!(
        row.value(first),
        0,
        "the next thread finds what a later function has set"
    );
}
/// The slot is behind all that this thread has ever set.
#[test]
fn a_function_sets_a_slot_that_was_never_set() {
    let slots = slots();
    let row = Row::default();
    let first = slots.takes(Some(FIRST)).expect("one is free");
    let second = slots.takes(Some(SECOND)).expect("one is free");
    row.is_set(first, 11);
    slots.ends(&row, &Nobody, |function, _| {
        if function == FIRST {
            row.is_set(second, 99)
        }
    });
    assert_eq!(
        row.value(second),
        0,
        "the next thread finds what was set behind the reach"
    );
}
/// The function is left with an exception, and the thread goes on. Its slot still says the value, until it's set anew.
#[test]
fn a_value_stays_until_its_function_has_come_back() {
    let slots = slots();
    let row = Row::default();
    let slot = slots.takes(Some(FIRST)).expect("one is free");
    row.is_set(slot, 11);
    never_comes_back(&slots, &row, || assert_eq!(row.value(slot), 11));
    assert_eq!(row.value(slot), 11, "the thread goes on");
    assert!(slots.has_somebody_for(&row));
    row.is_set(slot, 12);
    assert_eq!(row.value(slot), 12, "set anew");
}
fn waits_for_good(does: impl FnOnce()) {
    let once = std::panic::AssertUnwindSafe(does);
    let why = std::panic::catch_unwind(once).expect_err("it comes back");
    assert_eq!(why.downcast_ref(), Some(&"it waits for good"));
}
/// As its thread ends, and as somebody gives the slot back. On Windows neither ever ends (`slot_leaves-itself.json`), and here nothing guards a program against that.
#[test]
fn a_function_that_gives_its_own_slot_back_waits_for_itself() {
    let nobody = |_: GuestVa, _: u64| panic!("told twice");
    for at_the_end in [true, false] {
        let slots = slots();
        let row = Row::default();
        let slot = slots.takes(Some(FIRST)).expect("one is free");
        row.is_set(slot, 11);
        let gives = |_: GuestVa, _: u64| {
            slots.goes_back(slot, [&row].into_iter(), &Nobody, nobody);
        };
        waits_for_good(|| {
            if at_the_end {
                slots.ends(&row, &Nobody, gives)
            } else {
                slots.goes_back(slot, [&row].into_iter(), &Nobody, gives);
            }
        })
    }
}
/// As its thread ends, a function gives another slot back. It hears that slot's value itself, and nobody waits (`slot_others.json`).
#[test]
fn a_function_gives_another_slot_back() {
    let slots = slots();
    let row = Row::default();
    let first = slots.takes(Some(FIRST)).expect("one is free");
    let second = slots.takes(Some(SECOND)).expect("one is free");
    row.is_set(first, 11);
    row.is_set(second, 21);
    let told = RefCell::new(Vec::new());
    let hears = |function, value| told.borrow_mut().push((function, value));
    slots.ends(&row, &Nobody, |function, value| {
        hears(function, value);
        assert!(slots.goes_back(second, [&row].into_iter(), &Nobody, hears))
    });
    assert_eq!(told.into_inner(), [(FIRST, 11), (SECOND, 21)]);
}
/// The function sets its slot, and never comes back. What counts for the next time is what the slot says then, and 0 is nothing to tell (`slot_exits-twelve.json`, `slot_exits-zero.json`).
#[test]
fn what_a_function_sets_is_what_it_hears_next() {
    for (sets, hears) in [(12, vec![12]), (0, vec![])] {
        let slots = slots();
        let row = Row::default();
        let slot = slots.takes(Some(FIRST)).expect("one is free");
        row.is_set(slot, 11);
        never_comes_back(&slots, &row, || row.is_set(slot, sets));
        assert_eq!(slots.has_somebody_for(&row), sets != 0);
        let told = RefCell::new(Vec::new());
        slots.ends(&row, &Nobody, |_, value| told.borrow_mut().push(value));
        assert_eq!(told.into_inner(), hears, "it hears another value again");
    }
}
/// A function ends its thread. Whoever gives the slot back waits, for as long as the thread is there. Once it's gone, the slot's next owner hears nothing of its value.
#[test]
fn the_next_owner_of_a_slot_hears_nothing_of_an_old_value() {
    let begins = || {
        let (slots, row) = (slots(), Row::default());
        let slot = slots.takes(Some(FIRST)).expect("one is free");
        assert!(row.is_mine_now());
        row.is_set(slot, 11);
        never_comes_back(&slots, &row, || ());
        (slots, row, slot)
    };
    let nobody = |_: GuestVa, _: u64| panic!("somebody is told");
    let (slots, row, slot) = begins();
    waits_for_good(|| {
        slots.goes_back(slot, [&row].into_iter(), &Nobody, nobody);
    });
    let (slots, row, slot) = begins();
    row.is_free_again(&Nobody);
    assert!(slots.goes_back(slot, [&row].into_iter(), &Nobody, nobody));
    assert_eq!(slots.takes(Some(SECOND)), Some(slot));
    assert!(row.is_mine_now(), "the next thread");
    assert_eq!(row.value(slot), 0);
    slots.ends(&row, &Nobody, nobody)
}

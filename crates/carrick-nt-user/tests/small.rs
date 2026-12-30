//! What the words say while nobody sleeps (`runtime_calls.json`). `small::model` has the threads.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{
    After, Awake, Begins, Condition, Flags, Naps, Once, Patience, Shared64, SmallLock, Wakes,
};
use std::cell::Cell;

/// It counts who would be woken, and a sleep is a mistake.
#[derive(Default)]
struct Nobody(Cell<u32>);
impl Naps<Shared64> for Nobody {
    fn naps(&self, _: &Shared64, _: u32, _: Patience) -> Awake {
        panic!("it sleeps")
    }
    fn wakes(&self, _: &Shared64, _: Wakes) {
        self.0.set(self.0.get() + 1)
    }
}
/// It sleeps for no time.
struct IsLate;
impl Naps<Shared64> for IsLate {
    fn naps(&self, _: &Shared64, _: u32, _: Patience) -> Awake {
        Awake::IsLate
    }
    fn wakes(&self, _: &Shared64, _: Wakes) {}
}
/// Once somebody sleeps for it, this gives up. So the word stays as it is while that one waits.
struct GivesUp;
impl Naps<Shared64> for GivesUp {
    fn naps(&self, _: &Shared64, _: u32, _: Patience) -> Awake {
        std::panic::resume_unwind(Box::new("it waits"))
    }
    fn wakes(&self, _: &Shared64, _: Wakes) {}
}
type Lock = SmallLock<Shared64>;
fn others_get_it(lock: &Lock) -> (bool, bool) {
    let nobody = Nobody::default();
    let alone = lock.tries_alone();
    if alone {
        lock.gives_alone(&nobody)
    }
    let shared = lock.tries_shared();
    if shared {
        lock.gives_shared(&nobody)
    }
    (alone, shared)
}
/// "a small lock", line for line.
#[test]
fn a_lock_says_who_may_share_it() {
    let nobody = Nobody::default();
    let lock = Lock::default();
    assert_eq!(others_get_it(&lock), (true, true), "nobody has it");
    lock.takes_alone(&nobody);
    assert_eq!(others_get_it(&lock), (false, false), "one has it alone");
    lock.gives_alone(&nobody);
    lock.takes_shared(&nobody);
    lock.takes_shared(&nobody);
    assert_eq!(others_get_it(&lock), (false, true), "two share it");
    lock.gives_shared(&nobody);
    assert_eq!(others_get_it(&lock), (false, true), "one shares it");
    let waits = std::panic::AssertUnwindSafe(|| lock.takes_alone(&GivesUp));
    assert!(std::panic::catch_unwind(waits).is_err(), "it doesn't wait");
    let now = others_get_it(&lock);
    assert_eq!(
        now,
        (false, false),
        "one shares it, and one waits to have it alone"
    );
    assert_eq!(nobody.0.get(), 0, "somebody is woken for nothing");
    lock.gives_shared(&nobody);
    assert_eq!(nobody.0.get(), 1, "nobody is woken");
    assert_eq!(others_get_it(&lock), (true, true), "all have given it back");
}
/// The word is another one with each that comes to wait, and a program can see that. Beyond that the count changes nothing.
#[test]
fn a_lock_counts_who_comes_to_wait() {
    let nobody = Nobody::default();
    let lock = Lock::default();
    lock.takes_alone(&nobody);
    let word = || format!("{lock:?}");
    let mut before = word();
    // More than 16 bits can count.
    for nth in 0..0x1_0001 {
        let waits = std::panic::AssertUnwindSafe(|| lock.takes_shared(&GivesUp));
        assert!(std::panic::catch_unwind(waits).is_err(), "it doesn't wait");
        let now = word();
        assert_ne!(before, now, "nobody sees that number {nth} waits");
        before = now
    }
    assert_eq!(others_get_it(&lock), (false, false), "one has it alone");
    lock.gives_alone(&nobody);
    assert_eq!(nobody.0.get(), 1, "nobody is woken");
    assert_eq!(others_get_it(&lock), (true, true), "all have given it back");
}
/// "a condition".
#[test]
fn a_wake_for_nobody_leaves_a_condition_as_it_is() {
    struct NoLock;
    impl carrick_nt_user::Holds for NoLock {
        fn lets_go(&self) {}
        fn has_again(&self) {}
    }
    let nobody = Nobody::default();
    let its = Condition::<Shared64>::default();
    for whom in [Wakes::One, Wakes::All] {
        its.wakes(whom, &nobody)
    }
    assert_eq!(nobody.0.get(), 0, "somebody is woken for nothing");
    let how = its.sleeps(&NoLock, Patience::of(0), &IsLate);
    assert_eq!(how, Awake::IsLate);
    its.wakes(Wakes::One, &nobody);
    assert_eq!(nobody.0.get(), 0, "the one that was late still counts");
}
/// `late_wakes.json`: the work says itself how it ended, and its function comes back.
#[test]
fn work_ends_only_once() {
    let nobody = Nobody::default();
    for says in [Flags::NONE, Flags::FAILED] {
        for returns in [Flags::NONE, Flags::FAILED] {
            let its = Once::<Shared64>::default();
            assert_eq!(its.begins(Flags::NONE, &nobody), Ok(Begins::Itself));
            assert_eq!(its.ends(says, 0, &nobody), Ok(()));
            assert_eq!(
                its.after(returns, 0, &nobody),
                After::SaidTwice,
                "nobody hears that it ended twice"
            )
        }
    }
    let its = Once::<Shared64>::default();
    assert_eq!(its.begins(Flags::NONE, &nobody), Ok(Begins::Itself));
    let refused = After::Refused(Win32Error::INVALID_PARAMETER);
    assert_eq!(its.after(Flags::NONE, 0x41, &nobody), refused);
    assert_eq!(its.begins(Flags::NONE, &nobody), Ok(Begins::Itself));
    assert_eq!(its.after(Flags::NONE, 0x40, &nobody), After::IsOver)
}
/// "once": each answer that needs no other thread.
#[test]
fn work_that_is_done_once_answers_as_on_windows() {
    const REFUSED: Win32Error = Win32Error::INVALID_PARAMETER;
    const ISNT_SO: Win32Error = Win32Error::GEN_FAILURE;
    let nobody = Nobody::default();
    let its = Once::<Shared64>::default();
    let begins = |flags| its.begins(flags, &nobody);
    let ends = |flags, result| its.ends(flags, result, &nobody);
    assert_eq!(ends(Flags::NONE, 0), Err(ISNT_SO), "nobody has begun");
    assert_eq!(begins(Flags::LOOKS), Err(ISNT_SO), "nobody has begun");
    assert_eq!(begins(Flags::NONE), Ok(Begins::Itself));
    assert_eq!(begins(Flags::LOOKS), Err(ISNT_SO), "one has begun");
    assert_eq!(begins(Flags::BESIDE_OTHERS), Err(REFUSED));
    assert_eq!(ends(Flags::FAILED, 0x40), Err(REFUSED));
    assert_eq!(ends(Flags::FAILED, 0), Ok(()));
    assert_eq!(begins(Flags::NONE), Ok(Begins::Itself), "after it failed");
    assert_eq!(ends(Flags::NONE, 0x41), Err(REFUSED), "it has low bits");
    assert_eq!(ends(Flags::NONE, 0x40), Ok(()));
    assert_eq!(ends(Flags::NONE, 0x40), Err(ISNT_SO), "done again");
    for flags in [Flags::NONE, Flags::LOOKS] {
        assert_eq!(begins(flags), Ok(Begins::IsDone(0x40)))
    }
    for flags in [0x100, 3] {
        assert_eq!(begins(Flags::of(flags)), Err(REFUSED))
    }
}

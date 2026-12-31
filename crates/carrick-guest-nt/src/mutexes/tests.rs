//! What no program can make happen for certain: several wait for one mutex already when its owner ends, or an owner is ended in the very moment in
//! which it gets one.
//!
//! Each process here stands for one thread of a program, and says itself which one. There is one CPU, so everything has its order. Only
//! [`each_end_of_an_owner_is_told_once`] has four.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, one_of_plenty, plenty},
    waits::{
        After, Came, Is, Limit,
        events::{asked, asks},
        waits,
    },
};
use carrick_kernel::{Kill, Kinds, Process};
use carrick_ladder::alone::alone;
use carrick_mem::{Pool, TakeError};
use carrick_sync::Top;
use carrick_wire::{StartError, Ticks};
use core::{
    sync::atomic::{AtomicU32, Ordering::SeqCst},
    time::Duration,
};
use std::{sync::Mutex as Kept, vec, vec::Vec};

/// What a thread does, by the first byte. The second one says which thread it is, and the others which objects that is about.
const WAITS: u8 = 0;
const LOOKS: u8 = 1;
const LETS_GO: u8 = 2;
const SETS: u8 = 3;
/// It goes through its list.
const ENDS: u8 = 4;
/// It lets the first object go, sets the second, and ends the process of whoever waits.
const GIVES_AND_ENDS_IT: u8 = 5;
/// The same, and the end comes first.
const ENDS_IT_AND_GIVES: u8 = 6;
/// It has the mutex as often as anybody can.
const HAS_ALL: u8 = 7;
/// It takes so many hundreds of new mutexes.
const TAKES_MANY: u8 = 8;
/// The one that waits is stopped from outside, and goes on again.
const STOPS_IT: u8 = 9;
const LETS_IT_GO_ON: u8 = 10;
/// Nobody needs anything any more.
const GOES: u8 = 11;
/// It waits, but only for a millisecond.
const WAITS_A_WHILE: u8 = 12;
/// It waits for the beginning, and then takes the first mutex again and again. Each time it lets it go or ends.
const RUNS: u8 = 13;
/// It ends the process of another one, which waits.
const ENDS_ANOTHER: u8 = 14;
/// It wants a handle for a mutex that it has, and its program has no place for one more.
const GETS_NO_HANDLE: u8 = 15;
/// So often.
const ROUNDS: u32 = 4000;

const MUTEX: u8 = 0;
const OTHER: u8 = 1;
const EVENT: u8 = 2;
/// Those that run wait for this one, and it stays set.
const BEGINS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Came(Came),
    /// `None` if it worked.
    LetGo(Option<NtStatus>),
    Refused(NtStatus),
    /// The thread was ended while it waited. So many mutexes were in its list then.
    Dying(usize),
    /// So many were in its list when it ended.
    Ended(usize),
    /// It has run to its end.
    HasRun,
}
use Says::{Dying, Ended, HasRun, LetGo, Refused};
const TAKEN: Says = Says::Came(Came::Object(0));
const LEFT: Says = Says::Came(Came::Left(0));
const NOT_YET: Says = Says::Came(Came::TimeOver);
static HEARD: Kept<Vec<(u8, Says)>> = Kept::new(Vec::new());
/// Those that wait, for whoever ends one of them.
static WAITING: Kept<Vec<(u8, Ref<Process<S>>)>> = Kept::new(Vec::new());
/// Who has the first mutex, as those that run see it: 0 for nobody, or one more than its number.
static OWNER: AtomicU32 = AtomicU32::new(0);
/// So many of them have ended as its owner, and so often has somebody heard that.
static ENDS_OF_OWNERS: AtomicU32 = AtomicU32::new(0);
static TOLD: AtomicU32 = AtomicU32::new(0);
struct Threads {
    all: Pool<Waitable<S>>,
    objects: Kept<Vec<Ref<Waitable<S>>>>,
    threads: Kept<Vec<&'static Itself<S>>>,
}
impl Threads {
    /// Two mutexes, an event that is reset by itself, and one that isn't.
    fn objects(&'static self, cx: &mut Cx<'_, S>) -> Result<Vec<Ref<Waitable<S>>>, TakeError> {
        let mut all = self.objects.lock().expect("nobody failed");
        if all.is_empty() {
            let [first, second, third, fourth] = [(); 4].map(|()| one_of_plenty(&mut cx.at));
            for its in [
                made(&mut cx.at, None, first?)?.0,
                made(&mut cx.at, None, second?)?.0,
                Waitable::event(Is::NotSet, After::IsReset, third?),
                Waitable::event(Is::NotSet, After::Stays, fourth?),
            ] {
                all.push(Ref::new(&mut cx.at, &self.all, its)?)
            }
        }
        Ok(all.clone())
    }
    /// It's there for as long as the test.
    fn thread(&'static self, who: u8) -> &'static Itself<S> {
        let mut all = self.threads.lock().expect("nobody failed");
        while all.len() <= who.into() {
            let number =
                (0..all.len()).try_fold(ThreadNr::FIRST, |nr, _| carrick_wire::InARow::after(nr));
            let its = Itself::new(number.expect("there are more"), Starts::AtOnce);
            all.push(std::boxed::Box::leak(std::boxed::Box::new(its)))
        }
        all[usize::from(who)]
    }
}
fn all_left(cx: &mut Cx<'_, S>, itself: &Itself<S>) -> usize {
    let count = (0..).take_while(|_| itself.leaves_one(&mut cx.at)).count();
    itself.owns_nothing(&mut cx.at);
    count
}
impl Shared for Threads {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Threads {
            all: Pool::new::<S>(),
            objects: Kept::new(Vec::new()),
            threads: Kept::new(Vec::new()),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [does, who, which @ ..] = what else {
            return Err(StartError::BadProgram);
        };
        let (objects, itself) = (self.objects(cx)?, self.thread(*who));
        let these: Vec<_> = (which.iter())
            .filter_map(|nth| objects.get(usize::from(*nth)).cloned())
            .collect();
        drop(objects);
        let heard = |what| HEARD.lock().expect("nobody failed").push((*who, what));
        let sets = |cx: &mut Cx<'_, S>, its: &Ref<Waitable<S>>| {
            its.signal().with(&mut cx.at, |its, _| its.is = Is::Set)
        };
        let ends_it = |cx: &mut Cx<'_, S>| {
            let its = WAITING.lock().expect("nobody failed").pop();
            its.expect("one waits").1.end(&mut cx.at, Kill::OutOfMemory)
        };
        match *does {
            WAITS | WAITS_A_WHILE | LOOKS => {
                let limit = if *does == LOOKS {
                    Limit::Now
                } else {
                    let me = (*who, cx.process().clone());
                    WAITING.lock().expect("nobody failed").push(me);
                    let thread = cx.thread();
                    itself.stops.runs(&mut cx.at, thread);
                    if *does == WAITS {
                        Limit::Never
                    } else {
                        Limit::After(Duration::from_millis(1))
                    }
                };
                heard(match waits(cx, itself, &these, limit) {
                    Ok(came) => Says::Came(came),
                    Err(Early::Refused(why)) => Refused(why),
                    Err(_) => Dying(all_left(cx, itself)),
                });
                if *does != LOOKS {
                    let mut all = WAITING.lock().expect("nobody failed");
                    all.retain(|(its, _)| its != who);
                    drop(all);
                    itself.stops.has_ended(&mut cx.at)
                }
            }
            LETS_GO => heard(LetGo(asks(|| itself.lets_go(&mut cx.at, &these[0])).err())),
            SETS => sets(cx, &these[0]),
            ENDS => heard(Ended(all_left(cx, itself))),
            GIVES_AND_ENDS_IT | ENDS_IT_AND_GIVES => {
                if *does == ENDS_IT_AND_GIVES {
                    ends_it(cx)
                }
                let done = itself.lets_go(&mut cx.at, &these[0]);
                assert_eq!(done, Ok(()));
                sets(cx, &these[1]);
                if *does == GIVES_AND_ENDS_IT {
                    ends_it(cx)
                }
            }
            ENDS_ANOTHER => {
                let all = WAITING.lock().expect("nobody failed").clone();
                let its = all.iter().find(|(its, _)| *its == which[0]);
                its.expect("it waits").1.end(&mut cx.at, Kill::OutOfMemory)
            }
            HAS_ALL => these[0].signal().with(&mut cx.at, |its, _| {
                its.mutex_mut().expect("it's one").times = Times::MOST
            }),
            TAKES_MANY => {
                for _ in 0..u32::from(which[0]) * 100 {
                    let taken = one_of_plenty(&mut cx.at)?;
                    let (its, entry) = made(&mut cx.at, Some(itself.number), taken)?;
                    let its = Ref::new(&mut cx.at, &self.all, its)?;
                    let entry = entry.expect("it has an owner");
                    itself.has(&mut cx.at, &its, entry)
                }
            }
            GETS_NO_HANDLE => {
                let all = Locked::new(Handles::full());
                let among = plenty(&mut cx.at)?;
                let new = (
                    Room::new(&mut cx.at, &among).expect("there is plenty"),
                    Object::Waitable(these[0].clone(), None),
                );
                let its = gets_a_handle(&mut cx.at, &all, itself, new, Some(&these[0]));
                heard(Refused(its.expect_err("there's no place")))
            }
            STOPS_IT => assert!(itself.stops.stop(&mut cx.at).is_ok()),
            LETS_IT_GO_ON => {
                itself.stops.let_go(&mut cx.at);
            }
            RUNS => {
                let thread = cx.thread();
                itself.stops.runs(&mut cx.at, thread);
                let began = waits(cx, itself, &these[1..], Limit::Never);
                assert_eq!(began.map_err(drop), Ok(Came::Object(0)));
                runs(cx, itself, *who, &these[..1]);
                itself.stops.has_ended(&mut cx.at);
                heard(HasRun)
            }
            GOES => self.objects.lock().expect("nobody failed").clear(),
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
/// Waits with a limit and without one, and lets the mutex go or ends. The first wait has none.
fn runs(cx: &mut Cx<'_, S>, itself: &Itself<S>, who: u8, mutex: &[Ref<Waitable<S>>]) {
    let me = u32::from(who) + 1;
    for nth in 0..ROUNDS {
        let limit = if nth % 4 == 3 {
            Limit::After(Duration::from_micros(20))
        } else {
            Limit::Never
        };
        match waits(cx, itself, mutex, limit) {
            Ok(Came::TimeOver) => continue,
            Ok(Came::Object(0)) => (),
            Ok(Came::Left(0)) => {
                TOLD.fetch_add(1, SeqCst);
            }
            _ => panic!("nobody has ended this thread, and there is one mutex"),
        }
        assert_eq!(OWNER.swap(me, SeqCst), 0, "two have it at once");
        assert_eq!(OWNER.swap(0, SeqCst), me, "two have it at once");
        if (nth + u32::from(who)).is_multiple_of(3) {
            ENDS_OF_OWNERS.fetch_add(1, SeqCst);
            assert_eq!(all_left(cx, itself), 1, "it has just this one")
        } else {
            assert_eq!(itself.lets_go(&mut cx.at, &mutex[0]), Ok(()))
        }
    }
}
/// It's started once all others sleep or have gone.
fn then(all: &mut Processes, what: &[u8]) -> Vec<(u8, Says)> {
    all.start(what);
    std::mem::take(&mut *HEARD.lock().expect("nobody failed"))
}
fn ends(mut all: Processes) {
    all.start(&[GOES, 0]);
    all.stop()
}

/// They sleep already when the owner ends. The first of them hears that, and the next one doesn't.
#[test]
fn who_waits_for_a_mutex_gets_it_when_its_owner_ends() {
    alone(
        "mutexes::tests::who_waits_for_a_mutex_gets_it_when_its_owner_ends",
        || {
            let mut all = Processes::of::<Threads>(1);
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
            for who in [2, 3] {
                assert_eq!(then(&mut all, &[WAITS, who, MUTEX]), [], "somebody has it");
            }
            assert_eq!(
                then(&mut all, &[ENDS, 1]),
                [(1, Ended(1)), (2, LEFT)],
                "they sleep for ever"
            );
            // However often the last one had it.
            let then_ = then(&mut all, &[LETS_GO, 2, MUTEX]);
            assert_eq!(then_, [(2, LetGo(None)), (3, TAKEN)], "only one hears it");
            assert_eq!(then(&mut all, &[ENDS, 2]), [(2, Ended(0))]);
            assert_eq!(then(&mut all, &[LETS_GO, 3, MUTEX]), [(3, LetGo(None))]);
            // Nobody waits when this owner ends, and whoever comes later hears it.
            assert_eq!(then(&mut all, &[LOOKS, 3, MUTEX]), [(3, TAKEN)]);
            assert_eq!(then(&mut all, &[ENDS, 3]), [(3, Ended(1))]);
            assert_eq!(then(&mut all, &[WAITS, 4, MUTEX]), [(4, LEFT)]);
            assert_eq!(then(&mut all, &[ENDS, 4]), [(4, Ended(1))]);
            ends(all)
        },
    )
}
#[test]
fn only_one_has_a_mutex() {
    alone("mutexes::tests::only_one_has_a_mutex", || {
        let not_owned = LetGo(Some(NtStatus::STATUS_MUTANT_NOT_OWNED));
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LETS_GO, 1, MUTEX]), [(1, not_owned)]);
        assert_eq!(then(&mut all, &[WAITS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(
            then(&mut all, &[WAITS, 1, MUTEX]),
            [(1, TAKEN)],
            "its owner waits for itself"
        );
        assert_eq!(
            then(&mut all, &[LOOKS, 2, MUTEX]),
            [(2, NOT_YET)],
            "two have it"
        );
        assert_eq!(then(&mut all, &[LETS_GO, 2, MUTEX]), [(2, not_owned)]);
        for who in [2, 3, 4] {
            assert_eq!(then(&mut all, &[WAITS, who, MUTEX]), [], "two have it");
        }
        assert_eq!(
            then(&mut all, &[LETS_GO, 1, MUTEX]),
            [(1, LetGo(None))],
            "it had it twice"
        );
        for (who, next) in [(1, 2), (2, 3), (3, 4)] {
            let heard = then(&mut all, &[LETS_GO, who, MUTEX]);
            assert_eq!(heard, [(who, LetGo(None)), (next, TAKEN)], "the next one");
        }
        assert_eq!(then(&mut all, &[LETS_GO, 4, MUTEX]), [(4, LetGo(None))]);
        for who in 1..=4 {
            assert_eq!(then(&mut all, &[ENDS, who]), [(who, Ended(0))]);
        }
        ends(all)
    })
}
/// Whoever lets a mutex go has its lock while it asks. So it asks nobody but the one that gets it.
#[test]
fn a_mutex_asks_only_whom_it_lets_go() {
    alone("mutexes::tests::a_mutex_asks_only_whom_it_lets_go", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        for who in 2..=5 {
            assert_eq!(then(&mut all, &[WAITS, who, MUTEX]), []);
        }
        let heard = then(&mut all, &[LETS_GO, 1, MUTEX]);
        assert_eq!(
            (heard, asked()),
            (vec![(1, LetGo(None))], 0),
            "it still has it"
        );
        for who in 1..=4 {
            let heard = then(&mut all, &[LETS_GO, who, MUTEX]);
            assert_eq!(heard, [(who, LetGo(None)), (who + 1, TAKEN)]);
            assert_eq!(asked(), 1, "one gets it, and one is asked");
        }
        assert_eq!(then(&mut all, &[LETS_GO, 5, MUTEX]), [(5, LetGo(None))]);
        for who in 1..=5 {
            assert_eq!(then(&mut all, &[ENDS, who]), [(who, Ended(0))]);
        }
        ends(all)
    })
}
/// `CreateMutex` can say that its maker has the mutex at once. If there's no place for a handle, nobody has it.
#[test]
fn a_mutex_without_a_handle_is_free() {
    alone("mutexes::tests::a_mutex_without_a_handle_is_free", || {
        let full = Refused(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(then(&mut all, &[GETS_NO_HANDLE, 1, MUTEX]), [(1, full)]);
        assert_eq!(
            then(&mut all, &[LOOKS, 2, MUTEX]),
            [(2, TAKEN)],
            "somebody still has it"
        );
        assert_eq!(then(&mut all, &[ENDS, 1]), [(1, Ended(0))]);
        assert_eq!(then(&mut all, &[ENDS, 2]), [(2, Ended(1))]);
        ends(all)
    })
}
/// "A mutex can be acquired only MINLONG times."
#[test]
fn a_mutex_counts_only_so_far() {
    alone("mutexes::tests::a_mutex_counts_only_so_far", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(then(&mut all, &[HAS_ALL, 1, MUTEX]), []);
        let refused = Refused(NtStatus::STATUS_MUTANT_LIMIT_EXCEEDED);
        for does in [LOOKS, WAITS] {
            let heard = then(&mut all, &[does, 1, MUTEX]);
            assert_eq!(heard, [(1, refused)], "more often than it can count");
        }
        assert_eq!(then(&mut all, &[LETS_GO, 1, MUTEX]), [(1, LetGo(None))]);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, refused)]);
        assert_eq!(then(&mut all, &[ENDS, 1]), [(1, Ended(1))]);
        ends(all)
    })
}
/// The thread has what its wait says, and nothing else.
#[test]
fn a_mutex_is_one_of_several() {
    use Came::{Left, Object};
    alone("mutexes::tests::a_mutex_is_one_of_several", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        // The event comes, and both mutexes stay as they are.
        assert_eq!(then(&mut all, &[WAITS, 2, MUTEX, EVENT]), []);
        let came = |which| Says::Came(Object(which));
        assert_eq!(then(&mut all, &[SETS, 1, EVENT]), [(2, came(1))]);
        assert_eq!(then(&mut all, &[LETS_GO, 1, MUTEX]), [(1, LetGo(None))]);
        assert_eq!(
            then(&mut all, &[ENDS, 2]),
            [(2, Ended(0))],
            "it wasn't given that"
        );
        // Both are free, and it takes the first one that it names.
        assert_eq!(then(&mut all, &[LOOKS, 2, OTHER, MUTEX]), [(2, came(0))]);
        assert_eq!(then(&mut all, &[LOOKS, 1, OTHER, MUTEX]), [(1, came(1))]);
        // The last owner of the second one ends, and the event stays out of it.
        assert_eq!(then(&mut all, &[WAITS, 3, EVENT, OTHER]), []);
        let left = Says::Came(Left(1));
        assert_eq!(then(&mut all, &[ENDS, 2]), [(2, Ended(1)), (3, left)]);
        assert_eq!(then(&mut all, &[LOOKS, 4, EVENT]), [(4, NOT_YET)]);
        for who in [1, 3] {
            assert_eq!(then(&mut all, &[ENDS, who]), [(who, Ended(1))]);
        }
        ends(all)
    })
}
/// Somebody waits for a mutex or an event. In one turn of another thread both come, and its process is ended, before that or after.
#[test]
fn an_owner_may_be_ended_as_it_gets_a_mutex() {
    alone(
        "mutexes::tests::an_owner_may_be_ended_as_it_gets_a_mutex",
        || {
            let mut all = Processes::of::<Threads>(1);
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
            assert_eq!(then(&mut all, &[WAITS, 2, MUTEX, EVENT]), []);
            // The mutex was first. So the thread has it, and only it, and the end comes to somebody who has written that into his list.
            let heard = then(&mut all, &[GIVES_AND_ENDS_IT, 1, MUTEX, EVENT]);
            assert_eq!(heard, [(2, TAKEN)], "it was given the mutex");
            assert_eq!(
                then(&mut all, &[LOOKS, 3, EVENT]),
                [(3, TAKEN)],
                "and not the event"
            );
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, NOT_YET)]);
            assert_eq!(
                then(&mut all, &[ENDS, 2]),
                [(2, Ended(1))],
                "its list knows it"
            );
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, LEFT)]);

            // The end was first. So nobody has the mutex, and nobody has left it.
            assert_eq!(then(&mut all, &[WAITS, 4, MUTEX, EVENT]), []);
            let heard = then(&mut all, &[ENDS_IT_AND_GIVES, 1, MUTEX, EVENT]);
            assert_eq!(heard, [(4, Dying(0))], "it has nothing");
            let heard = then(&mut all, &[LOOKS, 5, MUTEX]);
            assert_eq!(heard, [(5, TAKEN)], "nobody has it, and nobody has left it");
            assert_eq!(then(&mut all, &[LOOKS, 5, EVENT]), [(5, TAKEN)]);
            assert_eq!(then(&mut all, &[ENDS, 5]), [(5, Ended(1))]);
            ends(all)
        },
    )
}
/// A program may name one mutex twice, and then the thread has two places in its line. It gets the mutex once, for the first of them.
#[test]
fn a_mutex_may_be_named_twice_in_one_wait() {
    alone(
        "mutexes::tests::a_mutex_may_be_named_twice_in_one_wait",
        || {
            let mut all = Processes::of::<Threads>(1);
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX, MUTEX]), [(1, TAKEN)]);
            assert_eq!(then(&mut all, &[WAITS, 2, MUTEX, MUTEX]), []);
            assert_eq!(then(&mut all, &[WAITS, 3, MUTEX]), []);
            assert_eq!(then(&mut all, &[ENDS, 1]), [(1, Ended(1)), (2, LEFT)]);
            // It has it once, and its other place is gone from the line.
            let heard = then(&mut all, &[LETS_GO, 2, MUTEX]);
            assert_eq!(heard, [(2, LetGo(None)), (3, TAKEN)], "it had it twice");
            for (who, had) in [(2, 0), (3, 1)] {
                assert_eq!(then(&mut all, &[ENDS, who]), [(who, Ended(had))]);
            }
            ends(all)
        },
    )
}
/// The owner ends in the moment in which the time of the one that waits is over. The kernel looks at the clock before the owner's turn, so the time is
/// first here. Then the next one gets the mutex, and hears of the end. The other order can't be made to happen on one CPU, but
/// both can happen in [`each_end_of_an_owner_is_told_once`].
#[test]
fn a_time_is_over_as_an_owner_ends() {
    alone("mutexes::tests::a_time_is_over_as_an_owner_ends", || {
        let mut all = Processes::of::<Threads>(1);
        all.stop_the_clock();
        let mut owner = 1;
        for an_alarm_rings in [false, true] {
            assert_eq!(then(&mut all, &[LOOKS, owner, MUTEX]), [(owner, TAKEN)]);
            let (waits, next) = (owner + 1, owner + 2);
            assert_eq!(then(&mut all, &[WAITS_A_WHILE, waits, MUTEX]), []);
            all.time_passes(A_LONG_TIME);
            if an_alarm_rings {
                all.alarms()
            }
            let heard = then(&mut all, &[ENDS, owner]);
            let expected = [(waits, NOT_YET), (owner, Ended(1))];
            assert_eq!(heard, expected, "its time was over");
            let heard = then(&mut all, &[LOOKS, next, MUTEX]);
            assert_eq!(
                heard,
                [(next, LEFT)],
                "it was free, and nobody has said why"
            );
            assert_eq!(
                then(&mut all, &[LETS_GO, next, MUTEX]),
                [(next, LetGo(None))]
            );
            for who in [waits, next] {
                assert_eq!(then(&mut all, &[ENDS, who]), [(who, Ended(0))]);
            }
            owner = next + 1
        }
        ends(all)
    })
}
/// More than a millisecond, however fast the machine counts.
const A_LONG_TIME: Ticks = Ticks(1 << 40);
/// Six threads on four CPUs, each many rounds. All of them wait already as the first owner ends, so that much doesn't depend on who is faster.
#[test]
fn each_end_of_an_owner_is_told_once() {
    alone("mutexes::tests::each_end_of_an_owner_is_told_once", || {
        let mut all = Processes::of::<Threads>(4);
        assert_eq!(then(&mut all, &[LOOKS, 0, MUTEX]), [(0, TAKEN)]);
        for who in 1..=6 {
            assert_eq!(then(&mut all, &[RUNS, who, MUTEX, BEGINS]), []);
        }
        assert_eq!(then(&mut all, &[SETS, 0, BEGINS]), [], "somebody has it");
        ENDS_OF_OWNERS.fetch_add(1, SeqCst);
        let mut heard = then(&mut all, &[ENDS, 0]);
        heard.sort_by_key(|(who, _)| *who);
        let mut expected = vec![(0, Ended(1))];
        expected.extend((1..=6).map(|who| (who, HasRun)));
        assert_eq!(heard, expected, "somebody sleeps for ever");
        // Whoever comes last hears of the last end, if that was one.
        let last = then(&mut all, &[LOOKS, 7, MUTEX]);
        assert!([[(7, TAKEN)], [(7, LEFT)]].contains(&last.as_slice().try_into().expect("one")));
        let told = TOLD.load(SeqCst) + u32::from(last == [(7, LEFT)]);
        let ended = ENDS_OF_OWNERS.load(SeqCst);
        assert!(ended > ROUNDS, "too few have ended: {ended}");
        assert_eq!(told, ended, "each end is told once");
        assert_eq!(then(&mut all, &[ENDS, 7]), [(7, Ended(1))]);
        ends(all)
    })
}
/// Each mutex is let go in a hold of its own. The kernel's own check in a test build looks at how long each hold is.
#[test]
fn an_owner_of_thousands_ends() {
    alone("mutexes::tests::an_owner_of_thousands_ends", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
        assert_eq!(then(&mut all, &[TAKES_MANY, 1, 80]), []);
        assert_eq!(then(&mut all, &[WAITS, 2, MUTEX]), []);
        let mut heard = then(&mut all, &[ENDS, 1]);
        heard.sort_by_key(|(who, _)| *who);
        assert_eq!(heard, vec![(1, Ended(8001)), (2, LEFT)]);
        assert_eq!(then(&mut all, &[ENDS, 2]), [(2, Ended(1))]);
        ends(all)
    })
}
/// It loses its place in the line, and waits again as soon as it may.
#[test]
fn a_stopped_thread_gets_its_mutex_later() {
    alone(
        "mutexes::tests::a_stopped_thread_gets_its_mutex_later",
        || {
            let mut all = Processes::of::<Threads>(1);
            assert_eq!(then(&mut all, &[LOOKS, 1, MUTEX]), [(1, TAKEN)]);
            assert_eq!(then(&mut all, &[WAITS, 2, MUTEX]), []);
            assert_eq!(then(&mut all, &[STOPS_IT, 2]), []);
            let heard = then(&mut all, &[LETS_GO, 1, MUTEX]);
            assert_eq!(heard, [(1, LetGo(None))], "it stands still");
            assert_eq!(
                then(&mut all, &[LOOKS, 3, MUTEX]),
                [(3, TAKEN)],
                "nobody has it"
            );
            assert_eq!(
                then(&mut all, &[LETS_IT_GO_ON, 2]),
                [],
                "somebody has it now"
            );
            let heard = then(&mut all, &[LETS_GO, 3, MUTEX]);
            assert_eq!(heard, [(3, LetGo(None)), (2, TAKEN)], "it waits again");
            assert_eq!(then(&mut all, &[ENDS, 2]), [(2, Ended(1))]);
            ends(all)
        },
    )
}
/// The next step of a program. Its functions hear of threads and of its end one at a time, and one mutex says whose turn it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// This thread wants its turn.
    Comes(u8),
    /// Whoever has its turn is done.
    IsDone,
    /// It ends itself in the middle. Its functions hear of that too, so it takes the mutex a second time before, and lets it go once. It still has it then until it
    /// has ended.
    Leaves,
    /// It calls `ExitProcess` in the middle, and takes the mutex a second time for that.
    EndsAll,
}
const ONE: u8 = 1;
const TWO: u8 = 2;
/// These two call `ExitProcess`.
const LAST_ONES: [u8; 2] = [3, 4];
/// Who goes first if somebody ends the whole program from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum First {
    /// The last one that came, and whoever has its turn goes last.
    TheLine,
    /// Whoever has its turn. Then the next one gets it, and goes too.
    TheOwner,
}
/// Who has its turn and who waits, as it has to be.
#[derive(Default)]
struct Turns {
    /// Whose turn it is, and behind it the line.
    line: Vec<u8>,
    came: Vec<u8>,
    /// The last one whose turn it was has ended in the middle, and nobody has heard that yet.
    was_left: bool,
    /// The one whose turn it is ends the program from inside its function.
    ends_all: bool,
}
impl Turns {
    /// Somebody that ends the program has its turn.
    fn is_the_end(&self) -> bool {
        self.ends_all || (self.line.first()).is_some_and(|first| LAST_ONES.contains(first))
    }
    fn next(&self) -> Vec<Next> {
        if self.is_the_end() {
            return Vec::new();
        }
        let mut all: Vec<_> = [ONE, TWO]
            .into_iter()
            .chain(LAST_ONES)
            .filter(|who| !self.came.contains(who))
            .map(Next::Comes)
            .collect();
        if !self.line.is_empty() {
            all.extend([Next::IsDone, Next::Leaves, Next::EndsAll])
        }
        all
    }
    /// What the first in the line hears now.
    fn gets_it(&mut self) -> Option<(u8, Says)> {
        let who = *self.line.first()?;
        let was_left = core::mem::take(&mut self.was_left);
        Some((who, if was_left { LEFT } else { TAKEN }))
    }
    /// It does this on the machine, and compares.
    fn does(&mut self, all: &mut Processes, next: Next) {
        let mut expected = Vec::new();
        let what = match next {
            Next::Comes(who) => {
                self.came.push(who);
                self.line.push(who);
                if self.line.len() == 1 {
                    expected.extend(self.gets_it())
                }
                [WAITS, who, MUTEX]
            }
            Next::IsDone => {
                let who = self.line.remove(0);
                expected.push((who, LetGo(None)));
                expected.extend(self.gets_it());
                [LETS_GO, who, MUTEX]
            }
            Next::Leaves => {
                let who = self.line.remove(0);
                let again = then(all, &[WAITS, who, MUTEX]);
                assert_eq!(again, [(who, TAKEN)], "it waits for itself");
                let once = then(all, &[LETS_GO, who, MUTEX]);
                assert_eq!(once, [(who, LetGo(None))], "it had its turn twice");
                expected.push((who, Ended(1)));
                self.was_left = true;
                expected.extend(self.gets_it());
                [ENDS, who, MUTEX]
            }
            Next::EndsAll => {
                let who = *must(self.line.first(), "somebody has its turn");
                let again = then(all, &[WAITS, who, MUTEX]);
                assert_eq!(again, [(who, TAKEN)], "it waits for itself");
                self.ends_all = true;
                return;
            }
        };
        assert_eq!(
            then(all, &what),
            expected,
            "whose turn it is after {next:?}"
        );
    }
    /// All go, wherever they are. As long as whoever has its turn stays, nobody else gets it.
    fn all_go(mut self, all: &mut Processes, first: First) {
        const NOBODY: u8 = 0;
        if first == First::TheLine {
            for who in self.line.drain(1.min(self.line.len())..).rev() {
                let heard = then(all, &[ENDS_ANOTHER, NOBODY, who]);
                assert_eq!(heard, [(who, Dying(0))], "it had its turn too")
            }
            if let [who] = self.line[..] {
                let heard = then(all, &[LOOKS, NOBODY, MUTEX]);
                assert_eq!(
                    heard,
                    [(NOBODY, NOT_YET)],
                    "nobody has its turn any more: {who}"
                );
            }
        }
        while !self.line.is_empty() {
            let who = self.line.remove(0);
            self.was_left = true;
            let is_free = self.line.is_empty();
            let mut expected = vec![(who, Ended(1))];
            expected.extend(self.gets_it());
            assert_eq!(then(all, &[ENDS, who]), expected, "whose turn it is now");
            self.was_left = is_free
        }
        let heard = then(all, &[LOOKS, NOBODY, MUTEX]);
        let last = if self.was_left { LEFT } else { TAKEN };
        assert_eq!(heard, [(NOBODY, last)], "nobody hears that it was left");
        let heard = then(all, &[LETS_GO, NOBODY, MUTEX]);
        assert_eq!(heard, [(NOBODY, LetGo(None))])
    }
}
/// **Two threads want their turn, and two more want to end the program, in every order.** Whoever has its turn comes back from its functions, or ends itself or the
/// program in the middle. Then all others go, wherever they are, and it still has its turn. The whole program can also go before that, after any of the steps, and then
/// whoever has its turn goes last or first.
#[test]
fn whoever_ends_a_program_gets_its_turn() {
    alone(
        "mutexes::tests::whoever_ends_a_program_gets_its_turn",
        || {
            let mut all = Processes::of::<Threads>(1);
            let mut ends_of_programs = 0;
            // Each is a way that the machine goes from the beginning.
            let mut open = vec![Vec::new()];
            while let Some(way) = open.pop() {
                for first in [First::TheLine, First::TheOwner] {
                    let mut turns = Turns::default();
                    for next in &way {
                        turns.does(&mut all, *next)
                    }
                    if first == First::TheLine {
                        for next in turns.next() {
                            open.push([&way[..], &[next]].concat())
                        }
                        ends_of_programs += u32::from(turns.is_the_end());
                    }
                    turns.all_go(&mut all, first)
                }
            }
            // Alone at first, behind one or two that had their turn, or in the line behind them.
            assert!(ends_of_programs > 50, "only {ends_of_programs}");
            ends(all)
        },
    )
}

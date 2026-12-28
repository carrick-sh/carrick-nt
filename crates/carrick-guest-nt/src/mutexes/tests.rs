//! What no program can make happen for certain: several wait for one mutex already when its owner ends, or an owner is ended in the very moment in
//! which it gets one.
//!
//! Each process here stands for one thread of a program, and says itself which one. There is one CPU, so everything has its order.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared},
    waits::{After, Came, Is, Limit, waits},
};
use carrick_kernel::{Kill, Process};
use carrick_ladder::alone::alone;
use carrick_mem::Pool;
use carrick_sync::Top;
use carrick_wire::StartError;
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

const MUTEX: u8 = 0;
const OTHER: u8 = 1;
const EVENT: u8 = 2;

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
}
use Says::{Dying, Ended, LetGo, Refused};
const TAKEN: Says = Says::Came(Came::Object(0));
const LEFT: Says = Says::Came(Came::Left(0));
const NOT_YET: Says = Says::Came(Came::TimeOver);
static HEARD: Kept<Vec<(u8, Says)>> = Kept::new(Vec::new());
/// The one that waits, for whoever ends it.
static WAITING: Kept<Option<Ref<Process<S>>>> = Kept::new(None);
struct Threads {
    all: Pool<Waitable<S>>,
    objects: Kept<Vec<Ref<Waitable<S>>>>,
    threads: Kept<Vec<&'static Itself<S>>>,
}
impl Threads {
    /// Two mutexes, and an event that is reset by itself.
    fn objects(&'static self, cx: &mut Cx<'_, S>) -> Result<Vec<Ref<Waitable<S>>>, NoMemory> {
        let mut all = self.objects.lock().expect("nobody failed");
        if all.is_empty() {
            for its in [
                made(&mut cx.at, None, None)?.0,
                made(&mut cx.at, None, None)?.0,
                Waitable::event(Is::NotSet, After::IsReset),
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
    fn new(_: &mut At<'_, Top>) -> Result<Self, NoMemory> {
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
            let its = WAITING.lock().expect("nobody failed").take();
            its.expect("one waits").end(&mut cx.at, Kill::OutOfMemory)
        };
        match *does {
            WAITS | LOOKS => {
                let limit = if *does == WAITS {
                    let me = Some(cx.process().clone());
                    *WAITING.lock().expect("nobody failed") = me;
                    let thread = cx.thread();
                    itself.stops.runs(&mut cx.at, thread);
                    Limit::Never
                } else {
                    Limit::Now
                };
                heard(match waits(cx, itself, &these, limit) {
                    Ok(came) => Says::Came(came),
                    Err(Early::Refused(why)) => Refused(why),
                    Err(_) => Dying(all_left(cx, itself)),
                });
                if *does == WAITS {
                    WAITING.lock().expect("nobody failed").take();
                    itself.stops.has_ended(&mut cx.at)
                }
            }
            LETS_GO => heard(LetGo(itself.lets_go(&mut cx.at, &these[0]).err())),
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
            HAS_ALL => these[0].signal().with(&mut cx.at, |its, _| {
                its.mutex_mut().expect("it's one").times = Times::MOST
            }),
            TAKES_MANY => {
                for _ in 0..u32::from(which[0]) * 100 {
                    let (its, entry) = made(&mut cx.at, Some(itself.number), None)?;
                    let its = Ref::new(&mut cx.at, &self.all, its)?;
                    let entry = entry.expect("it has an owner");
                    itself.has(&mut cx.at, &its, entry)
                }
            }
            STOPS_IT => assert!(itself.stops.stop(&mut cx.at).is_ok()),
            LETS_IT_GO_ON => {
                itself.stops.let_go(&mut cx.at);
            }
            GOES => self.objects.lock().expect("nobody failed").clear(),
            _ => unreachable!("no such byte"),
        }
        Ok(())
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

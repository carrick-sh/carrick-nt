//! Several wait for one event already when it's set, or one for several. No program can make that happen for certain.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, one_of_plenty, somebody};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::{Pool, TakeError};
use carrick_sync::Top;
use carrick_wire::StartError;
use core::slice::from_ref;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    vec::Vec,
};

/// What a process does with the event, by the first byte.
const WAITS: u8 = 0;
const LOOKS: u8 = 1;
const SETS: u8 = 2;
const RESETS: u8 = 3;
/// Nobody needs it any more. The machine wants everything back when it stops.
const LETS_GO: u8 = 4;
/// So often has a gate asked whether somebody may go. The kernel asks too, while all CPUs sleep.
pub(super) static ASKED: AtomicU32 = AtomicU32::new(0);
/// The same, during the last [change](asks) alone.
static BY_A_CHANGE: AtomicU32 = AtomicU32::new(0);
/// Changes an object. Nobody else may do anything meanwhile, so there is one CPU.
pub(crate) fn asks<R>(changes: impl FnOnce() -> R) -> R {
    let before = ASKED.load(SeqCst);
    let done = changes();
    let asked = ASKED.load(SeqCst).wrapping_sub(before);
    BY_A_CHANGE.store(asked, SeqCst);
    done
}
pub(crate) fn asked() -> u32 {
    BY_A_CHANGE.load(SeqCst)
}
/// Who has come back from a wait, and how.
static CAME: Mutex<Vec<(u8, Came)>> = Mutex::new(Vec::new());
/// Everybody shares one event.
struct OneEvent<const STAYS: bool> {
    all: Pool<Waitable<S>>,
    its: Mutex<Option<Ref<Waitable<S>>>>,
}
impl<const STAYS: bool> Shared for OneEvent<STAYS> {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(OneEvent {
            all: Pool::new::<S>(),
            its: Mutex::new(None),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let &[does, who] = what else {
            return Err(StartError::BadProgram);
        };
        let its = self.its.lock().expect("nobody failed").clone();
        let event = match its {
            Some(event) => event,
            None => {
                let after = if STAYS { After::Stays } else { After::IsReset };
                let taken = one_of_plenty(&mut cx.at)?;
                let event = Waitable::event(Is::NotSet, after, taken);
                let event = Ref::new(&mut cx.at, &self.all, event)?;
                *self.its.lock().expect("nobody failed") = Some(event.clone());
                event
            }
        };
        let mut set = |is| asks(|| event.signal().with(&mut cx.at, |signal, _| signal.is = is));
        match does {
            SETS => set(Is::Set),
            RESETS => set(Is::NotSet),
            LETS_GO => drop(self.its.lock().expect("nobody failed").take()),
            WAITS | LOOKS => {
                let limit = if does == WAITS {
                    Limit::Never
                } else {
                    Limit::Now
                };
                let came = waits(cx, &somebody(), from_ref(&event), limit)
                    .map_err(|_| StartError::BadProgram)?;
                CAME.lock().expect("nobody failed").push((who, came))
            }
            _ => unreachable!("no such byte"),
        }
        Ok(())
    }
}
/// Starts these, one after the other, each once all others sleep or have gone. Then it says who has come back, in the order of their names:
/// which of several that wait comes first is no rule.
fn after(all: &mut Processes, what: &[[u8; 2]]) -> Vec<(u8, Came)> {
    for one in what {
        all.start(one)
    }
    let mut came = std::mem::take(&mut *CAME.lock().expect("nobody failed"));
    came.sort_by_key(|(who, _)| *who);
    came
}
const THREE_WAIT: [[u8; 2]; 3] = [[WAITS, 1], [WAITS, 2], [WAITS, 3]];

#[test]
fn an_event_lets_one_go() {
    alone("waits::events::an_event_lets_one_go", || {
        let mut all = Processes::of::<OneEvent<false>>(2);
        assert_eq!(after(&mut all, &THREE_WAIT), [], "it isn't set");
        for left in [2, 1, 0] {
            let came = after(&mut all, &[[SETS, 0]]);
            assert_eq!(came.len(), 1, "how many came, with {left} left");
            assert_eq!(came[0].1, Came::Object(0));
        }
        // It's reset by whoever came. Setting it twice is no more than once.
        assert_eq!(after(&mut all, &[[LOOKS, 4]]), [(4, Came::TimeOver)]);
        let looks = after(&mut all, &[[SETS, 0], [SETS, 0], [LOOKS, 5], [LOOKS, 6]]);
        assert_eq!(looks, [(5, Came::Object(0)), (6, Came::TimeOver)]);
        let looks = after(&mut all, &[[SETS, 0], [RESETS, 0], [LOOKS, 7]]);
        assert_eq!(looks, [(7, Came::TimeOver)]);
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}
/// Whoever changes an event has its lock while it asks. So it asks nobody who can't go.
#[test]
fn an_event_asks_only_whom_it_lets_go() {
    alone("waits::events::an_event_asks_only_whom_it_lets_go", || {
        let mut all = Processes::of::<OneEvent<false>>(1);
        after(&mut all, &[1, 2, 3, 4, 5].map(|who| [WAITS, who]));
        let came = after(&mut all, &[[RESETS, 0]]);
        assert_eq!((came.len(), asked()), (0, 0), "a reset lets nobody go");
        for _ in 0..5 {
            let came = after(&mut all, &[[SETS, 0]]);
            assert_eq!((came.len(), asked()), (1, 1), "one goes, and one is asked");
        }
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}
#[test]
fn an_event_that_stays_lets_all_go() {
    alone("waits::events::an_event_that_stays_lets_all_go", || {
        let mut all = Processes::of::<OneEvent<true>>(2);
        assert_eq!(after(&mut all, &THREE_WAIT), [], "it isn't set");
        let came = after(&mut all, &[[SETS, 0], [LOOKS, 4], [WAITS, 5]]);
        assert_eq!(came, [1, 2, 3, 4, 5].map(|who| (who, Came::Object(0))));
        let came = after(&mut all, &[[RESETS, 0], [LOOKS, 6]]);
        assert_eq!(came, [(6, Came::TimeOver)], "it's reset");
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}

/// Four events, of which each wait takes one. A process waits for some of them.
struct Four {
    all: Pool<Waitable<S>>,
    its: Mutex<Vec<Ref<Waitable<S>>>>,
}
impl Shared for Four {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Four {
            all: Pool::new::<S>(),
            its: Mutex::new(Vec::new()),
        })
    }
    /// What it does, who it is, and which events that is about.
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [does, who, which @ ..] = what else {
            return Err(StartError::BadProgram);
        };
        let mut its = self.its.lock().expect("nobody failed");
        if *does == LETS_GO {
            its.clear();
            return Ok(());
        }
        while its.len() < 4 {
            let event = Waitable::event(Is::NotSet, After::IsReset, one_of_plenty(&mut cx.at)?);
            its.push(Ref::new(&mut cx.at, &self.all, event)?)
        }
        let these: Vec<_> = which
            .iter()
            .map(|nth| its[usize::from(*nth)].clone())
            .collect();
        drop(its);
        let limit = match *does {
            WAITS => Limit::Never,
            LOOKS => Limit::Now,
            _ => {
                for event in &these {
                    event
                        .signal()
                        .with(&mut cx.at, |signal, _| signal.is = Is::Set)
                }
                return Ok(());
            }
        };
        let came = waits(cx, &somebody(), &these, limit).map_err(|_| StartError::BadProgram)?;
        CAME.lock().expect("nobody failed").push((*who, came));
        Ok(())
    }
}
fn then(all: &mut Processes, what: &[u8]) -> Vec<(u8, Came)> {
    all.start(what);
    std::mem::take(&mut *CAME.lock().expect("nobody failed"))
}
#[test]
fn a_wait_for_several_takes_one() {
    use Came::{Object, TimeOver};
    alone("waits::events::a_wait_for_several_takes_one", || {
        let mut all = Processes::of::<Four>(2);
        // It sleeps at all of them before one is set.
        for (nth, which) in [(0, 0), (1, 1), (2, 3)] {
            assert_eq!(then(&mut all, &[WAITS, 1, 0, 1, 3]), []);
            let came = then(&mut all, &[SETS, 0, which]);
            assert_eq!(came, [(1, Object(nth))], "which one it was");
            assert_eq!(then(&mut all, &[LOOKS, 2, which]), [(2, TimeOver)]);
        }
        // Several are set already: the first of the list, and the others stay as they are.
        for (does, sets) in [(WAITS, [2, 0, 1]), (LOOKS, [1, 2, 0])] {
            assert_eq!(then(&mut all, &[SETS, 0, sets[0], sets[1], sets[2]]), []);
            for nth in 0..3 {
                let came = then(&mut all, &[does, 1, 3, 1, 2, 0]);
                assert_eq!(came, [(1, Object(nth + 1))], "what is left of three");
            }
            assert_eq!(then(&mut all, &[LOOKS, 1, 0, 1, 2, 3]), [(1, TimeOver)]);
        }
        // One is set that nobody waits for. Then the wait ends with another one, and that one is still there.
        assert_eq!(then(&mut all, &[WAITS, 1, 0, 1]), []);
        assert_eq!(then(&mut all, &[SETS, 0, 2]), []);
        assert_eq!(then(&mut all, &[SETS, 0, 1]), [(1, Object(1))]);
        assert_eq!(
            then(&mut all, &[SETS, 0, 0]),
            [],
            "nobody is there any more"
        );
        assert_eq!(then(&mut all, &[LOOKS, 1, 1, 0]), [(1, Object(1))]);
        assert_eq!(then(&mut all, &[LOOKS, 1, 2]), [(1, Object(0))]);
        // The same one twice, and as many as there are places.
        assert_eq!(then(&mut all, &[WAITS, 1, 3, 3, 3, 3, 3, 3, 3, 2]), []);
        assert_eq!(then(&mut all, &[SETS, 0, 2]), [(1, Object(7))]);
        assert_eq!(then(&mut all, &[WAITS, 1, 3, 3]), []);
        assert_eq!(then(&mut all, &[SETS, 0, 3]), [(1, Object(0))]);
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}

/// One that lets two through, and never more than three.
struct ASemaphore {
    all: Pool<Waitable<S>>,
    its: Mutex<Option<Ref<Waitable<S>>>>,
}
impl Shared for ASemaphore {
    fn new(_: &Kinds<S>, _: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(ASemaphore {
            all: Pool::new::<S>(),
            its: Mutex::new(None),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let &[does, who] = what else {
            return Err(StartError::BadProgram);
        };
        if does == LETS_GO {
            drop(self.its.lock().expect("nobody failed").take());
            return Ok(());
        }
        let mut its = self.its.lock().expect("nobody failed");
        if its.is_none() {
            let taken = one_of_plenty(&mut cx.at)?;
            *its = Some(Ref::new(
                &mut cx.at,
                &self.all,
                Waitable::semaphore(two_of_three(), taken),
            )?)
        }
        let semaphore = its.clone().ok_or(StartError::BadProgram)?;
        drop(its);
        if does == SETS {
            let more = i32::from(who);
            let done = asks(|| gives_more(cx, &semaphore, more));
            let done = done.map_err(|why| match why {
                Early::Refused(why) => why,
                Early::Unwritten | Early::Dying | Early::Moved => panic!("nobody has killed it"),
            });
            *BEFORE.lock().expect("nobody failed") = Some(done);
            return Ok(());
        }
        let limit = if does == WAITS {
            Limit::Never
        } else {
            Limit::Now
        };
        let came = waits(cx, &somebody(), from_ref(&semaphore), limit);
        let came = came.map_err(|_| StartError::BadProgram)?;
        CAME.lock().expect("nobody failed").push((who, came));
        Ok(())
    }
}
/// What the last one heard who gave it more.
static BEFORE: Mutex<Option<Result<u32, NtStatus>>> = Mutex::new(None);
fn two_of_three() -> Counts {
    Counts::of(2, 3).expect("two of three")
}
/// Three sleep, and it lets two more through at once: two go, and the third one sleeps on. What nobody waits for stays, but never more than it may have.
#[test]
fn a_semaphore_lets_as_many_more_go() {
    use Came::{Object, TimeOver};
    alone("waits::events::a_semaphore_lets_as_many_more_go", || {
        let mut all = Processes::of::<ASemaphore>(2);
        let gives = |all: &mut Processes, more, what: &[[u8; 2]]| {
            let came = after(all, &[&[[SETS, more]], what].concat());
            let before = BEFORE.lock().expect("nobody failed").take();
            (before.expect("somebody gave"), came)
        };
        after(&mut all, &[[LOOKS, 1], [LOOKS, 2]]);
        assert_eq!(after(&mut all, &THREE_WAIT), [], "nobody is let through");
        let (before, came) = gives(&mut all, 2, &[]);
        assert_eq!(before, Ok(0));
        assert_eq!(came.len(), 2, "how many go, and two may");
        let (before, came) = gives(&mut all, 3, &[]);
        assert_eq!((before, came.len()), (Ok(0), 1), "the third one");
        // Two are left.
        let (before, came) = gives(&mut all, 2, &[]);
        let too_many = Err(NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED);
        assert_eq!((before, came.len()), (too_many, 0));
        let (before, came) = gives(&mut all, 1, &[4, 5, 6, 7].map(|who| [LOOKS, who]));
        assert_eq!(before, Ok(2), "one too many changed nothing");
        let three = [
            (4, Object(0)),
            (5, Object(0)),
            (6, Object(0)),
            (7, TimeOver),
        ];
        assert_eq!(came, three);
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}
/// As for [an event](an_event_asks_only_whom_it_lets_go).
#[test]
fn a_semaphore_asks_only_whom_it_lets_go() {
    alone(
        "waits::events::a_semaphore_asks_only_whom_it_lets_go",
        || {
            let mut all = Processes::of::<ASemaphore>(1);
            after(&mut all, &[[LOOKS, 1], [LOOKS, 2]]);
            after(&mut all, &[1, 2, 3, 4, 5].map(|who| [WAITS, who]));
            for more in [1, 1, 3] {
                let came = after(&mut all, &[[SETS, more]]);
                let more = more.into();
                assert_eq!(
                    (came.len(), asked()),
                    (more as usize, more),
                    "too many are asked"
                );
            }
            all.start(&[LETS_GO, 0]);
            all.stop()
        },
    )
}
#[test]
fn a_semaphore_lets_so_many_go() {
    use Came::{Object, TimeOver};
    alone("waits::events::a_semaphore_lets_so_many_go", || {
        let mut all = Processes::of::<ASemaphore>(2);
        let came = after(&mut all, &[1, 2, 3, 4].map(|who| [LOOKS, who]));
        let two = [(1, Object(0)), (2, Object(0)), (3, TimeOver), (4, TimeOver)];
        assert_eq!(came, two, "it has let more go");
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}

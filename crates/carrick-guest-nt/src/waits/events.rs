//! Several wait for one event already when it's set. No program can make that happen for certain.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared};
use carrick_ladder::alone::alone;
use carrick_mem::Pool;
use carrick_wire::StartError;
use std::{sync::Mutex, vec::Vec};

/// What a process does with the event, by the first byte.
const WAITS: u8 = 0;
const LOOKS: u8 = 1;
const SETS: u8 = 2;
const RESETS: u8 = 3;
/// Nobody needs it any more. The machine wants everything back when it stops.
const LETS_GO: u8 = 4;
/// Who has come back from a wait, and how.
static CAME: Mutex<Vec<(u8, Came)>> = Mutex::new(Vec::new());
/// Everybody shares one event.
struct OneEvent<const STAYS: bool> {
    all: Pool<Waitable<S>>,
    its: Mutex<Option<Ref<Waitable<S>>>>,
}
impl<const STAYS: bool> Default for OneEvent<STAYS> {
    fn default() -> Self {
        OneEvent {
            all: Pool::new::<S>(),
            its: Mutex::new(None),
        }
    }
}
impl<const STAYS: bool> Shared for OneEvent<STAYS> {
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let &[does, who] = what else {
            return Err(StartError::BadProgram);
        };
        let its = self.its.lock().expect("nobody failed").clone();
        let event = match its {
            Some(event) => event,
            None => {
                let after = if STAYS { After::Stays } else { After::IsReset };
                let event = Ref::new(&mut cx.at, &self.all, Waitable::event(Is::NotSet, after))?;
                *self.its.lock().expect("nobody failed") = Some(event.clone());
                event
            }
        };
        let mut set = |is| event.signal.with(&mut cx.at, |signal, _| signal.is = is);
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
                let came = waits(cx, Some(&event), limit).map_err(|_| StartError::BadProgram)?;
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
            assert_eq!(came[0].1, Came::Object);
        }
        // It's reset by whoever came. Setting it twice is no more than once.
        assert_eq!(after(&mut all, &[[LOOKS, 4]]), [(4, Came::TimeOver)]);
        let looks = after(&mut all, &[[SETS, 0], [SETS, 0], [LOOKS, 5], [LOOKS, 6]]);
        assert_eq!(looks, [(5, Came::Object), (6, Came::TimeOver)]);
        let looks = after(&mut all, &[[SETS, 0], [RESETS, 0], [LOOKS, 7]]);
        assert_eq!(looks, [(7, Came::TimeOver)]);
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
        assert_eq!(came, [1, 2, 3, 4, 5].map(|who| (who, Came::Object)));
        let came = after(&mut all, &[[RESETS, 0], [LOOKS, 6]]);
        assert_eq!(came, [(6, Came::TimeOver)], "it's reset");
        all.start(&[LETS_GO, 0]);
        all.stop()
    })
}

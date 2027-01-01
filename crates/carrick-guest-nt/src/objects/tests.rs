//! What a program that starts another one gives to it. No program can do that yet, so the kernel does it here.
extern crate std;
use super::{
    children::{Goes, goes_along},
    *,
};
use crate::{
    door::Early,
    fake::{Processes, S, Shared, one_of_plenty, plenty},
    files::TheFolder,
    mutexes::{Place, Session},
    nt::{BeginsWith, Nt},
    waits::{After, Is},
};
use carrick_arch::UserVa;
use carrick_kernel::{Cx, Kill, Kinds};
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::{Locked, SignalsL, Top};
use carrick_wire::StartError;
use std::{
    sync::atomic::{AtomicU32, Ordering::SeqCst},
    vec::Vec,
};

/// So many handles, and only every fifth is marked. Later on there is a long stretch in which none is.
const MANY: u32 = 1000;
const MARKED: u32 = 5;
const NONE_FROM: u32 = 100;
const NONE_TO: u32 = 900;
struct Marks(Nt<S>);
fn has(nth: u32) -> bool {
    nth.is_multiple_of(MARKED) && !(NONE_FROM..NONE_TO).contains(&nth)
}
static DONE: AtomicU32 = AtomicU32::new(0);
/// The numbers of all handles in there. Each is for the same thing as ours with that number, and is marked too.
fn numbers(
    cx: &mut Cx<'_, S>,
    ours: &Locked<Handles<S>, SignalsL, S>,
    its: &Handles<S>,
) -> Vec<NtHandle> {
    let mut numbers = Vec::new();
    let mut from = Some(Slot::FIRST);
    while let Some((&slot, held)) = from.and_then(|from| its.all.starting_at(&from)) {
        assert_eq!(held.goes_along, GoesAlong::Yes, "its mark goes along too");
        let same = match (
            &held.object,
            ours.with(&mut cx.at, |all, _| all.get(slot.handle())),
        ) {
            (Object::Waitable(its, _), Ok(Object::Waitable(ours, _))) => {
                Place::of(its) == Place::of(&ours)
            }
            _ => false,
        };
        assert!(same, "the number is for something else");
        numbers.push(slot.handle());
        from = slot.after()
    }
    numbers
}
impl Marks {
    fn handles(
        &'static self,
        cx: &mut Cx<'_, S>,
    ) -> Result<Locked<Handles<S>, SignalsL, S>, TakeError> {
        let ours = Locked::new(Handles::none());
        let among = plenty(&mut cx.at)?;
        for nth in 1..=MANY {
            let event = Waitable::event(Is::NotSet, After::Stays, one_of_plenty(&mut cx.at)?);
            let event = Ref::new(&mut cx.at, &self.0.waitables, event)?;
            let room = Room::new(&mut cx.at, &among).expect("there is plenty");
            let along = if has(nth) {
                GoesAlong::Yes
            } else {
                GoesAlong::No
            };
            let its = Object::Waitable(event, None);
            let added = ours.with(&mut cx.at, |all, _| all.add_marked(room, its, along));
            assert_eq!(added, Ok(NtHandle::from_raw(u64::from(nth) * 4)));
        }
        Ok(ours)
    }
    /// There's no memory for a new program. Then its handles are still there, and whoever starts it gives them back in portions.
    fn has_no_room(&'static self, cx: &mut Cx<'_, S>, ours: &Locked<Handles<S>, SignalsL, S>) {
        let at = &mut cx.at;
        let session = Session::new(&self.0, at);
        let has = BeginsWith {
            file: NtHandle::NULL,
            clock: self.0.clocks.new_page(at).expect("a page"),
            session: session.expect("there is memory"),
            maker: None,
            image: None,
            memory: TheFolder::NONE,
            exceptions: UserVa::LOWEST,
            starts: crate::stops::Starts::AtOnce,
        };
        let among = plenty(at).expect("there is memory");
        let mut its = Handles::none();
        let gone = goes_along(cx, ours, Goes::Marked, (&mut its, &among));
        assert!(gone.is_ok(), "there is memory");
        let all = numbers(cx, ours, &its);
        let mut frames = Vec::new();
        while let Ok(frame) = <S as Sys>::memory().frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let mut rooms = Vec::new();
        while let Ok(room) = Room::<S>::new(&mut cx.at, &among) {
            rooms.push(room)
        }
        let begun = self.0.with_a_thread(&mut cx.at, has, &mut its);
        // Handles that go leave memory behind, and then there can be room for a program.
        let left = numbers(cx, ours, &its);
        assert_eq!(left, all, "its handles have gone at once");
        assert!(begun.is_err(), "it has room");
    }
}
impl Shared for Marks {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at).map(Marks)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let ours = self.handles(cx)?;
        if !what.is_empty() {
            self.has_no_room(cx, &ours);
            DONE.fetch_add(1, SeqCst);
            return Ok(());
        }
        let handle = |nth: u32| NtHandle::from_raw(u64::from(nth) * 4);
        let among = plenty(&mut cx.at)?;
        let mut gives = |goes: Goes<'_>| {
            let mut its = Handles::none();
            goes_along(cx, &ours, goes, (&mut its, &among)).map_err(|why| match why {
                Early::Refused(why) => why,
                Early::Unwritten | Early::Dying | Early::Moved => panic!("nobody kills it"),
            })?;
            Ok(numbers(cx, &ours, &its))
        };
        let marked: Vec<_> = (1..=MANY).filter(|&nth| has(nth)).map(handle).collect();
        assert_eq!(
            gives(Goes::These(&[])),
            Ok(Vec::new()),
            "nothing goes along"
        );
        assert_eq!(gives(Goes::Marked), Ok(marked), "nobody has marked these");
        let list = [handle(10), handle(5)];
        assert_eq!(
            gives(Goes::These(&list)),
            Ok(Vec::from([handle(5), handle(10)]))
        );
        // `child_lists.json`.
        for (list, all) in [
            ([NtHandle::NULL, handle(5)], Vec::from([handle(5)])),
            ([NtHandle::NULL, NtHandle::NULL], Vec::new()),
        ] {
            let its = gives(Goes::These(&list));
            assert_eq!(its, Ok(all), "null in a list means nothing");
        }
        let refused = Err(NtStatus::STATUS_INVALID_PARAMETER);
        // The program itself is -1, and its thread is -2.
        for pseudo in [u64::MAX, u64::MAX - 1] {
            let list = [handle(5), NtHandle::from_raw(pseudo)];
            assert_eq!(
                gives(Goes::These(&list)),
                refused,
                "a list with {pseudo:#x}"
            );
        }
        let list = [handle(5), handle(6)];
        assert_eq!(
            gives(Goes::These(&list)),
            refused,
            "a list with one that isn't marked"
        );
        let list = [handle(5), handle(MANY + 1)];
        assert_eq!(
            gives(Goes::These(&list)),
            refused,
            "a list with one that nobody has"
        );
        let list = [handle(5), handle(10), handle(5)];
        assert_eq!(
            gives(Goes::These(&list)),
            refused,
            "a list that names one twice"
        );
        // It has been ended, and hears so after the first handle, in a list and without one.
        cx.process().end(&mut cx.at, Kill::Asked);
        for goes in [Goes::Marked, Goes::These(&[handle(5), handle(10)])] {
            let mut its = Handles::none();
            let is_heard = matches!(
                goes_along(cx, &ours, goes, (&mut its, &among)),
                Err(Early::Dying)
            );
            assert!(is_heard, "a handle is a step like any other");
            assert_eq!(numbers(cx, &ours, &its), [handle(5)], "a handle is a step");
        }
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn a_child_gets_what_is_marked() {
    alone("objects::tests::a_child_gets_what_is_marked", || {
        let mut all = Processes::of::<Marks>(1);
        all.start(&[]);
        all.start(&[1]);
        assert_eq!(DONE.load(SeqCst), 2, "nobody looked");
        all.stop()
    })
}
/// No test can open so many handles, so it says how many there are.
#[test]
fn a_promised_place_is_nobodys() {
    let mut its = Handles::<S>::none();
    let full = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
    its.there = Slot::LAST.0 - 2;
    assert_eq!(its.free(), Ok(Slot::FIRST), "there are two");
    assert_eq!(its.promises::<2>(), Ok(()), "both are free");
    assert_eq!(its.free(), Err(full), "both are promised");
    assert_eq!(its.promises::<2>(), Err(full), "they are promised once");
    its.drops::<2>();
    assert_eq!(
        its.free(),
        Ok(Slot::FIRST),
        "the new program hasn't come, and its places are gone"
    );
    its.there = Slot::LAST.0 - 1;
    assert_eq!(its.promises::<2>(), Err(full), "one is too few");
    assert_eq!(its.free(), Ok(Slot::FIRST), "nobody has the last one");
}

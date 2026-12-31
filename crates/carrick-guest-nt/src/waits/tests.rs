//! What no program can make happen: a look at a thread between its last word and its end, and things that meet while somebody waits.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty, somebody},
    nt::Nt,
    objects::{Handles, Object, Room},
    threads::{Ending, code_of},
};
use carrick_kernel::Kinds;
use carrick_ladder::{alone::alone, fake_cpu::FakeCpu};
use carrick_mem::TakeError;
use carrick_nt_user::PriorityClass;
use carrick_sync::{Law, Locked, SignalsL, Top};
use carrick_wire::{StartError, Ticks};
use core::slice::from_ref;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    vec::Vec,
};

/// How many have come to the end of their looks.
static DONE: AtomicU32 = AtomicU32::new(0);
struct Looks(Nt<S>);
impl Shared for Looks {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at).map(Looks)
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let at = &mut cx.at;
        let among = plenty(at)?;
        let (program, _) = self.0.new_program(at, &among, PriorityClass::Normal)?;
        let (thread, _) = self.0.new_thread(at, Starts::AtOnce, &program, &among)?;
        let [first, second] = [7, 8].map(NtStatus::from_raw);
        assert_eq!(thread.code(at), Code::Runs, "it runs");
        thread.will_end(at, first);
        assert_eq!(thread.code(at), Code::Runs, "it's still there");
        assert!(
            thread.signal().try_now(at, &ThreadNr::FIRST).is_none(),
            "it's still there"
        );
        thread.will_end(at, second);
        thread.has_ended(at, OwnsNothing::UNSEEN);
        assert_eq!(thread.code(at), Code::Its(first), "its first word is right");
        assert!(
            thread.signal().try_now(at, &ThreadNr::FIRST).is_some(),
            "it has ended"
        );
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
#[test]
fn nobody_hears_a_code_before_the_end() {
    alone("waits::tests::nobody_hears_a_code_before_the_end", || {
        let mut all = Processes::of::<Looks>(1);
        all.start(&[]);
        assert_eq!(DONE.load(SeqCst), 1, "nobody looked");
        all.stop()
    })
}

/// A thread that hasn't a program, as itself, and as somebody has it who wants to wait for it.
#[derive(Default)]
struct Itself(Option<Ref<Waitable<S>>>);
impl Law for Itself {
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
struct OneThread {
    nt: Nt<S>,
    itself: Locked<Itself, ObjectL, S>,
    handles: Locked<Handles<S>, SignalsL, S>,
}
/// What a process does with the thread and its handle.
const BEGINS: u8 = 0;
/// So many milliseconds at most, or for ever if it's 0. Then it looks once more, if the thread has ended.
const WAITS: u8 = 1;
const CLOSES: u8 = 2;
const ENDS: u8 = 3;
/// After so many milliseconds. Whoever waits hasn't come back yet.
const ENDS_LATER: u8 = 4;
/// The code of the thread.
const CODE: NtStatus = NtStatus::from_raw(7);
/// How each wait has ended, and the code of the thread then.
static HEARD: Mutex<Vec<(Came, Code)>> = Mutex::new(Vec::new());
fn heard() -> Vec<(Came, Code)> {
    core::mem::take(&mut *HEARD.lock().unwrap())
}
impl Shared for OneThread {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(OneThread {
            nt: Nt::new(kinds, at)?,
            itself: Locked::new(Itself::default()),
            handles: Locked::new(Handles::none()),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let handle = NtHandle::FIRST_INPUT;
        match *what {
            [BEGINS] => {
                let among = plenty(&mut cx.at)?;
                let (program, _) =
                    self.nt
                        .new_program(&mut cx.at, &among, PriorityClass::Normal)?;
                let (its, _) =
                    (self.nt).new_thread(&mut cx.at, Starts::AtOnce, &program, &among)?;
                let room = Room::new(&mut cx.at, &among)?;
                let object = Object::Waitable(its.clone(), None);
                let added = (self.handles).with(&mut cx.at, |all, _| all.add(room, object));
                assert_eq!(added, Ok(handle));
                (self.itself).with(&mut cx.at, |itself, _| itself.0 = Some(its))
            }
            [WAITS, milliseconds] => {
                let its = self.handles.with(&mut cx.at, |all, _| all.get(handle));
                let Ok(Object::Waitable(its, _)) = its else {
                    panic!("it has no handle")
                };
                let limit = match milliseconds {
                    0 => Limit::Never,
                    some => Limit::After(Duration::from_millis(some.into())),
                };
                let Ok(came) = waits(cx, &somebody(), from_ref(&its), limit) else {
                    panic!("nobody has killed it")
                };
                let code = its.code(&mut cx.at);
                HEARD.lock().unwrap().push((came, code));
            }
            [CLOSES] => {
                let its = self.handles.with(&mut cx.at, |all, _| all.take(handle));
                assert!(its.is_ok());
                drop(its);
                let gone = self.handles.with(&mut cx.at, |all, _| all.get(handle));
                assert!(gone.is_err(), "it's nobody's handle now");
            }
            [ENDS] | [ENDS_LATER, _] => {
                if let [_, milliseconds] = *what {
                    let limit = Limit::After(Duration::from_millis(milliseconds.into()));
                    assert!(matches!(
                        waits(cx, &somebody(), &[], limit),
                        Ok(Came::TimeOver)
                    ));
                    assert_eq!(*HEARD.lock().unwrap(), [], "it comes too late");
                }
                let its = self.itself.with(&mut cx.at, |itself, _| itself.0.take());
                let its = its.expect("it runs");
                its.will_end(&mut cx.at, CODE);
                its.has_ended(&mut cx.at, OwnsNothing::UNSEEN)
            }
            _ => panic!("nobody knows what to do"),
        }
        Ok(())
    }
}
/// The object stays until the wait is over, whoever closes the handle meanwhile.
#[test]
fn a_wait_outlives_its_handle() {
    alone("waits::tests::a_wait_outlives_its_handle", || {
        let mut all = Processes::of::<OneThread>(2);
        all.start(&[BEGINS]);
        all.start(&[WAITS, 0]);
        all.start(&[CLOSES]);
        assert_eq!(heard(), [], "the wait ends with the handle");
        all.start(&[ENDS]);
        assert_eq!(heard(), [(Came::Object(0), Code::Its(CODE))]);
        all.stop()
    })
}
/// A thread ends just before the time is over, just after it, after it but before the CPU has looked at its clock, and after that but before
/// the one who waits goes on. There is one CPU, so the order is always the same. What two of them can do in one moment is up to the locks of the core, and their models have that.
#[test]
fn an_end_and_a_time_may_meet() {
    alone("waits::tests::an_end_and_a_time_may_meet", || {
        let time = Ticks(FakeCpu::HZ / 100);
        let ended = (Came::Object(0), Code::Its(CODE));
        let mut all = Processes::of::<OneThread>(1);
        all.stop_the_clock();
        let waits = |all: &mut Processes| {
            all.start(&[BEGINS]);
            all.start(&[WAITS, 10]);
            assert_eq!(heard(), [], "it doesn't wait");
        };
        waits(&mut all);
        all.start(&[ENDS]);
        assert_eq!(heard(), [ended], "it has ended in time");
        all.time_passes(time);
        all.alarms();
        assert_eq!(heard(), [], "its time was over later");
        all.start(&[CLOSES]);

        // The CPU looks at its clock before it does anything new.
        let late = (Came::TimeOver, Code::Runs);
        waits(&mut all);
        all.time_passes(time);
        all.start(&[ENDS]);
        all.alarms();
        assert_eq!(heard(), [late], "the time was over first");
        all.start(&[WAITS, 10]);
        assert_eq!(heard(), [ended], "the end is there all the same");
        all.start(&[CLOSES]);

        waits(&mut all);
        all.time_passes(time);
        all.alarms();
        assert_eq!(heard(), [late], "it was late");
        all.start(&[ENDS]);
        all.start(&[WAITS, 10]);
        assert_eq!(heard(), [ended], "a late look");
        all.start(&[CLOSES]);

        // Both are due at the same moment, and whoever ends the thread has its turn first. The wait is over then, and hasn't come back.
        all.start(&[BEGINS]);
        all.start(&[ENDS_LATER, 10]);
        all.start(&[WAITS, 10]);
        all.time_passes(time);
        all.alarms();
        let late = (Came::TimeOver, Code::Its(CODE));
        assert_eq!(heard(), [late], "the time has won already");
        all.start(&[WAITS, 10]);
        assert_eq!(heard(), [ended], "the end after it is there");
        all.start(&[CLOSES]);
        all.stop()
    })
}

/// A thread that has gone with its program, and the program's code.
struct GoneWithIt {
    nt: Nt<S>,
    ending: Locked<Ending, ObjectL, S>,
}
/// Whoever asks for its code. The code of the program comes before that, or never.
const ASKS_EARLY: u8 = 0;
const ASKS_LATE: u8 = 1;
static TOLD: Mutex<Vec<Result<NtStatus, ()>>> = Mutex::new(Vec::new());
impl Shared for GoneWithIt {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(GoneWithIt {
            nt: Nt::new(kinds, at)?,
            ending: Locked::new(Ending::NOT_YET),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        if what == [ASKS_LATE] {
            let first = self.ending.with(&mut cx.at, |its, _| its.begins(CODE));
            assert_eq!(first, (true, CODE));
        }
        let among = plenty(&mut cx.at)?;
        let (program, _) = self
            .nt
            .new_program(&mut cx.at, &among, PriorityClass::Normal)?;
        let (its, _) = (self.nt).new_thread(&mut cx.at, Starts::AtOnce, &program, &among)?;
        its.has_ended(&mut cx.at, OwnsNothing::UNSEEN);
        let code = code_of(cx, &somebody(), &its, &self.ending);
        TOLD.lock().unwrap().push(code.map_err(|why| {
            assert!(matches!(why, Early::Dying), "it's refused");
        }));
        Ok(())
    }
}
/// The core tells only a few threads at once that the program ends. One that asks before it has heard goes no further, and leaves once it hears.
#[test]
fn who_asks_too_early_never_hears() {
    alone("waits::tests::who_asks_too_early_never_hears", || {
        let mut all = Processes::of::<GoneWithIt>(1);
        let told = || core::mem::take(&mut *TOLD.lock().unwrap());
        all.start(&[ASKS_EARLY]);
        assert_eq!(told(), [], "it goes on with a code that nobody has said");
        all.kill();
        assert_eq!(told(), [Err(())], "it waits for ever");
        all.start(&[ASKS_LATE]);
        assert_eq!(told(), [Ok(CODE)], "the program's code is there");
        all.stop()
    })
}

/// 0 only looks, and "INFINITE" has no end.
#[test]
fn a_program_counts_in_milliseconds() {
    assert!(matches!(Limit::of(0), Limit::Now), "none of them");
    assert!(matches!(Limit::of(u32::MAX), Limit::Never), "no end");
    for n in [1, 500, u32::MAX - 1] {
        let time = Duration::from_millis(n.into());
        let is_it = matches!(Limit::of(n), Limit::After(its) if its == time);
        assert!(is_it, "{n} of them");
    }
}

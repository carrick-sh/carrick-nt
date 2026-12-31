//! The list with the core's own memory and pipes. `model` has what two threads can do at once.
extern crate std;
use super::{
    ours::{
        AThread, Called, Handled, PipeName, Sided, Wanted, comes_to, new_server, waits_at_the_door,
    },
    *,
};
use crate::{
    fake::{Processes, S, Shared},
    mutexes::Session,
    nt::Nt,
    pipes::{AllPipes, Size},
    stops::{Over, Starts, Stops},
    threads::ThreadNr,
};
use carrick_kernel::{Cx, Kinds as OfKernel};
use carrick_ladder::{alone::alone, fake_cpu::FakeCpu};
use carrick_mem::{Ref, TakeError};
use carrick_nt_abi::PipeRights;
use carrick_sync::{At, Law, Level, Locked, ObjectL, Top};
use carrick_wire::{StartError, Ticks, Writer};
use std::{string::String, sync::Mutex, vec::Vec};

struct Piped(Nt<S>);
/// The programs that have them.
const SERVER: u32 = 4;
const COMER: u32 = 8;
fn program(id: u32) -> ThreadNr {
    ThreadNr::of(id).expect("a program's number")
}
const PATIENCE: Duration = Duration::from_millis(50);
const IN_TICKS: Ticks = Ticks(FakeCpu::HZ / 20);
const ASKS: Asks = Asks {
    most: Most::Any,
    patience: Patience::For(PATIENCE),
    direction: Direction::Both,
    is_first: false,
};
fn called(cx: &mut Cx<'_, S>, text: &str) -> Called<S> {
    let mut bytes = [0; 64];
    let mut to = Writer::new(&mut bytes);
    for unit in text.encode_utf16() {
        to.put(&unit).expect("it's short")
    }
    let len = to.len();
    Called::new(&mut cx.at, &bytes[..len]).expect("there is memory")
}
fn name(cx: &mut Cx<'_, S>, text: &str) -> PipeName<S> {
    let called = called(cx, text);
    PipeName::of(&mut cx.at, &called).expect("there is memory")
}
fn makes_one(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    text: &str,
) -> (Ref<Server<S>>, bool) {
    let size = Size::of(65_536).expect("it isn't too large");
    let wanted = Wanted {
        name: name(cx, text),
        called: called(cx, text),
        asks: ASKS,
        sizes: [size; 2],
        handled: Handled {
            rights: PipeRights::TO_READ.with(PipeRights::TO_WRITE),
            goes_on: false,
        },
        server: program(SERVER),
    };
    let made = new_server(cx, all, session, wanted);
    made.unwrap_or_else(|_| panic!("there is memory"))
}
fn comes_by(cx: &mut Cx<'_, S>, session: &Session<S>, text: &str) -> Result<Ref<Side<S>>, NotCome> {
    let name = name(cx, text);
    let mine = Stops::new(Starts::AtOnce);
    let mut list = AThread::new(cx, &mine, session);
    let came = comes_to(&mut list, program(COMER), &name, Wants::Both, |_| {
        Ok::<_, NotCome>(())
    });
    came.map(|(side, ())| side)
}
/// What nobody has any more goes when its CPU gets to that: at the latest before a program goes on. So here is such a place.
fn all_goes(cx: &mut Cx<'_, S>) {
    assert!(cx.breathe().is_ok(), "nobody kills it")
}
fn has_come(cx: &mut Cx<'_, S>, server: &Ref<Server<S>>) -> bool {
    !Sided::Server(server.clone()).listens(&mut cx.at)
}
fn is_over(cx: &mut Cx<'_, S>, side: &Ref<Side<S>>) -> bool {
    let handled = Handled {
        rights: PipeRights::TO_ASK,
        goes_on: false,
    };
    Sided::Comer(side.clone(), handled).others_gone(&mut cx.at)
}
impl Shared for Piped {
    fn new(kinds: &OfKernel<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Piped(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let all = &self.0.pipes;
        let session = Session::new(&self.0, &mut cx.at)?;

        let (server, was_there) = makes_one(cx, all, &session, "A pipe \u{e4}");
        assert!(!was_there, "nobody else has the name");
        assert!(!has_come(cx, &server), "somebody comes before anybody has");
        let came = comes_by(cx, &session, "a PIPE \u{c4}");
        let side = came.unwrap_or_else(|why| panic!("in other letters: {why:?}"));
        all_goes(cx);
        assert!(has_come(cx, &server), "the server hears nothing");
        let second = comes_by(cx, &session, "A pipe \u{e4}");
        assert_eq!(second.err(), Some(NotCome::NoneFree));
        let another = comes_by(cx, &session, "A pipe");
        assert_eq!(another.err(), Some(NotCome::Nobody), "that is another name");
        assert!(!is_over(cx, &side), "both are there");
        for (rights, reads, writes) in [
            (PipeRights::TO_READ, true, false),
            (PipeRights::TO_WRITE, false, true),
            (PipeRights::TO_ASK, false, false),
        ] {
            let handled = Handled {
                rights,
                goes_on: false,
            };
            let handle = Sided::Comer(side.clone(), handled);
            assert_eq!(handle.reads().is_some(), reads, "who may read");
            assert_eq!(handle.writes().is_some(), writes, "who may write")
        }
        drop(server);
        all_goes(cx);
        assert!(
            is_over(cx, &side),
            "the server has gone, and nobody says so"
        );
        assert_eq!(side.inside.how_is(&mut cx.at), (Is::Over, 0));
        assert_eq!(side.inside.comer(&mut cx.at), Some(program(COMER)));
        let late = comes_by(cx, &session, "A pipe \u{e4}");
        assert_eq!(late.err(), Some(NotCome::Nobody), "the name has gone too");
        drop(side);

        // Many of one name. They are taken in the order in which they were made, also if some have gone before.
        let mut many: Vec<_> = (0..MANY)
            .map(|nth| {
                let (server, was_there) = makes_one(cx, all, &session, "many");
                assert_eq!(was_there, nth > 0, "number {nth}");
                Some(server)
            })
            .collect();
        for gone in many.iter_mut().step_by(3) {
            *gone = None
        }
        all_goes(cx);
        for server in many.iter().flatten() {
            assert!(!has_come(cx, server), "not in line");
            let came = comes_by(cx, &session, "many");
            assert!(came.is_ok(), "one is free");
            all_goes(cx);
            assert!(has_come(cx, server), "not in line")
        }
        assert_eq!(
            comes_by(cx, &session, "many").err(),
            Some(NotCome::NoneFree)
        );
        drop(many);
        all_goes(cx);
        assert_eq!(comes_by(cx, &session, "many").err(), Some(NotCome::Nobody));

        // `Budget` looks at its end whether all records have come back.
        Ok(())
    }
}
const MANY: usize = 100;
#[test]
fn a_pipe_has_a_name() {
    alone("pipe_names::tests::a_pipe_has_a_name", || {
        let mut all = Processes::of::<Piped>(1);
        all.start(&[]);
        all.stop()
    })
}

/// Programs that do one thing each. The next one starts once all others sleep or have gone, so the test decides every order.
struct Meet {
    nt: Nt<S>,
    place: Locked<Handles, ObjectL, S>,
}
/// The handles of both sides, which any of them may use.
#[derive(Default)]
struct Handles {
    session: Option<Ref<Session<S>>>,
    server: Option<Ref<Server<S>>>,
    side: Option<Ref<Side<S>>>,
}
impl Law for Handles {
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
const NAME: &str = "a name";
const MAKES_IT: u8 = 0;
const WAITS_AT_THE_DOOR: u8 = 1;
const COMES: u8 = 2;
const LEAVES: u8 = 3;
const THE_SERVER_GOES: u8 = 4;
const WAITS_FOR_THE_NAME: u8 = 5;
/// As long as the name's first pipe has said.
const WAITS_ITS_TIME: u8 = 6;
const ALL_GOES: u8 = 7;
/// Programs of this file's tests run one test at a time, each in a process of its own.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn said() -> Vec<String> {
    core::mem::take(&mut *SAID.lock().expect("nobody failed"))
}
impl Meet {
    fn handles<R>(&self, cx: &mut Cx<'_, S>, run: impl FnOnce(&mut Handles) -> R) -> R {
        self.place.with(&mut cx.at, |its, _| run(its))
    }
    fn waits_for(
        &self,
        cx: &mut Cx<'_, S>,
        patience: Option<Patience>,
    ) -> Result<(), NotFree<Over>> {
        let session = self.handles(cx, |its| its.session.clone());
        let session = session.expect("somebody has made it");
        let name = name(cx, NAME);
        let mine = Stops::new(Starts::AtOnce);
        let thread = cx.thread();
        mine.runs(&mut cx.at, thread);
        let mut list = AThread::new(cx, &mine, &session);
        let slept = match begins_to_wait(&mut list, &name, patience) {
            Ok(None) => Ok(()),
            Ok(Some(its)) => waits(&mut list, its),
            Err(why) => Err(why),
        };
        mine.has_ended(&mut cx.at);
        slept
    }
}
impl Shared for Meet {
    fn new(kinds: &OfKernel<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Meet {
            nt: Nt::new(kinds, at)?,
            place: Locked::new(Handles::default()),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [what] = what else {
            return Err(StartError::BadProgram);
        };
        let says: String = match *what {
            MAKES_IT => {
                let session = match self.handles(cx, |its| its.session.clone()) {
                    Some(session) => session,
                    None => Session::new(&self.nt, &mut cx.at)?,
                };
                let (server, _) = makes_one(cx, &self.nt.pipes, &session, NAME);
                let before = self.handles(cx, |its| {
                    its.session = Some(session);
                    its.server.replace(server)
                });
                // The one before is still somebody's.
                self.handles(cx, |_| ());
                drop(before);
                "made".into()
            }
            WAITS_AT_THE_DOOR => {
                let server = self.handles(cx, |its| its.server.clone());
                let server = server.expect("somebody has made it");
                let mine = Stops::new(Starts::AtOnce);
                let thread = cx.thread();
                mine.runs(&mut cx.at, thread);
                let met = waits_at_the_door(cx, &mine, server);
                mine.has_ended(&mut cx.at);
                std::format!("{met:?}")
            }
            COMES => {
                let session = self.handles(cx, |its| its.session.clone());
                let came = comes_by(cx, &session.expect("somebody has made it"), NAME);
                match came {
                    Ok(side) => {
                        self.handles(cx, |its| its.side = Some(side));
                        "came".into()
                    }
                    Err(why) => std::format!("{why:?}"),
                }
            }
            LEAVES => {
                drop(self.handles(cx, |its| its.side.take()));
                "left".into()
            }
            THE_SERVER_GOES => {
                drop(self.handles(cx, |its| its.server.take()));
                "gone".into()
            }
            WAITS_FOR_THE_NAME => {
                let slept = self.waits_for(cx, Some(Patience::ForEver));
                std::format!("{slept:?}")
            }
            WAITS_ITS_TIME => {
                let slept = self.waits_for(cx, None);
                std::format!("{slept:?}")
            }
            ALL_GOES => {
                drop(self.handles(cx, core::mem::take));
                "all gone".into()
            }
            _ => unreachable!("no such byte"),
        };
        all_goes(cx);
        SAID.lock().expect("nobody failed").push(says);
        Ok(())
    }
}
#[test]
fn a_servers_last_handle_goes_beside_its_wait() {
    alone(
        "pipe_names::tests::a_servers_last_handle_goes_beside_its_wait",
        || {
            let mut all = Processes::of::<Meet>(1);
            all.start(&[MAKES_IT]);
            all.start(&[WAITS_AT_THE_DOOR]);
            assert_eq!(said(), ["made"], "nobody has come");
            all.start(&[THE_SERVER_GOES]);
            assert_eq!(said(), ["gone", "Err(Over)"], "nobody tells the call");
            all.start(&[COMES]);
            assert_eq!(said(), ["Nobody"]);
            all.start(&[ALL_GOES]);
            all.stop()
        },
    )
}
#[test]
fn a_server_meets_whoever_comes() {
    alone("pipe_names::tests::a_server_meets_whoever_comes", || {
        let mut all = Processes::of::<Meet>(1);
        all.start(&[MAKES_IT]);
        all.start(&[WAITS_AT_THE_DOOR]);
        assert_eq!(said(), ["made"], "nobody has come");
        all.start(&[COMES]);
        assert_eq!(said(), ["came", "Ok(())"]);
        all.start(&[WAITS_AT_THE_DOOR]);
        assert_eq!(said(), ["Err(IsThere)"]);
        all.start(&[LEAVES]);
        all.start(&[WAITS_AT_THE_DOOR]);
        assert_eq!(said(), ["left", "Err(HasGone)"]);
        all.start(&[ALL_GOES]);
        all.stop()
    })
}
#[test]
fn somebody_waits_for_a_name() {
    alone("pipe_names::tests::somebody_waits_for_a_name", || {
        let mut all = Processes::of::<Meet>(1);
        all.stop_the_clock();
        all.start(&[MAKES_IT]);
        all.start(&[WAITS_FOR_THE_NAME]);
        assert_eq!(said(), ["made", "Ok(())"], "one is free");
        all.start(&[COMES]);
        all.start(&[WAITS_FOR_THE_NAME]);
        all.start(&[WAITS_FOR_THE_NAME]);
        all.start(&[WAITS_ITS_TIME]);
        assert_eq!(said(), ["came"], "all of them are taken");
        all.time_passes(IN_TICKS);
        all.alarms();
        assert_eq!(said(), ["Err(Ends(Time))"], "the first pipe says how long");
        all.start(&[THE_SERVER_GOES]);
        assert_eq!(said(), ["gone", "Err(Nobody)", "Err(Nobody)"]);
        all.start(&[ALL_GOES]);
        all.stop()
    })
}

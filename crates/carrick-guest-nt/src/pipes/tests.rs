//! What a pipe takes from the machine, against what it says to its container.
extern crate std;
use super::*;
use crate::{
    door::range,
    fake::{Processes, S, Shared, nobody_stops, one_of_plenty},
    going_on::ours::{Going, a_read},
    nt::Nt,
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use std::{
    sync::{Mutex, OnceLock},
    vec::Vec,
};

static FIRST: OnceLock<usize> = OnceLock::new();
struct Piped(Nt<S>);
/// Pages that the container has, and pages that the machine has left.
fn now(cx: &mut Cx<'_, S>) -> [usize; 2] {
    let held = cx.process().container().tally().held();
    let free = <S as Sys>::memory().frames.free(&mut cx.at.lend());
    [held.0, free.0]
}
impl Shared for Piped {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Piped(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [pages, many] = what else {
            return Err(StartError::BadProgram);
        };
        let bytes = usize::from(*pages) * PAGE + 1;
        let size = Size::of(bytes as u64).expect("it isn't too large");
        let before = now(cx);
        // Each process is the only one, and has as much as the first one at this point. The pipes of those before it have gone.
        let first = *FIRST.get_or_init(|| before[0]);
        assert_eq!(before[0], first, "a pipe that has gone still counts");
        let mut all = Vec::new();
        for _ in 0..*many {
            let taken = one_of_plenty(&mut cx.at)?;
            let its = new(cx, &self.0.pipes, size, taken, None);
            all.push(its.unwrap_or_else(|_| panic!("there is memory")))
        }
        let with = now(cx);
        let (says, takes) = (with[0] - before[0], before[1] - with[1]);
        assert!(says >= takes, "it takes more than it says");
        assert!(says >= usize::from(*many), "each has one at least");
        Ok(())
    }
}
/// Somebody reads and writes at the two ends of a side, and there is room for one place to wait at, and no more.
struct Cancelled(Nt<S>);
impl Shared for Cancelled {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Cancelled(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
        let all = &self.0.pipes;
        let mut pipe = || {
            let taken = one_of_plenty(&mut cx.at)?;
            let size = Size::of(1).expect("it isn't too large");
            let its = new(cx, all, size, taken, None);
            Ok::<_, TakeError>(its.unwrap_or_else(|_| panic!("there is memory")))
        };
        let ((reads, _to_it), (_from_it, writes)) = (pipe()?, pipe()?);
        let program = ThreadNr::FIRST;
        let handle = NtHandle::FIRST_INPUT;
        let by = || By { program, handle };
        let who = cx.thread().clone();
        let (read, written) = (&reads.between.read, &writes.between.written);
        read.with(&mut cx.at, |its, _| its.0.begins(who.clone(), by()));
        let begins = written.with(&mut cx.at, |its, _| its.0.begins(who, by(), 100));
        assert!(begins, "somebody reads");
        let is_marked = |cx: &mut Cx<'_, S>| {
            let read = read.with(&mut cx.at, |its, _| its.0.is_cancelled());
            let written = written.with(&mut cx.at, |its, _| its.0.calls.is_cancelled());
            [read, written]
        };
        let ends = Ends {
            reads: Some(reads.clone()),
            writes: Some(writes.clone()),
        };
        let mut frames = Vec::new();
        while let Ok(frame) = <S as Sys>::memory().frames.take(&mut cx.at) {
            frames.push(frame)
        }
        let mut places = Vec::new();
        while let Ok(place) = all.ending(cx) {
            places.push(place)
        }
        for free in [0, 1] {
            assert!(marks(cx, all, program, &ends).is_err(), "there is room");
            assert_eq!(
                is_marked(cx),
                [false; 2],
                "a read is marked, and nobody tells its thread ({free} free)"
            );
            drop(places.pop());
            assert!(cx.breathe().is_ok(), "nobody kills it");
        }
        let asked = marks(cx, all, program, &ends);
        let asked = asked.unwrap_or_else(|_| panic!("two places are free"));
        assert!(asked.iter().all(Option::is_some), "somebody isn't told");
        assert_eq!(is_marked(cx), [true; 2]);
        Ok(())
    }
}
/// Without memory for both places a cancel does nothing at all.
#[test]
fn a_cancel_without_memory_marks_nothing() {
    let name = "pipes::tests::a_cancel_without_memory_marks_nothing";
    alone(name, || {
        let mut all = Processes::of::<Cancelled>(1);
        all.start(&[]);
        all.stop()
    })
}
/// A thread reads at one end of a side, one writes at the other, and one cancels both.
struct Three {
    nt: Nt<S>,
    pipes: Locked<TwoPipes, ObjectL, S>,
}
struct TwoPipes(Option<[BothEnds<S>; 2]>);
impl Law for TwoPipes {
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
const MAKES: u8 = 0;
/// It stands still in its call, as if it were suspended, until somebody lets it go on.
const READS: u8 = 1;
/// It sleeps where only an alert finds it, as a write does that waits for room.
const WRITES: u8 = 2;
const CANCELS: u8 = 3;
const LETS_GO: u8 = 4;
/// Whose call is over, in this order.
static OVER: Mutex<Vec<u8>> = Mutex::new(Vec::new());
fn over() -> Vec<u8> {
    core::mem::take(&mut *OVER.lock().unwrap())
}
impl Shared for Three {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Three {
            nt: Nt::new(kinds, at)?,
            pipes: Locked::new(TwoPipes(None)),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let (all, mine) = (&self.nt.pipes, nobody_stops());
        if what == [MAKES] {
            let mut pipe = || {
                let taken = one_of_plenty(&mut cx.at)?;
                let size = Size::of(1).expect("it isn't too large");
                let its = new(cx, all, size, taken, None);
                Ok::<_, TakeError>(its.unwrap_or_else(|_| panic!("there is memory")))
            };
            let both = [pipe()?, pipe()?];
            self.pipes.with(&mut cx.at, |its, _| its.0 = Some(both));
            return Ok(());
        }
        let both = self.pipes.with(&mut cx.at, |its, _| its.0.clone());
        let [(reads, _to_it), (_from_it, writes)] = both.expect("they are there");
        let program = ThreadNr::FIRST;
        let by = By {
            program,
            handle: NtHandle::FIRST_INPUT,
        };
        let who = cx.thread().clone();
        match *what {
            [READS] => {
                let its = &reads.between;
                assert!(takes(cx, &mine, &its.reading).is_ok());
                its.read.with(&mut cx.at, |its, _| its.0.begins(who, by));
                // The turn is its own, so it gets no second one before somebody gives it back.
                assert!(takes(cx, &mine, &its.reading).is_ok());
                let heard = its.read.with(&mut cx.at, |its, _| its.0.ends());
                gives_on(cx, &its.reading, heard, How::Cancelled)
            }
            [WRITES] => {
                let its = &writes.between;
                assert!(takes(cx, &mine, &its.writing).is_ok());
                let begins = |its: &mut Written<S>| its.0.begins(who, by, 100);
                assert!(its.written.with(&mut cx.at, |its, _| begins(its)));
                let told = mine.waits(cx, Until::default(), |cx, until| {
                    let next =
                        (its.written).with(&mut cx.at, |its, _| its.0.goes_on(In::NoRoom, 0));
                    match next {
                        Next::Over(how, heard) => Ok((how, heard)),
                        Next::Waits | Next::Counts | Next::Puts | Next::PutsAtOnce => {
                            its.writing.wait(&mut cx.at, &cx.me, (), until)?;
                            panic!("nobody else gives its turn back")
                        }
                    }
                });
                let (how, heard) = told.unwrap_or_else(|_| panic!("nobody kills it"));
                gives_on(cx, &its.writing, heard, how)
            }
            [CANCELS] => {
                let ends = Ends {
                    reads: Some(reads),
                    writes: Some(writes),
                };
                assert!(cancels_at(cx, &mine, all, program, ends).is_ok())
            }
            [LETS_GO] => {
                (reads.between.reading).with(&mut cx.at, |its, _| *its = Turn::Free);
                drop(self.pipes.with(&mut cx.at, |its, _| its.0.take()))
            }
            _ => panic!("nobody knows what to do"),
        }
        OVER.lock().unwrap().extend(what);
        Ok(())
    }
}
/// The thread that reads stands still. The one that writes hears of the cancel all the same, and not only once the read has ended. Each start comes back when all sleep, so nothing
/// depends on who is faster.
#[test]
fn a_cancel_tells_both_before_it_waits() {
    let name = "pipes::tests::a_cancel_tells_both_before_it_waits";
    alone(name, || {
        let mut all = Processes::of::<Three>(2);
        for what in [MAKES, READS, WRITES] {
            all.start(&[what])
        }
        assert!(over().is_empty(), "somebody doesn't wait");
        all.start(&[CANCELS]);
        assert_eq!(
            over(),
            [WRITES],
            "the thread that writes hears nothing while the other stands still"
        );
        all.start(&[LETS_GO]);
        let mut rest = over();
        rest.sort_unstable();
        assert_eq!(rest, [READS, CANCELS, LETS_GO]);
        all.stop()
    })
}
/// A thread writes, and what it has written is read by an operation whose program ends before anybody hears how much that was.
struct Lost {
    nt: Nt<S>,
    now: Locked<OnePipe, ObjectL, S>,
}
struct OnePipe(Option<(BothEnds<S>, Ref<Going<S>>)>);
impl Law for OnePipe {
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
const GOES: u8 = 5;
impl Shared for Lost {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Lost {
            nt: Nt::new(kinds, at)?,
            now: Locked::new(OnePipe(None)),
        })
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let all = &self.nt.pipes;
        match *what {
            [MAKES] => {
                let taken = [(); 3].map(|()| one_of_plenty(&mut cx.at));
                let [pipe, hears, read] = taken;
                let size = Size::of(1).expect("it isn't too large");
                let ends = new(cx, all, size, pipe?, None);
                let ends = ends.unwrap_or_else(|_| panic!("there is memory"));
                let between = ends.0.between.clone();
                let nowhere = range(0, 0).expect("nothing lies anywhere");
                let read = a_read(cx, &all.going, between, [hears?, read?], nowhere)?;
                self.now
                    .with(&mut cx.at, |its, _| its.0 = Some((ends, read)))
            }
            [WRITES] => {
                let its = self.now.with(&mut cx.at, |its, _| its.0.clone());
                let ((_reads, writes), read) = its.expect("they are there");
                drop(read);
                let program = ThreadNr::FIRST;
                let handle = NtHandle::FIRST_INPUT;
                let (who, by) = (cx.thread().clone(), By { program, handle });
                let written = &writes.between.written;
                assert!(written.with(&mut cx.at, |its, _| its.0.begins(who, by, 100)));
                // All of it was in the pipe, and none of it is there any more.
                let (page, nothing) = (range(0x1000, 100), range(0x1064, 0));
                let mut rest = Rest {
                    all: page.expect("a range"),
                    left: nothing.expect("an empty one"),
                    how_far: In::All,
                };
                let mine = nobody_stops();
                let how = loop {
                    let step = mine.waits(cx, Until::default(), |cx, until| {
                        writes_on(cx, &writes, &mut rest, until)
                    });
                    match step.unwrap_or_else(|_| panic!("nobody kills it")) {
                        Step::GoesOn => {}
                        Step::Over(how, _) => break how,
                        Step::Pauses | Step::Failed(_) => panic!("there is nothing to write"),
                    }
                };
                assert_eq!(how, How::Done)
            }
            [GOES] => {
                let ends = self.now.with(&mut cx.at, |its, _| its.0.take());
                let (ends, read) = ends.expect("they are there");
                drop(read);
                // The other end stays, so nobody hears that the pipe is broken.
                assert!(cx.breathe().is_ok(), "nobody kills it");
                KEPT.lock().unwrap().push(ends)
            }
            [LETS_GO] => drop(core::mem::take(&mut *KEPT.lock().unwrap())),
            _ => panic!("nobody knows what to do"),
        }
        OVER.lock().unwrap().extend(what);
        Ok(())
    }
}
/// Both ends of the pipe, for as long as the test looks.
static KEPT: Mutex<Vec<BothEnds<S>>> = Mutex::new(Vec::new());
/// Whoever waits hears of it, though the count is lost. Each start comes back when all sleep.
#[test]
fn a_write_outlasts_a_reader_that_dies() {
    let name = "pipes::tests::a_write_outlasts_a_reader_that_dies";
    alone(name, || {
        let mut all = Processes::of::<Lost>(2);
        for what in [MAKES, WRITES] {
            all.start(&[what])
        }
        assert_eq!(over(), [MAKES], "the write doesn't wait");
        all.start(&[GOES]);
        let mut now = over();
        now.sort_unstable();
        assert_eq!(now, [WRITES, GOES], "a write waits for bytes that are read");
        all.start(&[LETS_GO]);
        all.stop()
    })
}
/// The largest one, one whose list just fits into half as many pages, small ones, and at last none. Nothing is written to any.
#[test]
fn a_pipe_counts_for_its_container() {
    let name = "pipes::tests::a_pipe_counts_for_its_container";
    alone(name, || {
        let mut all = Processes::of::<Piped>(1);
        for what in [[255, 20], [254, 20], [0, 200], [16, 100], [0, 0]] {
            all.start(&what)
        }
        all.stop()
    })
}

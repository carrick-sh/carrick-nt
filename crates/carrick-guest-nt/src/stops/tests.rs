//! Stops and questions that meet something else. Each process does one thing after the other, and the next one starts once all others sleep or
//! have gone, so a test decides every order.
extern crate std;
use super::*;
use crate::fake::{MIDDLE, Processes, S, Shared};
use carrick_kernel::CpuSet;
use carrick_ladder::alone::alone;
use carrick_mem::Pool;
use carrick_sync::Top;
use carrick_wire::{CpuId, StartError};
use std::{sync::Mutex, vec::Vec};

/// What a thread does, and then with what: another thread, an event, or its own mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Does {
    /// It waits for an event as a program does, so it can be stopped there.
    Waits,
    /// It's in the kernel until an event comes, and hears nothing meanwhile.
    IsDeaf,
    Looks,
    Sets,
    StopsIt,
    LetsGo,
    /// It wants to know the other one's mark.
    Asks,
    /// The other one has this mark from now on: its own.
    Marks,
    /// It has this mark, and says so once it's asked for it here.
    HasMark,
    TellsMark,
    /// It's suspended from its first moment on.
    ComesStopped,
    /// It stays on this CPU from now on.
    StaysOn,
    /// It asks while the other one answers somebody else.
    AsksInTheMiddle,
}
use Does::*;
const ALL: [Does; 13] = [
    Waits,
    IsDeaf,
    Looks,
    Sets,
    StopsIt,
    LetsGo,
    Asks,
    Marks,
    HasMark,
    TellsMark,
    ComesStopped,
    StaysOn,
    AsksInTheMiddle,
];
/// What a thread has heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Heard {
    Came(u8),
    NotThere,
    /// So many stops there were before.
    Before(u32),
    Refused(u32),
    Mark(u64),
}
use Heard::{Before, Came, Mark, NotThere, Refused};

/// Something that comes once, and one takes it.
struct Comes(bool);
impl State for Comes {
    type Shared = ();
    type Want = ();
    type Got = ();
    const NAME: &'static str = "something that comes";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.0
    }
    fn take(&mut self, _: &(), _: &()) {
        self.0 = false
    }
}
const THREADS: usize = 5;
struct Threads {
    its: [Stops<S>; THREADS],
    events: [Gate<Comes, ObjectL, S>; THREADS],
    questions: Pool<Question<S>>,
}
static HEARD: Mutex<Vec<(u8, Heard)>> = Mutex::new(Vec::new());
impl Shared for Threads {
    fn new(_: &mut At<'_, Top>) -> Result<Self, NoMemory> {
        Ok(Threads {
            its: core::array::from_fn(|_| Stops::new(Starts::AtOnce)),
            events: core::array::from_fn(|_| Gate::new(Comes(false))),
            questions: Pool::new::<S>(),
        })
    }
    /// First who it is, and then pairs of what it does and with what.
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        let [who, does @ ..] = what else {
            return Err(StartError::BadProgram);
        };
        let mine = &self.its[usize::from(*who)];
        let thread = cx.thread();
        mine.runs(&mut cx.at, thread);
        for pair in does.as_chunks::<2>().0 {
            let [does, with] = *pair;
            let heard = self.one(cx, mine, ALL[usize::from(does)], with);
            if let Some(heard) = heard {
                HEARD.lock().expect("nobody failed").push((*who, heard))
            }
        }
        mine.has_ended(&mut cx.at);
        Ok(())
    }
}
impl Threads {
    fn one(
        &'static self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        does: Does,
        with: u8,
    ) -> Option<Heard> {
        let nth = usize::from(with);
        let refused = |why: NtStatus| Refused(why.as_u32());
        match does {
            Waits => {
                let came = mine.waits(cx, Until::default(), |cx, until| {
                    self.events[nth].wait(&mut cx.at, &cx.me, (), until)
                });
                assert!(came.is_ok(), "nobody has killed it");
                Some(Came(with))
            }
            IsDeaf => {
                let came = self.events[nth].wait(&mut cx.at, &cx.me, (), Until::default());
                assert!(came.is_ok(), "nobody has killed it");
                None
            }
            Looks => {
                let there = self.events[nth].try_now(&mut cx.at, &());
                Some(there.map_or(NotThere, |()| Came(with)))
            }
            Sets => {
                self.events[nth].with(&mut cx.at, |its, _| its.0 = true);
                None
            }
            StopsIt => Some(match self.its[nth].stop(&mut cx.at) {
                Ok(Count(before)) => Before(before),
                Err(why) => refused(why),
            }),
            LetsGo => {
                let Count(before) = self.its[nth].let_go(&mut cx.at);
                Some(Before(before))
            }
            Asks | Marks | AsksInTheMiddle => {
                let wish = if does == Marks {
                    Wish::Take
                } else {
                    Wish::Tell
                };
                let new = || Question::new(wish, Parts::ALL);
                let question = Ref::made(&mut cx.at, &self.questions, new, |_| ());
                let question = question.expect("there is memory");
                if does == Marks {
                    let regs = cx.regs().clone();
                    question.with(&mut cx.at, |its| its.regs = Some(regs))
                }
                let its = &self.its[nth];
                let heard = if does == AsksInTheMiddle {
                    MIDDLE.has_one();
                    its.is_asked(cx, mine, &question).and_then(|()| {
                        MIDDLE.lets_go();
                        its.hears(cx, mine, &question)
                    })
                } else {
                    its.asks(cx, mine, &question)
                };
                match heard {
                    Ok(()) if does == Marks => None,
                    Ok(()) => {
                        let its = question.with(&mut cx.at, |its| its.regs.take());
                        Some(Mark(its.expect("it has answered").turns))
                    }
                    Err(Early::Refused(why)) => Some(refused(why)),
                    Err(_) => panic!("nobody has killed it"),
                }
            }
            HasMark => {
                cx.regs().turns = with.into();
                None
            }
            TellsMark => Some(Mark(cx.regs().turns)),
            StaysOn => {
                let thread = cx.thread();
                let done = thread.restrict(&mut cx.at, CpuSet::only(CpuId(with.into())));
                assert!(done, "there is no such CPU");
                None
            }
            ComesStopped => {
                let its = Stops::new(Starts::Later);
                let thread = cx.thread();
                its.runs(&mut cx.at, thread);
                let told = cx.me.word().take_alert(LOOK);
                its.has_ended(&mut cx.at);
                Some(if told { Came(with) } else { NotThere })
            }
        }
    }
}
/// Another thread does these, and this is what anybody has heard by the time all sleep again.
fn then(all: &mut Processes, who: u8, does: &[(Does, u8)]) -> Vec<(u8, Heard)> {
    let mut what = std::vec![who];
    for (does, with) in does {
        what.extend([*does as u8, *with])
    }
    all.start(&what);
    let mut heard = std::mem::take(&mut *HEARD.lock().expect("nobody failed"));
    heard.sort_by_key(|(who, _)| *who);
    heard
}
/// The thread that all this happens to, and the others.
const T: u8 = 0;
const A: u8 = 1;
const B: u8 = 2;
const C: u8 = 3;
/// `C`, as whoever only does something quickly.
fn quickly(all: &mut Processes, does: &[(Does, u8)]) -> Vec<(u8, Heard)> {
    then(all, C, does)
}

#[test]
fn a_stopped_thread_takes_nothing() {
    alone("stops::tests::a_stopped_thread_takes_nothing", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, T, &[(Waits, 0)]), []);
        let twice = quickly(&mut all, &[(StopsIt, T), (StopsIt, T)]);
        assert_eq!(twice, [(C, Before(0)), (C, Before(1))]);
        // What it waits for comes, and it's there for anybody else.
        let other = quickly(&mut all, &[(Sets, 0)]);
        assert_eq!(other, [], "it takes something while it's stopped");
        assert_eq!(quickly(&mut all, &[(Looks, 0)]), [(C, Came(0))]);
        assert_eq!(quickly(&mut all, &[(Sets, 0)]), []);
        let once = quickly(&mut all, &[(LetsGo, T)]);
        assert_eq!(once, [(C, Before(2))], "it goes on, and is stopped once");
        let gone = quickly(&mut all, &[(LetsGo, T)]);
        assert_eq!(gone, [(T, Came(0)), (C, Before(1))]);
        all.stop()
    })
}
/// There is one CPU, so `C` does all of it before the other one can hear anything.
#[test]
fn only_the_count_decides() {
    alone("stops::tests::only_the_count_decides", || {
        let mut all = Processes::of::<Threads>(1);
        let waits_still = |all: &mut Processes| {
            assert_eq!(quickly(all, &[(Sets, 0)]), [], "it isn't stopped");
            assert_eq!(quickly(all, &[(Looks, 0)]), [(C, Came(0))]);
        };
        assert_eq!(then(&mut all, T, &[(Waits, 0), (Waits, 0)]), []);
        quickly(&mut all, &[(StopsIt, T), (LetsGo, T), (StopsIt, T)]);
        waits_still(&mut all);
        // It stands still now, and is let go for less than a moment.
        quickly(&mut all, &[(LetsGo, T), (StopsIt, T)]);
        waits_still(&mut all);
        quickly(&mut all, &[(LetsGo, T)]);
        let came = quickly(&mut all, &[(Sets, 0)]);
        assert_eq!(came, [(T, Came(0))], "one was enough");
        // The alert comes, and nobody means it any more.
        quickly(&mut all, &[(StopsIt, T), (LetsGo, T)]);
        let came = quickly(&mut all, &[(Sets, 0)]);
        assert_eq!(came, [(T, Came(0))], "an old alert stops it");
        all.stop()
    })
}
#[test]
fn a_thread_is_stopped_127_times_at_most() {
    alone(
        "stops::tests::a_thread_is_stopped_127_times_at_most",
        || {
            let mut all = Processes::of::<Threads>(1);
            assert_eq!(then(&mut all, T, &[(Waits, 0)]), []);
            let heard = quickly(&mut all, &[(StopsIt, T); 128]);
            let (last, before) = heard.split_last().expect("it has heard something");
            let each = (0..127).map(|nth| (C, Before(nth)));
            assert!(each.eq(before.iter().copied()));
            let full = NtStatus::STATUS_SUSPEND_COUNT_EXCEEDED.as_u32();
            assert_eq!(*last, (C, Refused(full)), "there is no limit");
            quickly(&mut all, &[(LetsGo, T); 127]);
            assert_eq!(quickly(&mut all, &[(LetsGo, T)]), [(C, Before(0))]);
            assert_eq!(quickly(&mut all, &[(Sets, 0)]), [(T, Came(0))]);
            all.stop()
        },
    )
}
#[test]
fn a_stopped_thread_answers_and_stays() {
    alone("stops::tests::a_stopped_thread_answers_and_stays", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(
            then(&mut all, T, &[(HasMark, 7), (Waits, 0), (TellsMark, 0)]),
            []
        );
        // It answers while it waits, too.
        assert_eq!(then(&mut all, A, &[(Asks, T)]), [(A, Mark(7))]);
        quickly(&mut all, &[(StopsIt, T)]);
        for _ in 0..3 {
            let mark = then(&mut all, A, &[(Asks, T)]);
            assert_eq!(mark, [(A, Mark(7))], "a stopped thread doesn't answer");
        }
        assert_eq!(then(&mut all, A, &[(HasMark, 9), (Marks, T)]), []);
        assert_eq!(quickly(&mut all, &[(Sets, 0)]), [], "it isn't stopped");
        let mark = then(&mut all, A, &[(Asks, T)]);
        assert_eq!(mark, [(A, Mark(9))], "it isn't stopped any more");
        let gone = quickly(&mut all, &[(LetsGo, T)]);
        assert_eq!(gone, [(T, Came(0)), (T, Mark(9)), (C, Before(1))]);
        all.stop()
    })
}
/// Whoever asks is stopped before it hears the answer. The next one gets one all the same.
#[test]
fn a_stopped_asker_keeps_nobody_out() {
    alone("stops::tests::a_stopped_asker_keeps_nobody_out", || {
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(
            then(&mut all, T, &[(HasMark, 7), (IsDeaf, 0), (Waits, 1)]),
            []
        );
        assert_eq!(then(&mut all, A, &[(Asks, T)]), []);
        assert_eq!(quickly(&mut all, &[(StopsIt, A)]), [(C, Before(0))]);
        assert_eq!(
            quickly(&mut all, &[(Sets, 0)]),
            [],
            "it's stopped, and has heard"
        );
        let other = then(&mut all, B, &[(Asks, T)]);
        assert_eq!(other, [(B, Mark(7))], "a stopped asker keeps the place");
        let late = quickly(&mut all, &[(LetsGo, A)]);
        assert_eq!(late, [(A, Mark(7)), (C, Before(1))]);
        assert_eq!(quickly(&mut all, &[(Sets, 1)]), [(T, Came(1))]);
        all.stop()
    })
}
/// `A` has asked. While that is answered, `C` asks too. The thread has cleared its alert before, so this one is for `C`.
#[test]
fn a_question_in_the_middle_of_a_look_is_heard() {
    alone(
        "stops::tests::a_question_in_the_middle_of_a_look_is_heard",
        || {
            let mut all = Processes::of::<Threads>(2);
            let deaf = [(StaysOn, 0), (HasMark, 7), (IsDeaf, 0), (Waits, 1)];
            assert_eq!(then(&mut all, T, &deaf), []);
            assert_eq!(then(&mut all, A, &[(Asks, T)]), []);
            MIDDLE.holds_the_next();
            let both = quickly(&mut all, &[(StaysOn, 1), (Sets, 0), (AsksInTheMiddle, T)]);
            assert_eq!(
                both,
                [(A, Mark(7)), (C, Mark(7))],
                "a question is never heard"
            );
            assert_eq!(quickly(&mut all, &[(Sets, 1)]), [(T, Came(1))]);
            all.stop()
        },
    )
}
/// Itself, and two that ask each other at the same time.
#[test]
fn whoever_asks_answers_too() {
    alone("stops::tests::whoever_asks_answers_too", || {
        let mut all = Processes::of::<Threads>(1);
        let itself = then(&mut all, T, &[(HasMark, 5), (Asks, T)]);
        assert_eq!(itself, [(T, Mark(5))], "it waits for itself");
        assert_eq!(
            then(&mut all, A, &[(HasMark, 1), (IsDeaf, 0), (Asks, B)]),
            []
        );
        assert_eq!(then(&mut all, B, &[(HasMark, 2), (Asks, A)]), []);
        let both = quickly(&mut all, &[(Sets, 0)]);
        assert_eq!(both, [(A, Mark(2)), (B, Mark(1))]);
        all.stop()
    })
}
/// One has asked already and one waits for its turn when the thread ends. Later nobody stops it.
#[test]
fn an_end_is_an_answer() {
    alone("stops::tests::an_end_is_an_answer", || {
        let ended = Refused(NtStatus::STATUS_UNSUCCESSFUL.as_u32());
        let terminates = Refused(NtStatus::STATUS_THREAD_IS_TERMINATING.as_u32());
        let mut all = Processes::of::<Threads>(1);
        assert_eq!(then(&mut all, T, &[(IsDeaf, 0)]), []);
        assert_eq!(then(&mut all, A, &[(Asks, T)]), []);
        assert_eq!(then(&mut all, B, &[(Asks, T)]), []);
        let both = quickly(&mut all, &[(Sets, 0)]);
        assert_eq!(both, [(A, ended), (B, ended)], "nobody told who had asked");
        let late = quickly(&mut all, &[(StopsIt, T), (Asks, T)]);
        assert_eq!(late, [(C, terminates), (C, ended)]);
        all.stop()
    })
}
#[test]
fn a_thread_that_comes_stopped_hears_it() {
    alone("stops::tests::a_thread_that_comes_stopped_hears_it", || {
        let mut all = Processes::of::<Threads>(1);
        let told = quickly(&mut all, &[(ComesStopped, 0)]);
        assert_eq!(told, [(C, Came(0))], "it would take its first step");
        all.stop()
    })
}

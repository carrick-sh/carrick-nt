//! How a thread is stopped from outside, and asked what it has in its registers.
//!
//! **Only the thread itself stops, and only it touches its registers.** Whoever suspends it adds one to a count and gives it an alert. It looks
//! at the count on its way back to its program, and when the alert ends one of its waits, and there it stays until the count is 0. A question
//! about its registers comes the same way, and it answers at its next look, also while it stands still.
//!
//! **An asker that is stopped itself keeps nobody else out.** The answer goes to an object of the asker's own, and the place for a question is
//! free again before the asker has heard.
use crate::{
    door::{Early, not_copied},
    nt::NtThread,
    regs::{AskedRegs, Call, NtRegs, Parts},
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, Finding, Thread};
use carrick_mem::{Pooled, Ref, Sys};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_sync::{
    Alert, Alerts, At, Current, Drain, Ended, Gate, Killed, Level, ObjectL, State, Until,
};
use carrick_wire::{must, wrong};
use core::{mem, ops::Deref, ptr};

/// "Look at your count, and whether somebody asks." It's the only alert that a thread of ours ever gets.
const LOOK: Alert = Alert::new(1);

#[cfg(test)]
mod tests;

/// How often a thread is suspended.
///
/// Bare: a count, as a program sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Count(u32);
impl Count {
    const NONE: Count = Count(0);
    /// "MAXIMUM_SUSPEND_COUNT".
    const MOST: Count = Count(127);
    pub(crate) fn of(starts: Starts) -> Count {
        match starts {
            Starts::AtOnce => Count::NONE,
            Starts::Later => Count(1),
        }
    }
}
/// When a new thread takes its first step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Starts {
    AtOnce,
    /// It comes suspended: "CREATE_SUSPENDED".
    Later,
}

/// The place for a question to a thread.
enum Place<S: Sys> {
    Free,
    /// Somebody has it, and is about to ask.
    Kept,
    Asked(Ref<Question<S>>),
}
/// Whom the alert goes to.
enum Its<S: Sys> {
    /// Nobody knows of it yet, or it's the first one and hasn't begun.
    IsntThere,
    Runs(Ref<Thread<S>>),
    HasEnded,
}
struct Control<S: Sys> {
    count: Count,
    /// The thread has looked at the count, and waits until it's 0.
    stands: bool,
    place: Place<S>,
    its: Its<S>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// For the thread itself: nobody stops it, and nobody asks.
    GoOn,
    /// The place for a question.
    Place,
}
impl<S: Sys> State for Control<S> {
    type Shared = ();
    type Want = Want;
    type Got = ();
    const NAME: &'static str = "a thread's control";
    fn ready(&self, _: &(), want: &Want) -> bool {
        match want {
            Want::GoOn if wrong!(AResumeIsntHeard) => false,
            Want::GoOn => self.count == Count::NONE && !matches!(self.place, Place::Asked(_)),
            Want::Place => matches!(self.place, Place::Free) || matches!(self.its, Its::HasEnded),
        }
    }
    fn take(&mut self, _: &(), want: &Want) {
        match want {
            Want::GoOn => self.stands = false,
            Want::Place if matches!(self.its, Its::HasEnded) => {}
            Want::Place => self.place = Place::Kept,
        }
    }
}

/// What the thread that is asked does with its registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// It says what is in them.
    Tell,
    /// It has these from now on.
    Take,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Done,
    HasEnded,
}
/// One question, and its answer. The asker makes it, and nobody else ever sees what is in it but the thread that is asked.
pub struct Question<S: Sys> {
    wish: Wish,
    parts: Parts,
    its: Gate<Asked<S>, ObjectL, S>,
}
/// In the machine's own form. Only the parts that the question names mean anything.
pub(crate) struct Asked<S: Sys> {
    answer: Option<Answer>,
    pub(crate) regs: Option<<S::A as Arch>::Regs>,
    pub(crate) vectors: <S::A as Arch>::Extra,
}
impl<S: Sys> State for Asked<S> {
    type Shared = ();
    type Want = ();
    type Got = Answer;
    const NAME: &'static str = "an answer about registers";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.answer.is_some()
    }
    fn take(&mut self, _: &(), _: &()) -> Answer {
        must(self.answer, "it's ready")
    }
}
impl<S: Sys> Pooled for Question<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Question<S> {
    pub(crate) fn new(wish: Wish, parts: Parts) -> Question<S> {
        Question {
            wish,
            parts,
            its: Gate::new(Asked {
                answer: None,
                regs: None,
                vectors: Default::default(),
            }),
        }
    }
    pub(crate) fn with<H: Level, R>(
        &self,
        at: &mut At<'_, H>,
        f: impl FnOnce(&mut Asked<S>) -> R,
    ) -> R {
        self.its.with(at, |its, _| f(its))
    }
    fn is_answered<H: Level>(&self, at: &mut At<'_, H>, answer: Answer) {
        self.with(at, |its| its.answer = Some(answer))
    }
}

/// Whether a thread has taken an alert out of its word, and hasn't looked yet what it was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ALook {
    NotOwed,
    Owed,
}
/// Why a program's wait has no result.
#[derive(Debug)]
pub(crate) enum Over {
    Time,
    /// The thread has to go.
    Dying,
}
/// How often a thread is suspended, and who asks it something.
pub(crate) struct Stops<S: Sys>(Gate<Control<S>, ObjectL, S>);
impl<S: Sys> Stops<S> {
    pub(crate) fn new(starts: Starts) -> Stops<S> {
        Stops(Gate::new(Control {
            count: Count::of(starts),
            stands: false,
            place: Place::Free,
            its: Its::IsntThere,
        }))
    }
    /// The thread is there. If it comes suspended, it hears of that before its first step.
    pub(crate) fn runs<H: Level>(&self, at: &mut At<'_, H>, thread: &Ref<Thread<S>>) {
        let count = self.0.with(at, |its, _| {
            its.its = Its::Runs(thread.clone());
            its.count
        });
        if count != Count::NONE && !wrong!(ANewThreadIsntTold) {
            thread.post(at, LOOK)
        }
    }
    /// From here on nobody stops it, and nobody asks. Whoever has asked hears that.
    pub(crate) fn has_ended<H: Level>(&self, at: &mut At<'_, H>) {
        let (its, place) = self.0.with(at, |control, _| {
            let its = mem::replace(&mut control.its, Its::HasEnded);
            (its, mem::replace(&mut control.place, Place::Free))
        });
        if wrong!(AnEndedThreadIsKept) {
            #[expect(clippy::mem_forget, reason = "that's the mistake")]
            mem::forget(its)
        }
        if let Place::Asked(question) = place
            && !wrong!(AnEndAnswersNobody)
        {
            question.is_answered(at, Answer::HasEnded)
        }
    }
    /// The thread itself, from its first step to its end.
    pub(crate) fn thread<H: Level>(&self, at: &mut At<'_, H>) -> Option<Ref<Thread<S>>> {
        self.0.with(at, |control, _| match &control.its {
            Its::Runs(thread) => Some(thread.clone()),
            Its::IsntThere | Its::HasEnded => None,
        })
    }
    /// The thread leaves its sleep, and looks again at what it waits for. Whoever calls this has changed that before.
    pub(crate) fn looks_again<H: Level>(at: &mut At<'_, H>, thread: &Thread<S>) {
        thread.post(at, LOOK)
    }
    /// One more. Gives back how many there were.
    pub(crate) fn stop<H: Level>(&self, at: &mut At<'_, H>) -> Result<Count, NtStatus> {
        let (before, thread) = self.0.with(at, |control, _| {
            let thread = match &control.its {
                Its::Runs(thread) => thread.clone(),
                Its::IsntThere | Its::HasEnded => {
                    return Err(NtStatus::STATUS_THREAD_IS_TERMINATING);
                }
            };
            let before = control.count;
            if before == Count::MOST && !wrong!(NobodyCountsTo127) {
                return Err(NtStatus::STATUS_SUSPEND_COUNT_EXCEEDED);
            }
            control.count = Count(before.0.saturating_add(1));
            Ok((before, thread))
        })?;
        // It sees the new count, because that came first.
        thread.post(at, LOOK);
        Ok(before)
    }
    /// One less, if there is any. Gives back how many there were.
    pub(crate) fn let_go<H: Level>(&self, at: &mut At<'_, H>) -> Count {
        self.0.with(at, |control, _| {
            let before = control.count;
            control.count = if wrong!(OneResumeIsEnough) {
                Count::NONE
            } else {
                Count(before.0.saturating_sub(1))
            };
            before
        })
    }

    /// For its own thread, which has an alert. When it comes back, nobody stops the thread and nobody asks.
    ///
    /// The alert goes first, then comes the look, and then the wait, which hears the next alert too. So whatever comes in between is seen. Only
    /// this one alert goes: another one may mean something else.
    pub(crate) fn looks(&self, cx: &mut Cx<'_, S>) -> Result<(), Killed>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        if wrong!(AnAlertIsAStop) {
            (self.0).with(&mut cx.at, |its, _| its.count = Count(its.count.0.max(1)))
        }
        loop {
            if !wrong!(TheLookComesFirst) {
                cx.me.word().take_alert(LOOK);
            }
            self.answers(cx);
            if wrong!(TheLookComesFirst) {
                cx.me.word().take_alert(LOOK);
            }
            let until = Until {
                accept: if wrong!(AStoppedThreadIsDeaf) {
                    Alerts::NONE
                } else {
                    Alerts::NONE.with(LOOK)
                },
                ..Until::default()
            };
            match self.0.wait(&mut cx.at, &cx.me, Want::GoOn, until) {
                Ok(()) => return Ok(()),
                Err(Ended::Killed(why)) => return Err(why),
                Err(Ended::Attention(_)) if wrong!(AnAnswerLetsItGo) => return Ok(()),
                // It has no deadline.
                Err(Ended::Attention(_) | Ended::TimedOut) => {}
            }
        }
    }
    /// For a sleep whose place in its queue counts. The thread has had an alert, and still has that place. **If it's only suspended, it sleeps on there:** a thread that
    /// sleeps does nothing anyway. If somebody asks, it has to leave, because it can't answer from there.
    ///
    /// **After each call the thread has to [`look`](Self::looks), also if it doesn't sleep on.** The alert is gone in both cases, and a wake can still come before the thread
    /// has left its queue. Then the sleep ends well, and nothing else tells the thread that somebody asks or has suspended it. `owes` says so from here on.
    pub(crate) fn sleeps_on<H: Level>(
        &self,
        at: &mut At<'_, H>,
        me: &Current<'_, S>,
        owes: &mut ALook,
    ) -> bool {
        if wrong!(ASuspendedThreadLosesItsPlace) {
            return false;
        }
        // As in `looks`: the alert goes first.
        me.word().take_alert(LOOK);
        let sleeps_on = (self.0).with(at, |control, _| match control.place {
            Place::Free | Place::Kept => true,
            Place::Asked(_) => false,
        });
        if sleeps_on || !wrong!(AWakeHidesAQuestion) {
            *owes = ALook::Owed
        }
        sleeps_on
    }
    /// If somebody asks. The place is free for the next one before the answer is there.
    fn answers(&self, cx: &mut Cx<'_, S>)
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let question = self.0.with(&mut cx.at, |control, _| {
            control.stands = true;
            match &mut control.place {
                Place::Free | Place::Kept => None,
                place @ Place::Asked(_) => {
                    let left = if wrong!(TheAskerFreesThePlace) {
                        Place::Kept
                    } else {
                        Place::Free
                    };
                    match mem::replace(place, left) {
                        Place::Asked(question) => Some(question),
                        Place::Free | Place::Kept => None,
                    }
                }
            }
        });
        let Some(question) = question else { return };
        match question.wish {
            Wish::Tell => tells(cx, &question),
            Wish::Take => takes(cx, &question),
        }
        question.is_answered(&mut cx.at, Answer::Done)
    }

    /// Every wait of a program's goes through here, for the thread that these belong to. **Nobody else knows that one can be interrupted:** the
    /// thread stops, answers, and then waits again until the same moment. What it waits for may have come meanwhile, and then that counts, also
    /// if the time is over.
    pub(crate) fn waits<R>(
        &self,
        cx: &mut Cx<'_, S>,
        until: Until,
        mut wait: impl FnMut(&mut Cx<'_, S>, Until) -> Result<R, Ended>,
    ) -> Result<R, Over>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let until = Until {
            accept: until.accept.with(LOOK),
            ..until
        };
        loop {
            match wait(cx, until) {
                Ok(got) => return Ok(got),
                Err(Ended::TimedOut) => return Err(Over::Time),
                Err(Ended::Killed(_)) => return Err(Over::Dying),
                Err(Ended::Attention(_)) => self.looks(cx).map_err(|_| Over::Dying)?,
            }
        }
    }
    /// The thread of `mine` asks this one, and comes back with the answer. It may be the same thread: then it hears its own alert in the wait
    /// for the answer.
    pub(crate) fn asks(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        question: &Ref<Question<S>>,
    ) -> Result<(), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        self.is_asked(cx, mine, question)?;
        self.hears(cx, mine, question)
    }
    /// Windows says something else than for a thread that can't be stopped (`thread_stops.json`).
    const ENDED: Early = Early::Refused(NtStatus::STATUS_UNSUCCESSFUL);
    /// Once this comes back, the thread has the question and an alert for it.
    pub(crate) fn is_asked(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        question: &Ref<Question<S>>,
    ) -> Result<(), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        // It has no deadline, so only a kill ends it early.
        let place = mine.waits(cx, Until::default(), |cx, until| {
            self.0.wait(&mut cx.at, &cx.me, Want::Place, until)
        });
        place.map_err(|_| Early::Dying)?;
        let thread = self.0.with(&mut cx.at, |control, _| match &control.its {
            Its::Runs(thread) => {
                control.place = Place::Asked(question.clone());
                Some(thread.clone())
            }
            Its::IsntThere | Its::HasEnded => {
                control.place = Place::Free;
                None
            }
        });
        let Some(thread) = thread else {
            return Err(Self::ENDED);
        };
        if !wrong!(NobodyHearsAQuestion) {
            thread.post(&mut cx.at, LOOK)
        }
        Ok(())
    }
    /// The answer to a question that this one has.
    pub(crate) fn hears(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        question: &Ref<Question<S>>,
    ) -> Result<(), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let answer = mine.waits(cx, Until::default(), |cx, until| {
            question.its.wait(&mut cx.at, &cx.me, (), until)
        });
        if wrong!(TheAskerFreesThePlace) {
            (self.0).with(&mut cx.at, |control, _| control.place = Place::Free)
        }
        match answer {
            Ok(Answer::Done) => Ok(()),
            Ok(Answer::HasEnded) => Err(Self::ENDED),
            Err(_) => {
                self.takes_back(cx, question);
                Err(Early::Dying)
            }
        }
    }
    /// The asker has to go. If the thread has the question already, its answer is for nobody.
    fn takes_back(&self, cx: &mut Cx<'_, S>, question: &Ref<Question<S>>) {
        let back = self.0.with(&mut cx.at, |control, _| match &control.place {
            Place::Asked(its) if ptr::eq(its.deref(), question.deref()) => {
                mem::replace(&mut control.place, Place::Free)
            }
            Place::Asked(_) | Place::Free | Place::Kept => Place::Free,
        });
        drop(back)
    }
    /// While every CPU is idle. A thread that sleeps hears each alert, so nobody may wait for its answer then.
    pub(crate) fn has_heard<H: Level>(&self, at: &mut At<'_, H>) -> Result<(), Finding> {
        let (asked, stands) = (self.0).with(at, |control, _| {
            let stands = control.stands && control.count == Count::NONE;
            (matches!(control.place, Place::Asked(_)), stands)
        });
        if stands {
            return Err(Finding("a thread stands still, and nobody has stopped it"));
        }
        if asked {
            return Err(Finding(
                "a thread was asked for its registers and sleeps on",
            ));
        }
        Ok(())
    }
}
/// Its own registers, for whoever has asked. In a call they are as the program had them when it called.
fn tells<S: Sys>(cx: &mut Cx<'_, S>, question: &Question<S>)
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let regs = cx.regs().clone();
    question.with(&mut cx.at, |its| its.regs = Some(regs));
    if <S::A as Arch>::Regs::has_vectors(question.parts) {
        let mut vectors = <S::A as Arch>::Extra::default();
        cx.extra(|extra| <S::A as Arch>::Regs::vectors_are(&mut vectors, extra));
        question.with(&mut cx.at, |its| its.vectors = vectors)
    }
}
/// It has what somebody else has chosen. The thread is in the kernel, so for its program all of it changes in one step.
fn takes<S: Sys>(cx: &mut Cx<'_, S>, question: &Question<S>)
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let regs = question.with(&mut cx.at, |its| its.regs.take());
    if let Some(regs) = regs {
        cx.regs().parts_are(question.parts, &regs)
    }
    if <S::A as Arch>::Regs::has_vectors(question.parts) {
        let mut vectors = <S::A as Arch>::Extra::default();
        question.with(&mut cx.at, |its| mem::swap(&mut its.vectors, &mut vectors));
        cx.extra(|extra| <S::A as Arch>::Regs::vectors_are(extra, &vectors))
    }
}

/// `SuspendThread`: a handle. The answer is how often it was suspended before.
pub(crate) fn stop<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let Count(before) = its.stops()?.stop(&mut cx.at)?;
    cx.regs().gives([before.into(), 0]);
    Ok(())
}
/// `ResumeThread`: the same.
pub(crate) fn let_go<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let Count(before) = its.stops()?.let_go(&mut cx.at);
    cx.regs().gives([before.into(), 0]);
    Ok(())
}
/// `GetThreadContext` and `SetThreadContext`: a handle, and where the program's own record is. Its flags say which parts count, and nobody touches
/// the others, neither there nor in the thread.
///
/// Whether the thread is suspended doesn't matter. If it isn't, these are its registers of one moment.
pub(crate) fn registers<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    wish: Wish,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, context, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let its = its.stops()?;
    let parts = <S::A as Arch>::Regs::parts(cx, context, wish)?;
    let all = &me.process.kind.questions;
    let question = Ref::made(&mut cx.at, all, || Question::new(wish, parts), |_| ())?;
    if wish == Wish::Take {
        <S::A as Arch>::Regs::gets(cx, context, parts, &question)?
    }
    its.asks(cx, me.stops(), &question)?;
    if wish == Wish::Tell {
        let done = <S::A as Arch>::Regs::puts(cx, context, parts, &question);
        done.map_err(|why| not_copied(cx, why))?
    }
    Ok(())
}

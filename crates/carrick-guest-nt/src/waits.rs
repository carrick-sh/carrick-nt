//! What a program can wait for, and each wait for it.
//!
//! **There is one type for all such objects, and one function for all waits**: [`waits`]. Only it knows how the kernel waits for several things.
//! So a wait for a time, for one object, for one of several and for the end of a thread are the same thing.
use crate::{
    budget::{Amount, Taken},
    door::{self, Early},
    jobs::ItsJobs,
    life::Life,
    mutexes::{Got, Itself, LastOwner, Mutex, OwnsNothing, Place},
    nt::NtThread,
    objects::{Object, Room},
    regs::{AskedRegs, Call, NtRegs},
    shares::Share,
    stops::{Over, Starts, Stops},
    threads::ThreadNr,
    timers::{Due, First, Timer, To},
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, Kernel, Process, Usage};
use carrick_mem::{Pooled, Ref, Sys, Transfer};
use carrick_nt_abi::{NtHandle, NtStatus, ProgramTimes};
use carrick_nt_user::PriorityClass;
use carrick_sync::{
    At, Drain, Ended, Gate, Law, Level, Locked, ObjectL, State, Until, Watch, Watched, wait_any,
};
use carrick_wire::{End, How, index, low_half, must, received, record, stop, wrong};
use core::{
    array,
    pin::{Pin, pin},
    slice,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Is {
    Set,
    NotSet,
}
/// What happens to an object when a wait for it has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum After {
    /// It stays set, for everybody who asks: the end of a thread, or a "manual-reset event object".
    Stays,
    /// It's reset at once, so it lets only one thread go: an "auto-reset event object".
    IsReset,
    /// It lets as many go as are left, and is reset after the last: a "semaphore object".
    Counts(Counts),
}
/// How many waits a semaphore lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Counts {
    /// Bare: a count of waits.
    left: u32,
    /// Nobody ever gives it more than so many.
    ///
    /// Bare: a count of waits.
    most: u32,
}
impl Counts {
    /// "This value must be greater than or equal to zero and less than or equal to lMaximumCount", and that one "must be greater than zero".
    ///
    /// Bare: two counts, as a program says them.
    pub(crate) fn of(left: i32, most: i32) -> Result<Counts, NtStatus> {
        let is_right = 0 <= left && left <= most && most > 0;
        if !is_right && !wrong!(ASemaphoreCanBeAnything) {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        let [left, most] = [left, most].map(i32::cast_unsigned);
        Ok(Counts { left, most })
    }
    fn is(self) -> Is {
        if self.left > 0 { Is::Set } else { Is::NotSet }
    }
}
/// What a thread has ended with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Code {
    /// It hasn't.
    Runs,
    /// Somebody has said so.
    Its(NtStatus),
    /// Another thread has ended it with the program, whose code it is (`last_words.json`). [`Ending`](crate::threads::Ending) knows that.
    ItsProgram,
}
/// Whether a wait for an object ends.
pub(crate) struct Signal<S: Sys> {
    pub(crate) is: Is,
    after: After,
    /// Then this alone says who may have it.
    mutex: Option<Mutex<S>>,
    /// What a thread ends with, as soon as somebody has said so. Nobody hears it before it has ended.
    pub(crate) code: Option<NtStatus>,
    /// Only a program has one, as soon as it loads.
    life: Option<Life<S>>,
}
impl<S: Sys> Signal<S> {
    pub(crate) fn new(is: Is, after: After) -> Self {
        Signal {
            is,
            after,
            mutex: None,
            code: None,
            life: None,
        }
    }
    fn lets_go(&self, who: ThreadNr) -> bool {
        match &self.mutex {
            Some(its) => its.may_have(who),
            None => self.is == Is::Set,
        }
    }
    fn counts(&mut self, counts: Counts) {
        self.is = counts.is();
        self.after = After::Counts(counts)
    }
    /// Lets so many more through, or nobody if that is more than there may be. The answer is how many it would have let through before.
    ///
    /// Bare: counts of waits, the first one as a program says it.
    pub(crate) fn lets_through(&mut self, more: i32) -> Result<u32, NtStatus> {
        let After::Counts(counts) = self.after else {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH);
        };
        if more <= 0 && !wrong!(ASemaphoreTakesNothing) {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        let left = counts.left.saturating_add(more.cast_unsigned());
        if left > counts.most && !wrong!(ASemaphoreHasNoMost) {
            return Err(NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED);
        }
        self.counts(Counts { left, ..counts });
        Ok(counts.left)
    }
    pub(crate) fn mutex_mut(&mut self) -> Result<&mut Mutex<S>, NtStatus> {
        (self.mutex.as_mut()).ok_or(NtStatus::STATUS_OBJECT_TYPE_MISMATCH)
    }
}
impl<S: Sys> State for Signal<S> {
    type Shared = ();
    /// Who waits. Only a mutex looks at that.
    type Want = ThreadNr;
    type Got = Got<S>;
    const NAME: &'static str = "an object";
    fn ready(&self, _: &(), who: &ThreadNr) -> bool {
        #[cfg(test)]
        events::ASKED.fetch_add(1, core::sync::atomic::Ordering::SeqCst);
        self.lets_go(*who)
    }
    /// Nobody who waits can go, so the gate asks none of them. **A mutex's owner never waits for it:** it gets it as it comes, and has [one place](each_once) in a queue at most.
    fn is_over(&self) -> bool {
        match &self.mutex {
            Some(its) => its.has_an_owner() || wrong!(NobodyHearsOfAFreeMutex),
            None => {
                self.is == Is::NotSet
                    || wrong!(TheLastOneIsForNobody)
                        && matches!(self.after, After::Counts(Counts { left: 1, .. }))
            }
        }
    }
    /// A check of the core's isn't a look at somebody who waits.
    #[cfg(test)]
    fn ready_for_audit(&self, _: &(), who: &ThreadNr) -> bool {
        self.lets_go(*who)
    }
    fn take(&mut self, _: &(), who: &ThreadNr) -> Got<S> {
        if let Some(its) = &mut self.mutex {
            return its.goes_to(*who);
        }
        match self.after {
            After::Stays => {}
            After::IsReset if wrong!(AnEventLetsEveryoneGo) => {}
            After::Counts(_) if wrong!(ASemaphoreCountsNobody) => {}
            After::IsReset => self.is = Is::NotSet,
            After::Counts(counts) => self.counts(Counts {
                left: counts.left.saturating_sub(1),
                ..counts
            }),
        }
        Got::Done
    }
}
/// How urgent a program or a thread is. Its object has it, so whoever has a handle can ask and say it. Nobody else ever looks at it.
pub(crate) struct Urgency<T>(pub(crate) T);
impl<T> Law for Urgency<T> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// What it is, beside something to wait for.
enum What<S: Sys> {
    /// Its end is what others wait for. It has this number for as long as somebody has a handle of it, and who has one can stop it. The last one
    /// is its program.
    Thread(
        Gate<Signal<S>, ObjectL, S>,
        #[expect(dead_code, reason = "it's dropped")] Ref<Share<S>>,
        Itself<S>,
        Ref<Waitable<S>>,
    ),
    /// The same for a whole program: this is set once its last thread has gone and all of its handles are closed.
    Process(
        Gate<Signal<S>, ObjectL, S>,
        #[expect(dead_code, reason = "it's dropped")] Ref<Share<S>>,
        ThreadNr,
        Locked<Urgency<PriorityClass>, ObjectL, S>,
        /// Those that it is in.
        Locked<ItsJobs<S>, ObjectL, S>,
    ),
    Event(Gate<Signal<S>, ObjectL, S>),
    Semaphore(Gate<Signal<S>, ObjectL, S>),
    Mutex(Gate<Signal<S>, ObjectL, S>),
    /// [`timers`](crate::timers) says why it's an object of its own.
    Timer(Ref<Timer<S>>),
}
/// An object that a program can wait for.
pub(crate) struct Waitable<S: Sys>(
    What<S>,
    #[expect(dead_code, reason = "it's dropped")] Taken<S>,
);
impl<S: Sys> Pooled for Waitable<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        match &self.0 {
            What::Thread(..)
            | What::Process(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Mutex(_) => {}
            What::Timer(_) if wrong!(ATimerRunsForEver) => {}
            What::Timer(its) => Timer::sets(its, at, To::Stop),
        }
    }
}
impl<S: Sys> Waitable<S> {
    pub(crate) fn thread(
        number: ThreadNr,
        share: Ref<Share<S>>,
        starts: Starts,
        program: Ref<Waitable<S>>,
        taken: Taken<S>,
    ) -> Waitable<S> {
        let is = if wrong!(EveryThreadHasEnded) {
            Is::Set
        } else {
            Is::NotSet
        };
        let signal = Signal::new(is, After::Stays);
        let itself = Itself::new(number, starts);
        Waitable(
            What::Thread(Gate::new(signal), share, itself, program),
            taken,
        )
    }
    /// A program that begins now.
    pub(crate) fn process(
        number: ThreadNr,
        share: Ref<Share<S>>,
        class: PriorityClass,
        taken: Taken<S>,
    ) -> Waitable<S> {
        let signal = Signal::new(Is::NotSet, After::Stays);
        Waitable(
            What::Process(
                Gate::new(signal),
                share,
                number,
                Locked::new(Urgency(class)),
                Locked::new(ItsJobs::none()),
            ),
            taken,
        )
    }
    /// A program's number. It has it for as long as somebody has a handle of it.
    pub(crate) fn process_number(&self) -> Result<ThreadNr, NtStatus> {
        match &self.0 {
            What::Process(_, _, number, ..) => Ok(*number),
            What::Thread(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Timer(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    fn urgency(&self) -> Result<&Locked<Urgency<PriorityClass>, ObjectL, S>, NtStatus> {
        match &self.0 {
            What::Process(.., its, _) => Ok(its),
            What::Thread(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Timer(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// Which jobs a program is in.
    pub(crate) fn jobs(&self) -> Result<&Locked<ItsJobs<S>, ObjectL, S>, NtStatus> {
        match &self.0 {
            What::Process(.., its) => Ok(its),
            What::Thread(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Timer(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// How urgent a program is, also after its end.
    pub(crate) fn class<H: Level>(&self, at: &mut At<'_, H>) -> Result<PriorityClass, NtStatus> {
        Ok(self.urgency()?.with(at, |its, _| its.0))
    }
    pub(crate) fn has_class<H: Level>(
        &self,
        at: &mut At<'_, H>,
        class: PriorityClass,
    ) -> Result<(), NtStatus> {
        self.urgency()?.with(at, |its, _| its.0 = class);
        Ok(())
    }
    /// The program begins now. If somebody has said before that it ends, it ends with this code.
    #[must_use]
    pub(crate) fn begins<H: Level>(
        &self,
        at: &mut At<'_, H>,
        kernel: &'static Kernel<S>,
        process: Ref<Process<S>>,
    ) -> Option<NtStatus> {
        let life = Life::new(kernel, process);
        self.signal().with(at, |signal, _| {
            signal.life = Some(life);
            signal.code
        })
    }
    /// The program is told to end with this code. That needs one hold, and doesn't wait for the end. If somebody else has told it before, or it has ended by itself, that code counts. One that
    /// hasn't begun ends as it begins.
    pub(crate) fn has_to_end<H: Level>(&self, at: &mut At<'_, H>, code: NtStatus) {
        let its = self.signal().with(at, |signal, _| match &signal.life {
            Some(life) => life.runs(),
            None => {
                if !wrong!(WhoeverBeginsHearsNothing) {
                    signal.code.get_or_insert(code);
                }
                None
            }
        });
        if let Some(process) = its {
            let code = code.as_u32();
            let how = How::Exited;
            process.end_as(at, End { how, code })
        }
    }
    /// The program itself, unless it's over.
    pub(crate) fn runs<H: Level>(&self, at: &mut At<'_, H>) -> Option<Ref<Process<S>>> {
        self.signal()
            .with(at, |signal, _| signal.life.as_ref().and_then(Life::runs))
    }
    /// When it began and ended. `until_now` is what it has used if it still runs. After its end, only what it had used then counts.
    pub(crate) fn times<H: Level>(
        &self,
        at: &mut At<'_, H>,
        until_now: Usage,
    ) -> Result<ProgramTimes, NtStatus> {
        let its = (self.signal()).with(at, |signal, _| {
            signal.life.as_ref().map(|its| its.times(until_now))
        });
        // Nobody can have a handle of a program that hasn't begun.
        its.ok_or(NtStatus::STATUS_INVALID_HANDLE)
    }
    /// The program has ended with this code, and whoever waits hears that. All of it comes in one hold, so nobody finds one without the other.
    pub(crate) fn is_over<H: Level>(&self, at: &mut At<'_, H>, code: NtStatus, used: Usage) {
        let _process = self.signal().with(at, |signal, _| {
            signal.code = Some(code);
            signal.is = Is::Set;
            signal.life.as_mut().and_then(|its| its.ends(used))
        });
    }
    pub(crate) fn mutex(its: Mutex<S>, taken: Taken<S>) -> Waitable<S> {
        let signal = Signal {
            mutex: Some(its),
            ..Signal::new(Is::NotSet, After::IsReset)
        };
        Waitable(What::Mutex(Gate::new(signal)), taken)
    }
    pub(crate) fn event(is: Is, after: After, taken: Taken<S>) -> Waitable<S> {
        Waitable(What::Event(Gate::new(Signal::new(is, after))), taken)
    }
    /// It lets so many waits through.
    pub(crate) fn semaphore(counts: Counts, taken: Taken<S>) -> Waitable<S> {
        let signal = Signal::new(counts.is(), After::Counts(counts));
        Waitable(What::Semaphore(Gate::new(signal)), taken)
    }
    /// What a wait for it waits for.
    pub(crate) fn signal(&self) -> &Gate<Signal<S>, ObjectL, S> {
        match &self.0 {
            What::Thread(signal, ..)
            | What::Process(signal, ..)
            | What::Event(signal)
            | What::Semaphore(signal)
            | What::Mutex(signal) => signal,
            What::Timer(its) => &its.signal,
        }
    }
    /// Which thread it is.
    pub(crate) fn number(&self) -> Result<ThreadNr, NtStatus> {
        Ok(self.itself()?.number)
    }
    /// How a thread is stopped, and asked.
    pub(crate) fn stops(&self) -> Result<&Stops<S>, NtStatus> {
        Ok(&self.itself()?.stops)
    }
    pub(crate) fn itself(&self) -> Result<&Itself<S>, NtStatus> {
        match &self.0 {
            What::Thread(_, _, its, _) => Ok(its),
            What::Process(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Timer(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// Which program a thread belongs to.
    pub(crate) fn program(&self) -> Result<&Ref<Waitable<S>>, NtStatus> {
        match &self.0 {
            What::Thread(.., its) => Ok(its),
            What::Process(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Timer(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    pub(crate) fn of(timer: Ref<Timer<S>>, taken: Taken<S>) -> Waitable<S> {
        Waitable(What::Timer(timer), taken)
    }
    pub(crate) fn timer(&self) -> Result<&Ref<Timer<S>>, NtStatus> {
        match &self.0 {
            What::Timer(its) => Ok(its),
            What::Thread(..)
            | What::Process(..)
            | What::Event(_)
            | What::Semaphore(_)
            | What::Mutex(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// Somebody has said how it ends. The first one is right.
    pub(crate) fn will_end<H: Level>(&self, at: &mut At<'_, H>, code: NtStatus) {
        self.signal().with(at, |signal, _| {
            signal.code.get_or_insert(code);
        })
    }
    /// It has ended, and whoever waits hears that.
    pub(crate) fn has_ended<H: Level>(&self, at: &mut At<'_, H>, _: OwnsNothing) {
        self.signal().with(at, |signal, _| signal.is = Is::Set)
    }
    /// What a program has ended with. `None` while it runs.
    pub(crate) fn program_code<H: Level>(&self, at: &mut At<'_, H>) -> Option<NtStatus> {
        self.signal()
            .with(at, |signal, _| signal.code.filter(|_| signal.is == Is::Set))
    }
    pub(crate) fn code<H: Level>(&self, at: &mut At<'_, H>) -> Code {
        self.signal().with(at, |signal, _| match signal.code {
            Some(its) if signal.is == Is::Set || wrong!(ACodeComesBeforeTheEnd) => Code::Its(its),
            None if signal.is == Is::Set => Code::ItsProgram,
            Some(_) | None => Code::Runs,
        })
    }
}

/// How a wait has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    /// Which one of the list.
    Object(usize),
    /// The same, and it's a mutex whose last owner has ended with it.
    Left(usize),
    TimeOver,
}
/// How long a program wants to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    /// It only looks.
    Now,
    After(Duration),
    Never,
}
impl Limit {
    /// "INFINITE".
    const FOR_EVER: u32 = u32::MAX;
    /// Bare: as a program says it.
    pub(crate) fn of(milliseconds: u32) -> Limit {
        match milliseconds {
            0 => Limit::Now,
            Self::FOR_EVER => Limit::Never,
            some if wrong!(AMillisecondIsShort) => Limit::After(Duration::from_micros(some.into())),
            some => Limit::After(Duration::from_millis(some.into())),
        }
    }
    /// For a wait that begins now.
    pub(crate) fn until<S: Sys>(self, cx: &Cx<'_, S>) -> Until {
        let deadline = match self {
            Limit::Never => None,
            Limit::Now => cx
                .kernel()
                .deadline(cx.kernel().moment_after(Duration::ZERO)),
            Limit::After(some) => cx.kernel().deadline(cx.kernel().moment_after(some)),
        };
        Until {
            deadline,
            ..Until::default()
        }
    }
}
/// Every wait of a program's: until one of these is set, or the time is over. Without an object, only the time ends it. The answer is where in
/// the list that object stands.
///
/// What is there already counts, however short the time is. If several are, the first one in the list does. Nothing happens to the others. If an
/// object is set at the very moment at which the time is over, the time may win. Then the object keeps what it has, and the next look finds it.
#[inline(never)]
pub(crate) fn waits<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Itself<S>,
    all: &[Ref<Waitable<S>>],
    limit: Limit,
) -> Result<Came, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if limit == Limit::Now {
        let there = all
            .iter()
            .enumerate()
            .find_map(|(nth, its)| Some((nth, its.signal().try_now(&mut cx.at, &mine.number)?)));
        let there = there.filter(|_| !wrong!(TheClockIsAskedFirst));
        return match there {
            Some(which) => came_for(cx, mine, all, which),
            None => Ok(Came::TimeOver),
        };
    }
    let until = limit.until(cx);
    let who = mine.number;
    let came = mine.stops.waits(cx, until, |cx, until| match all {
        [] => wait_any(&mut cx.at, &cx.me, &[], until).map(|which| (which, Got::Done)),
        [one] => {
            let watch = pin!(Watch::new(one.signal(), &cx.me, who));
            let which = wait_any(&mut cx.at, &cx.me, &[watch.as_ref()], until)?;
            Ok((which, must(watch.as_ref().got(), "it's this one")))
        }
        [first, ..] => waits_for_several(cx, all, (first, who), until),
    });
    match came {
        Ok(which) => came_for(cx, mine, all, which),
        Err(Over::Time) => Ok(Came::TimeOver),
        Err(Over::Dying) => Err(Early::Dying),
    }
}
/// A wait has ended with this one. If it's a mutex that the thread didn't have, that goes into its list, and nothing comes before that: not even
/// the end of the thread.
#[inline(never)]
fn came_for<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Itself<S>,
    all: &[Ref<Waitable<S>>],
    (which, got): (usize, Got<S>),
) -> Result<Came, Early> {
    match got {
        Got::Done => Ok(Came::Object(which)),
        Got::TooOften => Err(NtStatus::STATUS_MUTANT_LIMIT_EXCEEDED.into()),
        Got::Mutex(entry, last) => {
            if wrong!(AnEndComesBeforeTheList) && cx.breathe().is_err() {
                return Err(Early::Dying);
            }
            let its = must(all.get(which), "it's one of these");
            mine.has(&mut cx.at, its, entry);
            Ok(match last {
                LastOwner::LetItGo => Came::Object(which),
                LastOwner::HasEnded => Came::Left(which),
            })
        }
    }
}
/// So many objects can one thread wait for. Each needs a place on the kernel's stack for as long as the wait takes.
const SEVERAL: usize = 8;
/// Each object of the list, where it is named first. Whoever names one twice has one place in its queue: once a thread has a mutex, it doesn't wait there
/// any more.
fn each_once<S: Sys>(all: &[Ref<Waitable<S>>]) -> impl Iterator<Item = (usize, &Ref<Waitable<S>>)> {
    all.iter().enumerate().filter(|(nth, its)| {
        let before = all.iter().take(*nth);
        !before.map(Place::of).any(|other| other == Place::of(its))
            || wrong!(WhoeverNamesItTwiceWaitsTwice)
    })
}
/// A function of its own, so that only such a wait has all these places on its stack.
#[inline(never)]
fn waits_for_several<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &[Ref<Waitable<S>>],
    (first, who): (&Ref<Waitable<S>>, ThreadNr),
    until: Until,
) -> Result<(usize, Got<S>), Ended> {
    // The places that nobody needs watch the first one again, and never get into its queue.
    let nth = |nth| Watch::new(all.get(nth).unwrap_or(first).signal(), &cx.me, who);
    let own = [
        pin!(nth(0)),
        pin!(nth(1)),
        pin!(nth(2)),
        pin!(nth(3)),
        pin!(nth(4)),
        pin!(nth(5)),
        pin!(nth(6)),
        pin!(nth(7)),
    ];
    let mut places: [Pin<&dyn Watched<S>>; SEVERAL] = own.each_ref().map(|its| its.as_ref() as _);
    let all = if wrong!(OnlyTheFirstCounts) {
        slice::from_ref(first)
    } else {
        all
    };
    let mut from = [0; SEVERAL];
    let mut count = 0;
    for (nth, _) in each_once(all) {
        let next = (places.get(nth).copied(), places.get_mut(count));
        let (Some(its), Some(to)) = next else {
            stop("nobody waits for more than there are places")
        };
        *to = its;
        *must(from.get_mut(count), "as many as places") = nth;
        count = count.saturating_add(1)
    }
    let these = must(places.get(..count), "no more than places");
    let which = wait_any(&mut cx.at, &cx.me, these, until)?;
    let which = *must(from.get(which), "it's one of these");
    let got = own.get(which).and_then(|its| its.as_ref().got());
    Ok((which, must(got, "it's this one")))
}

/// `WaitForSingleObject`: a handle, and a time.
pub(crate) fn wait_for_one<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, milliseconds, ..] = call.first;
    let object = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    match waits(
        cx,
        me.itself(),
        &[object],
        Limit::of(low_half(milliseconds)),
    )? {
        Came::Object(_) => Ok(()),
        Came::Left(_) => Err(NtStatus::STATUS_ABANDONED_WAIT_0.into()),
        Came::TimeOver => Err(NtStatus::STATUS_TIMEOUT.into()),
    }
}
record! {
    /// One of the list for [`wait_for_any`].
    ///
    /// Bare: a handle.
    struct Listed {
        handle: u64,
    }
}
/// `WaitForMultipleObjects` for any of them: how many there are, where their handles are, and a time. The answer is which one it was.
///
/// It looks at every handle before it waits. So if one is wrong, nothing has happened to the others.
pub(crate) fn wait_for_any<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    /// "MAXIMUM_WAIT_OBJECTS".
    const MOST: usize = 64;
    let [count, handles, milliseconds, _] = call.first;
    let count = index(low_half(count).into());
    if count == 0 || count > MOST {
        return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
    }
    if count > SEVERAL {
        return Err(NtStatus::STATUS_NOT_IMPLEMENTED.into());
    }
    let first = object_at(cx, me, handles)?;
    if wrong!(AWaitBeginsTooEarly) {
        let (Ok(_) | Err(_)) = waits(cx, me.itself(), core::slice::from_ref(&first), Limit::Now);
    }
    let mut all: [Ref<Waitable<S>>; SEVERAL] = array::from_fn(|_| first.clone());
    let mut from = handles;
    for its in all.iter_mut().take(count).skip(1) {
        from = from.saturating_add(size_of::<Listed>() as u64);
        *its = object_at(cx, me, from)?
    }
    let these = must(all.get(..count), "there are as many places");
    match waits(cx, me.itself(), these, Limit::of(low_half(milliseconds)))? {
        Came::Object(which) => {
            cx.regs().gives([which as u64, 0]);
            Ok(())
        }
        Came::Left(which) => {
            cx.regs().gives([which as u64, 0]);
            Err(NtStatus::STATUS_ABANDONED_WAIT_0.into())
        }
        Came::TimeOver => Err(NtStatus::STATUS_TIMEOUT.into()),
    }
}
/// What the handle at this address is for.
#[inline(never)]
fn object_at<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    from: u64,
) -> Result<Ref<Waitable<S>>, Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let from = door::range(from, size_of::<Listed>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, from);
    let its: Result<Listed, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let its = its.map_err(|why| door::not_copied(cx, why))?;
    Ok(me.waitable(&mut cx.at, NtHandle::from_raw(its.handle))?)
}
/// `CreateEvent`: whether it stays set, and whether it's set now. Its maker gets a handle.
pub(crate) fn make_event<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [stays, is, ..] = call.first.map(low_half);
    let after = if stays != 0 || wrong!(EveryEventStays) {
        After::Stays
    } else {
        After::IsReset
    };
    let is = if is != 0 { Is::Set } else { Is::NotSet };
    let taken = me
        .process
        .session
        .takes(if wrong!(AnEventCountsForNobody) {
            Amount::NONE
        } else {
            Amount::ONE
        })?;
    gets_a_handle(cx, me, Waitable::event(is, after, taken))
}
/// `CreateSemaphore`: how many waits it lets through, and how many it may ever have. Its maker gets a handle.
pub(crate) fn make_semaphore<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [left, most, ..] = call.first.map(low_half);
    let counts = Counts::of(left.cast_signed(), most.cast_signed())?;
    let taken = me
        .process
        .session
        .takes(if wrong!(ASemaphoreCountsForNobody) {
            Amount::NONE
        } else {
            Amount::ONE
        })?;
    gets_a_handle(cx, me, Waitable::semaphore(counts, taken))
}
/// `ReleaseSemaphore`: a handle, and how many more waits it lets through. As many of those who wait go at once. The answer is how many it would have let
/// through before.
pub(crate) fn lets_more_through<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, more, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let more = low_half(more).cast_signed();
    let before = (its.signal()).with(&mut cx.at, |signal, _| signal.lets_through(more))?;
    cx.regs().gives([before.into(), 0]);
    Ok(())
}
fn gets_a_handle<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    its: Waitable<S>,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let its = Ref::new(&mut cx.at, &me.process.kind.waitables, its)?;
    let room = Room::new(&mut cx.at, &me.process.session.records)?;
    let all = &me.process.handles;
    let handle = all.with(&mut cx.at, |all, _| {
        all.add(room, Object::Waitable(its, None))
    })?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// `CreateWaitableTimer`: whether it stays set once its time has come. Its maker gets a handle.
pub(crate) fn make_timer<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [stays, ..] = call.first.map(low_half);
    let after = if stays != 0 {
        After::Stays
    } else {
        After::IsReset
    };
    let taken = me.process.session.takes(if wrong!(ATimerCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let container = cx.process().container().clone();
    let its = Timer::new(me.process.kind, &mut cx.at, container, after);
    let its = its?.ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES)?;
    gets_a_handle(cx, me, Waitable::of(its, taken))
}
/// `SetWaitableTimer`: a handle, when it comes, and how many milliseconds later once more. "The time is in 100 nanosecond intervals. Positive
/// values indicate absolute time. Negative values indicate relative time."
///
/// An absolute time is worked out here, once. If somebody sets the host's clock afterwards, the timer doesn't follow.
pub(crate) fn set_timer<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, first, period, _] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let timer = its.timer()?;
    let kernel = cx.kernel();
    let first = match First::of(first) {
        First::In(time) => kernel.moment_after(time),
        First::At(wall) => kernel.moment_on_the_wall(wall),
    };
    let period = Duration::from_millis(low_half(period).into());
    // If the counter never gets there, it never comes.
    let to = Due::new(kernel, first, period).map_or(To::Never, To::Come);
    Timer::sets(timer, &mut cx.at, to);
    Ok(())
}
/// `CancelWaitableTimer`: a handle. "It does not change the signaled state of the timer."
pub(crate) fn stop_timer<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    Timer::sets(its.timer()?, &mut cx.at, To::Stop);
    Ok(())
}
/// `SetEvent` and `ResetEvent`: a handle, and whether it's set from now on.
pub(crate) fn set_event<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, is, ..] = call.first;
    let event = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let What::Event(signal) = &event.0 else {
        return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
    };
    let is = if low_half(is) != 0 {
        Is::Set
    } else {
        Is::NotSet
    };
    signal.with(&mut cx.at, |signal, _| signal.is = is);
    Ok(())
}
/// `Sleep`: a time. If it's 0, everybody else who is ready gets a turn.
pub(crate) fn sleep<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [milliseconds, ..] = call.first;
    match Limit::of(low_half(milliseconds)) {
        Limit::Now => {
            cx.give_way();
            Ok(())
        }
        limit @ (Limit::After(_) | Limit::Never) => waits(cx, me.itself(), &[], limit).map(|_| ()),
    }
}

#[cfg(test)]
pub(crate) mod events;
#[cfg(test)]
mod tests;

//! The rules as the kernel has them: with the core's operations, its memory and its locks, and with our events and ports.
use super::{
    AYes, Answer, Begun, Calls, Cancels, Does, Has, Holds, Kinds, Record, Rest, Room, Said, Tells,
    Told, begins, cancels, ends, goes,
};
use crate::{
    budget::{Amount, Taken},
    door::{Early, says_status},
    files::Asked,
    nt::NtThread,
    pipes::Between,
    port::Place,
    threads::ThreadNr,
    waits::Waitable,
};
use carrick_kernel::{
    Cx, Kinds as OfKernel,
    operations::{
        AllOperations, Ends, Here, HowItEnds, NewOperation, NotBegun, OpNr, Operations, Pieces,
        Side,
    },
};
use carrick_mem::{Map, Pool, Pooled, Ref, Sys, TakeError, Transfer, UserRange, Vacant, as_dyn};
use carrick_nt_abi::NtStatus;
use carrick_sync::{At, AtomU64, Drain, Law, Level, Locked, ObjectL, Top, Word};
use carrick_wire::{bytes_of, must, wrong};
use core::{marker::PhantomData, ptr, sync::atomic::Ordering::Release};

/// What the rules need to know of this kernel.
pub(crate) struct Ours<S: Sys>(PhantomData<S>);
/// By this the core finds one, and by whose call it has begun.
#[derive(Clone, Copy)]
pub(crate) struct Op {
    nr: OpNr,
    does: Does,
    by: ThreadNr,
}
impl<S: Sys> Kinds for Ours<S> {
    type Block = UserRange;
    type Event = Ref<Waitable<S>>;
    type Place = Place<S>;
    type Operation = Op;
    type Numbers = Map<super::ByNumber, Op, S>;
    type Records = Map<super::ByRecord, Op, S>;
    type List = Ref<Hears<S>>;
    type Has = Locked<Has<Self>, ObjectL, S>;
}
impl<S: Sys> Law for Begun<Ours<S>> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Law for Has<Ours<S>> {
    /// The same.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl Law for AYes {
    /// The same.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// What all handles of a pipe's side have together about operations that go on.
pub(crate) struct Hears<S: Sys> {
    begun: Locked<Begun<Ours<S>>, ObjectL, S>,
    a_yes: Locked<AYes, ObjectL, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Hears<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Hears<S> {
    pub(crate) fn new(taken: Taken<S>) -> Self {
        Hears {
            begun: Locked::new(Begun::default()),
            a_yes: Locked::new(AYes::BringsAPacket),
            _taken: taken,
        }
    }
    /// `SetFileCompletionNotificationModes`. What it has said once stays (`pipe_operations.json`). The second mode is about the handle itself, and nobody
    /// is told by that here.
    ///
    /// Bare: a bit for each, as a program says it.
    pub(crate) fn has_modes<H: Level>(
        &self,
        at: &mut At<'_, H>,
        modes: u8,
    ) -> Result<(), NtStatus> {
        const NO_PACKET_AFTER_A_YES: u8 = 1;
        const NOT_THE_HANDLE: u8 = 2;
        if modes & !(NO_PACKET_AFTER_A_YES | NOT_THE_HANDLE) != 0 {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        if modes & NO_PACKET_AFTER_A_YES != 0 {
            self.a_yes.with(at, |its, _| *its = AYes::BringsNone)
        }
        Ok(())
    }
}

/// The record of one operation. The core tells it the end.
pub(crate) struct Going<S: Sys> {
    told: Told<Ours<S>>,
    /// The thread that makes the call. While that is on its way nobody else has the same word, and the hidden thread has its own from the beginning.
    ///
    /// Bare: an address that nobody looks at.
    caller: usize,
    /// What the calls that wait know of the pipe. `None` for a server that waits for somebody.
    between: Option<Ref<Between<S>>>,
    /// Only for a read of a folder's news. It knows what has come of it, and hears of the end as this goes, also if nobody is told.
    news: Option<Ref<Asked<S>>>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Going<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        goes(&mut Locks(at), &self.told);
        // Its program has gone, and nobody knows how much it has read.
        let is_told = self.told.has.with(at, |has, _| has.is_told());
        if let Some(between) = &self.between
            && self.told.does == Does::Reads
            && !is_told
            && !wrong!(ALostReadIsForgotten)
        {
            between.may_be_read(at)
        }
    }
}
impl<S: Sys> Ends<S> for Going<S> {
    fn ends(&self, here: &mut Here<'_, '_, S>, how: HowItEnds) {
        // Whoever waits in a call counts all bytes, whichever way they went.
        if let Some(between) = &self.between
            && !wrong!(AnOperationIsNoNewsForACall)
        {
            let bytes = how.bytes as u64;
            match self.told.does {
                Does::Reads => between.are_read(here.at, bytes),
                Does::Writes => between.are_put(here.at, bytes),
                Does::Meets | Does::Watches => {}
            }
        }
        let answer = self.news.as_ref().map(|news| news.is_over(here, how));
        let is_its_call = who(here.me.word()) == self.caller;
        ends(&mut Teller { here, is_its_call }, &self.told, how, answer)
    }
}
/// Bare: an address that nobody looks at.
fn who<S: Sys>(word: &Word<S>) -> usize {
    ptr::from_ref(word).addr()
}

struct Locks<'a, 't, H: Level>(&'a mut At<'t, H>);
impl<H: Level, S: Sys> Holds<Ours<S>> for Locks<'_, '_, H> {
    fn list<R>(&mut self, list: &Ref<Hears<S>>, run: impl FnOnce(&mut Begun<Ours<S>>) -> R) -> R {
        list.begun.with(self.0, |all, _| run(all))
    }
    fn has<R>(
        &mut self,
        its: &Locked<Has<Ours<S>>, ObjectL, S>,
        run: impl FnOnce(&mut Has<Ours<S>>) -> R,
    ) -> R {
        its.with(self.0, |has, _| run(has))
    }
}
/// Whoever has found an end: the call, or the hidden thread.
struct Teller<'h, 'a, 't, S: Sys> {
    here: &'h mut Here<'a, 't, S>,
    is_its_call: bool,
}
impl<S: Sys> Holds<Ours<S>> for Teller<'_, '_, '_, S> {
    fn list<R>(&mut self, list: &Ref<Hears<S>>, run: impl FnOnce(&mut Begun<Ours<S>>) -> R) -> R {
        Locks(self.here.at).list(list, run)
    }
    fn has<R>(
        &mut self,
        its: &Locked<Has<Ours<S>>, ObjectL, S>,
        run: impl FnOnce(&mut Has<Ours<S>>) -> R,
    ) -> R {
        Locks(self.here.at).has(its, run)
    }
}
/// The status is the first word of a block, and the count is the second one.
const STATUS: usize = size_of::<u64>();
impl<S: Sys> Teller<'_, '_, '_, S> {
    /// One word. If its page has gone, the program has taken it away, and nobody can say anything there.
    ///
    /// Bare: a status or a count.
    fn puts(&mut self, to: UserRange, word: u64) {
        let mut to = Transfer::new(self.here.space, to);
        let (Ok(()) | Err(_)) = to.put_bytes(self.here.at, self.here.me, bytes_of(&word));
    }
}
impl<S: Sys> Tells<Ours<S>> for Teller<'_, '_, '_, S> {
    fn is_its_call(&self, _: ThreadNr) -> bool {
        self.is_its_call
    }
    fn count(&mut self, block: &UserRange, bytes: usize) {
        let (_, count) = must(block.split_at(STATUS), "a block has two words");
        self.puts(count, bytes as u64)
    }
    fn status(&mut self, block: &UserRange, status: NtStatus) {
        let (to, _) = must(block.split_at(STATUS), "a block has two words");
        S::U64::fence(Release);
        self.puts(to, status.as_u32().into())
    }
    fn sets(&mut self, event: &Ref<Waitable<S>>) {
        event.is_told(self.here.at)
    }
    fn brings(&mut self, place: Place<S>, record: Record, answer: Answer) -> Result<(), Place<S>> {
        let bytes = u32::try_from(answer.bytes).unwrap_or(u32::MAX);
        place.brings(self.here.at, (record.0, bytes), answer.status)
    }
}

/// A call on its way.
struct Caller<'a, 'c, S: Sys> {
    cx: &'a mut Cx<'c, S>,
    all: &'a Operations<S>,
    side: &'a Ref<Side<S>>,
}
impl<S: Sys> Caller<'_, '_, S> {
    fn tells<R>(&mut self, run: impl FnOnce(&mut Teller<'_, '_, '_, S>) -> R) -> R {
        let here = &mut self.cx.here();
        let is_its_call = true;
        run(&mut Teller { here, is_its_call })
    }
}
impl<S: Sys> Holds<Ours<S>> for Caller<'_, '_, S> {
    fn list<R>(&mut self, list: &Ref<Hears<S>>, run: impl FnOnce(&mut Begun<Ours<S>>) -> R) -> R {
        Locks(&mut self.cx.at).list(list, run)
    }
    fn has<R>(
        &mut self,
        its: &Locked<Has<Ours<S>>, ObjectL, S>,
        run: impl FnOnce(&mut Has<Ours<S>>) -> R,
    ) -> R {
        Locks(&mut self.cx.at).has(its, run)
    }
}
impl<S: Sys> Tells<Ours<S>> for Caller<'_, '_, S> {
    fn is_its_call(&self, _: ThreadNr) -> bool {
        true
    }
    fn count(&mut self, block: &UserRange, bytes: usize) {
        self.tells(|its| its.count(block, bytes))
    }
    fn status(&mut self, block: &UserRange, status: NtStatus) {
        self.tells(|its| its.status(block, status))
    }
    fn sets(&mut self, event: &Ref<Waitable<S>>) {
        self.tells(|its| its.sets(event))
    }
    fn brings(&mut self, place: Place<S>, record: Record, answer: Answer) -> Result<(), Place<S>> {
        self.tells(|its| its.brings(place, record, answer))
    }
}
impl<S: Sys> Calls<Ours<S>> for Caller<'_, '_, S> {
    type New = NewOperation<S>;
    type Refused = Early;
    fn pends(&mut self, block: &UserRange) -> Result<(), Early> {
        says_status(self.cx, *block, NtStatus::STATUS_PENDING, 0)
    }
    fn resets(&mut self, event: &Ref<Waitable<S>>) {
        event.is_new_again(&mut self.cx.at)
    }
    fn begins(&mut self, new: NewOperation<S>) -> Result<(), Early> {
        Ok(self.all.begins(&mut self.cx.here(), self.side, new)?)
    }
}
impl From<NotBegun> for Early {
    fn from(why: NotBegun) -> Early {
        match why {
            NotBegun::NoMemory
            | NotBegun::TooMany
            | NotBegun::TooManyPieces
            | NotBegun::TooManySides => NtStatus::STATUS_INSUFFICIENT_RESOURCES.into(),
            // Another thread has closed it since this call has found it.
            NotBegun::NobodyHasAHandle => NtStatus::STATUS_INVALID_HANDLE.into(),
            NotBegun::TheProgramGoes | NotBegun::Killed(_) => Early::Dying,
        }
    }
}

/// What a program wants that has looked at all of it before.
pub(crate) struct Wants<S: Sys> {
    pub(crate) does: Does,
    pub(crate) side: Ref<Side<S>>,
    pub(crate) between: Option<Ref<Between<S>>>,
    pub(crate) news: Option<Ref<Asked<S>>>,
    pub(crate) memory: UserRange,
    pub(crate) block: UserRange,
    pub(crate) record: Record,
    pub(crate) event: Option<Ref<Waitable<S>>>,
    pub(crate) place: Option<Place<S>>,
}
/// It begins, and the program hears what its call says. If it goes on, that is `STATUS_PENDING`.
#[inline(never)]
pub(crate) fn begin<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    hears: &Ref<Hears<S>>,
    wants: Wants<S>,
) -> Result<(), Early> {
    let all = cx.operations(&me.process.kind.pipes.going.operations)?;
    let (does, side) = (wants.does, wants.side.clone());
    let (its, new) = makes(cx, me, &all, hears, wants)?;
    let op = Op {
        nr: new.nr(),
        does,
        by: me.number,
    };
    let room = room(cx)?;
    let (all, side) = (&*all, &side);
    match begins(&mut Caller { cx, all, side }, &its.told, room, op, new)? {
        Said::Yes => Ok(()),
        Said::No(why) => Err(why.into()),
        Said::GoesOn => Err(NtStatus::STATUS_PENDING.into()),
    }
}
type Made<S> = (Ref<Going<S>>, NewOperation<S>);
/// Our record of it, and the core's. Each part is a function of its own, because a kernel's stack is short.
#[inline(never)]
fn makes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    all: &Operations<S>,
    hears: &Ref<Hears<S>>,
    wants: Wants<S>,
) -> Result<Made<S>, Early> {
    let memory = Pieces::one(&mut cx.at, wants.memory)?;
    let its = record(cx, me, hears, wants)?;
    if wrong!(AnOperationThatEndedCounts) {
        #[expect(clippy::mem_forget, reason = "that's the mistake")]
        core::mem::forget(its.clone())
    }
    let ends = as_dyn!(its.clone(), dyn Ends<S>);
    let new = all.operation(&mut cx.at, memory, ends)?;
    Ok((its, new))
}
/// For its place in the lists.
#[inline(never)]
fn room<S: Sys>(cx: &mut Cx<'_, S>) -> Result<Room<Ours<S>>, Early> {
    Ok(Room {
        number: Vacant::new(&mut cx.at)?,
        record: Vacant::new(&mut cx.at)?,
    })
}
#[inline(never)]
fn record<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    hears: &Ref<Hears<S>>,
    wants: Wants<S>,
) -> Result<Ref<Going<S>>, Early> {
    let amount = if wrong!(AnOperationCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    };
    let taken = me.process.session.takes(amount)?;
    let rest = Rest {
        block: wants.block,
        event: wants.event,
        place: wants.place,
        a_yes: hears.a_yes.with(&mut cx.at, |its, _| *its),
    };
    let its = Going {
        told: Told {
            does: wants.does,
            by: me.number,
            program: me.process.number,
            record: wants.record,
            list: hears.clone(),
            has: Locked::new(Has::new(rest)),
        },
        caller: who(cx.me.word()),
        between: wants.between,
        news: wants.news,
        _taken: taken,
    };
    Ok(Ref::new(
        &mut cx.at,
        &me.process.kind.pipes.going.going,
        its,
    )?)
}

/// A read that has begun, as it's before anybody has been told of its end.
#[cfg(test)]
pub(crate) fn a_read<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllGoing<S>,
    between: Ref<Between<S>>,
    [for_all, for_this]: [Taken<S>; 2],
    nowhere: UserRange,
) -> Result<Ref<Going<S>>, TakeError> {
    let list = Ref::new(&mut cx.at, &all.hears, Hears::new(for_all))?;
    let (event, place, a_yes) = (None, None, AYes::BringsNone);
    let rest = Rest {
        block: nowhere,
        event,
        place,
        a_yes,
    };
    let its = Going {
        told: Told {
            does: Does::Reads,
            by: ThreadNr::FIRST,
            program: ThreadNr::FIRST,
            record: Record(0),
            list,
            has: Locked::new(Has::new(rest)),
        },
        caller: 0,
        between: Some(between),
        news: None,
        _taken: for_this,
    };
    Ref::new(&mut cx.at, &all.going, its)
}

/// Whose operations a cancel is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    TheProgram,
    /// `CancelIo`.
    ThisThread(ThreadNr),
}
/// The places at which a handle can have operations: what it reads, what it writes, its door, and the door of a read that waits for a folder's news.
pub(crate) struct Sides<S: Sys> {
    pub(crate) reads: Option<Ref<Side<S>>>,
    pub(crate) writes: Option<Ref<Side<S>>>,
    pub(crate) door: Option<Ref<Side<S>>>,
    pub(crate) news: Option<Ref<Side<S>>>,
}
struct Canceller<'a, 'c, S: Sys> {
    cx: &'a mut Cx<'c, S>,
    all: Ref<Operations<S>>,
    sides: Sides<S>,
    whose: Whose,
}
impl<S: Sys> Holds<Ours<S>> for Canceller<'_, '_, S> {
    fn list<R>(&mut self, list: &Ref<Hears<S>>, run: impl FnOnce(&mut Begun<Ours<S>>) -> R) -> R {
        Locks(&mut self.cx.at).list(list, run)
    }
    fn has<R>(
        &mut self,
        its: &Locked<Has<Ours<S>>, ObjectL, S>,
        run: impl FnOnce(&mut Has<Ours<S>>) -> R,
    ) -> R {
        Locks(&mut self.cx.at).has(its, run)
    }
}
impl<S: Sys> Cancels<Ours<S>> for Canceller<'_, '_, S> {
    type Ends = Early;
    fn cancels(&mut self, its: Op) -> bool {
        let is_meant = match self.whose {
            Whose::TheProgram => true,
            Whose::ThisThread(nr) => its.by == nr || wrong!(CancelIoIsForAllThreads),
        };
        let side = match its.does {
            Does::Reads => &self.sides.reads,
            Does::Writes => &self.sides.writes,
            Does::Meets => &self.sides.door,
            Does::Watches => &self.sides.news,
        };
        match side {
            Some(side) if is_meant => self.all.cancels(&mut self.cx.here(), side, its.nr),
            Some(_) | None => false,
        }
    }
    fn pauses(&mut self) -> Result<(), Early> {
        self.cx.breathe().map_err(|_| Early::Dying)
    }
}
/// Whether there was one. It doesn't wait for their ends. Nobody keeps the handle's object for this, because otherwise its last handle couldn't go meanwhile.
#[inline(never)]
pub(crate) fn cancel<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (hears, sides): (Ref<Hears<S>>, Sides<S>),
    record: Option<Record>,
    whose: Whose,
) -> Result<bool, Early> {
    let all = cx.operations(&me.process.kind.pipes.going.operations)?;
    let mut who = Canceller {
        cx,
        all,
        sides,
        whose,
    };
    cancels(&mut who, &hears, me.process.number, record)
}
/// Where these come from.
pub(crate) struct AllGoing<S: Sys> {
    pub(crate) operations: AllOperations<S>,
    pub(crate) hears: Pool<Hears<S>>,
    going: Pool<Going<S>>,
}
/// At so many sides of pipes may the programs of a container have operations that go on. Each such side is a few records, so those are full first.
///
/// Bare: a count.
const MOST_SIDES: usize = 65_536;
impl<S: Sys> AllGoing<S> {
    #[expect(
        clippy::large_stack_frames,
        reason = "once, before any program runs: a kernel that uses too much of a stack doesn't pass its audit"
    )]
    pub(crate) fn new(from: &OfKernel<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(AllGoing {
            operations: AllOperations::new(at, from.rests(), MOST_SIDES)?,
            hears: const { Pool::new::<S>() },
            going: const { Pool::new::<S>() },
        })
    }
}

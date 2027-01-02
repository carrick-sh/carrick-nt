//! `CreatePipe`: two handles, and the core's pipe between them. Also what `CancelIoEx` and `CloseHandle` mean for such a handle.
//!
//! **Each end does one thing at a time.** A second read or write of the same end waits for the first, also by a copy of its handle
//! (`pipe_edges-writers.json`, `pipe_edges-readers.json`). So nobody passes anybody in the core's pipe, and two long writes don't mix.
//!
//! A call has its end's *turn*, a state that somebody has and no lock: its thread may be suspended in the middle, and holds no lock then. In its turn
//! it goes on step by step, and before each step it asks [`call`] whether it still should. **Nobody has two locks here at once.** Whoever cancels
//! marks the call first, and only then tells its thread. The thread takes that alert, then looks at the mark, and then sleeps.
use crate::{
    budget::{Amount, Taken},
    door::{Early, not_copied},
    files,
    going_on::{
        Record,
        ours::{AllGoing, Whose, cancel as cancel_operations},
    },
    nt::NtThread,
    objects::{Object, Room},
    pipe_names::{Door, Gated, Inside, Server, Side},
    regs::{AskedRegs, Call, NtRegs},
    stops::{Over, Stops},
    threads::ThreadNr,
};
use by_thread::{Where, is_at};
use carrick_arch::{Arch, PAGE, Pages};
use carrick_kernel::{
    Cx, Kinds, StreamEnd, Thread, lookout,
    operations::{AllOperations, Side as OpSide},
    pipe::{Awaits, Begins, Counts, End, Pipe, Pipes, Reader, There, Writer},
};
use carrick_mem::{AccessError, Held, Pool, Pooled, Ref, Sys, TakeError, Transfer, UserRange};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_sync::{
    At, Drain, Ended, Gate, Law, Level, Locked, ObjectL, State, Top, Until, wait_any,
};
use carrick_wire::{low_half, must, stop, wrong};
use core::pin::pin;

pub(crate) mod by_thread;
mod call;
pub(crate) mod going;
pub(crate) use call::By;
use call::{Calls, Cancels, How, In, Next, NextOfAFlush, Writes};
#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;

/// Whether a call has an end's turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    Free,
    Taken,
}
impl State for Turn {
    type Shared = ();
    type Want = ();
    type Got = ();
    const NAME: &'static str = "a turn at a pipe's end";
    /// First come, first served. So each hold looks at one of those who wait, however many they are.
    const FIFO: bool = true;
    fn ready(&self, _: &(), _: &()) -> bool {
        *self == Turn::Free
    }
    fn take(&mut self, _: &(), _: &()) {
        *self = Turn::Taken
    }
}

struct HasEnded(Option<How>);
impl State for HasEnded {
    type Shared = ();
    type Want = ();
    type Got = How;
    const NAME: &'static str = "the end of a call";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.0.is_some()
    }
    fn take(&mut self, _: &(), _: &()) -> How {
        must(self.0, "it's ready")
    }
}
/// Where somebody hears how a call has ended. Whoever waits for that makes it, and it stays also if the end is busy with the next call by then.
pub(crate) struct Ending<S: Sys>(Gate<HasEnded, ObjectL, S>);
impl<S: Sys> Pooled for Ending<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}

struct Written<S: Sys>(Writes<Ref<Thread<S>>, Ref<Ending<S>>>);
impl<S: Sys> State for Written<S> {
    type Shared = ();
    type Want = ();
    type Got = ();
    const NAME: &'static str = "a write whose bytes are in the pipe";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.0.is_over() || self.0.is_unsure() || self.0.calls.is_cancelled()
    }
    fn take(&mut self, _: &(), _: &()) {}
}
struct Read<S: Sys>(Calls<Ref<Thread<S>>, Ref<Ending<S>>>);
impl<S: Sys> Law for Read<S> {
    /// Nobody waits for it: a read sleeps in the core's pipe.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}

/// What both ends know.
pub(crate) struct Between<S: Sys> {
    writing: Gate<Turn, ObjectL, S>,
    reading: Gate<Turn, ObjectL, S>,
    written: Gate<Written<S>, ObjectL, S>,
    read: Locked<Read<S>, ObjectL, S>,
    /// What the pipe keeps for itself ([`Size::kept`]). It counts for the container whose program has made it, until both ends have gone.
    _kept: Held<S>,
    /// For this and for both ends.
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Between<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
/// All handles for reading from one pipe.
pub(crate) struct ReadEnd<S: Sys> {
    between: Ref<Between<S>>,
    pipe: Reader<S>,
    /// For what goes on after its call. `None` for a pipe without a name, where nothing does.
    side: Option<Ref<OpSide<S>>>,
}
impl<S: Sys> Pooled for ReadEnd<S> {
    /// First our own state, because a write that the core's pipe wakes looks there.
    fn last(&mut self, at: &mut At<'_, Drain>) {
        (self.between.written).with(at, |its, _| its.0.nobody_reads());
        match self.side.take() {
            // What waits there is over, and then the side closes the pipe's end by itself.
            Some(side) => OpSide::the_last_handle_goes(side, at),
            None => self.pipe.close(at),
        }
    }
}
/// All handles for writing to one.
pub(crate) struct WriteEnd<S: Sys> {
    between: Ref<Between<S>>,
    pipe: Writer<S>,
    /// As above.
    side: Option<Ref<OpSide<S>>>,
}
impl<S: Sys> Pooled for WriteEnd<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        match self.side.take() {
            Some(side) => OpSide::the_last_handle_goes(side, at),
            None => self.pipe.close(at),
        }
    }
}

impl<S: Sys> Between<S> {
    /// An operation that goes on by itself has read so many. A write that waits in its call may be over by that.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn are_read<H: Level>(&self, at: &mut At<'_, H>, bytes: u64) {
        self.written.with(at, |its, _| its.0.are_read(bytes))
    }
    /// One that reads has gone with its program, and nobody was told of its end. Whoever waits in a call has to count anew.
    pub(crate) fn may_be_read<H: Level>(&self, at: &mut At<'_, H>) {
        self.written.with(at, |its, _| its.0.may_be_read())
    }
    /// The same as [`are_read`](Self::are_read) for what one has written.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn are_put<H: Level>(&self, at: &mut At<'_, H>, bytes: u64) {
        self.written.with(at, |its, _| its.0.are_put(bytes))
    }
}
impl<S: Sys> ReadEnd<S> {
    pub(crate) fn side(&self) -> Option<&Ref<OpSide<S>>> {
        self.side.as_ref()
    }
    pub(crate) fn between(&self) -> &Ref<Between<S>> {
        &self.between
    }
    /// How many bytes are there to read.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn bytes(&self, cx: &mut Cx<'_, S>, mine: &Stops<S>) -> Result<u64, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        bytes_in(cx, mine, self.pipe.pipe())
    }
    /// Nobody writes any more. Bytes may still be there.
    pub(crate) fn is_broken<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        self.pipe.look(at).others_gone
    }
}
/// Bare: a count of bytes.
fn bytes_in<S: Sys>(cx: &mut Cx<'_, S>, mine: &Stops<S>, pipe: &Pipe<S>) -> Result<u64, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let there = mine.waits(cx, Until::default(), |cx, _| pipe.bytes(&mut cx.at, &cx.me));
    match there {
        Ok(bytes) => Ok(bytes as u64),
        Err(Over::Time | Over::Dying) => Err(Early::Dying),
    }
}
impl<S: Sys> WriteEnd<S> {
    pub(crate) fn side(&self) -> Option<&Ref<OpSide<S>>> {
        self.side.as_ref()
    }
    pub(crate) fn between(&self) -> &Ref<Between<S>> {
        &self.between
    }
    /// How many bytes nobody has read yet.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn bytes(&self, cx: &mut Cx<'_, S>, mine: &Stops<S>) -> Result<u64, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        bytes_in(cx, mine, self.pipe.pipe())
    }
    /// Nobody reads any more.
    pub(crate) fn is_broken<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        self.pipe.look(at).others_gone
    }
}

/// Where all of these come from.
pub(crate) struct AllPipes<S: Sys> {
    pub(crate) pipes: Pipes<S>,
    between: Pool<Between<S>>,
    readers: Pool<ReadEnd<S>>,
    writers: Pool<WriteEnd<S>>,
    endings: Pool<Ending<S>>,
    pub(crate) sides: Pool<Side<S>>,
    pub(crate) doors: Pool<Door<S>>,
    pub(crate) insides: Pool<Inside<S>>,
    pub(crate) servers: Pool<Server<S>>,
    pub(crate) gates: Pool<Gated<S>>,
    pub(crate) going: AllGoing<S>,
}
impl<S: Sys> AllPipes<S> {
    #[expect(
        clippy::large_stack_frames,
        reason = "once, before any program runs: a kernel that uses too much of a stack doesn't pass its audit"
    )]
    pub(crate) fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Self::with(AllGoing::new(kinds, at)?))
    }
    #[expect(
        clippy::large_stack_frames,
        reason = "once, before any program runs: a kernel that uses too much of a stack doesn't pass its audit"
    )]
    fn with(going: AllGoing<S>) -> Self {
        AllPipes {
            going,
            pipes: Pipes::default(),
            between: const { Pool::new::<S>() },
            readers: const { Pool::new::<S>() },
            writers: const { Pool::new::<S>() },
            endings: const { Pool::new::<S>() },
            sides: const { Pool::new::<S>() },
            doors: const { Pool::new::<S>() },
            insides: const { Pool::new::<S>() },
            servers: const { Pool::new::<S>() },
            gates: const { Pool::new::<S>() },
        }
    }
    fn ending(&'static self, cx: &mut Cx<'_, S>) -> Result<Ref<Ending<S>>, Early> {
        let its = Ending(Gate::new(HasEnded(None)));
        Ok(Ref::new(&mut cx.at, &self.endings, its)?)
    }
}

/// How many bytes may be left to read as a write ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Size(Pages, u64);
impl Size {
    /// What a pipe without a size has (`pipe_rules.json`).
    const USUAL: u64 = PAGE as u64;
    /// Windows takes any size (`pipe_edges.json`). A pipe with less than its size would hold up a write that goes through on Windows, and nobody would
    /// know why. So a larger one is refused.
    const MOST: Pages = Pages(256);
    /// What one page of the pipe needs in the core's list. `tests.rs` compares it with what is really taken.
    ///
    /// Bare: a count of bytes.
    const A_PLACE: usize = 32;
    /// Bare: a count of bytes, as the program has written it.
    pub(crate) fn of(bytes: u64) -> Option<Size> {
        let bytes = if bytes == 0 { Size::USUAL } else { bytes };
        let pages = Pages(usize::try_from(bytes.div_ceil(PAGE as u64)).ok()?);
        if wrong!(ALargePipeHasLess) {
            return Some(Size(pages.min(Size::MOST), bytes));
        }
        (pages <= Size::MOST).then_some(Size(pages, bytes))
    }
    /// Bare: a count of bytes, as the program wants it.
    pub(crate) fn bytes(self) -> u64 {
        self.1
    }
    /// So many that a full pipe always has more than the size in it.
    ///
    /// Each write fills the last page, if its odd bytes fit there, and every new page but the last. So two neighbours always have more than a page's bytes
    /// together, but for the first page, which may be partly read. That one has a byte, and `n` pairs come after it.
    fn room(self) -> Pages {
        if wrong!(APipeHasOnlyItsPages) {
            return self.0;
        }
        Pages(self.0.0.saturating_mul(2).saturating_add(1))
    }
    /// What it needs beside its bytes: the core's list of its pages, and one page for everything small, such as its two ends.
    fn kept(self) -> Pages {
        if wrong!(APipeKeepsPagesForNobody) {
            return Pages(0);
        }
        let list = self.room().0.saturating_mul(Size::A_PLACE);
        // The core takes frames that lie side by side, and those come in powers of two.
        let list = list.div_ceil(PAGE).next_power_of_two();
        Pages(list.saturating_add(1))
    }
}

/// The two ends of one pipe.
pub(crate) type BothEnds<S> = (Ref<ReadEnd<S>>, Ref<WriteEnd<S>>);
/// What both ends know, and each of them.
pub(crate) const A_PIPE: Amount = Amount::of(3);
/// `CreatePipe`: how large. It gives back the reading end's handle, and the writing end's.
pub(crate) fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [size, ..] = call.first;
    let size = Size::of(size).ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES)?;
    let session = &me.process.session;
    let among = &session.records;
    let rooms = [Room::new(&mut cx.at, among)?, Room::new(&mut cx.at, among)?];
    let taken = session.takes(if wrong!(APipeCountsForNobody) {
        Amount::NONE
    } else {
        A_PIPE
    })?;
    let (reads, writes) = new(cx, &me.process.kind.pipes, size, taken, None)?;
    let (reads, writes) = (Object::ReadEnd(reads), Object::WriteEnd(writes));
    let [first, second] = rooms;
    let handles = me.process.handles.with(&mut cx.at, |all, _| {
        let reads = all.add(first, reads)?;
        match all.add(second, writes) {
            Ok(writes) => Ok([reads, writes]),
            Err(why) => all.take(reads).and(Err(why)),
        }
    })?;
    cx.regs().gives(handles.map(NtHandle::as_u64));
    Ok(())
}
#[inline(never)]
pub(crate) fn new<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    size: Size,
    taken: Taken<S>,
    operations: Option<&'static AllOperations<S>>,
) -> Result<BothEnds<S>, Early> {
    let by = cx.process().container().tally().clone();
    let (reader, writer) = all.pipes.open(&mut cx.at, size.room(), &by)?;
    let mut kept = Held::nothing(by);
    kept.more(size.kept());
    let between = Between {
        writing: Gate::new(Turn::Free),
        reading: Gate::new(Turn::Free),
        written: Gate::new(Written(Writes::new(size.1))),
        read: Locked::new(Read(Calls::new())),
        _kept: kept,
        _taken: taken,
    };
    let between = Ref::new(&mut cx.at, &all.between, between)?;
    let (mut read_side, mut write_side) = (None, None);
    if let Some(all) = operations {
        read_side = Some(OpSide::reads(&mut cx.at, all, &reader)?);
        write_side = Some(OpSide::writes(&mut cx.at, all, &writer)?);
    }
    let reads = ReadEnd {
        between: between.clone(),
        pipe: reader,
        side: read_side,
    };
    let writes = WriteEnd {
        between,
        pipe: writer,
        side: write_side,
    };
    let reads = Ref::new(&mut cx.at, &all.readers, reads)?;
    let writes = Ref::new(&mut cx.at, &all.writers, writes)?;
    Ok((reads, writes))
}

/// Waits until it's this call's turn.
fn takes<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    turn: &Gate<Turn, ObjectL, S>,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let taken = mine.waits(cx, Until::default(), |cx, until| {
        turn.wait(&mut cx.at, &cx.me, (), until)
    });
    // It has no deadline.
    taken.map_err(|_: Over| Early::Dying)
}
/// The call has ended. Whoever waits for that hears it before the next call begins.
///
/// **A thread always gets here from the hold in which its call has ended.** It sees a kill or a suspension only where it sleeps, or on its way back to
/// the program, and between the two it does neither. So whoever waits for the end hears of it, however long this thread stands still afterwards. In
/// the model this step is `Tells`.
fn gives_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    turn: &Gate<Turn, ObjectL, S>,
    heard: Option<Ref<Ending<S>>>,
    how: How,
) {
    if let Some(place) = heard {
        place.0.with(&mut cx.at, |its, _| its.0 = Some(how))
    }
    turn.with(&mut cx.at, |its, _| *its = Turn::Free)
}
/// Why the pipe gave nothing, or took nothing.
fn failed<S: Sys>(cx: &mut Cx<'_, S>, why: End) -> Early {
    match why {
        End::Ended(StreamEnd::Fault) => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        End::Ended(StreamEnd::NoMemory) => not_copied(cx, AccessError::NoMemory),
        End::NoPage => NtStatus::STATUS_INSUFFICIENT_RESOURCES.into(),
        End::Ended(StreamEnd::Ended(_) | StreamEnd::Host(_)) => Early::Dying,
        End::Done | End::Pause | End::WouldWait | End::NobodyReads | End::NobodyWrites => {
            stop("a pipe's call has failed without a reason")
        }
    }
}

/// How a step of a call came out.
enum Step<S: Sys> {
    GoesOn,
    /// Others should have this CPU for once.
    Pauses,
    Over(How, Option<Ref<Ending<S>>>),
    Failed(End),
}
/// A write's bytes.
struct Rest {
    all: UserRange,
    left: UserRange,
    how_far: In,
}
impl Rest {
    /// Bare: a count of bytes.
    fn put(&self) -> u64 {
        self.all.len().saturating_sub(self.left.len()) as u64
    }
}
/// `NtWriteFile` to such a pipe. All of it is written, or it says why not. What has gone in before stays there, and Windows takes it out again
/// (`docs/windows.md`).
pub(crate) fn write<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    end: &WriteEnd<S>,
    handle: NtHandle,
    data: UserRange,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let (between, mine) = (&*end.between, me.stops());
    takes(cx, mine, &between.writing)?;
    let (who, by) = (cx.thread().clone(), me.by(handle));
    let len = data.len() as u64;
    let begins = (between.written).with(&mut cx.at, |its, _| its.0.begins(who, by, len));
    if !begins {
        gives_on(cx, &between.writing, None, How::OthersGone);
        return Err(NtStatus::STATUS_PIPE_CLOSING.into());
    }
    let mut rest = Rest {
        all: data,
        left: data,
        how_far: if data.is_empty() { In::All } else { In::Some },
    };
    let why = loop {
        let step = mine.waits(cx, Until::default(), |cx, until| {
            writes_on(cx, end, &mut rest, until)
        });
        match step {
            Ok(Step::GoesOn) => {}
            Ok(Step::Pauses) => {
                if cx.breathe().is_err() {
                    break Early::Dying;
                }
            }
            Ok(Step::Over(how, heard)) => {
                gives_on(cx, &between.writing, heard, how);
                return match how {
                    How::Done => Ok(()),
                    How::Cancelled => Err(NtStatus::STATUS_CANCELLED.into()),
                    How::OthersGone | How::CutOff => Err(NtStatus::STATUS_PIPE_BROKEN.into()),
                };
            }
            Ok(Step::Failed(why)) => break failed(cx, why),
            Err(Over::Time | Over::Dying) => break Early::Dying,
        }
    };
    let (how, put) = (How::CutOff, rest.put());
    let heard = (between.written).with(&mut cx.at, |its, _| its.0.ends(how, put));
    gives_on(cx, &between.writing, heard, how);
    Err(why)
}
#[inline(never)]
fn writes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    end: &WriteEnd<S>,
    rest: &mut Rest,
    until: Until,
) -> Result<Step<S>, Ended> {
    let (written, put) = (&end.between.written, rest.put());
    let next = written.with(&mut cx.at, |its, _| its.0.goes_on(rest.how_far, put));
    let may_wait = match next {
        Next::Over(how, heard) => return Ok(Step::Over(how, heard)),
        Next::Waits => {
            written.wait(&mut cx.at, &cx.me, (), until)?;
            return Ok(Step::GoesOn);
        }
        Next::Counts => {
            let left = end.pipe.pipe().bytes(&mut cx.at, &cx.me);
            written.with(&mut cx.at, |its, _| match left {
                Ok(left) => its.0.has_counted(put, left as u64),
                Err(_) => its.0.may_be_read(),
            });
            return left.map(|_| Step::GoesOn);
        }
        Next::Puts => Some(until),
        Next::PutsAtOnce => None,
    };
    let mut from = Transfer::new(&cx.space, rest.left);
    // Nobody else writes there, so nobody is passed. What is left may go into the last page.
    let moved = (end.pipe).write(&mut cx.at, &cx.me, &mut from, Begins::New, |_| may_wait);
    rest.left = must(rest.left.split_at(moved.bytes), "no more than there was").1;
    if rest.left.is_empty() {
        rest.how_far = In::All
    }
    match moved.end {
        // If nobody reads, that was said in our own state before.
        End::Done | End::NobodyReads => Ok(Step::GoesOn),
        End::Pause => Ok(Step::Pauses),
        End::WouldWait => {
            rest.how_far = In::NoRoom;
            Ok(Step::GoesOn)
        }
        End::Ended(StreamEnd::Ended(why)) => Err(why),
        why @ (End::NobodyWrites | End::NoPage | End::Ended(_)) => Ok(Step::Failed(why)),
    }
}

/// `FlushFileBuffers`: until the other side has read all that is in the pipe. It has the writers' turn meanwhile.
///
/// Microsoft's page asks for the right to write. A [file](files::flush) has rules of its own. For whatever else has bytes nobody has written it.
pub(crate) fn flush<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let object = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    let end = match &object {
        Object::WriteEnd(end) => end.clone(),
        Object::Named(its) if its.listens(&mut cx.at) => return Err(Early::Unwritten),
        Object::Named(its) => its.writes().ok_or(NtStatus::STATUS_ACCESS_DENIED)?.clone(),
        Object::File(file) => return files::flush(cx, me, file),
        Object::ReadEnd(_) => return Err(NtStatus::STATUS_ACCESS_DENIED.into()),
        Object::Input(_) | Object::Output(_) | Object::Nothing(_) => {
            return Err(NtStatus::STATUS_INVALID_DEVICE_REQUEST.into());
        }
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into()),
    };
    // This call keeps the end, and not the whole side. So the last handle of the side can go meanwhile.
    drop(object);
    is_at(cx, me, Where::Writes(end.clone()), |cx| {
        flushes(cx, me, &end, handle)
    })
}
fn flushes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    end: &WriteEnd<S>,
    handle: NtHandle,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let (between, mine) = (&*end.between, me.stops());
    takes(cx, mine, &between.writing)?;
    let (who, by) = (cx.thread().clone(), me.by(handle));
    (between.written).with(&mut cx.at, |its, _| its.0.begins_to_flush(who, by));
    let mut left = None;
    let over = mine.waits(cx, Until::default(), |cx, until| {
        flushes_on(cx, end, &mut left, until)
    });
    let (how, heard) = over.unwrap_or_else(|_: Over| {
        let how = How::CutOff;
        let heard = (between.written).with(&mut cx.at, |its, _| its.0.ends(how, 0));
        (how, heard)
    });
    gives_on(cx, &between.writing, heard, how);
    match how {
        How::Done => Ok(()),
        How::Cancelled => Err(NtStatus::STATUS_CANCELLED.into()),
        How::OthersGone => Err(NtStatus::STATUS_PIPE_BROKEN.into()),
        How::CutOff => Err(Early::Dying),
    }
}
/// Where the end of a call is told, if somebody waits for that.
type Heard<S> = Option<Ref<Ending<S>>>;
/// Bare: `left` counts bytes.
fn flushes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    end: &WriteEnd<S>,
    left: &mut Option<u64>,
    until: Until,
) -> Result<(How, Heard<S>), Ended> {
    let written = &end.between.written;
    loop {
        let counted = left.take();
        match written.with(&mut cx.at, |its, _| its.0.flushes_on(counted)) {
            NextOfAFlush::Over(how, heard) => return Ok((how, heard)),
            NextOfAFlush::Waits => written.wait(&mut cx.at, &cx.me, (), until)?,
            NextOfAFlush::Counts => *left = Some(end.pipe.pipe().bytes(&mut cx.at, &cx.me)? as u64),
        }
    }
}

/// `NtReadFile` from such a pipe: what is there, but no more than there is room for. If nothing is there it waits, also if there is no room for any.
///
/// Bare: a count of bytes.
pub(crate) fn read<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    end: &ReadEnd<S>,
    handle: NtHandle,
    room: UserRange,
) -> Result<usize, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let (between, mine) = (&*end.between, me.stops());
    takes(cx, mine, &between.reading)?;
    let (who, by) = (cx.thread().clone(), me.by(handle));
    (between.read).with(&mut cx.at, |its, _| its.0.begins(who, by));
    let mut got = 0;
    let step = mine.waits(cx, Until::default(), |cx, until| {
        reads_on(cx, end, room, &mut got, until)
    });
    let (how, answer) = match step {
        Ok(Step::Over(How::Done, _)) => (How::Done, Ok(got)),
        Ok(Step::Over(How::Cancelled, _)) => {
            (How::Cancelled, Err(NtStatus::STATUS_CANCELLED.into()))
        }
        Ok(Step::Over(How::OthersGone | How::CutOff, _)) => {
            (How::OthersGone, Err(NtStatus::STATUS_PIPE_BROKEN.into()))
        }
        Ok(Step::Failed(why)) => (How::CutOff, Err(failed(cx, why))),
        Ok(Step::GoesOn | Step::Pauses) => stop("a read has several steps"),
        Err(Over::Time | Over::Dying) => (How::CutOff, Err(Early::Dying)),
    };
    // Whatever has come out of the pipe makes room, also if the read has failed behind it.
    let bytes = got as u64;
    (between.written).with(&mut cx.at, |its, _| its.0.are_read(bytes));
    let heard = between.read.with(&mut cx.at, |its, _| its.0.ends());
    gives_on(cx, &between.reading, heard, how);
    answer
}
/// Bare: `got` counts bytes.
#[inline(never)]
fn reads_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    end: &ReadEnd<S>,
    room: UserRange,
    got: &mut usize,
    until: Until,
) -> Result<Step<S>, Ended> {
    let is_cancelled = (end.between.read).with(&mut cx.at, |its, _| its.0.is_cancelled());
    if is_cancelled {
        return Ok(Step::Over(How::Cancelled, None));
    }
    if room.is_empty() {
        let awaits = Awaits::new(Counts::All, lookout::Awaits::Something);
        let watch = pin!(end.pipe.watch(&cx.me, awaits));
        let watch = watch.as_ref();
        wait_any(&mut cx.at, &cx.me, &[watch], until)?;
        let how = match must(watch.got(), "it has won").there {
            There::Something => How::Done,
            There::Nothing => How::OthersGone,
        };
        return Ok(Step::Over(how, None));
    }
    let mut to = Transfer::new(&cx.space, room);
    let moved = (end.pipe).read(&mut cx.at, &cx.me, &mut to, Begins::New, |_| Some(until));
    *got = moved.bytes;
    match moved.end {
        End::Done => Ok(Step::Over(How::Done, None)),
        End::NobodyWrites => Ok(Step::Over(How::OthersGone, None)),
        End::Ended(StreamEnd::Ended(why)) => Err(why),
        why @ (End::Pause | End::WouldWait | End::NobodyReads | End::NoPage | End::Ended(_)) => {
            Ok(Step::Failed(why))
        }
    }
}

/// The ends behind a handle. A side of a pipe with a name can have both.
struct Ends<S: Sys> {
    reads: Option<Ref<ReadEnd<S>>>,
    writes: Option<Ref<WriteEnd<S>>>,
}
impl<S: Sys> Ends<S> {
    fn of(its: &Object<S>) -> Ends<S> {
        let (reads, writes) = match its {
            Object::ReadEnd(end) => (Some(end), None),
            Object::WriteEnd(end) => (None, Some(end)),
            Object::Named(its) if wrong!(ASideIsOneEnd) => (its.ends().0, None),
            Object::Named(its) => its.ends(),
            Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::Port(_)
            | Object::Socket(_)
            | Object::Job(_)
            | Object::File(_)
            | Object::Nothing(_) => (None, None),
        };
        Ends {
            reads: reads.cloned(),
            writes: writes.cloned(),
        }
    }
}
/// `CancelIoEx` without a record: the calls that the handle's ends are busy with, whichever of this program's handles they came by. Another program's call goes on. One that only waits for its turn goes on
/// (`pipe_cancels.json`). It comes back once each of them has ended.
pub(crate) fn cancel<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, record, only_mine, _] = call.first;
    let handle = NtHandle::from_raw(handle);
    let nothing = NtStatus::STATUS_NOT_FOUND;
    let object = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    if low_half(only_mine) != 0 {
        let whose = Whose::ThisThread(me.number);
        return match cancels_what_goes_on(cx, me, object, None, whose) {
            // `CancelIo` says yes also if there was nothing (`pipe_operations.json`).
            Err(Early::Refused(NtStatus::STATUS_NOT_FOUND)) => Ok(()),
            other => other,
        };
    }
    if record != 0 {
        let record = Some(Record(record));
        return cancels_what_goes_on(cx, me, object, record, Whose::TheProgram);
    }
    let mut is_one = false;
    if let Object::Named(its) = &object
        && its.handled().goes_on
    {
        let its = (its.hears().clone(), its.sides());
        is_one = cancel_operations(cx, me, its, None, Whose::TheProgram)?
    }
    if let Object::File(its) = &object
        && its.goes_on()
    {
        return cancels_what_goes_on(cx, me, object, None, Whose::TheProgram);
    }
    match &object {
        Object::Named(its) if is_one && its.listens(&mut cx.at) => return Ok(()),
        // Somebody may wait at its door, and nobody can end that yet.
        Object::Named(its) if its.listens(&mut cx.at) => return Err(Early::Unwritten),
        Object::ReadEnd(_) | Object::WriteEnd(_) | Object::Named(_) => {}
        // Nobody else can wait for what a thread does with one of these.
        Object::File(_) | Object::Nothing(_) => return Err(nothing.into()),
        // A read of a program's input may well wait, and nobody can end that yet.
        Object::Input(_) | Object::Output(_) => return Err(Early::Unwritten),
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    }
    let ends = Ends::of(&object);
    // Otherwise nobody would hear that the last handle has gone, for as long as this call waits.
    let kept = wrong!(ACancelKeepsItsObject).then_some(object);
    let its = cancels_at(
        cx,
        me.stops(),
        &me.process.kind.pipes,
        me.process.number,
        ends,
    );
    drop(kept);
    match its {
        Err(Early::Refused(NtStatus::STATUS_NOT_FOUND)) if is_one => Ok(()),
        other => other,
    }
}
/// `CancelIoEx` with a record, and `CancelIo`. They are only for what goes on after its call.
fn cancels_what_goes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    object: Object<S>,
    record: Option<Record>,
    whose: Whose,
) -> Result<(), Early> {
    let is_one = match object {
        Object::Named(its) if its.handled().goes_on => {
            let sides = (its.hears().clone(), its.sides());
            drop(its);
            cancel_operations(cx, me, sides, record, whose)?
        }
        Object::File(its) if its.goes_on() => {
            let listens = its.if_it_listens(&mut cx.at);
            drop(its);
            match listens {
                Some(its) => {
                    let sides = (its.hears.clone(), its.sides(&mut cx.at));
                    cancel_operations(cx, me, sides, record, whose)?
                }
                None => false,
            }
        }
        // Nothing goes on there.
        Object::Named(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::File(_)
        | Object::Nothing(_) => false,
        Object::Input(_) | Object::Output(_) => return Err(Early::Unwritten),
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    if is_one {
        Ok(())
    } else {
        Err(NtStatus::STATUS_NOT_FOUND.into())
    }
}
/// It has the ends no more while it waits.
fn cancels_at<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    all: &'static AllPipes<S>,
    program: ThreadNr,
    ends: Ends<S>,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let asked = marks(cx, all, program, &ends)?;
    drop(ends);
    // Each thread is told before this one waits for any of them: that can take as long as somebody is suspended, and this one may be ended.
    for (nth, (who, _)) in asked.iter().flatten().enumerate() {
        let is_told = nth == 0 || !wrong!(ACancelTellsOnlyTheFirst);
        if is_told && !wrong!(ACancelTellsNobody) {
            Stops::looks_again(&mut cx.at, who)
        }
    }
    let mut is_one = false;
    for (_, place) in asked.into_iter().flatten() {
        is_one |= match hears(cx, mine, &place)? {
            How::Cancelled => true,
            How::Done | How::OthersGone | How::CutOff => false,
        }
    }
    if is_one {
        Ok(())
    } else {
        Err(NtStatus::STATUS_NOT_FOUND.into())
    }
}
type Asked<S> = (Ref<Thread<S>>, Ref<Ending<S>>);
/// Marks what the program has going on at these ends, and gives back whom to tell, and where to wait for the end of each.
///
/// The places to wait at come first. Without memory for them nothing is marked: nobody would tell a thread whose call is, and it would sleep on.
#[inline(never)]
fn marks<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    program: ThreadNr,
    Ends { reads, writes }: &Ends<S>,
) -> Result<[Option<Asked<S>>; 2], Early> {
    let mut for_the_write = None;
    if writes.is_some() && !wrong!(AReadIsMarkedBeforeThereIsRoom) {
        for_the_write = Some(all.ending(cx)?)
    }
    let read = match reads {
        Some(end) => {
            let place = all.ending(cx)?;
            marks_read(cx, program, end, place)
        }
        None => Cancels::Nothing,
    };
    let written = match (writes, for_the_write) {
        (Some(end), place) => {
            let place = match place {
                Some(place) => place,
                None => all.ending(cx)?,
            };
            (end.between.written).with(&mut cx.at, |its, _| its.0.cancels(program, place))
        }
        (None, _) => Cancels::Nothing,
    };
    Ok([read, written].map(|its| match its {
        Cancels::Asked(who, place) => Some((who, place)),
        Cancels::Nothing => None,
    }))
}
fn marks_read<S: Sys>(
    cx: &mut Cx<'_, S>,
    program: ThreadNr,
    end: &ReadEnd<S>,
    place: Ref<Ending<S>>,
) -> Cancels<Ref<Thread<S>>, Ref<Ending<S>>> {
    let read = &end.between.read;
    let now = read.with(&mut cx.at, |its, _| {
        (its.0.number(program), its.0.is_cancelled())
    });
    let (Some(number), is_cancelled) = now else {
        return Cancels::Nothing;
    };
    // Nobody else can take what is there. So this read will end by itself, also if its thread is suspended (`pipe_stops.json`).
    let seen = end.pipe.look(&mut cx.at);
    let ends_anyway = seen.there == There::Something || seen.others_gone;
    if ends_anyway && !is_cancelled && !wrong!(ACancelWaitsForBytes) {
        return Cancels::Nothing;
    }
    read.with(&mut cx.at, |its, _| its.0.cancels(number, place))
}
fn hears<S: Sys>(cx: &mut Cx<'_, S>, mine: &Stops<S>, place: &Ending<S>) -> Result<How, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let how = mine.waits(cx, Until::default(), |cx, until| {
        place.0.wait(&mut cx.at, &cx.me, (), until)
    });
    how.map_err(|_: Over| Early::Dying)
}

/// `NtClose`: from now on it's nobody's handle. If an end of a pipe is busy with a call of this program that came by this very handle, whoever closes it waits until that is over
/// (`pipe_rules-close.json`).
pub(crate) fn close<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    handle: NtHandle,
) -> Result<Object<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let handles = &me.process.handles;
    // Places to wait at come first. Without memory for them, the handle stays.
    let now = Ends::of(&handles.with(&mut cx.at, |all, _| all.get(handle))?);
    let all = &me.process.kind.pipes;
    let read = now.reads.map(|_| all.ending(cx)).transpose()?;
    let written = now.writes.map(|_| all.ending(cx)).transpose()?;
    let object = me.process.takes_back(&mut cx.at, handle)?;
    let by = me.by(handle);
    // Another thread may have closed it meanwhile, and got it again for something else. Then nobody waits here.
    let Ends { reads, writes } = Ends::of(&object);
    let read = reads.zip(read).and_then(|(end, place)| {
        (end.between.read).with(&mut cx.at, |its, _| its.0.closes(by, place))
    });
    let written = writes.zip(written).and_then(|(end, place)| {
        (end.between.written).with(&mut cx.at, |its, _| its.0.calls.closes(by, place))
    });
    for place in [read, written].into_iter().flatten() {
        hears(cx, me.stops(), &place)?;
    }
    Ok(object)
}

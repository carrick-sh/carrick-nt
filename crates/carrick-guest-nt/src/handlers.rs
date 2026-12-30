//! The handlers that a program has set for its exceptions, in the order in which they want to be asked.
//!
//! **The kernel only keeps them in order, and calls nobody.** They are here because all threads of a program share them: each call is one short
//! hold, so no thread ever has the lists while it runs the program's code. Our `ntdll` asks for one handler after the other
//! (`carrick_nt_user::dispatch`).
use crate::{
    budget::{Amount, Taken},
    door::Early,
    nt::NtThread,
    regs::{Call, NtRegs},
    threads::Ending,
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Map, Sys, Vacant};
use carrick_nt_abi::{End, GuestVa, List, NtStatus, Turn};
use carrick_sync::{At, Law, Level};
use carrick_wire::{check, low_half, wrong};
use core::mem;

/// One that a program has set.
struct Handler<S: Sys> {
    at: GuestVa,
    _taken: Taken<S>,
}
type All<S> = Map<Turn, Handler<S>, S>;
/// Memory for one more.
type Room<S> = Vacant<Turn, Handler<S>, S>;
/// One that nobody asks any more, and its memory.
type Gone<S> = (Room<S>, Handler<S>);

/// One of a program's lists.
struct Listed<S: Sys> {
    all: All<S>,
    count: u32,
}
impl<S: Sys> Listed<S> {
    /// How many there may be. The kernel has them in its own memory, so there is a limit. Microsoft names none.
    const MOST: u32 = 4096;
    fn new() -> Self {
        Listed {
            all: Map::default(),
            count: 0,
        }
    }
    fn is_full(&self) -> bool {
        self.count == Self::MOST && !wrong!(AListHasNoLimit)
    }
    fn add(&mut self, room: Room<S>, turn: Turn, handler: Handler<S>) {
        let before = self.all.insert(room, turn, handler);
        check(before.is_none(), "two handlers have the same turn");
        self.count = self.count.saturating_add(1);
    }
    /// `None` if it isn't there. Its memory goes after the hold.
    fn remove(&mut self, turn: Turn) -> Option<Gone<S>> {
        let gone = self.all.take(&turn)?;
        if !wrong!(ARemovedHandlerCounts) {
            self.count = self.count.saturating_sub(1)
        }
        Some(gone)
    }
    fn next(&self, after: Option<Turn>) -> Option<(Turn, GuestVa)> {
        let from = match after {
            Some(turn) if !wrong!(TheListBeginsAgain) => turn.after()?,
            _ => Turn::LOWEST,
        };
        let (turn, handler) = self.all.starting_at(&from)?;
        Some((*turn, handler.at))
    }
}

/// All that a program wants to have asked about an exception, beside the frames on its stack.
pub(crate) struct Handlers<S: Sys> {
    first: Listed<S>,
    later: Listed<S>,
    /// The turns that were given last at both ends. None is given twice, in whichever list: so a program can't take a handler out of one with
    /// the handle that it has got for the other.
    lowest: Turn,
    highest: Turn,
    /// Who is asked at the end, or null.
    filter: GuestVa,
}
impl<S: Sys> Law for Handlers<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Handlers<S> {
    /// As it begins, and after its end.
    pub(crate) fn none() -> Self {
        Handlers {
            first: Listed::new(),
            later: Listed::new(),
            lowest: Turn::NOBODY,
            highest: Turn::NOBODY,
            filter: GuestVa::NULL,
        }
    }
    fn list(&mut self, which: List) -> &mut Listed<S> {
        match which {
            List::First => &mut self.first,
            List::Continue => &mut self.later,
        }
    }
    /// `None` if there are too many already.
    fn add(&mut self, which: List, end: End, room: Room<S>, handler: Handler<S>) -> Option<Turn> {
        if self.list(which).is_full() {
            return None;
        }
        let turn = if end == End::Front && !wrong!(TheLastHandlerIsFirst) {
            self.lowest = self.lowest.before()?;
            self.lowest
        } else {
            self.highest = self.highest.after()?;
            self.highest
        };
        self.list(which).add(room, turn, handler);
        Some(turn)
    }
    fn remove(&mut self, which: List, turn: Turn) -> Option<Gone<S>> {
        let gone = self.list(which).remove(turn);
        if gone.is_none() && wrong!(AHandleFitsBothLists) {
            let first = self.first.remove(turn);
            return first.or_else(|| self.later.remove(turn));
        }
        gone
    }
    /// All of them, one after the other, as the process ends.
    pub(crate) fn apart(self) -> impl Iterator {
        let (first, later) = (self.first.all.apart(), self.later.all.apart());
        first.chain(later)
    }
}

/// Bare: a word of a call.
fn list_of(said: u64) -> Result<List, NtStatus> {
    List::of(low_half(said)).ok_or(NtStatus::STATUS_INVALID_PARAMETER)
}
pub(crate) fn add<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [list, end, handler, _] = call.first;
    let list = list_of(list)?;
    let end = End::of(low_half(end)).ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    let none = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
    let taken = me
        .process
        .session
        .takes(if wrong!(AHandlerCountsForNobody) {
            Amount::NONE
        } else {
            Amount::ONE
        })?;
    let room = Room::new(&mut cx.at).map_err(|_| none)?;
    let handler = Handler {
        at: GuestVa::new(handler),
        _taken: taken,
    };
    let its = &me.process.handlers;
    let turn = its.with(&mut cx.at, |all, _| all.add(list, end, room, handler));
    cx.regs().gives([turn.ok_or(none)?.handle(), 0]);
    Ok(())
}
pub(crate) fn remove<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [list, turn, ..] = call.first;
    let list = list_of(list)?;
    let its = &me.process.handlers;
    let gone = its.with(&mut cx.at, |all, _| all.remove(list, Turn::of(turn)));
    gone.map(drop)
        .ok_or(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND.into())
}
pub(crate) fn next<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [list, after, ..] = call.first;
    let list = list_of(list)?;
    let after = Some(Turn::of(after)).filter(|turn| *turn != Turn::NOBODY);
    let its = &me.process.handlers;
    let next = its.with(&mut cx.at, |all, _| all.list(list).next(after));
    let (turn, handler) = next.ok_or(NtStatus::STATUS_NO_MORE_ENTRIES)?;
    cx.regs().gives([turn.handle(), handler.as_u64()]);
    Ok(())
}
pub(crate) fn set_filter<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [filter, ..] = call.first;
    let new = GuestVa::new(filter);
    let its = &me.process.handlers;
    let before = its.with(&mut cx.at, |all, _| mem::replace(&mut all.filter, new));
    cx.regs().gives([before.as_u64(), 0]);
    Ok(())
}
/// On a program's way out a block that is given back twice ends nothing (`end_breaks-heap.json`). So whoever asks hears of the way out too.
pub(crate) fn tell_filter<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let its = &me.process.handlers;
    let filter = its.with(&mut cx.at, |all, _| all.filter);
    let Ending(code) = me.process.ending(&mut cx.at);
    let is_ending = code.is_some() && !wrong!(ABrokenHeapCountsAtTheEnd);
    cx.regs().gives([filter.as_u64(), is_ending.into()]);
    Ok(())
}

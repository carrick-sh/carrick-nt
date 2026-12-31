//! What a program can do with another one that it has started, and with itself: open it by its number, and say how urgent it is.
use crate::{
    door::Early,
    nt::NtThread,
    objects::{Allows, Object, Right, Room},
    regs::{Call, NtRegs},
    threads::ThreadNr,
    waits::Waitable,
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Map, Ref, Sys, Vacant};
use carrick_nt_abi::{NtHandle, NtServiceId, NtStatus};
use carrick_nt_user::PriorityClass;
use carrick_sync::{At, Law, Level};
use carrick_wire::{check, low_half, wrong};

/// A program that somebody can open by its number. The number is nobody else's for as long as this is here.
type Found<S> = Ref<Waitable<S>>;
/// Memory for one of them.
pub(crate) type FoundRoom<S> = Vacant<ThreadNr, Found<S>, S>;
/// The programs of one container that have loaded and haven't ended. There is one entry for each, and it counts with its program.
pub(crate) struct Programs<S: Sys>(Map<ThreadNr, Found<S>, S>);
impl<S: Sys> Law for Programs<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Programs<S> {
    pub(crate) fn none() -> Self {
        Programs(Map::default())
    }
    pub(crate) fn comes(&mut self, room: FoundRoom<S>, number: ThreadNr, its: Found<S>) {
        let before = self.0.insert(room, number, its);
        check(before.is_none(), "two programs have the same number")
    }
    /// One that has never loaded isn't there.
    #[must_use = "it's dropped after the hold"]
    pub(crate) fn goes(&mut self, number: ThreadNr) -> Option<(FoundRoom<S>, Found<S>)> {
        if wrong!(AnEndedProgramIsFound) {
            return None;
        }
        self.0.take(&number)
    }
    /// Bare: a number, as a program says it.
    fn finds(&self, number: u32) -> Option<Ref<Waitable<S>>> {
        self.0.get(&ThreadNr::of(number)?).cloned()
    }
}

type Answers<S> = fn(&mut Cx<'_, S>, &NtThread<S>, &Call) -> Result<(), Early>;
/// The calls here. A function of its own, because a kernel's stack is short.
#[inline(never)]
pub(crate) fn asked<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let all: [(NtServiceId, Answers<S>); 5] = [
        (NtServiceId::OpensProcess, open),
        (NtServiceId::TellsPriority, tell_priority),
        (NtServiceId::SetsPriority, set_priority),
        (NtServiceId::SeesProgram, sees),
        (NtServiceId::TellsMaker, tell_maker),
    ];
    let its = all.into_iter().find(|(its, _)| *its == which);
    let (_, answers) = its.ok_or(Early::Unwritten)?;
    answers(cx, me, call)
}
/// `OpenProcess`: a program's number, and what the handle has to be good for. A program finds itself, and each one of its container that has loaded and hasn't ended.
///
/// **The number of a program in another container is one that nobody has.** Each container has its own list, and nothing else is asked.
///
/// If the program ends just now, whoever is first in the list's hold decides. A handle that was made before is good, and says how the program has ended.
fn open<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    /// Every number is a multiple of 4, and the lowest two bits don't count (`node_again.json`).
    const COUNTS: u32 = !3;
    let [number, may, ..] = call.first.map(low_half);
    let number = if wrong!(EveryBitOfANumberCounts) {
        number
    } else {
        number & COUNTS
    };
    let mine = &me.process.object;
    let its = if number == me.process.number.id() {
        Some(mine.clone())
    } else {
        (me.process.session.programs).with(&mut cx.at, |all, _| all.finds(number))
    };
    if its.is_none() && wrong!(AnotherSessionsProgramIsRefused) {
        let numbers = &me.process.kind.numbers;
        if numbers.with(&mut cx.at, |all, _| all.has(number)) {
            return Err(NtStatus::STATUS_ACCESS_DENIED.into());
        }
    }
    let its = its.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    let its = Object::Process(its, Allows::of(may));
    let room = Room::new(&mut cx.at, &me.process.session.records)?;
    let handle = (me.process.handles).with(&mut cx.at, |all, _| all.add(room, its))?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// `GetPriorityClass`: a handle of a program. The answer is the class, as the program says it.
fn tell_priority<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let (its, may) = me.program(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::AsksItsClass)?;
    let class = its.class(&mut cx.at)?;
    cx.regs().gives([class.number().into(), 0]);
    Ok(())
}
/// `K32EnumProcessModules`: whether the caller may see which libraries this program has. A handle has to allow both, to ask about the program and to read its memory (`node_more.json`).
///
/// **The list lies in a program's own memory,** and only its own code reads it. So a program sees its own one, and of any other one that it may open it hears that nobody has written that.
fn sees<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, ..] = call.first;
    let (its, may) = me.program(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::AsksItsClass)?;
    may.allows(Right::ReadsItsMemory)?;
    let is_itself = its.process_number()? == me.process.number;
    if is_itself || wrong!(EveryProgramHasTheAskersLibraries) {
        Ok(())
    } else {
        Err(Early::Unwritten)
    }
}
/// `NtQueryInformationProcess`, for the program itself: the number of whoever has started it, or 0 if that was somebody outside of the machine.
///
/// It stays the same when that program ends. Nobody else gets the number for as long as this program is there.
fn tell_maker<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, _: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let number = match &me.process.maker {
        Some(_) if wrong!(EveryProgramComesFromOutside) => 0,
        Some(maker) => maker.process_number()?.id(),
        None => 0,
    };
    cx.regs().gives([number.into(), 0]);
    Ok(())
}
/// `SetPriorityClass`: a handle of a program, and the class. **It's only remembered.** The kernel under us has no priorities, and every thread gets its turn like the
/// others.
///
/// A number that means no class is named first, and then a wrong handle (`node_registry.json`).
fn set_priority<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, class, ..] = call.first;
    let class = PriorityClass::of(low_half(class));
    let good = class.ok_or(NtStatus::STATUS_INVALID_PARAMETER);
    if !wrong!(TheHandleIsLookedAtFirst) {
        good?;
    }
    let (its, may) = me.program(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::SetsItsClass)?;
    its.has_class(&mut cx.at, good?)?;
    Ok(())
}

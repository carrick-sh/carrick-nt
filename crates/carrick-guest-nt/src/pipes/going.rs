//! `NtReadFile`, `NtWriteFile` and `ConnectNamedPipe` that go on after their call: what a program has to have ready. Then
//! [`begin`] does the rest.
//!
//! **Each operation has exactly one piece of memory,** because no call of these takes more.
use crate::{
    door::{Early, OnTheStack, has_room, index_of, probe, probe_writable, range},
    going_on::{
        Does, Record,
        ours::{Wants, begin},
    },
    nt::NtThread,
    objects::Object,
    pipe_names::Sided,
    pipes::Between,
    port::Place,
    regs::{Call, NtRegs},
    waits::Waitable,
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, operations::Side};
use carrick_mem::{Ref, Sys, UserRange};
use carrick_nt_abi::{IoStatusBlock, NtHandle, NtStatus};
use carrick_wire::low_half;

/// The event of an operation, and whether a packet comes. 0 is no event.
///
/// Bare: a handle, whose lowest bit may say that no packet should come. A handle never means anything by that bit.
#[inline(never)]
pub(crate) fn event<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    handle: u64,
) -> Result<Option<Ref<Waitable<S>>>, Early> {
    if handle & !1 == 0 {
        return Ok(None);
    }
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle & !1))?;
    if !its.is_an_event() {
        return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
    }
    Ok(Some(its))
}
/// Whether a call asks for that: it names an event, or what a packet brings.
pub(crate) fn is_asked(call: &Call) -> bool {
    let [_, event, _, context] = call.first;
    event != 0 || context != 0
}
/// A read or a write. The checks come in the order of the calls that wait.
#[inline(never)]
pub(crate) fn read_or_write<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    does: Does,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let what = OnTheStack::of_any(cx, call)?;
    let [handle, wants_event, routine, context] = call.first;
    let handle = NtHandle::from_raw(handle);
    if routine != 0 || what.offset != 0 {
        return Err(Early::Unwritten);
    }
    let its = goes_on(cx, me, handle)?;
    let end = end(cx, &its, does).ok_or(NtStatus::STATUS_ACCESS_DENIED)?;
    if its.listens(&mut cx.at) {
        return Err(NtStatus::STATUS_PIPE_LISTENING.into());
    }
    let block = probe_writable(cx, what.block, size_of::<IoStatusBlock>())?;
    // Before its bytes are looked at, as in a call that waits. And a write of nothing has to hear it too.
    if end.is_broken {
        return Err(NtStatus::STATUS_PIPE_CLOSING.into());
    }
    let memory = memory(cx, &what, does)?;
    let event = event(cx, me, wants_event)?;
    let place = match context {
        0 => None,
        _ => place(cx, me, &its)?,
    };
    let hears = its.hears().clone();
    // From here on only the program's own handles keep the side open.
    drop(its);
    let wants = Wants {
        does,
        side: end.side.ok_or(Early::Unwritten)?,
        between: Some(end.between),
        news: None,
        memory,
        record: Record(what.block),
        block,
        event,
        place,
    };
    begin(cx, me, &hears, wants)
}
/// A pipe's side, if its handle was made for operations that go on.
#[inline(never)]
fn goes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    handle: NtHandle,
) -> Result<Sided<S>, Early> {
    let Object::Named(its) = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?
    else {
        return Err(Early::Unwritten);
    };
    if its.handled().goes_on {
        Ok(its)
    } else {
        Err(Early::Unwritten)
    }
}
/// Where its packet will be.
#[inline(never)]
fn place<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    its: &Sided<S>,
) -> Result<Option<Place<S>>, Early> {
    its.bound().promises(cx, me)
}
/// What an operation needs of the pipe that it's at.
struct End<S: Sys> {
    side: Option<Ref<Side<S>>>,
    between: Ref<Between<S>>,
    /// A write would hear that nobody reads any more.
    is_broken: bool,
}
/// `None` if the handle isn't for that.
#[inline(never)]
fn end<S: Sys>(cx: &mut Cx<'_, S>, its: &Sided<S>, does: Does) -> Option<End<S>> {
    match does {
        Does::Writes => its.writes().map(|end| End {
            side: end.side().cloned(),
            between: end.between().clone(),
            is_broken: end.is_broken(&mut cx.at),
        }),
        Does::Reads | Does::Meets | Does::Watches => its.reads().map(|end| End {
            side: end.side().cloned(),
            between: end.between().clone(),
            is_broken: false,
        }),
    }
}
/// The one piece of memory that an operation has. The program may use all of it now.
#[inline(never)]
fn memory<S: Sys>(cx: &mut Cx<'_, S>, what: &OnTheStack, does: Does) -> Result<UserRange, Early> {
    let len = index_of(what.length);
    let memory = range(what.buffer, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    if len > 0 {
        match does {
            Does::Writes => probe(cx, what.buffer, len)?,
            Does::Reads | Does::Meets | Does::Watches => has_room(cx, what.buffer, len)?,
        }
    }
    Ok(memory)
}
/// `ConnectNamedPipe` with a record, at a server to which nobody has come yet.
///
/// The record is where its status block lies.
#[inline(never)]
pub(crate) fn meet<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    its: Sided<S>,
    call: &Call,
) -> Result<(), Early> {
    let [_, at, wants_event, context] = call.first;
    if !its.handled().goes_on {
        return Err(Early::Unwritten);
    }
    let block = probe_writable(cx, at, size_of::<IoStatusBlock>())?;
    let event = event(cx, me, wants_event)?;
    let place = match low_half(context) {
        0 => None,
        _ => place(cx, me, &its)?,
    };
    let (hears, side) = (its.hears().clone(), its.sides().door);
    drop(its);
    let (nothing, _) = block.split_at(0).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let wants = Wants {
        does: Does::Meets,
        side: side.ok_or(Early::Unwritten)?,
        between: None,
        news: None,
        memory: nothing,
        record: Record(at),
        block,
        event,
        place,
    };
    begin(cx, me, &hears, wants)
}
/// `SetFileCompletionNotificationModes`: a handle, and the modes.
pub(crate) fn has_modes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, modes, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let modes = u8::try_from(low_half(modes)).map_err(|_| NtStatus::STATUS_INVALID_PARAMETER)?;
    match (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))? {
        Object::Named(its) => Ok(its.hears().has_modes(&mut cx.at, modes)?),
        Object::File(its) if its.goes_on() => {
            let its = its.listens(cx, me)?;
            Ok(its.hears.has_modes(&mut cx.at, modes)?)
        }
        Object::Input(_)
        | Object::Output(_)
        | Object::File(_)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_) => Err(Early::Unwritten),
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into()),
    }
}

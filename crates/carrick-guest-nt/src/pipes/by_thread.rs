//! `CancelSynchronousIo`: somebody ends what a thread does in its call.
//!
//! **A thread has a signpost, and that's no second list.** It says at which end of a pipe the thread is, and only the thread itself changes it: before it waits for the
//! end's turn, and after its call has ended. Whether there is a call, and whose it is, only the end's own state says, in one hold. So whoever comes too early or too late finds
//! nothing, and never another thread's call.
//!
//! **Nobody waits for the call's end,** as Microsoft's page says. So nobody stands still at a thread that is suspended either.
use super::{ReadEnd, WriteEnd};
use crate::{door::Early, nt::NtThread, objects::Right, regs::Call, stops::Stops};
use carrick_kernel::{Cx, Thread, pipe::There};
use carrick_mem::{Ref, Sys};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_sync::{At, Law, Level, Locked, ObjectL};
use carrick_wire::wrong;
use core::{mem, ptr};

/// Where a thread may be waiting in its call.
pub(crate) enum Where<S: Sys> {
    Nowhere,
    Reads(Ref<ReadEnd<S>>),
    /// It writes, or waits until all is read.
    Writes(Ref<WriteEnd<S>>),
    /// It's a call that Windows can cancel, and nobody can do that here yet: at the program's input or output, or at the door of a server.
    Elsewhere,
}
impl<S: Sys> Where<S> {
    fn copy(&self) -> Self {
        match self {
            Where::Nowhere => Where::Nowhere,
            Where::Reads(end) => Where::Reads(end.clone()),
            Where::Writes(end) => Where::Writes(end.clone()),
            Where::Elsewhere => Where::Elsewhere,
        }
    }
}
impl<S: Sys> Law for Where<S> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// One thread's. It keeps an end no longer than the call itself does.
pub(crate) struct Signpost<S: Sys>(Locked<Where<S>, ObjectL, S>);
impl<S: Sys> Signpost<S> {
    pub(crate) fn new() -> Self {
        Signpost(Locked::new(Where::Nowhere))
    }
    /// What was there goes once nobody has a hold any more.
    fn says<H: Level>(&self, at: &mut At<'_, H>, now: Where<S>) {
        let before = self.0.with(at, |its, _| mem::replace(its, now));
        drop(before)
    }
}
/// One call of this thread, which is there meanwhile.
pub(crate) fn is_at<S: Sys, R>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    place: Where<S>,
    call: impl FnOnce(&mut Cx<'_, S>) -> R,
) -> R {
    let signpost = &me.itself().signpost;
    signpost.says(&mut cx.at, place);
    let done = call(cx);
    signpost.says(&mut cx.at, Where::Nowhere);
    done
}

/// A handle of the thread. It's there for libuv, which ends a read of 0 bytes so, and asks again until the reader says that it's out.
pub(crate) fn cancel<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, ..] = call.first;
    let (its, may) = me.thread(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::CancelsAThread)?;
    let its = its.itself()?;
    let nothing = Early::Refused(NtStatus::STATUS_NOT_FOUND);
    let thread = its
        .stops
        .thread(&mut cx.at)
        .ok_or(NtStatus::STATUS_NOT_FOUND)?;
    let place = its.signpost.0.with(&mut cx.at, |its, _| its.copy());
    let is_marked = match place {
        Where::Nowhere => return Err(nothing),
        Where::Elsewhere => return Err(Early::Unwritten),
        Where::Writes(end) => (end.between.written).with(&mut cx.at, |its, _| {
            its.0.is_cancelled_for(|who| is_same(who, &thread))
        }),
        Where::Reads(end) => marks_its_read(cx, &end, &thread),
    };
    if !is_marked {
        return Err(nothing);
    }
    if !wrong!(ACancelByThreadTellsNobody) {
        Stops::looks_again(&mut cx.at, &thread)
    }
    Ok(())
}
fn is_same<S: Sys>(one: &Ref<Thread<S>>, other: &Ref<Thread<S>>) -> bool {
    ptr::eq(&raw const **one, &raw const **other)
}
/// As for `CancelIoEx`: if something is there, the read ends by itself, also if its thread is suspended.
fn marks_its_read<S: Sys>(cx: &mut Cx<'_, S>, end: &ReadEnd<S>, thread: &Ref<Thread<S>>) -> bool {
    let read = &end.between.read;
    let number = read.with(&mut cx.at, |its, _| {
        its.0.number_of(|who| is_same(who, thread))
    });
    let Some(number) = number else { return false };
    let seen = end.pipe.look(&mut cx.at);
    if seen.there == There::Something || seen.others_gone {
        return false;
    }
    read.with(&mut cx.at, |its, _| its.0.is_marked(number))
}

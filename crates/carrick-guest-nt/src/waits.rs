//! What a program can wait for, and each wait for it.
//!
//! **There is one type for all such objects, and one function for all waits**: [`waits`]. Only it knows how the kernel waits for several things.
//! So a wait for a time, for one object and for the end of a thread are the same thing, and a wait for one of several will be, too.
use crate::{
    door::Early,
    nt::{Nt, NtThread},
    regs::Call,
    threads::ThreadNr,
};
use carrick_kernel::Cx;
use carrick_mem::{Pooled, Ref, Sys};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_sync::{At, Drain, Ended, Gate, Level, ObjectL, State, Until, Watch, wait_any};
use carrick_wire::{low_half, wrong};
use core::{pin::pin, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Set,
    NotSet,
}
/// Whether a wait for an object ends.
struct Signal {
    is: Is,
    /// What a thread ends with, as soon as somebody has said so. Nobody hears it before it has ended.
    code: Option<NtStatus>,
}
impl State for Signal {
    type Shared = ();
    type Want = ();
    type Got = ();
    const NAME: &'static str = "an object";
    fn ready(&self, _: &(), _: &()) -> bool {
        self.is == Is::Set
    }
    /// The end of a thread is there for everybody who asks.
    fn take(&mut self, _: &(), _: &()) {}
}
/// An object that a program can wait for. So far each is a thread, and its end is what they wait for.
pub(crate) struct Waitable<S: Sys> {
    signal: Gate<Signal, ObjectL, S>,
    /// It has this number for as long as somebody has a handle of it.
    pub(crate) number: ThreadNr,
    kind: &'static Nt<S>,
}
impl<S: Sys> Pooled for Waitable<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        drop((self.kind.numbers).with(at, |all, _| all.back(self.number)))
    }
}
impl<S: Sys> Waitable<S> {
    pub(crate) fn thread(number: ThreadNr, kind: &'static Nt<S>) -> Waitable<S> {
        let signal = Signal {
            is: if wrong!(EveryThreadHasEnded) {
                Is::Set
            } else {
                Is::NotSet
            },
            code: None,
        };
        Waitable {
            signal: Gate::new(signal),
            number,
            kind,
        }
    }
    /// Somebody has said how it ends. The first one is right.
    pub(crate) fn will_end<H: Level>(&self, at: &mut At<'_, H>, code: NtStatus) {
        self.signal.with(at, |signal, _| {
            signal.code.get_or_insert(code);
        })
    }
    /// It has ended, and whoever waits hears that. If its whole process ends, nobody has said with what. Then nobody can ask either: only
    /// that process has handles of it.
    pub(crate) fn has_ended<H: Level>(&self, at: &mut At<'_, H>) {
        self.signal.with(at, |signal, _| {
            signal.code.get_or_insert(NtStatus::STATUS_UNSUCCESSFUL);
            signal.is = Is::Set
        })
    }
    /// What it has ended with, or `None` while it runs.
    pub(crate) fn code<H: Level>(&self, at: &mut At<'_, H>) -> Option<NtStatus> {
        self.signal.with(at, |signal, _| {
            signal
                .code
                .filter(|_| signal.is == Is::Set || wrong!(ACodeComesBeforeTheEnd))
        })
    }
}

/// How a wait has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    Object,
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
            some => Limit::After(Duration::from_millis(some.into())),
        }
    }
    /// For a wait that begins now. No alert ends one yet.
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
/// Every wait of a program's. Without an object, only the time ends it.
///
/// What is there already counts, however short the time is.
#[inline(never)]
pub(crate) fn waits<S: Sys>(
    cx: &mut Cx<'_, S>,
    object: Option<&Ref<Waitable<S>>>,
    limit: Limit,
) -> Result<Came, Early> {
    if limit == Limit::Now {
        let there = object.and_then(|its| its.signal.try_now(&mut cx.at, &()));
        let there = there.filter(|()| !wrong!(TheClockIsAskedFirst));
        return Ok(there.map_or(Came::TimeOver, |()| Came::Object));
    }
    let until = limit.until(cx);
    let came = match object {
        Some(object) => {
            let watch = pin!(Watch::new(&object.signal, &cx.me, ()));
            wait_any(&mut cx.at, &cx.me, &[watch.as_ref()], until)
        }
        None => wait_any(&mut cx.at, &cx.me, &[], until),
    };
    match came {
        Ok(_) => Ok(Came::Object),
        Err(Ended::TimedOut) => Ok(Came::TimeOver),
        Err(Ended::Killed(_) | Ended::Attention(_)) => Err(Early::Dying),
    }
}

/// `WaitForSingleObject`: a handle, and a time.
pub(crate) fn wait_for_one<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: Call,
) -> Result<(), Early> {
    let [handle, milliseconds, ..] = call.first;
    let object = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    match waits(cx, Some(&object), Limit::of(low_half(milliseconds)))? {
        Came::Object => Ok(()),
        Came::TimeOver => Err(NtStatus::STATUS_TIMEOUT.into()),
    }
}
/// `Sleep`: a time. If it's 0, everybody else who is ready gets a turn.
pub(crate) fn sleep<S: Sys>(cx: &mut Cx<'_, S>, call: Call) -> Result<(), Early> {
    let [milliseconds, ..] = call.first;
    match Limit::of(low_half(milliseconds)) {
        Limit::Now => {
            cx.give_way();
            Ok(())
        }
        limit @ (Limit::After(_) | Limit::Never) => waits(cx, None, limit).map(|_| ()),
    }
}

#[cfg(test)]
mod tests;

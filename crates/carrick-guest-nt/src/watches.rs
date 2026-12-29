//! Threads that sleep for as long as a value in their program's memory is what it was (`WaitOnAddress`, `address_waits.json`).
//!
//! **Who sleeps is in the core's table, [`Sleepers`].** This file only finds the value, and says by what its sleepers are known: whose memory it is, and
//! the address, down to the byte. How many bytes somebody watches doesn't matter to a wake.
//!
//! **No wake is lost, though a value is read in parts.** The CPU gives 4 bytes in one step, and a program may watch 8, or bytes on both sides of a page's end.
//! A thread reads all parts in the hold that puts it into the queue. Another one stores a new value, and only then wakes. If a part still was the old one,
//! it was read before that store. So the wake comes after this hold, and finds the thread. Which parts were read first doesn't matter.
//!
//! **That needs a wake after each store to the value, if it lies in two parts.** Somebody wants to sleep while both halves are 0. The value is (0, 1), and the first half is
//! read. Now it becomes (1, 0) in one step, and nobody is woken, because nobody can sleep on (0, 1). The second half is read, and the thread sleeps, although the value never was
//! (0, 0). A count that only goes up can't come to that.
use crate::{
    door::{self, Early},
    nt::NtThread,
    regs::{AskedRegs, Call, NtRegs},
    stops::{ALook, Over, Stops},
    waits::Limit,
};
use carrick_arch::{Arch, UserOp, UserVa};
use carrick_kernel::{Cx, HowMany, Rack, Secret, Sleepers, Whom};
use carrick_mem::{NoMemory, SpaceNr, Sys};
use carrick_nt_abi::NtStatus;
use carrick_nt_user::Width;
use carrick_sync::{At, Ended, RearmEnd, Top};
use carrick_wire::{index, low_half, wrong};
use core::ops::ControlFlow;

/// By this its sleepers are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Place {
    /// Always there, but in a planted build.
    space: Option<SpaceNr>,
    at: UserVa,
}
impl Place {
    pub(crate) fn of<S: Sys>(cx: &Cx<'_, S>, at: UserVa) -> Place {
        let at = if wrong!(TheNextByteIsTheSame) {
            UserVa::new(at.get() & !7).unwrap_or(at)
        } else {
            at
        };
        let space = (!wrong!(AnAddressIsEverybodys)).then(|| cx.space.number());
        Place { space, at }
    }
}
/// All that sleep like this, in every program for Windows of the machine.
pub(crate) struct Watchers<S: Sys>(Sleepers<Place, (), S>);
/// A function of its own, so that the kernel's stack has room for only one at a time.
#[inline(never)]
fn rack<S: Sys>(at: &mut At<'_, Top>) -> Result<&'static Rack<Place, (), S>, NoMemory> {
    S::memory().keep(at, Rack::empty())
}
impl<S: Sys> Watchers<S> {
    pub(crate) fn new(at: &mut At<'_, Top>, secret: Secret) -> Result<Self, NoMemory> {
        Sleepers::new(secret, || rack(at)).map(Watchers)
    }
    /// There is one for each kernel.
    #[inline(never)]
    pub(crate) fn kept(at: &mut At<'_, Top>, secret: Secret) -> Result<&'static Self, NoMemory> {
        let its = Self::new(at, secret)?;
        S::memory().keep(at, its)
    }
    /// Those who have slept there for the longest time look again, so many of them at most.
    pub(crate) fn wake(&self, cx: &mut Cx<'_, S>, key: Place, most: HowMany) {
        self.0
            .wake(&mut cx.at, &cx.me, Whom { key, mark: () }, most);
    }
    /// Sleeps until somebody wakes it, or until the time is over. If the value is another one already, it's awake at once.
    ///
    /// **A thread that is suspended meanwhile sleeps on in its place** (`address_rules.json`). So a wake counts for it and for nobody else, and its time can be over. When
    /// it's awake, it stands still until somebody lets it go on.
    ///
    /// **One that is asked for its registers wakes.** It can't answer in its sleep, and out of the queue a wake may pass it. "WaitOnAddress function" says that it may return
    /// for no reason, and whoever calls it looks again.
    pub(crate) fn watch(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        value: &Value,
        limit: Limit,
    ) -> Result<(), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let key = Place::of(cx, value.at);
        let until = limit.until(cx);
        loop {
            let mut was_there = false;
            let mut look = ALook::NotOwed;
            let done = mine.waits(cx, until, |cx, until| {
                if was_there && !wrong!(AWakePassesAThreadThatIsAsked) {
                    return Ok(Ok(()));
                }
                let whom = Whom { key, mark: () };
                let slept = self.0.sleep_rearm(
                    &mut cx.at,
                    &cx.me,
                    whom,
                    until,
                    || value.is_still::<S>(),
                    |at, ended| match ended {
                        Ended::Attention(_) if mine.sleeps_on(at, &cx.me, &mut look) => {
                            ControlFlow::Continue(until.deadline)
                        }
                        Ended::Attention(_) | Ended::TimedOut | Ended::Killed(_) => {
                            ControlFlow::Break(ended)
                        }
                    },
                );
                match slept {
                    Ok(Ok(())) | Err(Awake::Another) => Ok(Ok(())),
                    Ok(Err(RearmEnd::BeforeQueue(why))) => Err(why),
                    Ok(Err(RearmEnd::AfterQueue(why))) => {
                        was_there = true;
                        Err(why)
                    }
                    Err(Awake::Refused) => Ok(Err(NotThere)),
                }
            });
            // It has taken its alert, so nobody else tells it to stand still or to answer.
            if look == ALook::Owed && !wrong!(ASleeperIsNeverStopped) {
                mine.looks(cx).map_err(|_| Early::Dying)?
            }
            match done {
                Ok(Ok(())) => return Ok(()),
                Err(Over::Time) => return Err(NtStatus::STATUS_TIMEOUT.into()),
                Err(Over::Dying) => return Err(Early::Dying),
                // Its page may only not have come yet. Another thread may take it away again, so this one looks once more.
                Ok(Err(NotThere)) => {
                    if wrong!(APageThatIsntThereIsAFault) {
                        return Err(NtStatus::STATUS_ACCESS_VIOLATION.into());
                    }
                    door::probe(cx, value.at.get(), value.width.bytes().into())?;
                    cx.me.word().alive().map_err(|_| Early::Dying)?
                }
            }
        }
    }
}
/// The CPU couldn't read the value.
struct NotThere;
/// Why a thread doesn't sleep.
enum Awake {
    /// The value is another one.
    Another,
    Refused,
}
/// What a thread watches.
pub(crate) struct Value {
    at: UserVa,
    /// Bare: a program's own bytes. The first one is the lowest.
    was: u64,
    width: Width,
}
impl Value {
    /// `None` if it goes on behind the last address.
    ///
    /// Bare: an address and a value, as a program says them.
    pub(crate) fn new(at: u64, was: u64, width: Width) -> Option<Value> {
        let last = at.checked_add(u64::from(width.bytes()).checked_sub(1)?)?;
        UserVa::new(last)?;
        let at = UserVa::new(at)?;
        Some(Value { at, was, width })
    }
    /// Reads all parts, each in one step of the CPU's.
    fn is_still<S: Sys>(&self) -> Result<(), Awake> {
        let part = |at| S::A::user_u32(UserVa::new(at)?, UserOp::Load).ok();
        match self.width.is_still(self.at.get(), self.was, part) {
            Some(true) => Ok(()),
            Some(false) => Err(Awake::Another),
            None => Err(Awake::Refused),
        }
    }
}

/// `WaitOnAddress`: where the value is, what it was, how many bytes of it count, and a time.
pub(crate) fn watch<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [at, was, len, milliseconds] = call.first;
    let width = Width::of(index(low_half(len).into()));
    let width = width.map_err(|_| NtStatus::STATUS_INVALID_PARAMETER)?;
    let value = Value::new(at, was, width).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let limit = Limit::of(low_half(milliseconds));
    me.watchers().watch(cx, me.stops(), &value, limit)
}
/// `WakeByAddressSingle` and `WakeByAddressAll`: the address, and whether all look again. Nothing there is touched, so it needn't be there any more.
pub(crate) fn wake<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) {
    let [at, is_all, ..] = call.first;
    let Some(at) = UserVa::new(at) else { return };
    let most = if low_half(is_all) == 0 && !wrong!(OneWakeIsForAll) {
        HowMany::ONE
    } else {
        HowMany::ALL
    };
    let place = Place::of(cx, at);
    me.watchers().wake(cx, place, most)
}

#[cfg(test)]
mod tests;

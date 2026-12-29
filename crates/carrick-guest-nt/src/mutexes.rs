//! A mutex: what a wait for it takes, who has it, and what happens if its owner ends.
//!
//! **Who has a mutex is in its gate, and the thread has a list of all that it has.** Only the thread itself ever touches that list. So whoever ends
//! finds each of its mutexes there, and nobody else has to look for them.
//!
//! **The memory for an entry of that list comes with the mutex.** It's in the mutex while nobody has it, and in the owner's list otherwise. So a
//! thread that gets a mutex never fails for want of memory.
use crate::{
    door::{self, Early},
    nt::NtThread,
    objects::{Object, Room},
    regs::{Call, NtRegs},
    stops::{Starts, Stops},
    threads::ThreadNr,
    waits::Waitable,
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Bytes, Map, NoMemory, Ref, Sys, Transfer, Vacant};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_sync::{At, Law, Level, Locked, MayAllocate, ObjectL};
use carrick_wire::{Racy, check, index, low_half, must, wrong};
use core::{cmp::Ordering, ptr};

#[cfg(test)]
mod tests;

/// Where a mutex is. No two have the same place at the same time, and whoever has one keeps it there.
///
/// Bare: an address of the kernel's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place(usize);
impl Place {
    const FIRST: Place = Place(0);
    pub(crate) fn of<S: Sys>(its: &Ref<Waitable<S>>) -> Place {
        Place(ptr::from_ref::<Waitable<S>>(its).addr())
    }
}
/// Memory for a mutex in its owner's list.
type Entry<S> = Vacant<Place, Ref<Waitable<S>>, S>;

/// How often its owner has taken a mutex, and hasn't let it go yet.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Times(u32);
impl Times {
    const NONE: Times = Times(0);
    const ONCE: Times = Times(1);
    /// "A mutex can be acquired only MINLONG times" (`KeWaitForSingleObject`).
    const MOST: Times = Times(1 << 31);
}
/// What has become of the last owner. A new mutex had none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LastOwner {
    LetItGo,
    /// It has ended with the mutex, and whoever gets it next hears that.
    HasEnded,
}
/// The state of a mutex.
pub(crate) struct Mutex<S: Sys> {
    /// Nobody has it if it's `None`, and then the entry is here.
    owner: Option<ThreadNr>,
    times: Times,
    last: LastOwner,
    entry: Option<Entry<S>>,
}
/// What a thread gets that has waited for something.
pub(crate) enum Got<S: Sys> {
    /// There's nothing to do for it.
    Done,
    /// It has this mutex now, and didn't before. The entry goes to its list.
    Mutex(Entry<S>, LastOwner),
    /// It has the mutex as often as anybody can. Nothing has changed.
    TooOften,
}
impl<S: Sys> Mutex<S> {
    /// Nobody has it, or this one does. Then the entry is for the caller.
    fn new(entry: Entry<S>, owner: Option<ThreadNr>) -> (Mutex<S>, Option<Entry<S>>) {
        let (here, with_owner) = match owner {
            Some(_) => (None, Some(entry)),
            None => (Some(entry), None),
        };
        let its = Mutex {
            owner,
            times: owner.map_or(Times::NONE, |_| Times::ONCE),
            last: LastOwner::LetItGo,
            entry: here,
        };
        (its, with_owner)
    }
    pub(crate) fn may_have(&self, who: ThreadNr) -> bool {
        match self.owner {
            None => true,
            Some(_) if wrong!(TwoHaveAMutex) => true,
            Some(owner) => owner == who && !wrong!(AnOwnerWaitsForItself),
        }
    }
    pub(crate) fn goes_to(&mut self, who: ThreadNr) -> Got<S> {
        if self.owner.is_some() {
            if self.times == Times::MOST && !wrong!(AMutexCountsOn) {
                return Got::TooOften;
            }
            self.times = Times(self.times.0.saturating_add(1));
            return Got::Done;
        }
        self.owner = Some(who);
        self.times = Times::ONCE;
        let last = core::mem::replace(&mut self.last, LastOwner::LetItGo);
        let last = if wrong!(NobodyHearsOfALeftMutex) {
            LastOwner::LetItGo
        } else {
            last
        };
        let entry = must(self.entry.take(), "a free mutex has its entry");
        Got::Mutex(entry, last)
    }
    /// One time less. `true` if it was the last one: then its owner still has it, and gives the entry back with [`is_free`](Self::is_free).
    fn lets_go_once(&mut self, who: ThreadNr) -> Result<bool, NtStatus> {
        if self.owner != Some(who) && !(wrong!(AnybodyLetsItGo) && self.owner.is_some()) {
            return Err(NtStatus::STATUS_MUTANT_NOT_OWNED);
        }
        if self.times == Times::ONCE || wrong!(TheFirstReleaseFreesIt) {
            return Ok(true);
        }
        self.times = Times(self.times.0.saturating_sub(1));
        Ok(false)
    }
    /// The next one in the line gets it in this hold.
    fn is_free(&mut self, entry: Entry<S>, last: LastOwner) {
        self.owner = None;
        self.times = Times::NONE;
        self.last = last;
        self.entry = Some(entry)
    }
}

/// All mutexes that one thread has.
struct Owns<S: Sys>(Map<Place, Ref<Waitable<S>>, S>);
impl<S: Sys> Law for Owns<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// A thread has no mutex any more, and never gets one again. Whoever says that it has ended needs this, so nobody hears that too early.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OwnsNothing(());
#[cfg(any(carrick_planted, test))]
impl OwnsNothing {
    /// For a mistake that doesn't look, and for a test's thread, which never had any.
    pub(crate) const UNSEEN: OwnsNothing = OwnsNothing(());
}

/// What belongs to a thread as somebody who waits.
pub(crate) struct Itself<S: Sys> {
    /// A mutex knows its owner so.
    pub(crate) number: ThreadNr,
    pub(crate) stops: Stops<S>,
    owns: Locked<Owns<S>, ObjectL, S>,
}
impl<S: Sys> Itself<S> {
    pub(crate) fn new(number: ThreadNr, starts: Starts) -> Itself<S> {
        Itself {
            number,
            stops: Stops::new(starts),
            owns: Locked::new(Owns(Map::default())),
        }
    }
    /// For the thread itself: it has this mutex, and nobody has written that into its list yet.
    ///
    /// Between the gate that gives a thread a mutex and this, the mutex has an owner whose list doesn't know it. That holds only while no
    /// other thread can end this one alone. A kill of the process does end it, and so does `ExitProcess` in another thread, while its caller goes on.
    /// Neither takes the thread out of the kernel: it comes here first, and then goes through its list. **Whoever builds a way to end one thread from outside (`TerminateThread`) has to keep it so.**
    pub(crate) fn has<H: Level>(
        &self,
        at: &mut At<'_, H>,
        mutex: &Ref<Waitable<S>>,
        entry: Entry<S>,
    ) {
        if wrong!(AnOwnerForgetsItsMutex) {
            return;
        }
        let before = self.owns.with(at, |all, _| {
            all.0.insert(entry, Place::of(mutex), mutex.clone())
        });
        check(before.is_none(), "a thread has the same mutex twice")
    }
    /// For the thread itself: `ReleaseMutex`.
    pub(crate) fn lets_go<H: Level>(
        &self,
        at: &mut At<'_, H>,
        mutex: &Ref<Waitable<S>>,
    ) -> Result<(), NtStatus> {
        let gate = mutex.signal();
        let is_last = gate.with(at, |signal, _| {
            signal.mutex_mut()?.lets_go_once(self.number)
        })?;
        if is_last {
            let its = self.owns.with(at, |all, _| all.0.take(&Place::of(mutex)));
            self.gives_back(at, its, LastOwner::LetItGo)
        }
        Ok(())
    }
    /// For the thread itself, as it ends: one of its mutexes, if there is any. Whoever gets it next hears that its owner has ended.
    ///
    /// Each takes a hold of its own, so others get a turn in between, however many there are.
    pub(crate) fn leaves_one<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        let its = self.owns.with(at, |all, _| {
            let first = all.0.starting_at(&Place::FIRST).map(|(place, _)| *place);
            first.and_then(|place| all.0.take(&place))
        });
        let is_one = its.is_some();
        self.gives_back(at, its, LastOwner::HasEnded);
        is_one
    }
    fn gives_back<H: Level>(
        &self,
        at: &mut At<'_, H>,
        its: Option<(Entry<S>, Ref<Waitable<S>>)>,
        last: LastOwner,
    ) {
        let Some((entry, mutex)) = its else { return };
        mutex.signal().with(at, |signal, _| {
            if let Ok(its) = signal.mutex_mut() {
                its.is_free(entry, last)
            }
        })
    }
    /// After [`leaves_one`](Self::leaves_one) has found none.
    pub(crate) fn owns_nothing<H: Level>(&self, at: &mut At<'_, H>) -> OwnsNothing {
        let is_so = self
            .owns
            .with(at, |all, _| all.0.starting_at(&Place::FIRST).is_none());
        check(is_so, "a thread ends and still has a mutex");
        OwnsNothing(())
    }
}

/// Who knows a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KnownTo {
    ItsSession,
    AllSessions,
}
/// The name of an object, as its program has written it. It never changes, and "name comparison is case sensitive".
///
/// The first byte says whether it's for all sessions, and UTF-16 comes behind it.
pub(crate) struct ObjectName<S: Sys>(Ref<Bytes<S>>);
impl<S: Sys> Clone for ObjectName<S> {
    fn clone(&self) -> Self {
        ObjectName(self.0.clone())
    }
}
impl<S: Sys> PartialEq for ObjectName<S> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl<S: Sys> Eq for ObjectName<S> {}
impl<S: Sys> PartialOrd for ObjectName<S> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<S: Sys> Ord for ObjectName<S> {
    fn cmp(&self, other: &Self) -> Ordering {
        let bytes: &[u8] = &self.0;
        bytes.cmp(&other.0)
    }
}
impl<S: Sys> ObjectName<S> {
    /// "The name is limited to MAX_PATH characters."
    ///
    /// Bare: a count of units.
    const LONGEST: usize = 260;
    /// Bare: the address of the name, and how many units it has.
    #[inline(never)]
    fn read(
        cx: &mut Cx<'_, S>,
        known_to: KnownTo,
        from: u64,
        units: usize,
    ) -> Result<ObjectName<S>, Early> {
        const UNIT: usize = size_of::<u16>();
        const ROOM: usize = 1 + 2 * 260;
        const { check(ROOM == 1 + UNIT * 260, "a unit has two bytes") };
        if units > Self::LONGEST {
            return Err(NtStatus::STATUS_NAME_TOO_LONG.into());
        }
        let len = units.saturating_mul(UNIT);
        let mut bytes = [0u8; ROOM];
        let (first, rest) = must(bytes.split_first_mut(), "it has room for more than one");
        *first = match known_to {
            KnownTo::ItsSession => 0,
            KnownTo::AllSessions => 1,
        };
        let to = must(rest.get_mut(..len), "nothing longer comes here");
        let from = door::range(from, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
        let mut from = Transfer::new(&cx.space, from);
        let got = from.get(&mut cx.at, &cx.me, &Racy::of(to));
        got.map_err(|why| door::not_copied(cx, why))?;
        let all = must(bytes.get(..=len), "as above");
        let none = |_: NoMemory| NtStatus::STATUS_NO_MEMORY;
        let its = Bytes::new(&mut cx.at, all).map_err(none)?;
        Ok(ObjectName(its.share(&mut cx.at).map_err(none)?))
    }
}
/// What a process knows by a name.
pub(crate) struct Named<S: Sys> {
    its: Ref<Waitable<S>>,
    /// Bare: a count. The last one that goes takes the name along.
    handles: u32,
}
impl<S: Sys> Named<S> {
    fn is(&self, object: &Object<S>) -> bool {
        matches!(object, Object::Waitable(its) if Place::of(its) == Place::of(&self.its))
    }
}
/// Memory for one more name.
pub(crate) type NameRoom<S> = Vacant<ObjectName<S>, Named<S>, S>;
/// All names of one process. They are in the same lock as its handles, so nobody finds a name whose last handle is going.
pub(crate) struct Names<S: Sys>(Map<ObjectName<S>, Named<S>, S>);
impl<S: Sys> Names<S> {
    pub(crate) fn none() -> Self {
        Names(Map::default())
    }
    fn get(&self, name: &ObjectName<S>) -> Option<Ref<Waitable<S>>> {
        self.0.get(name).map(|named| named.its.clone())
    }
    /// It has no handle yet.
    fn add(&mut self, room: NameRoom<S>, name: ObjectName<S>, its: Ref<Waitable<S>>) {
        let before = self.0.insert(room, name, Named { its, handles: 0 });
        check(before.is_none(), "two objects have the same name")
    }
    /// There's one more handle for this.
    pub(crate) fn one_more(&mut self, object: &Object<S>) {
        if let Some(name) = object.name()
            && let Some(named) = self.0.get_mut(name)
            && named.is(object)
        {
            named.handles = named.handles.saturating_add(1)
        }
    }
    /// There's one less. The object is still the caller's, so nothing of it goes here.
    pub(crate) fn one_less(&mut self, object: &Object<S>) {
        let Some(name) = object.name() else { return };
        // Another thread may have closed the last handle while this one was copying it. Then the name can belong to another object by now.
        let Some(named) = self.0.get_mut(name).filter(|its| its.is(object)) else {
            return;
        };
        named.handles = named.handles.saturating_sub(1);
        if named.handles == 0 && !wrong!(ANameOutlivesItsHandles) {
            let gone = self.0.remove(name);
            check(gone.is_some(), "it was there")
        }
    }
    /// Each of them, as its process ends.
    pub(crate) fn apart(self) -> impl Iterator {
        self.0.apart()
    }
}
impl<S: Sys> Object<S> {
    fn name(&self) -> Option<&ObjectName<S>> {
        match self {
            Object::Waitable(its) => its.name(),
            Object::Input(_)
            | Object::Output(_)
            | Object::Process(..)
            | Object::Port(_)
            | Object::File(_)
            | Object::Nothing(_) => None,
        }
    }
}

/// `CreateMutex`: whether its maker has it, and a name: where it is, how many units it has, and whether it's for all sessions. Without units it
/// has no name. Its maker gets a handle, and hears whether the name was there already. Then it has the object that was there, and it doesn't own it,
/// whatever it has said (`rust_names.json`).
pub(crate) fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [is_owned, name, units, is_global] = call.first;
    let [is_owned, is_global] = [is_owned, is_global].map(|its| low_half(its) != 0);
    let known_to = if is_global {
        KnownTo::AllSessions
    } else {
        KnownTo::ItsSession
    };
    let name = match index(low_half(units).into()) {
        0 => None,
        units => Some(ObjectName::read(cx, known_to, name, units)?),
    };
    let owner = is_owned.then_some(me.number);
    let (handle, was_there) = comes(cx, me, name, owner)?;
    cx.regs().gives([handle.as_u64(), was_there.into()]);
    Ok(())
}
#[inline(never)]
fn comes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    name: Option<ObjectName<S>>,
    owner: Option<ThreadNr>,
) -> Result<(NtHandle, bool), NtStatus> {
    let none = |_: NoMemory| NtStatus::STATUS_NO_MEMORY;
    let at = &mut cx.at;
    let mut name_room = match &name {
        Some(_) => Some(NameRoom::new(at).map_err(none)?),
        None => None,
    };
    let mut room = Some(Room::new(at).map_err(none)?);
    let (mutex, entry) = made(at, owner, name.clone()).map_err(none)?;
    let mutex = Ref::new(at, &me.process.kind.waitables, mutex).map_err(none)?;
    let done = me.process.handles.with(at, |all, _| {
        let slot = all.free()?;
        let there = name.as_ref().and_then(|name| all.names.get(name));
        let was_there = there.is_some();
        if !was_there
            && let Some(name) = &name
            && let Some(room) = name_room.take()
        {
            all.names.add(room, name.clone(), mutex.clone())
        }
        let its = Object::Waitable(there.unwrap_or_else(|| mutex.clone()));
        let room = must(room.take(), "only this takes it");
        Ok((all.put(room, slot, its), was_there))
    });
    // Its gate says since the beginning that this thread has it. So nobody could take it in between.
    if let (Ok((_, false)), Some(entry)) = (&done, entry) {
        me.itself().has(at, &mutex, entry)
    }
    done
}
/// If it has an owner, that one gets the entry too.
fn made<S: Sys, H: MayAllocate>(
    at: &mut At<'_, H>,
    owner: Option<ThreadNr>,
    name: Option<ObjectName<S>>,
) -> Result<(Waitable<S>, Option<Entry<S>>), NoMemory> {
    let (its, entry) = Mutex::new(Entry::new(at)?, owner);
    Ok((Waitable::mutex(its, name), entry))
}
/// One that nobody has yet, and that has no name.
pub(crate) fn free<S: Sys, H: MayAllocate>(at: &mut At<'_, H>) -> Result<Waitable<S>, NoMemory> {
    made(at, None, None).map(|(its, _)| its)
}
/// `ReleaseMutex`: a handle.
pub(crate) fn let_go<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    Ok(me.itself().lets_go(&mut cx.at, &its)?)
}

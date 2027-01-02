//! A mutex: what a wait for it takes, who has it, and what happens if its owner ends.
//!
//! **Who has a mutex is in its gate, and the thread has a list of all that it has.** Only the thread itself ever touches that list. So whoever ends
//! finds each of its mutexes there, and nobody else has to look for them.
//!
//! **The memory for an entry of that list comes with the mutex.** It's in the mutex while nobody has it, and in the owner's list otherwise. So a
//! thread that gets a mutex never fails for want of memory.
use crate::{
    budget::{Amount, Budget, Full, Taken},
    door::{self, Early},
    files::locks::LocksOf,
    letters::Letters,
    life::ThreadLife,
    nt::{Nt, NtThread},
    objects::{Handles, Object, Room},
    open_names::OfContainer,
    pipe_names::NamedPipes,
    pipes::by_thread::Signpost,
    programs::Programs,
    regs::{Call, NtRegs},
    sockets::TheNet,
    stops::{Starts, Stops},
    threads::ThreadNr,
    waits::{Urgency, Waitable},
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, Usage};
use carrick_mem::{Map, Pooled, Ref, Sys, TakeError, Transfer, Vacant};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_nt_user::ThreadPriority;
use carrick_sync::{At, Drain, Law, Level, Locked, MayAllocate, ObjectL, SignalsL, Top};
use carrick_wire::{Racy, check, index, low_half, must, wrong};
use core::ptr;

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
pub(crate) type Mutex<S> = MutexWith<Entry<S>>;
/// The same with any entry. A model has nothing to keep there.
pub(crate) struct MutexWith<E> {
    /// Nobody has it if it's `None`, and then the entry is here.
    owner: Option<ThreadNr>,
    times: Times,
    last: LastOwner,
    entry: Option<E>,
}
/// What a thread gets that has waited for something.
pub(crate) type Got<S> = GotWith<Entry<S>>;
pub(crate) enum GotWith<E> {
    /// There's nothing to do for it.
    Done,
    /// It has this mutex now, and didn't before. The entry goes to its list.
    Mutex(E, LastOwner),
    /// It has the mutex as often as anybody can. Nothing has changed.
    TooOften,
}
impl<E> MutexWith<E> {
    /// Nobody has it, or this one does. Then the entry is for the caller.
    pub(crate) fn new(entry: E, owner: Option<ThreadNr>) -> (Self, Option<E>) {
        let (here, with_owner) = match owner {
            Some(_) => (None, Some(entry)),
            None => (Some(entry), None),
        };
        let its = MutexWith {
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
    /// As [`State::is_over`](carrick_sync::State::is_over).
    pub(crate) fn is_over(&self) -> bool {
        self.owner.is_some() || wrong!(NobodyHearsOfAFreeMutex)
    }
    pub(crate) fn goes_to(&mut self, who: ThreadNr) -> GotWith<E> {
        if self.owner.is_some() {
            if self.times == Times::MOST && !wrong!(AMutexCountsOn) {
                return GotWith::TooOften;
            }
            self.times = Times(self.times.0.saturating_add(1));
            return GotWith::Done;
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
        GotWith::Mutex(entry, last)
    }
    /// One time less. `true` if it was the last one: then its owner still has it, and gives the entry back with [`is_free`](Self::is_free).
    pub(crate) fn lets_go_once(&mut self, who: ThreadNr) -> Result<bool, NtStatus> {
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
    pub(crate) fn is_free(&mut self, entry: E, last: LastOwner) {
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
    /// Where it may be waiting, for somebody who wants to end that.
    pub(crate) signpost: Signpost<S>,
    owns: Locked<Owns<S>, ObjectL, S>,
    /// When it began and ended, and how long it has had a CPU.
    pub(crate) life: Locked<ThreadLife<S>, ObjectL, S>,
    /// It stays there after its end, and somebody can still change it (`node_more.json`).
    pub(crate) urgency: Locked<Urgency<ThreadPriority>, ObjectL, S>,
}
impl<S: Sys> Itself<S> {
    pub(crate) fn new(number: ThreadNr, starts: Starts) -> Itself<S> {
        Itself {
            number,
            stops: Stops::new(starts),
            signpost: Signpost::new(),
            owns: Locked::new(Owns(Map::default())),
            life: Locked::new(ThreadLife::NotYet),
            urgency: Locked::new(Urgency(ThreadPriority::NORMAL)),
        }
    }
    /// How long it has had a CPU, until now. `None` after its end.
    pub(crate) fn used(&self, at: &mut At<'_, Drain>) -> Option<Usage> {
        let thread = self.life.with(at, |its, _| its.runs())?;
        Some(thread.used(at))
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
/// What can have a name among the objects that somebody waits for.
pub(crate) struct AnObject;
/// The name of an object, as its program has written it: "name comparison is case sensitive".
///
/// The first byte says whether it's for all sessions, and UTF-16 comes behind it.
pub(crate) type ObjectName<S> = Letters<AnObject, S>;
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
        Ok(ObjectName::new(&mut cx.at, all)?)
    }
}
/// What a session knows by a name.
struct Named<S: Sys> {
    its: Ref<Waitable<S>>,
    /// The last one that goes takes the name along.
    ///
    /// Bare: a count of [`Known`].
    known: u32,
}
/// Memory for one more name.
type NameRoom<S> = Vacant<ObjectName<S>, Named<S>, S>;
struct Names<S: Sys>(Map<ObjectName<S>, Named<S>, S>);
impl<S: Sys> Law for Names<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// What the programs of one container share: a program finds an object of another one by its name.
///
/// They also share the room for whatever the kernel keeps for them. `docs/windows.md` has both numbers. They are our own.
pub(crate) struct Session<S: Sys> {
    names: Locked<Names<S>, ObjectL, S>,
    /// Nobody has this lock and that of `names` at once.
    pub(crate) pipes: Locked<NamedPipes<S>, ObjectL, S>,
    /// Who has which file open, and by which name. Nobody has this lock and another one at once, but for that of a tree of files.
    pub(crate) opens: Locked<OfContainer<S>, ObjectL, S>,
    /// Who has which part of a file locked. Nobody has this lock and another one at once, but for the turns of a file.
    pub(crate) locks: Locked<LocksOf<S>, ObjectL, S>,
    /// Those that have loaded, and haven't ended.
    pub(crate) programs: Locked<Programs<S>, ObjectL, S>,
    /// Who has which port. Nobody has this lock and another one at once.
    pub(crate) net: Locked<TheNet<S>, ObjectL, S>,
    /// For all records of all kinds, but for packets.
    pub(crate) records: Ref<Budget<S>>,
    /// For the packets that wait in all of its ports.
    pub(crate) packets: Ref<Budget<S>>,
}
/// So many records can one container have.
const MOST_RECORDS: Amount = Amount::of(65_536);
/// Each open is a record too, so this limit is never the first one.
///
/// Bare: a count.
const MOST_OPENS: u32 = 65_536;
const MOST_PACKETS: Amount = Amount::of(65_536);
impl<S: Sys> Session<S> {
    pub(crate) fn new(
        kind: &'static Nt<S>,
        at: &mut At<'_, Top>,
    ) -> Result<Ref<Session<S>>, TakeError> {
        let session = Session {
            names: Locked::new(Names(Map::default())),
            pipes: Locked::new(NamedPipes::default()),
            opens: Locked::new(OfContainer::none(MOST_OPENS)),
            locks: Locked::new(LocksOf::none()),
            programs: Locked::new(Programs::none()),
            net: Locked::new(TheNet::NONE),
            records: Ref::new(at, &kind.budgets, Budget::new(MOST_RECORDS))?,
            packets: Ref::new(at, &kind.budgets, Budget::new(MOST_PACKETS))?,
        };
        Ref::new(at, &kind.sessions, session)
    }
    /// Room for so many records, before they are made.
    pub(crate) fn takes(&self, amount: Amount) -> Result<Taken<S>, Full> {
        Budget::takes(&self.records, amount)
    }
}
impl<S: Sys> Pooled for Session<S> {
    /// Each open keeps its session, so all of them have gone.
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let is_empty = self.opens.with(at, |all, _| all.is_empty());
        check(
            is_empty,
            "all files are closed, and one still counts as open",
        );
        let is_empty = self.locks.with(at, |all, _| all.is_empty());
        check(is_empty, "all files are closed, and one is still locked")
    }
}
/// Whether it counts for its name already.
#[derive(Clone, Copy)]
enum Counts {
    NotYet,
    Yes,
}
impl Law for Counts {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// The name stands for its object for as long as somebody has one of these. Each handle has one, and gives it to its copies, also in another
/// program. So nobody has to count handles, however they go: with their program, or because a new one never came.
///
/// It's an object already before it counts, so nothing can fail after that.
pub(crate) struct Known<S: Sys> {
    session: Ref<Session<S>>,
    name: ObjectName<S>,
    counts: Locked<Counts, ObjectL, S>,
    /// For this and the name. The one that the session keeps isn't counted: there is none without one of these.
    _taken: Taken<S>,
}
impl<S: Sys> Known<S> {
    fn new(session: Ref<Session<S>>, name: ObjectName<S>, taken: Taken<S>) -> Known<S> {
        let counts = Locked::new(Counts::NotYet);
        Known {
            session,
            name,
            counts,
            _taken: taken,
        }
    }
    /// What has the name already, or this one from now on.
    fn finds<H: Level>(
        &self,
        at: &mut At<'_, H>,
        room: NameRoom<S>,
        new: &Ref<Waitable<S>>,
    ) -> Option<Ref<Waitable<S>>> {
        let there = self.session.names.with(at, |all, _| {
            if let Some(named) = all.0.get_mut(&self.name) {
                named.known = named.known.saturating_add(1);
                return Some(named.its.clone());
            }
            let its = new.clone();
            let before = all
                .0
                .insert(room, self.name.clone(), Named { its, known: 1 });
            check(before.is_none(), "two objects have the same name");
            None
        });
        self.counts.with(at, |counts, _| *counts = Counts::Yes);
        there
    }
}
impl<S: Sys> Pooled for Known<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        if let Counts::NotYet = self.counts.with(at, |counts, _| *counts) {
            return;
        }
        // The object may go with its name, and does so after the hold.
        let _gone = self.session.names.with(at, |all, _| {
            let named = must(all.0.get_mut(&self.name), "a name goes before its handles");
            named.known = named.known.saturating_sub(1);
            let is_last = named.known == 0 && !wrong!(ANameOutlivesItsHandles);
            is_last.then(|| all.0.take(&self.name)).flatten()
        });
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
) -> Result<(NtHandle, bool), Early> {
    let at = &mut cx.at;
    let kind = me.process.kind;
    let session = &me.process.session;
    let room = Room::new(at, &session.records)?;
    let named = match &name {
        Some(name) => {
            let taken = session.takes(if wrong!(ANameCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            })?;
            let known = Known::new(session.clone(), name.clone(), taken);
            Some((NameRoom::new(at)?, Ref::new(at, &kind.known, known)?))
        }
        None => None,
    };
    let taken = session.takes(if wrong!(AMutexCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let (mutex, entry) = made(at, owner, taken)?;
    let mutex = Ref::new(at, &kind.waitables, mutex)?;
    let (there, known) = match named {
        Some((room, known)) => (known.finds(at, room, &mutex), Some(known)),
        None => (None, None),
    };
    let was_there = there.is_some();
    // Its gate says since the beginning that this thread has it. So nobody could take it in between.
    let is_owned = !was_there && entry.is_some();
    if let Some(entry) = entry
        && !was_there
    {
        me.itself().has(at, &mutex, entry)
    }
    let its = Object::Waitable(there.unwrap_or_else(|| mutex.clone()), known);
    let owned = is_owned.then_some(&mutex);
    let handle = gets_a_handle(at, &me.process.handles, me.itself(), (room, its), owned)?;
    Ok((handle, was_there))
}
/// If the program has no place for one more handle, a mutex that this thread already has is let go again. Another program may have found it by its
/// name in between.
fn gets_a_handle<S: Sys, H: Level>(
    at: &mut At<'_, H>,
    handles: &Locked<Handles<S>, SignalsL, S>,
    itself: &Itself<S>,
    (room, object): (Room<S>, Object<S>),
    owned: Option<&Ref<Waitable<S>>>,
) -> Result<NtHandle, NtStatus> {
    let handle = handles.with(at, |all, _| all.add(room, object));
    if handle.is_err()
        && let Some(mutex) = owned
        && !wrong!(AMutexWithoutAHandleStays)
    {
        itself.lets_go(at, mutex)?
    }
    handle
}
/// If it has an owner, that one gets the entry too.
fn made<S: Sys, H: MayAllocate>(
    at: &mut At<'_, H>,
    owner: Option<ThreadNr>,
    taken: Taken<S>,
) -> Result<(Waitable<S>, Option<Entry<S>>), TakeError> {
    let (its, entry) = Mutex::new(Entry::new(at)?, owner);
    Ok((Waitable::mutex(its, taken), entry))
}
/// One that nobody has yet.
pub(crate) fn free<S: Sys, H: MayAllocate>(
    at: &mut At<'_, H>,
    taken: Taken<S>,
) -> Result<Waitable<S>, TakeError> {
    made(at, None, taken).map(|(its, _)| its)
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

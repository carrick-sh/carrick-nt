//! What a process has handles of. A handle is a number of four bytes that a program gets and gives back, and only its process knows it.
use crate::{
    budget::{Amount, Budget, NoRecord, Taken},
    door::Early,
    files::File,
    jobs::{self, Job},
    mutexes::Known,
    nt::NtThread,
    pipe_names::Sided,
    pipes::{ReadEnd, WriteEnd},
    port::{self, Port},
    sockets::{self, Socket},
    threads::ThreadNr,
    waits::Waitable,
};
use carrick_kernel::{Cx, LastOut, Stream};
use carrick_mem::{Apart, Map, Ref, Row, Sys, Vacant};
use carrick_nt_abi::{NtHandle, NtStatus, Opens};
use carrick_sync::{At, Law, Level, MayAllocate};
use carrick_wire::{InARow, check, must, wrong};

pub(crate) mod children;
#[cfg(test)]
mod tests;

/// Where a handle stands in its process's list. The handle itself is four times that.
///
/// The two lowest bits of a handle say nothing. Real Windows waits for one that has them, and closes it (`small_answers.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Slot(u32);
impl Slot {
    /// 0 is no handle.
    const FIRST: Slot = Slot(1);
    /// "The per-process limit on kernel handles is 2^24" ("Kernel objects").
    const LAST: Slot = Slot(1 << 24);
    const SHIFT: u32 = 2;
    fn of(handle: NtHandle) -> Option<Slot> {
        let slot = Slot(u32::try_from(handle.as_u64() >> Slot::SHIFT).ok()?);
        (slot.handle() == handle || !wrong!(TheLowestBitsCount)).then_some(slot)
    }
    fn handle(self) -> NtHandle {
        NtHandle::from_raw(u64::from(self.0) << Slot::SHIFT)
    }
}
impl InARow for Slot {
    fn after(self) -> Option<Slot> {
        (self < Slot::LAST).then(|| Slot(self.0.saturating_add(1)))
    }
}

/// What a handle of a program or of a thread is good for. Whatever else one can do with either, each of its handles can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Allows(u32);
/// Whoever opens a program, or copies its handle or a thread's, says which rights the new one has. Only these make a difference here. **The same bit means one thing for a
/// program and another for a thread.**
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Right {
    /// To end it (`child_rules.json`): `PROCESS_TERMINATE`.
    Ends,
    /// To ask how urgent it is (`node_registry.json`), and whether it's in a job: `PROCESS_QUERY_LIMITED_INFORMATION`, or `PROCESS_QUERY_INFORMATION`, which brings that along.
    AsksItsClass,
    /// To say how urgent it is (`node_registry.json`): `PROCESS_SET_INFORMATION`.
    SetsItsClass,
    /// To put it into a job, together with [`Right::Ends`]: `PROCESS_SET_QUOTA`.
    SetsItsQuota,
    /// To read its memory, which holds the list of its libraries (`node_more.json`): `PROCESS_VM_READ`.
    ReadsItsMemory,
    /// To cancel what a thread does: `THREAD_TERMINATE`.
    CancelsAThread,
    /// To ask how urgent a thread is (`node_more.json`): `THREAD_QUERY_INFORMATION` or `THREAD_QUERY_LIMITED_INFORMATION`.
    AsksAThread,
    /// To say how urgent a thread is (`node_more.json`): `THREAD_SET_INFORMATION` or `THREAD_SET_LIMITED_INFORMATION`.
    SetsAThread,
}
impl Allows {
    pub(crate) const ALL: Allows = Allows(u32::MAX);
    /// Bare: an "Access Mask", as a program says it.
    pub(crate) fn of(rights: u32) -> Allows {
        Allows(rights)
    }
    pub(crate) fn allows(self, right: Right) -> Result<(), NtStatus> {
        let (one_of, everybody_may) = match right {
            Right::Ends => (0x1, wrong!(EveryHandleEndsAProgram)),
            Right::CancelsAThread => (0x1, wrong!(EveryHandleCancels)),
            Right::AsksItsClass => (0x1000 | 0x400, wrong!(EveryHandleAsksForAClass)),
            Right::SetsItsClass => (0x200, wrong!(EveryHandleSetsAClass)),
            Right::SetsItsQuota => (0x100, wrong!(AnyHandlePutsAProgramIn)),
            Right::ReadsItsMemory => (0x10, wrong!(EveryHandleListsLibraries)),
            Right::AsksAThread => (0x40 | 0x800, wrong!(EveryHandleAsksAThread)),
            Right::SetsAThread => (0x20 | 0x400, wrong!(EveryHandleSetsAThread)),
        };
        if self.0 & one_of != 0 || everybody_may {
            Ok(())
        } else {
            Err(NtStatus::STATUS_ACCESS_DENIED)
        }
    }
}
/// What a handle is for.
pub(crate) enum Object<S: Sys> {
    /// `None` is one where nothing ever comes.
    Input(Option<Ref<Stream<S>>>),
    /// `None` is one that nobody wants.
    Output(Option<Ref<Stream<S>>>),
    /// Whatever else a program can wait for: an event, a semaphore, a timer or a mutex. If it has a name, each of its handles keeps that.
    Waitable(Ref<Waitable<S>>, Option<Ref<Known<S>>>),
    /// A program, and what this handle is good for.
    Process(Ref<Waitable<S>>, Allows),
    /// The same for a thread.
    Thread(Ref<Waitable<S>>, Allows),
    /// It has one handle only, and ends with it.
    Port(Ref<Port<S>>),
    /// It counts its handles itself, and tells its programs when the last one has gone.
    Job(Ref<Job<S>>),
    /// It counts its handles itself, and its port is free once the last one has gone.
    Socket(Ref<Socket<S>>),
    /// One that somebody has given the program.
    File(Ref<File<S>>),
    /// The device that has nothing and takes everything: `NUL`. Nothing ever changes in it, so all that it knows is what this handle may do.
    Nothing(Opens),
    /// Two that `CreatePipe` has made. An end goes with the last of its handles.
    ReadEnd(Ref<ReadEnd<S>>),
    WriteEnd(Ref<WriteEnd<S>>),
    /// A side of a pipe with a name.
    Named(Sided<S>),
}
impl<S: Sys> Clone for Object<S> {
    fn clone(&self) -> Self {
        match self {
            Object::Input(its) => Object::Input(its.clone()),
            Object::Output(its) => Object::Output(its.clone()),
            Object::Waitable(its, name) => Object::Waitable(its.clone(), name.clone()),
            Object::Process(its, may) => Object::Process(its.clone(), *may),
            Object::Thread(its, may) => Object::Thread(its.clone(), *may),
            Object::Port(its) => Object::Port(its.clone()),
            Object::Job(its) => Object::Job(its.clone()),
            Object::Socket(its) => Object::Socket(its.clone()),
            Object::File(its) => Object::File(its.clone()),
            Object::Nothing(how) => Object::Nothing(*how),
            Object::ReadEnd(its) => Object::ReadEnd(its.clone()),
            Object::WriteEnd(its) => Object::WriteEnd(its.clone()),
            Object::Named(its) => Object::Named(its.clone()),
        }
    }
}
/// How many handles something has that ends with the last one. Whoever has it in hand just now doesn't count, such as a call that is under way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HandleCount {
    /// A new object has none, until its maker has one.
    ///
    /// Bare: a count of handles.
    Open(u32),
    /// The last one has gone, and there never is another one.
    Closed,
}
impl Law for HandleCount {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl HandleCount {
    pub(crate) const NEW: HandleCount = HandleCount::Open(0);
    /// For each new handle, before it's there.
    pub(crate) fn one_more(&mut self) -> Result<(), NtStatus> {
        let HandleCount::Open(count) = self else {
            return Err(NtStatus::STATUS_INVALID_HANDLE);
        };
        *count = count.saturating_add(1);
        Ok(())
    }
    /// For each that has gone. Whether it was the last one.
    pub(crate) fn one_less(&mut self) -> bool {
        let HandleCount::Open(count) = self else {
            return false;
        };
        *count = count.saturating_sub(1);
        let is_last = *count == 0;
        if is_last {
            *self = HandleCount::Closed
        }
        is_last
    }
}
impl<S: Sys> Object<S> {
    /// For each new handle, before it's there. **Each handle that comes is told here, but for the first ones of kinds that don't count,** and each that goes comes to [`let_go`] or
    /// [`let_go_at_the_end`]. A kind that counts its handles gives back what has to be let go if the new handle never comes. It's refused if the last one has gone meanwhile.
    pub(crate) fn one_more<H: Level>(
        &self,
        at: &mut At<'_, H>,
    ) -> Result<Option<Object<S>>, NtStatus> {
        match self {
            Object::Job(job) => job.one_more(at)?,
            Object::Socket(socket) => socket.one_more(at)?,
            Object::File(file) => file.one_more(at)?,
            // It has one handle only, so there's nothing to count.
            Object::Port(_)
            | Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => return Ok(None),
        }
        Ok(Some(self.clone()))
    }
}
/// A new handle in the caller's list, for whatever it is. An object that counts its handles hears of it first.
#[inline(never)]
pub(crate) fn adds<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    room: Room<S>,
    object: Object<S>,
    along: GoesAlong,
) -> Result<NtHandle, Early> {
    let counts = object.one_more(&mut cx.at)?;
    let its = &me.process.handles;
    let added = its.with(&mut cx.at, |all, _| all.add_marked(room, object, along));
    if let (Err(_), Some(object)) = (&added, counts) {
        let_go(cx, object)?
    }
    Ok(added?)
}
/// An object that has one handle less. **Each handle that goes comes here,** because some kinds of objects have something to do then. A program goes on while it's at it, and is killed only after
/// that.
pub(crate) fn let_go<S: Sys>(cx: &mut Cx<'_, S>, object: Object<S>) -> Result<(), Early> {
    match &object {
        Object::Port(port) => port::let_go(cx, port),
        Object::Job(job) => jobs::let_go(cx, job),
        Object::Socket(socket) => {
            socket.one_less(&mut cx.at);
            Ok(())
        }
        Object::File(file) => {
            file.one_less(&mut cx.at.lend());
            Ok(())
        }
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => Ok(()),
    }
}
/// The same as the process ends.
pub(crate) fn let_go_at_the_end<S: Sys>(
    last: &mut LastOut<'_, S>,
    whose: ThreadNr,
    object: Object<S>,
) {
    match &object {
        Object::Port(port) => port::let_go_at_the_end(last, port),
        Object::Job(job) => jobs::let_go_at_the_end(last, job),
        Object::Socket(socket) => sockets::let_go_at_the_end(last, socket),
        Object::File(_) if wrong!(AKilledProgramHasItsFilesOpen) => {}
        Object::File(file) => {
            file.its_program_ends(&mut last.at(), whose);
            file.one_less(&mut last.at())
        }
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => {}
    }
}

/// Whether a program that this one starts can have the handle too, with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GoesAlong {
    Yes,
    No,
}
impl GoesAlong {
    /// As a program says it: 0 is no.
    pub(crate) fn of(says: u32) -> GoesAlong {
        if says == 0 {
            GoesAlong::No
        } else {
            GoesAlong::Yes
        }
    }
}
/// A handle, as its process has it. The mark is the handle's own, so a copy can have another one (`child_rules.json`).
pub(crate) struct Held<S: Sys> {
    pub(crate) object: Object<S>,
    goes_along: GoesAlong,
    _taken: Taken<S>,
}
type All<S> = Map<Slot, Held<S>, S, Row<Slot>>;
/// Room for one more handle. Whoever makes one has this before it takes the list.
pub(crate) struct Room<S: Sys> {
    memory: Vacant<Slot, Held<S>, S, Row<Slot>>,
    taken: Taken<S>,
}
impl<S: Sys> Room<S> {
    /// It counts among these records.
    pub(crate) fn new<H: MayAllocate>(
        at: &mut At<'_, H>,
        among: &Ref<Budget<S>>,
    ) -> Result<Room<S>, NoRecord> {
        let taken = Budget::takes(
            among,
            if wrong!(AHandleCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            },
        )?;
        let memory = Vacant::new(at)?;
        Ok(Room { memory, taken })
    }
}
/// All handles of one process.
pub(crate) struct Handles<S: Sys> {
    all: All<S>,
    /// So many handles there are.
    ///
    /// Bare: a count of handles.
    there: u32,
    /// So many more will come for certain, so nobody else gets their places.
    ///
    /// Bare: a count of handles.
    promised: u32,
}
impl<S: Sys> Law for Handles<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Handles<S> {
    /// As it begins, and after its end.
    pub(crate) fn none() -> Self {
        Handles {
            all: Map::default(),
            there: 0,
            promised: 0,
        }
    }
    /// There's nothing in it, and it has no place for anything.
    #[cfg(test)]
    pub(crate) fn full() -> Self {
        Handles {
            there: Slot::LAST.0,
            ..Self::none()
        }
    }
    /// The lowest one that is free. It stays so for as long as the caller has the list.
    pub(crate) fn free(&self) -> Result<Slot, NtStatus> {
        let full = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
        if self.there.saturating_add(self.promised) >= Slot::LAST.0 && !wrong!(APromisedPlaceIsFree)
        {
            return Err(full);
        }
        self.all.lowest_free(Slot::FIRST).ok_or(full)
    }
    /// `N` places before what they are for is there, such as a new program and its thread. If they are free, they stay so until [`keeps`](Self::keeps) or [`drops`](Self::drops).
    pub(crate) fn promises<const N: usize>(&mut self) -> Result<(), NtStatus> {
        let more = self.promised.saturating_add(Self::count::<N>());
        if self.there.saturating_add(more) > Slot::LAST.0 {
            return Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        }
        self.promised = more;
        Ok(())
    }
    /// Bare: a count of handles.
    fn count<const N: usize>() -> u32 {
        u32::try_from(N).unwrap_or(u32::MAX)
    }
    /// It has come.
    pub(crate) fn keeps<const N: usize>(
        &mut self,
        all: [(Room<S>, Object<S>); N],
    ) -> [NtHandle; N] {
        self.drops::<N>();
        all.map(|(room, object)| {
            let along = if wrong!(ANewProgramsHandlesAreMarked) {
                GoesAlong::Yes
            } else {
                GoesAlong::No
            };
            let handle = self.add_marked(room, object, along);
            must(handle.ok(), "a promised place is taken")
        })
    }
    /// It never comes.
    pub(crate) fn drops<const N: usize>(&mut self) {
        if wrong!(APromiseNeverEnds) {
            return;
        }
        self.promised = self.promised.saturating_sub(Self::count::<N>())
    }
    /// At a place that is [`free`](Self::free).
    pub(crate) fn put(&mut self, room: Room<S>, slot: Slot, object: Object<S>) -> NtHandle {
        self.puts(room, slot, object, GoesAlong::No)
    }
    fn puts(&mut self, room: Room<S>, at: Slot, object: Object<S>, along: GoesAlong) -> NtHandle {
        let its = Held {
            object,
            goes_along: along,
            _taken: room.taken,
        };
        let before = self.all.insert(room.memory, at, its);
        check(before.is_none(), "a free handle had an object");
        self.there = self.there.saturating_add(1);
        at.handle()
    }
    /// Both at once.
    pub(crate) fn add(&mut self, room: Room<S>, object: Object<S>) -> Result<NtHandle, NtStatus> {
        self.add_marked(room, object, GoesAlong::No)
    }
    /// The same, for whoever says if it goes along.
    pub(crate) fn add_marked(
        &mut self,
        room: Room<S>,
        object: Object<S>,
        along: GoesAlong,
    ) -> Result<NtHandle, NtStatus> {
        let slot = self.free()?;
        Ok(self.puts(room, slot, object, along))
    }
    /// From now on it goes along, or it doesn't.
    pub(crate) fn mark(&mut self, handle: NtHandle, to: GoesAlong) -> Result<(), NtStatus> {
        let slot = Slot::of(handle);
        let its = slot.and_then(|slot| self.all.get_mut(&slot));
        its.ok_or(NtStatus::STATUS_INVALID_HANDLE)?.goes_along = to;
        Ok(())
    }
    /// Whether it goes along.
    pub(crate) fn mark_of(&self, handle: NtHandle) -> Result<GoesAlong, NtStatus> {
        Ok(self.held(handle)?.1.goes_along)
    }
    fn held(&self, handle: NtHandle) -> Result<(Slot, &Held<S>), NtStatus> {
        let slot = Slot::of(handle).ok_or(NtStatus::STATUS_INVALID_HANDLE)?;
        let its = self.all.get(&slot);
        Ok((slot, its.ok_or(NtStatus::STATUS_INVALID_HANDLE)?))
    }
    pub(crate) fn get(&self, handle: NtHandle) -> Result<Object<S>, NtStatus> {
        Ok(self.held(handle)?.1.object.clone())
    }
    /// From now on it's nobody's handle.
    pub(crate) fn take(&mut self, handle: NtHandle) -> Result<Object<S>, NtStatus> {
        if wrong!(AClosedHandleStays) {
            return self.get(handle);
        }
        let slot = Slot::of(handle);
        let its = slot.and_then(|slot| self.all.remove(&slot));
        let its = its.ok_or(NtStatus::STATUS_INVALID_HANDLE)?.object;
        self.there = self.there.saturating_sub(1);
        Ok(its)
    }
    /// Each of them, as its process ends.
    pub(crate) fn apart(self) -> Apart<Slot, Held<S>, S, Row<Slot>> {
        self.all.apart()
    }
}

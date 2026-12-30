//! What a process has handles of. A handle is a number of four bytes that a program gets and gives back, and only its process knows it.
use crate::{
    files::File,
    mutexes::Names,
    pipes::{ReadEnd, WriteEnd},
    port::Port,
    waits::Waitable,
};
use carrick_kernel::Stream;
use carrick_mem::{Apart, Map, Ref, Row, Sys, Vacant};
use carrick_nt_abi::{NtHandle, NtStatus, Opens};
use carrick_sync::{At, Law, Level};
use carrick_wire::{InARow, check, wrong};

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

/// What a handle is for.
pub(crate) enum Object<S: Sys> {
    /// `None` is one where nothing ever comes.
    Input(Option<Ref<Stream<S>>>),
    /// `None` is one that nobody wants.
    Output(Option<Ref<Stream<S>>>),
    /// Whatever a program can wait for: a thread, an event, a timer or a mutex.
    Waitable(Ref<Waitable<S>>),
    /// It has one handle only, and ends with it.
    Port(Ref<Port<S>>),
    /// One that somebody has given the program.
    File(Ref<File<S>>),
    /// The device that has nothing and takes everything: `NUL`. Nothing ever changes in it, so all that it knows is what this handle may do.
    Nothing(Opens),
    /// Two that `CreatePipe` has made. An end goes with the last of its handles.
    ReadEnd(Ref<ReadEnd<S>>),
    WriteEnd(Ref<WriteEnd<S>>),
}
impl<S: Sys> Clone for Object<S> {
    fn clone(&self) -> Self {
        match self {
            Object::Input(its) => Object::Input(its.clone()),
            Object::Output(its) => Object::Output(its.clone()),
            Object::Waitable(its) => Object::Waitable(its.clone()),
            Object::Port(its) => Object::Port(its.clone()),
            Object::File(its) => Object::File(its.clone()),
            Object::Nothing(how) => Object::Nothing(*how),
            Object::ReadEnd(its) => Object::ReadEnd(its.clone()),
            Object::WriteEnd(its) => Object::WriteEnd(its.clone()),
        }
    }
}

type All<S> = Map<Slot, Object<S>, S, Row<Slot>>;
/// Memory for one more handle. Whoever makes one has this before it takes the list.
pub(crate) type Room<S> = Vacant<Slot, Object<S>, S, Row<Slot>>;
/// All handles of one process, and the names that it knows.
pub(crate) struct Handles<S: Sys> {
    all: All<S>,
    pub(crate) names: Names<S>,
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
            names: Names::none(),
        }
    }
    /// The lowest one that is free. It stays so for as long as the caller has the list.
    pub(crate) fn free(&self) -> Result<Slot, NtStatus> {
        let slot = self.all.lowest_free(Slot::FIRST);
        slot.ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES)
    }
    /// At a place that is [`free`](Self::free).
    pub(crate) fn put(&mut self, room: Room<S>, slot: Slot, object: Object<S>) -> NtHandle {
        self.names.one_more(&object);
        let before = self.all.insert(room, slot, object);
        check(before.is_none(), "a free handle had an object");
        slot.handle()
    }
    /// Both at once.
    pub(crate) fn add(&mut self, room: Room<S>, object: Object<S>) -> Result<NtHandle, NtStatus> {
        let slot = self.free()?;
        Ok(self.put(room, slot, object))
    }
    pub(crate) fn get(&self, handle: NtHandle) -> Result<Object<S>, NtStatus> {
        let slot = Slot::of(handle);
        let its = slot.and_then(|slot| self.all.get(&slot));
        its.cloned().ok_or(NtStatus::STATUS_INVALID_HANDLE)
    }
    /// From now on it's nobody's handle.
    pub(crate) fn take(&mut self, handle: NtHandle) -> Result<Object<S>, NtStatus> {
        if wrong!(AClosedHandleStays) {
            return self.get(handle);
        }
        let slot = Slot::of(handle);
        let its = slot.and_then(|slot| self.all.remove(&slot));
        let its = its.ok_or(NtStatus::STATUS_INVALID_HANDLE)?;
        self.names.one_less(&its);
        Ok(its)
    }
    /// Each of them, as its process ends.
    pub(crate) fn apart(self) -> (Apart<Slot, Object<S>, S, Row<Slot>>, impl Iterator) {
        (self.all.apart(), self.names.apart())
    }
}

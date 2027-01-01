//! The table of [who has a file open, and by which name](carrick_nt_user::open_names), on the kernel's own lists and under its own lock. **No call comes here yet.** So only the tests build it, and
//! they say how long it holds its lock.
use carrick_mem::{Map, Sys, TakeError, Vacant};
use carrick_nt_user::{
    Openers,
    open_names::{
        Lists, NameRecord, OpenNames, OpenNr, OpenRecord, Records, Rooms, Table, TheFile, TheName,
    },
};
use carrick_sync::{At, Law, Level, Locked, MayAllocate, ObjectL};
use carrick_wire::check;
use core::marker::PhantomData;

mod tests;

/// One of the kernel's lists.
pub(crate) struct List<K: Ord, V, S: Sys>(Map<K, V, S>);
impl<K: Ord, V, S: Sys> Records<K, V> for List<K, V, S> {
    type Room = Vacant<K, V, S>;
    type Left = (Vacant<K, V, S>, V);
    fn find(&mut self, key: &K) -> Option<&mut V> {
        self.0.get_mut(key)
    }
    fn starting_at(&self, key: &K) -> Option<(&K, &V)> {
        self.0.starting_at(key)
    }
    fn put(&mut self, room: Self::Room, key: K, its: V) {
        let before = self.0.insert(room, key, its);
        check(before.is_none(), "two have the same place in a list")
    }
    fn take(&mut self, key: &K) -> Option<Self::Left> {
        self.0.take(key)
    }
}
/// The kernel's lists.
pub(crate) struct Ours<S>(PhantomData<fn() -> S>);
impl<S: Sys> Lists for Ours<S> {
    type Files = List<TheFile, Openers, S>;
    type Names = List<TheName, NameRecord, S>;
    type Opens = List<OpenNr, OpenRecord, S>;
}
/// Memory for one more open.
pub(crate) fn rooms<S: Sys, H: MayAllocate>(
    at: &mut At<'_, H>,
) -> Result<Rooms<Ours<S>>, TakeError> {
    Ok(Rooms::of(
        Vacant::new(at)?,
        Vacant::new(at)?,
        Vacant::new(at)?,
    ))
}
/// One for each container.
pub(crate) struct OfContainer<S: Sys>(OpenNames<Ours<S>>);
impl<S: Sys> OfContainer<S> {
    /// Nobody has anything open. There can be so many opens at once.
    ///
    /// Bare: a count.
    pub(crate) fn none(most: u32) -> OfContainer<S> {
        OfContainer(OpenNames::none(
            List(Map::new()),
            List(Map::new()),
            List(Map::new()),
            most,
        ))
    }
}
impl<S: Sys> Law for OfContainer<S> {
    /// Nobody waits for a file. Whoever may not have it hears that at once.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// The table, for somebody who may take its lock now.
pub(crate) struct Here<'a, 'b, H: Level, S: Sys>(
    pub(crate) &'a Locked<OfContainer<S>, ObjectL, S>,
    pub(crate) &'a mut At<'b, H>,
);
impl<H: Level, S: Sys> Table for Here<'_, '_, H, S> {
    type Lists = Ours<S>;
    fn with<R>(&mut self, does: impl FnOnce(&mut OpenNames<Ours<S>>) -> R) -> R {
        self.0.with(self.1, |all, _| does(&mut all.0))
    }
}

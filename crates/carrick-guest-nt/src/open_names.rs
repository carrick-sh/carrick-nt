//! The table of [who has a file open, and by which name](carrick_nt_user::open_names), on the kernel's own lists and under its own lock. Each container has one. The tests say how long it holds its
//! lock.
//!
//! **Every open is here, also one that only asks,** from the look that lets it in to its [end](closes). A file counts its handles itself ([`File`](crate::files::File)), and closes with the last one.
use crate::{
    files::{WHOSE, attributes},
    mutexes::Session,
};
use carrick_files::{FileId, HasNames, Kind, Node, Refused, Seen, SeenNode, Stamps};
use carrick_mem::{Map, Sys, TakeError, Vacant};
use carrick_nt_abi::FileMarks;
use carrick_nt_user::open_names::news::{Log, Tale, Tells, WatchKey};
use carrick_nt_user::{
    Openers,
    changes::{Mapped, What},
    open_names::{
        Closing, Entry, IsOpen, Lists, Meets, NameRecord, NameRoom, Now, OpenNames, OpenNr,
        OpenRecord, Records, Rooms, Table, TheFile, TheName,
    },
};
use carrick_sync::{At, Drain, Law, Level, Locked, MayAllocate, ObjectL};
use carrick_wire::check;
#[cfg(carrick_planted)]
use carrick_wire::wrong;
use core::{
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

#[cfg(test)]
mod tests;

pub(crate) use carrick_nt_user::open_names::Opening;

/// As the table knows a file.
pub(crate) fn the_file(id: FileId) -> TheFile {
    TheFile {
        tree: id.tree.get(),
        nr: id.nr,
    }
}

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
    type Names = List<TheName, NameRecord<Self::Log>, S>;
    type Opens = List<OpenNr, OpenRecord, S>;
    type Watches = List<WatchKey, NoWatch, S>;
}
/// Nobody can watch a folder yet, so there is nothing to tell, and no name has a log.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NoNews {}
impl Tale for NoNews {
    type Link = ();
    fn inside(self, (): ()) -> NoNews {
        self
    }
}
/// So nobody can make one, and it takes no memory.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NoLog {}
impl Deref for NoLog {
    type Target = Log<NoNews>;
    fn deref(&self) -> &Log<NoNews> {
        match *self {}
    }
}
impl DerefMut for NoLog {
    fn deref_mut(&mut self) -> &mut Log<NoNews> {
        match *self {}
    }
}
/// Nobody has one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NoWatch {}
impl<S: Sys> Tells for Ours<S> {
    type Watch = NoWatch;
    type Tale = NoNews;
    type Log = NoLog;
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
/// Memory for one more folder on a way.
pub(crate) fn name_room<S: Sys, H: MayAllocate>(
    at: &mut At<'_, H>,
) -> Result<NameRoom<Ours<S>>, TakeError> {
    Ok(NameRoom::of(Vacant::new(at)?))
}
/// One for each container.
pub(crate) struct OfContainer<S: Sys>(OpenNames<Ours<S>>);
impl<S: Sys> OfContainer<S> {
    /// Nobody has anything open.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Nobody has anything open. There can be so many opens at once.
    ///
    /// Bare: a count.
    pub(crate) fn none(most: u32) -> OfContainer<S> {
        OfContainer(OpenNames::none(
            List(Map::new()),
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
/// What a tree shows to the look of an open.
pub(crate) fn meets(seen: &Seen<'_>) -> Meets {
    match (&seen.node, &seen.new, seen.folder) {
        (Some(node), ..) => Meets::There(the_file(node.attr.id), entry_of(node)),
        (None, Some(new), Some(folder)) => Meets::New {
            folder: the_file(folder.id),
            name: TheName {
                file: the_file(new.file),
                entry: Entry(new.entry.0),
            },
        },
        (None, ..) => Meets::Unknown,
    }
}
/// The name by which the tree shows it. Whatever has one in a folder that can change has a number for that.
pub(crate) fn the_name(node: &SeenNode<'_>) -> Result<TheName, Refused> {
    let (file, entry) = (the_file(node.attr.id), entry_of(node));
    entry.map(|entry| TheName { file, entry }).ok_or(Refused)
}
fn entry_of(node: &SeenNode<'_>) -> Option<Entry> {
    node.entry.map(|entry| Entry(entry.0))
}
impl<S: Sys> Session<S> {
    /// The table, for somebody who may take its lock now.
    pub(crate) fn table<'a, 'b, H: Level>(&'a self, at: &'a mut At<'b, H>) -> Here<'a, 'b, H, S> {
        Here(&self.opens, at)
    }
    /// An open ends. If it takes its name along, the tree doesn't have that any more when this comes back. It waits for nobody and needs no memory, so a program's end comes here too.
    ///
    /// `node` is what this very open has found, so it stands for the name too.
    pub(crate) fn closes(
        &self,
        at: &mut At<'_, Drain>,
        node: &Node<S>,
        open: IsOpen,
        stamps: Stamps,
    ) {
        let Some(mut closing) = Closing::begins(&mut self.table(at), open) else {
            return;
        };
        #[cfg(carrick_planted)]
        if wrong!(ACloseTakesNoName) {
            return closing.ends(&mut self.table(at));
        }
        let gone = node.remove_now(at, WHOSE, stamps, &mut |at, seen| {
            let now = seen.node.as_ref().ok_or(Refused)?;
            let now = now_is(now)?;
            closing
                .looks(&mut self.table(at), now, None)
                .map_err(|_| Refused)
        });
        // The look knows what has come of it, and without one the name had gone before.
        drop(gone);
        closing.ends(&mut self.table(at))
    }
}
/// What the rules want to know of it.
pub(crate) fn now_is(node: &SeenNode<'_>) -> Result<Now, Refused> {
    // A folder can be read-only too, for a delete.
    let marks = FileMarks::of(attributes(node.attr));
    let what = match (node.attr.kind == Kind::Folder, node.names) {
        (false, _) => What::File,
        (true, HasNames::No) => What::EmptyFolder,
        (true, HasNames::Yes) => What::FullFolder,
    };
    let mapped = match node.mapped {
        carrick_files::Mapped::Yes => Mapped::Yes,
        carrick_files::Mapped::No => Mapped::No,
    };
    Ok(Now {
        what,
        marks,
        mapped,
    })
}
#[cfg(test)]
impl<S: Sys> Session<S> {
    /// Whether one more may have this file now. It closes it at once.
    pub(crate) fn may_come(
        &self,
        cx: &mut carrick_kernel::Cx<'_, S>,
        (node, file): (&Node<S>, FileId),
        (rights, shares): (carrick_nt_abi::FileRights, carrick_nt_abi::FileShares),
    ) -> Result<(), carrick_nt_abi::NtStatus> {
        use carrick_nt_user::{
            Claim,
            changes::Leaves,
            open_names::{Empties, Stands},
        };
        let rooms = rooms(&mut cx.at).expect("there is memory");
        let claims = Claim::of(rights, shares);
        let mut opening = Opening::new(claims, Leaves::AsItIs, Empties::No, rooms);
        let _ = opening.looks(
            &mut self.table(&mut cx.at),
            Meets::There(the_file(file), None),
            &Stands::AtTheTop,
        );
        let open = opening.done(&mut self.table(&mut cx.at));
        let open = open.expect("it has looked")?;
        self.closes(&mut cx.at.lend(), node, open, Stamps::default());
        Ok(())
    }
}

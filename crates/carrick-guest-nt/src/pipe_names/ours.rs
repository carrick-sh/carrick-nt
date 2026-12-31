//! The list as the kernel has it: in a session, with the core's memory, its lock and its pipes.
//!
//! A server's pipe is up to two of the core's pipes, one for each direction, and the door: a third one in which nothing is ever written. All of it is made
//! before the name is there. The other side is made with it, whole, so whoever comes only has to take it.
use super::{
    Asks, Direction, Entries, Free, Holds, Kinds, Made, Named, New, NotCome, NotMade, Nth,
    PipeNames, Wants, comes, goes, makes,
};
use crate::{
    budget::{Amount, Taken},
    door::Early,
    letters::Letters,
    mutexes::Session,
    pipes::{self, A_PIPE, AllPipes, ReadEnd, Size, WriteEnd},
};
use carrick_arch::Pages;
use carrick_kernel::{
    Cx,
    pipe::{Reader, Writer},
};
use carrick_mem::{Map, Pooled, Ref, Sys, TakeError, Vacant};
use carrick_nt_user::large_name;
use carrick_sync::{At, Drain, Law, Level, Locked, MayWaitForever, ObjectL};
use carrick_wire::{Writer as Puts, must, wrong};
use core::marker::PhantomData;

/// What can have a name among pipes.
pub(crate) struct APipe;
/// The name of a pipe, without `\\.\pipe\`, in UTF-16. Its letters are large, because their size doesn't matter (`named_pipes.json`).
pub(crate) type PipeName<S> = Letters<APipe, S>;
impl<S: Sys> PipeName<S> {
    const ROOM: usize = carrick_nt_user::PipeName::LONGEST * size_of::<u16>();
    /// `None` if it's longer than any that `kernel32` lets through.
    ///
    /// Bare: UTF-16, as the program has written it.
    #[inline(never)]
    pub(crate) fn of<H: MayWaitForever>(
        at: &mut At<'_, H>,
        units: impl Iterator<Item = u16> + Clone,
    ) -> Result<Option<PipeName<S>>, TakeError> {
        const ROOM: usize = 2 * carrick_nt_user::PipeName::LONGEST;
        const { carrick_wire::check(ROOM == Self::ROOM, "a unit has two bytes") };
        let mut bytes = [0; ROOM];
        let mut to = Puts::new(&mut bytes);
        for (was, large) in units.clone().zip(large_name(units)) {
            let unit = if wrong!(APipesNameKeepsItsLetters) {
                was
            } else {
                large
            };
            if to.put(&unit).is_none() {
                return Ok(None);
            }
        }
        let len = to.len();
        let all = must(bytes.get(..len), "it was put there");
        Letters::new(at, all).map(Some)
    }
}

/// One side of a pipe with a name. An end is there if bytes may go that way.
pub(crate) struct Side<S: Sys> {
    pub(crate) reads: Option<Ref<ReadEnd<S>>>,
    pub(crate) writes: Option<Ref<WriteEnd<S>>>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Side<S> {
    /// Its ends go with it, and close if nobody else has them.
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
/// The writing end of the door. Nobody ever writes there. It goes when somebody comes, or with the server.
pub(crate) struct Door<S: Sys> {
    end: Writer<S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Door<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        self.end.close(at)
    }
}
/// The server's side. The pipe goes with it.
pub(crate) struct Server<S: Sys> {
    session: Ref<Session<S>>,
    name: PipeName<S>,
    /// `None` until it's in the list. Nothing can fail after that.
    nth: Locked<Place, ObjectL, S>,
    /// `None` once it has gone.
    pub(crate) side: Option<Ref<Side<S>>>,
    /// Whoever reads there hears that somebody has come.
    pub(crate) door: Reader<S>,
    /// For this, and for its name.
    _taken: Taken<S>,
}
struct Place(Option<Nth>);
impl Law for Place {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Pooled for Server<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let side = self.side.take();
        if let Some(nth) = self.nth.with(at, |its, _| its.0) {
            let mut list = InSession(&self.session.pipes, at);
            goes(&mut list, &self.name, nth, || drop(side))
        }
        self.door.close(at)
    }
}

/// What the rules need to know of this kernel.
pub(crate) struct Ours<S: Sys>(PhantomData<S>);
impl<S: Sys> Kinds for Ours<S> {
    type Name = PipeName<S>;
    type Side = Ref<Side<S>>;
    type Door = Ref<Door<S>>;
    type Names = Map<PipeName<S>, Named<Self>, S>;
    type Free = Map<Nth, Free<Self>, S>;
    type Taken = Map<Nth, (), S>;
}
impl<K: Ord, V, S: Sys> Entries<K, V> for Map<K, V, S> {
    type Room = Vacant<K, V, S>;
    fn find(&mut self, key: &K) -> Option<&mut V> {
        self.get_mut(key)
    }
    fn put(&mut self, room: Vacant<K, V, S>, key: K, value: V) {
        let before = self.insert(room, key, value);
        carrick_wire::check(before.is_none(), "two have the same place in a list")
    }
    fn take(&mut self, key: &K) -> Option<(Vacant<K, V, S>, V)> {
        Map::take(self, key)
    }
    fn starting_at(&self, key: &K) -> Option<&K> {
        Map::starting_at(self, key).map(|(key, _)| key)
    }
}
/// All pipes of a session that have a name.
pub(crate) struct NamedPipes<S: Sys>(PipeNames<Ours<S>>);
impl<S: Sys> Default for NamedPipes<S> {
    fn default() -> Self {
        NamedPipes(PipeNames::default())
    }
}
impl<S: Sys> Law for NamedPipes<S> {
    /// Nobody waits for one yet.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
struct InSession<'a, 'b, H: Level, S: Sys>(
    &'a Locked<NamedPipes<S>, ObjectL, S>,
    &'a mut At<'b, H>,
);
impl<H: Level, S: Sys> Holds<Ours<S>> for InSession<'_, '_, H, S> {
    fn with<R>(&mut self, run: impl FnOnce(&mut PipeNames<Ours<S>>) -> R) -> R {
        self.0.with(self.1, |all, _| run(&mut all.0))
    }
}

/// Why there is no new pipe.
pub(crate) enum NoServer {
    NotMade(NotMade),
    Early(Early),
}
impl<E: Into<Early>> From<E> for NoServer {
    fn from(why: E) -> Self {
        NoServer::Early(why.into())
    }
}
/// `CreateNamedPipeW`: how large the pipe to the server is, and the one from it. Says whether the name was there already.
pub(crate) fn new_server<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    name: PipeName<S>,
    asks: Asks,
    [to, from]: [Size; 2],
) -> Result<(Ref<Server<S>>, bool), NoServer> {
    let (parts, side, door) = parts(cx, all, session, asks.direction, [to, from])?;
    let server = its_server(cx, all, session, &name, parts)?;
    let new = New {
        name_room: Vacant::new(&mut cx.at)?,
        free_room: Vacant::new(&mut cx.at)?,
        taken_room: Vacant::new(&mut cx.at)?,
        side,
        door,
    };
    let mut list = InSession(&session.pipes, &mut cx.at);
    let made: Made<_> = makes(&mut list, &name, asks, new).map_err(NoServer::NotMade)?;
    (server.nth).with(&mut cx.at, |its, _| its.0 = Some(made.nth));
    let was_there = made.was_there();
    Ok((server, was_there))
}
/// The server's own.
struct Parts<S: Sys> {
    side: Ref<Side<S>>,
    door: Reader<S>,
}
type AllParts<S> = (Parts<S>, Ref<Side<S>>, Ref<Door<S>>);
/// Both sides and the door, before anybody knows them. A function of its own, as are those below it, because a kernel's stack is short.
#[inline(never)]
fn parts<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
    direction: Direction,
    [to, from]: [Size; 2],
) -> Result<AllParts<S>, NoServer> {
    let goes_to = direction != Direction::FromTheServer;
    let goes_from = direction != Direction::ToTheServer;
    let (server_reads, other_writes) = one_way(cx, all, session, goes_to.then_some(to))?;
    let (other_reads, server_writes) = one_way(cx, all, session, goes_from.then_some(from))?;
    let other = side(cx, all, session, (other_reads, other_writes))?;
    let side = side(cx, all, session, (server_reads, server_writes))?;
    let (reader, door) = new_door(cx, all, session)?;
    let parts = Parts { side, door: reader };
    Ok((parts, other, door))
}
/// It isn't in the list yet.
#[inline(never)]
fn its_server<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    name: &PipeName<S>,
    parts: Parts<S>,
) -> Result<Ref<Server<S>>, NoServer> {
    let server = Server {
        session: session.clone(),
        name: name.clone(),
        nth: Locked::new(Place(None)),
        side: Some(parts.side),
        door: parts.door,
        _taken: session.takes(Amount::of(2))?,
    };
    Ok(Ref::new(&mut cx.at, &all.servers, server)?)
}
type EndsOfOneWay<S> = (Option<Ref<ReadEnd<S>>>, Option<Ref<WriteEnd<S>>>);
#[inline(never)]
fn one_way<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
    size: Option<Size>,
) -> Result<EndsOfOneWay<S>, NoServer> {
    let Some(size) = size else {
        return Ok((None, None));
    };
    let taken = session.takes(A_PIPE)?;
    let (reads, writes) = pipes::new(cx, all, size, taken)?;
    Ok((Some(reads), Some(writes)))
}
#[inline(never)]
fn side<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
    (reads, writes): EndsOfOneWay<S>,
) -> Result<Ref<Side<S>>, NoServer> {
    let its = Side {
        reads,
        writes,
        _taken: session.takes(Amount::ONE)?,
    };
    Ok(Ref::new(&mut cx.at, &all.sides, its)?)
}
#[inline(never)]
fn new_door<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
) -> Result<(Reader<S>, Ref<Door<S>>), NoServer> {
    let by = cx.process().container().tally().clone();
    let (reader, end) = all.pipes.open(&mut cx.at, Pages(1), &by)?;
    let door = Door {
        end,
        _taken: session.takes(Amount::ONE)?,
    };
    Ok((reader, Ref::new(&mut cx.at, &all.doors, door)?))
}
/// `CreateFileW` with a pipe's name. `room` is what whoever comes needs beside the pipe, such as a place for a handle.
pub(crate) fn comes_to<S: Sys, H: Level, R, E: From<NotCome>>(
    at: &mut At<'_, H>,
    session: &Session<S>,
    name: &PipeName<S>,
    wants: Wants,
    room: impl FnMut() -> Result<R, E>,
) -> Result<(Ref<Side<S>>, R), E> {
    comes(&mut InSession(&session.pipes, at), name, wants, room)
}

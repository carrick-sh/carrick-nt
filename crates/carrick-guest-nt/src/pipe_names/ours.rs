//! The list as the kernel has it: in a session, with the core's memory, its lock and its pipes.
//!
//! A server's pipe is up to two of the core's pipes, one for each direction, and the door: a third one in which nothing is ever written. All of it is made
//! before the name is there. The other side is made with it, whole, so whoever comes only has to take it.
//!
//! **A server's handles have an object of their own, [`Server`], and a call that waits never has that.** It has the server's [`Inside`]. So the pipe is over when the
//! last handle goes, whoever still waits, and nobody has to count handles.
use super::{
    Asks, AtTheDoor, Direction, Entries, Free, Heard, Holds, Is, Kinds, Made, Named, New, News,
    NotCome, NotMade, NotMet, Nth, Patience, PipeNames, Sleeps, Then, Wants, comes, goes, makes,
    meets,
};
use crate::{
    budget::{Amount, Taken},
    door::Early,
    going_on::ours::{Hears, Sides},
    letters::Letters,
    mutexes::Session,
    pipes::{self, AllPipes, ReadEnd, Size, WriteEnd},
    port::Bound,
    regs::AskedRegs,
    stops::{Over, Stops},
    threads::ThreadNr,
    waits::Limit,
};
use carrick_arch::{Arch, Pages};
use carrick_kernel::{
    Cx, lookout,
    operations::Side as OpSide,
    pipe::{Awaits, Counts, Reader, Writer},
};
use carrick_mem::{Map, Pooled, Ref, Sys, TakeError, Vacant};
use carrick_nt_abi::{NtStatus, PipeRights};
use carrick_nt_user::large_name;
use carrick_sync::{
    At, Drain, Gate, Law, Level, Locked, MayWaitForever, ObjectL, State, Until, wait_any,
};
use carrick_wire::{Cursor, Writer as Puts, must, wrong};
use core::{iter, marker::PhantomData, pin::pin};

/// What can have a name among pipes.
pub(crate) struct APipe;
/// The name of a pipe, without `\\.\pipe\`, in UTF-16. Its letters are large, because their size doesn't matter (`named_pipes.json`).
pub(crate) type PipeName<S> = Letters<APipe, S>;
/// The same as its server has written it.
pub(crate) struct AsWritten;
pub(crate) type Called<S> = Letters<AsWritten, S>;
impl<S: Sys> PipeName<S> {
    #[inline(never)]
    pub(crate) fn of<H: MayWaitForever>(
        at: &mut At<'_, H>,
        called: &Called<S>,
    ) -> Result<PipeName<S>, TakeError> {
        let mut from = Cursor::new(called.bytes());
        let units = iter::from_fn(move || from.take());
        let mut bytes = [0; ROOM];
        let mut to = Puts::new(&mut bytes);
        for (was, large) in units.clone().zip(large_name(units)) {
            let unit = if wrong!(APipesNameKeepsItsLetters) {
                was
            } else {
                large
            };
            must(to.put(&unit), "nobody keeps a longer one")
        }
        let len = to.len();
        Letters::new(at, must(bytes.get(..len), "it was put there"))
    }
}
/// Bare: how many bytes the longest name has.
pub(super) const ROOM: usize = 2 * carrick_nt_user::PipeName::LONGEST;

/// Where those sleep who wait for a name.
pub(crate) struct Gated<S: Sys>(Gate<News, ObjectL, S>);
impl<S: Sys> Pooled for Gated<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl State for News {
    type Shared = ();
    type Want = Heard;
    type Got = Then;
    const NAME: &'static str = "news of a pipe's name";
    /// So a hold looks no further than to the first one who has heard all. Somebody behind that one may have heard less, and misses nothing: the first one has looked into the
    /// list after all news, and has found nothing there.
    const FIFO: bool = true;
    fn ready(&self, _: &(), heard: &Heard) -> bool {
        self.is_new(*heard)
    }
    fn take(&mut self, _: &(), _: &Heard) -> Then {
        self.is_heard()
    }
}

/// What a handle of a pipe is good for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handled {
    pub(crate) rights: PipeRights,
    /// `FILE_FLAG_OVERLAPPED`: a read or a write of it may go on after its call.
    pub(crate) goes_on: bool,
}
/// What whoever comes gets. An end is there if bytes may go that way, also if their handle may not use it: it stays open for as long as they have the handle.
pub(crate) struct Side<S: Sys> {
    reads: Option<Ref<ReadEnd<S>>>,
    writes: Option<Ref<WriteEnd<S>>>,
    pub(crate) inside: Ref<Inside<S>>,
    bound: Bound<S>,
    hears: Ref<Hears<S>>,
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
/// What both sides know of a pipe, and all that a call needs that waits for somebody.
pub(crate) struct Inside<S: Sys> {
    pub(crate) session: Ref<Session<S>>,
    pub(crate) name: PipeName<S>,
    pub(crate) called: Called<S>,
    place: Locked<Place, ObjectL, S>,
    /// Whoever reads there hears that somebody has come, or that the server has gone.
    door: Reader<S>,
    /// The program that has made it.
    pub(crate) server: ThreadNr,
    pub(crate) asks: Asks,
    /// To the server, and from it.
    pub(crate) sizes: [Size; 2],
    _taken: Taken<S>,
}
#[derive(Clone, Copy)]
struct Place {
    /// `None` until it's in the list. Nothing can fail after that.
    nth: Option<Nth>,
    /// The program that has come.
    comer: Option<ThreadNr>,
}
impl Law for Place {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Pooled for Inside<S> {
    /// The door is closed by its side.
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Inside<S> {
    /// How the pipe is, and how many of its name have a server.
    ///
    /// Bare: a count.
    pub(crate) fn how_is<H: Level>(&self, at: &mut At<'_, H>) -> (Is, u32) {
        let nth = self.nth(at);
        InSession(&self.session.pipes, at).with(|all| all.how_is(&self.name, nth))
    }
    fn nth<H: Level>(&self, at: &mut At<'_, H>) -> Nth {
        let nth = self.place.with(at, |its, _| its.nth);
        must(nth, "nobody has a handle of a pipe that isn't in the list")
    }
    /// The program that has come.
    pub(crate) fn comer<H: Level>(&self, at: &mut At<'_, H>) -> Option<ThreadNr> {
        self.place.with(at, |its, _| its.comer)
    }
    /// Somebody has come, for whoever has a handle of the server's.
    fn has_come<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        self.door.look(at).others_gone
    }
}
/// All handles of the server's side. The pipe goes with the last of them.
pub(crate) struct Server<S: Sys> {
    pub(crate) inside: Ref<Inside<S>>,
    /// `None` too once it has gone.
    reads: Option<Ref<ReadEnd<S>>>,
    writes: Option<Ref<WriteEnd<S>>>,
    handled: Handled,
    bound: Bound<S>,
    hears: Ref<Hears<S>>,
    /// Its waits for somebody that go on after their call stand here. `None` once it has gone.
    door: Option<Ref<OpSide<S>>>,
    /// For this, and for the name.
    _taken: Taken<S>,
}
impl<S: Sys> Server<S> {
    pub(crate) fn handled(&self) -> Handled {
        self.handled
    }
}
impl<S: Sys> Pooled for Server<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        // First of all. Otherwise whoever waits would take the end of the door for somebody who comes.
        if let Some(door) = self.door.take() {
            OpSide::the_last_handle_goes(door, at)
        }
        let ends = (self.reads.take(), self.writes.take());
        let inside = &self.inside;
        if let Some(nth) = inside.place.with(at, |its, _| its.nth) {
            let mut list = InSession(&inside.session.pipes, at);
            goes(&mut list, &inside.name, nth, || drop(ends))
        }
    }
}

/// What a handle of a pipe with a name is for.
pub(crate) enum Sided<S: Sys> {
    Server(Ref<Server<S>>),
    Comer(Ref<Side<S>>, Handled),
}
impl<S: Sys> Clone for Sided<S> {
    fn clone(&self) -> Self {
        match self {
            Sided::Server(its) => Sided::Server(its.clone()),
            Sided::Comer(its, handled) => Sided::Comer(its.clone(), *handled),
        }
    }
}
impl<S: Sys> Sided<S> {
    pub(crate) fn inside(&self) -> &Ref<Inside<S>> {
        match self {
            Sided::Server(its) => &its.inside,
            Sided::Comer(its, _) => &its.inside,
        }
    }
    pub(crate) fn handled(&self) -> Handled {
        match self {
            Sided::Server(its) => its.handled,
            Sided::Comer(_, handled) => *handled,
        }
    }
    /// Where a port hears of this side.
    pub(crate) fn bound(&self) -> &Bound<S> {
        match self {
            Sided::Server(its) => &its.bound,
            Sided::Comer(its, _) => &its.bound,
        }
    }
    pub(crate) fn hears(&self) -> &Ref<Hears<S>> {
        match self {
            Sided::Server(its) => &its.hears,
            Sided::Comer(its, _) => &its.hears,
        }
    }
    /// Where operations of this side can go on.
    pub(crate) fn sides(&self) -> Sides<S> {
        let (reads, writes) = self.ends();
        Sides {
            reads: reads.and_then(|end| end.side().cloned()),
            writes: writes.and_then(|end| end.side().cloned()),
            door: match self {
                Sided::Server(its) => its.door.clone(),
                Sided::Comer(..) => None,
            },
            news: None,
        }
    }
    /// Where this handle may read.
    pub(crate) fn reads(&self) -> Option<&Ref<ReadEnd<S>>> {
        let may = self.handled().rights.reads() || wrong!(EverySideMayReadAndWrite);
        self.ends().0.filter(|_| may)
    }
    /// Where it may write.
    pub(crate) fn writes(&self) -> Option<&Ref<WriteEnd<S>>> {
        let may = self.handled().rights.writes() || wrong!(EverySideMayReadAndWrite);
        self.ends().1.filter(|_| may)
    }
    /// Both ends of this side, whatever its handle may do.
    pub(crate) fn ends(&self) -> BothOrOne<'_, S> {
        match self {
            Sided::Server(its) => (its.reads.as_ref(), its.writes.as_ref()),
            Sided::Comer(its, _) => (its.reads.as_ref(), its.writes.as_ref()),
        }
    }
    /// Nobody has come yet, so nothing can be read or written.
    pub(crate) fn listens<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        match self {
            Sided::Server(its) => !its.inside.has_come(at) && !wrong!(AServerNeedsNobody),
            Sided::Comer(..) => false,
        }
    }
    /// The other side has closed its ends. If a program has both of them, one is as good as the other.
    pub(crate) fn others_gone<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        AnEnd::of(self.ends()).is_some_and(|end| end.others_gone(at))
    }
}
type BothOrOne<'a, S> = (Option<&'a Ref<ReadEnd<S>>>, Option<&'a Ref<WriteEnd<S>>>);
/// One of a side's ends, to see whether the other side is still there.
enum AnEnd<S: Sys> {
    Reads(Ref<ReadEnd<S>>),
    Writes(Ref<WriteEnd<S>>),
}
impl<S: Sys> AnEnd<S> {
    fn of(ends: BothOrOne<'_, S>) -> Option<AnEnd<S>> {
        match ends {
            (Some(its), _) => Some(AnEnd::Reads(its.clone())),
            (None, Some(its)) => Some(AnEnd::Writes(its.clone())),
            (None, None) => None,
        }
    }
    fn others_gone<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        match self {
            AnEnd::Reads(its) => its.is_broken(at),
            AnEnd::Writes(its) => its.is_broken(at),
        }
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
    type Gate = Ref<Gated<S>>;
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
    /// Whoever waits for a name sleeps at a gate of its own.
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
    fn news<R>(&mut self, gate: &Ref<Gated<S>>, run: impl FnOnce(&mut News) -> R) -> R {
        gate.0.with(self.1, |news, _| run(news))
    }
}
/// A thread that can sleep, and the list of its session.
pub(crate) struct AThread<'a, 'c, S: Sys> {
    pub(crate) cx: &'a mut Cx<'c, S>,
    mine: &'a Stops<S>,
    session: &'a Session<S>,
    until: Until,
}
impl<'a, 'c, S: Sys> AThread<'a, 'c, S> {
    pub(crate) fn new(cx: &'a mut Cx<'c, S>, mine: &'a Stops<S>, session: &'a Session<S>) -> Self {
        AThread {
            cx,
            mine,
            session,
            until: Until::default(),
        }
    }
}
impl<S: Sys> Holds<Ours<S>> for AThread<'_, '_, S> {
    fn with<R>(&mut self, run: impl FnOnce(&mut PipeNames<Ours<S>>) -> R) -> R {
        InSession(&self.session.pipes, &mut self.cx.at).with(run)
    }
    fn news<R>(&mut self, gate: &Ref<Gated<S>>, run: impl FnOnce(&mut News) -> R) -> R {
        InSession(&self.session.pipes, &mut self.cx.at).news(gate, run)
    }
}
impl<S: Sys> Sleeps<Ours<S>> for AThread<'_, '_, S>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    type Ends = Over;
    fn begins(&mut self, patience: Patience) {
        let limit = match patience {
            Patience::For(time) => Limit::After(time),
            Patience::ForEver => Limit::Never,
        };
        self.until = limit.until(self.cx)
    }
    fn sleeps(&mut self, gate: &Ref<Gated<S>>, heard: Heard) -> Result<Then, Over> {
        self.mine.waits(self.cx, self.until, |cx, until| {
            gate.0.wait(&mut cx.at, &cx.me, heard, until)
        })
    }
}
/// `ConnectNamedPipe` at this server. The end is only there to see whether the other side is, and goes before the thread sleeps: otherwise it would keep the server's side open.
struct Waiting<'a, S: Sys>(&'a Inside<S>, Option<AnEnd<S>>);
impl<S: Sys> AtTheDoor<AThread<'_, '_, S>, Over> for Waiting<'_, S>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    fn is_closed(&mut self, list: &mut AThread<'_, '_, S>) -> bool {
        self.0.has_come(&mut list.cx.at)
    }
    fn others_gone(&mut self, list: &mut AThread<'_, '_, S>) -> bool {
        (self.1.as_ref()).is_some_and(|end| end.others_gone(&mut list.cx.at))
    }
    fn sleeps(&mut self, list: &mut AThread<'_, '_, S>) -> Result<(), Over> {
        self.1 = None;
        let door = &self.0.door;
        list.mine.waits(list.cx, Until::default(), |cx, until| {
            let awaits = Awaits::new(Counts::TheEnd, lookout::Awaits::Something);
            let watch = pin!(door.watch(&cx.me, awaits));
            wait_any(&mut cx.at, &cx.me, &[watch.as_ref()], until).map(|_| ())
        })
    }
}
/// Waits until somebody has come to this server, unless somebody has already. It lets go of the server first, so that its last handle can go meanwhile.
pub(crate) fn waits_at_the_door<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    server: Ref<Server<S>>,
) -> Result<(), NotMet<Over>>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let inside = server.inside.clone();
    let end = AnEnd::of((server.reads.as_ref(), server.writes.as_ref()));
    if wrong!(ACallKeepsItsServer) {
        #[expect(clippy::mem_forget, reason = "that's the mistake")]
        core::mem::forget(server)
    } else {
        drop(server)
    }
    let nth = inside.nth(&mut cx.at);
    let mut list = AThread::new(cx, mine, &inside.session);
    meets(&mut list, &inside.name, nth, Waiting(&inside, end))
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
/// What a program wants that makes a pipe.
pub(crate) struct Wanted<S: Sys> {
    pub(crate) name: PipeName<S>,
    pub(crate) called: Called<S>,
    pub(crate) asks: Asks,
    /// How large the pipe to the server is, and the one from it.
    pub(crate) sizes: [Size; 2],
    pub(crate) handled: Handled,
    pub(crate) server: ThreadNr,
}
/// `CreateNamedPipeW`. Says whether the name was there already.
pub(crate) fn new_server<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    wanted: Wanted<S>,
) -> Result<(Ref<Server<S>>, bool), NoServer> {
    let (name, asks) = (wanted.name.clone(), wanted.asks);
    let (server, side, door) = both(cx, all, session, wanted)?;
    let new = New {
        name_room: Vacant::new(&mut cx.at)?,
        free_room: Vacant::new(&mut cx.at)?,
        taken_room: Vacant::new(&mut cx.at)?,
        side,
        door,
        gate: Ref::new(&mut cx.at, &all.gates, Gated(Gate::new(News::NONE)))?,
    };
    let mut list = InSession(&session.pipes, &mut cx.at);
    let made: Made<_> = makes(&mut list, &name, asks, new).map_err(NoServer::NotMade)?;
    let place = &server.inside.place;
    place.with(&mut cx.at, |its, _| its.nth = Some(made.nth));
    Ok((server, made.was_there()))
}
type Both<S> = (Ref<Server<S>>, Ref<Side<S>>, Ref<Door<S>>);
/// Both sides and the door, before anybody knows them. A function of its own, as are those below it, because a kernel's stack is short.
#[inline(never)]
fn both<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    wanted: Wanted<S>,
) -> Result<Both<S>, NoServer> {
    let ([to, from], handled) = (wanted.sizes, wanted.handled);
    let direction = wanted.asks.direction;
    let goes_to = direction != Direction::FromTheServer;
    let goes_from = direction != Direction::ToTheServer;
    let (reads, other_writes) = one_way(cx, all, session, goes_to.then_some(to))?;
    let (other_reads, writes) = one_way(cx, all, session, goes_from.then_some(from))?;
    let (inside, door) = inside(cx, all, session, wanted)?;
    let other = other(cx, all, (other_reads, other_writes), &inside)?;
    let server = Server {
        inside: inside.clone(),
        reads,
        writes,
        handled,
        bound: Bound::to_none(),
        hears: hears(cx, all, session)?,
        door: Some(OpSide::reads(
            &mut cx.at,
            &all.going.operations,
            &inside.door,
        )?),
        // The third is its door's side.
        _taken: session.takes(Amount::of(3))?,
    };
    Ok((Ref::new(&mut cx.at, &all.servers, server)?, other, door))
}
/// The side of whoever will come.
#[inline(never)]
fn other<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    (reads, writes): EndsOfOneWay<S>,
    inside: &Ref<Inside<S>>,
) -> Result<Ref<Side<S>>, NoServer> {
    let other = Side {
        reads,
        writes,
        inside: inside.clone(),
        bound: Bound::to_none(),
        hears: hears(cx, all, &inside.session)?,
        _taken: inside.session.takes(Amount::ONE)?,
    };
    Ok(Ref::new(&mut cx.at, &all.sides, other)?)
}
type AndDoor<S> = (Ref<Inside<S>>, Ref<Door<S>>);
/// What both sides know, and the door's other end.
#[inline(never)]
fn inside<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Ref<Session<S>>,
    wanted: Wanted<S>,
) -> Result<AndDoor<S>, NoServer> {
    let (reader, door) = new_door(cx, all, session)?;
    let place = Place {
        nth: None,
        comer: None,
    };
    let inside = Inside {
        session: session.clone(),
        name: wanted.name,
        called: wanted.called,
        place: Locked::new(place),
        door: reader,
        server: wanted.server,
        asks: wanted.asks,
        sizes: wanted.sizes,
        _taken: session.takes(Amount::ONE)?,
    };
    Ok((Ref::new(&mut cx.at, &all.insides, inside)?, door))
}
#[inline(never)]
fn hears<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
) -> Result<Ref<Hears<S>>, NoServer> {
    let its = Hears::new(session.takes(Amount::ONE)?);
    Ok(Ref::new(&mut cx.at, &all.going.hears, its)?)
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
    // And one for each end, where operations can go on.
    let taken = session.takes(Amount::of(5))?;
    let (reads, writes) = pipes::new(cx, all, size, taken, Some(&all.going.operations))?;
    Ok((Some(reads), Some(writes)))
}
/// Whoever reads there waits until the other end goes.
#[inline(never)]
pub(crate) fn new_door<S: Sys>(
    cx: &mut Cx<'_, S>,
    all: &'static AllPipes<S>,
    session: &Session<S>,
) -> Result<(Reader<S>, Ref<Door<S>>), Early> {
    let by = cx.process().container().tally().clone();
    let (reader, end) = all.pipes.open(&mut cx.at, Pages(1), &by)?;
    let door = Door {
        end,
        _taken: session.takes(Amount::ONE)?,
    };
    Ok((reader, Ref::new(&mut cx.at, &all.doors, door)?))
}
/// `CreateFileW` with a pipe's name, by this program. `room` is what it needs beside the pipe: a place for a handle.
pub(crate) fn comes_to<S: Sys, R, E: From<NotCome>>(
    list: &mut AThread<'_, '_, S>,
    who: ThreadNr,
    name: &PipeName<S>,
    wants: Wants,
    room: impl FnMut(&mut AThread<'_, '_, S>) -> Result<R, E>,
) -> Result<(Ref<Side<S>>, R), E> {
    comes(list, name, wants, room, |list, side: &Ref<Side<S>>| {
        let place = &side.inside.place;
        place.with(&mut list.cx.at, |its, _| its.comer = Some(who))
    })
}
/// What Windows says to all of these is in `named_pipes.json`.
impl From<NotCome> for NtStatus {
    fn from(why: NotCome) -> NtStatus {
        match why {
            NotCome::Nobody => NtStatus::STATUS_OBJECT_NAME_NOT_FOUND,
            NotCome::NoneFree => NtStatus::STATUS_PIPE_NOT_AVAILABLE,
            NotCome::WrongDirection => NtStatus::STATUS_ACCESS_DENIED,
        }
    }
}
impl From<NotMade> for NtStatus {
    fn from(why: NotMade) -> NtStatus {
        match why {
            NotMade::TooMany => NtStatus::STATUS_INSTANCE_NOT_AVAILABLE,
            NotMade::NotTheFirst | NotMade::AnotherDirection => NtStatus::STATUS_ACCESS_DENIED,
        }
    }
}

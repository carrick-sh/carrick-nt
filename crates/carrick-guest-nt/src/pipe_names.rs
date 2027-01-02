//! The names of pipes: who may make one more of a name, who gets which, and when a name goes.
//!
//! **A server's pipe is in the list for as long as its server has it.** It's free until somebody comes, and then it's taken for good. Whoever comes
//! gets it in the hold in which it stops being free. So two never get the same one, and nobody gets one whose server has gone.
//!
//! **All that needs memory or can fail comes before the hold,** and all that the list doesn't need any more goes behind it. No hold walks a list: a name is
//! found by its letters, and the free pipes of a name are a list of their own.
//!
//! **Whoever waits for a name sleeps at a gate of its own, and what they hear there is only that there's news.** The list alone says whether a pipe is free.
//! They look at the count of the news first, then into the list, and then they sleep until the count is another one. Whoever changes the list does that first,
//! and tells the news behind it. So a change that the look has missed is news behind the count that was seen, and nobody sleeps on.
//!
//! The rules are written once, for any memory and any lock. The kernel runs them with its own (`ours`), and `model` with loom's.
use carrick_wire::{InARow, check, must, wrong};
use core::{num::NonZeroU32, time::Duration};

mod calls;
#[cfg(test)]
mod model;
mod ours;
#[cfg(test)]
mod tests;
pub(crate) use calls::{Local, asked, tell_name};
pub(crate) use ours::{Door, Gated, Inside, NamedPipes, Server, Side, Sided, new_door};

/// Which way the bytes go, as the server has said it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// `PIPE_ACCESS_INBOUND`
    ToTheServer,
    /// `PIPE_ACCESS_OUTBOUND`
    FromTheServer,
    /// `PIPE_ACCESS_DUPLEX`
    Both,
}
/// What somebody wants to do who comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wants {
    ToRead,
    ToWrite,
    Both,
}
impl Direction {
    fn has(self, wants: Wants) -> bool {
        match (self, wants) {
            (Direction::Both, _)
            | (Direction::ToTheServer, Wants::ToWrite)
            | (Direction::FromTheServer, Wants::ToRead) => true,
            (Direction::ToTheServer, Wants::ToRead | Wants::Both)
            | (Direction::FromTheServer, Wants::ToWrite | Wants::Both) => {
                wrong!(AnybodyMayComeEitherWay)
            }
        }
    }
}
/// How many pipes may have one name. The first one says it for all.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Most {
    Of(NonZeroU32),
    /// `PIPE_UNLIMITED_INSTANCES`
    Any,
}
/// What whoever makes a pipe wants.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asks {
    pub(crate) most: Most,
    /// How long somebody waits for the name who doesn't say it. Only the first pipe's counts.
    pub(crate) patience: Patience,
    pub(crate) direction: Direction,
    /// `FILE_FLAG_FIRST_PIPE_INSTANCE`: nobody else may have the name.
    pub(crate) is_first: bool,
}
/// How long somebody waits for a free pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Patience {
    For(Duration),
    /// `NMPWAIT_WAIT_FOREVER`
    ForEver,
}
/// Why there is no new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotMade {
    TooMany,
    NotTheFirst,
    AnotherDirection,
}
/// Why somebody who comes gets none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotCome {
    /// Nobody has the name.
    Nobody,
    /// Each of them is taken.
    NoneFree,
    WrongDirection,
}
/// Which pipe of a list it is. No other one ever gets the same number, so the free ones are in the order in which they were made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Nth(u64);
impl Nth {
    const FIRST: Nth = Nth(0);
}
impl InARow for Nth {
    fn after(self) -> Option<Nth> {
        self.0.checked_add(1).map(Nth)
    }
}

/// A map whose memory for one more entry is there before anybody needs it.
pub(crate) trait Entries<K, V>: Default {
    type Room;
    fn find(&mut self, key: &K) -> Option<&mut V>;
    /// There is none with this key yet.
    fn put(&mut self, room: Self::Room, key: K, value: V);
    fn take(&mut self, key: &K) -> Option<(Self::Room, V)>;
    /// The lowest key that is this one or higher.
    fn starting_at(&self, key: &K) -> Option<&K>;
}
/// Whose memory it is, and what a pipe is.
pub(crate) trait Kinds: Sized {
    type Name: Ord + Clone;
    /// What whoever comes gets.
    type Side;
    /// It's open for as long as nobody has come.
    type Door;
    type Names: Entries<Self::Name, Named<Self>>;
    type Free: Entries<Nth, Free<Self>>;
    type Taken: Entries<Nth, ()>;
    /// Where those sleep who wait for a name. All who have one have the same.
    type Gate: Clone;
}
type NameRoom<K> = <<K as Kinds>::Names as Entries<<K as Kinds>::Name, Named<K>>>::Room;
type FreeRoom<K> = <<K as Kinds>::Free as Entries<Nth, Free<K>>>::Room;
type TakenRoom<K> = <<K as Kinds>::Taken as Entries<Nth, ()>>::Room;

/// All pipes that have the same name.
pub(crate) struct Named<K: Kinds> {
    most: Most,
    direction: Direction,
    /// Those in both lists.
    ///
    /// Bare: a count.
    count: u32,
    free: K::Free,
    taken: K::Taken,
    /// The first one. A later name of the same letters begins with another.
    begins: Nth,
    patience: Patience,
    gate: K::Gate,
}
/// One that waits for somebody.
pub(crate) struct Free<K: Kinds> {
    side: K::Side,
    door: K::Door,
    /// For its place among those that are taken.
    room: TakenRoom<K>,
}
/// The whole list.
pub(crate) struct PipeNames<K: Kinds> {
    names: K::Names,
    next: Nth,
}
impl<K: Kinds> Default for PipeNames<K> {
    fn default() -> Self {
        PipeNames {
            names: K::Names::default(),
            next: Nth::FIRST,
        }
    }
}
/// Memory for one more pipe, and what it is for whoever comes.
pub(crate) struct New<K: Kinds> {
    pub(crate) name_room: NameRoom<K>,
    pub(crate) free_room: FreeRoom<K>,
    pub(crate) taken_room: TakenRoom<K>,
    pub(crate) side: K::Side,
    pub(crate) door: K::Door,
    /// For the name, if it's a new one.
    pub(crate) gate: K::Gate,
}
/// It's in the list.
pub(crate) struct Made<K: Kinds> {
    pub(crate) nth: Nth,
    /// `Some` if the name was there already, and then nobody needs this memory.
    was_there: Option<(NameRoom<K>, K::Gate)>,
    /// Who waits for the name sleeps there.
    gate: K::Gate,
}
impl<K: Kinds> Made<K> {
    pub(crate) fn was_there(&self) -> bool {
        self.was_there.is_some()
    }
}
/// What is out of the list, and goes behind the hold.
struct Out<K: Kinds> {
    _its: Option<(FreeRoom<K>, Free<K>)>,
    _taken: Option<(TakenRoom<K>, ())>,
    _name: Option<(NameRoom<K>, Named<K>)>,
    /// It was the only one with its name. Who still waits for that sleeps there.
    was_last: Option<K::Gate>,
}
/// What has become of a server's pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Is {
    Free,
    Taken,
    /// The server has gone.
    Over,
}
/// What somebody finds who waits for a name.
struct Found<K: Kinds> {
    begins: Nth,
    patience: Patience,
    gate: K::Gate,
    has_a_free_one: bool,
}

/// Each of these is a part of one hold.
impl<K: Kinds> PipeNames<K> {
    /// "Too many" comes before all else (`named_pipes.json`).
    fn makes(
        &mut self,
        name: &K::Name,
        asks: Asks,
        new: New<K>,
    ) -> Result<Made<K>, (NotMade, New<K>)> {
        let there = self.names.find(name);
        if let Some(named) = &there {
            let is_full = match named.most {
                Most::Of(most) => named.count >= most.get() && !wrong!(ANameHasNoLimit),
                Most::Any => false,
            };
            let refused = if is_full {
                Some(NotMade::TooMany)
            } else if asks.is_first && !wrong!(NobodyHasToBeTheFirst) {
                Some(NotMade::NotTheFirst)
            } else if asks.direction != named.direction {
                Some(NotMade::AnotherDirection)
            } else {
                None
            };
            if let Some(why) = refused {
                return Err((why, new));
            }
        }
        let nth = self.next;
        self.next = must(nth.after(), "nobody lives so long");
        let New {
            name_room,
            free_room,
            taken_room: room,
            side,
            door,
            gate,
        } = new;
        let its = Free { side, door, room };
        let (gate, was_there) = match there {
            Some(named) => {
                named.count = named.count.saturating_add(1);
                named.free.put(free_room, nth, its);
                (named.gate.clone(), Some((name_room, gate)))
            }
            None => {
                let mut free = K::Free::default();
                free.put(free_room, nth, its);
                let named = Named {
                    most: asks.most,
                    direction: asks.direction,
                    count: 1,
                    free,
                    taken: K::Taken::default(),
                    begins: nth,
                    patience: asks.patience,
                    gate: gate.clone(),
                };
                self.names.put(name_room, name.clone(), named);
                (gate, None)
            }
        };
        Ok(Made {
            nth,
            was_there,
            gate,
        })
    }
    /// The one that has been free for longest. A wrong direction comes before "all are taken" (`named_pipes_more.json`).
    fn finds(&mut self, name: &K::Name, wants: Wants) -> Result<Nth, NotCome> {
        let named = self.names.find(name).ok_or(NotCome::Nobody)?;
        let first = named.free.starting_at(&Nth::FIRST).copied();
        let is_wrong = !named.direction.has(wants);
        if is_wrong && !(first.is_none() && wrong!(AFullNameHidesAWrongDirection)) {
            return Err(NotCome::WrongDirection);
        }
        first.ok_or(NotCome::NoneFree)
    }
    /// `None` if somebody else has it.
    fn takes(&mut self, name: &K::Name, nth: Nth) -> Option<(FreeRoom<K>, K::Side, K::Door)> {
        let named = self.names.find(name)?;
        let (left, Free { side, door, room }) = named.free.take(&nth)?;
        named.taken.put(room, nth, ());
        Some((left, side, door))
    }
    fn goes(&mut self, name: &K::Name, nth: Nth) -> Out<K> {
        let named = must(self.names.find(name), "a name goes before its pipes");
        let its = named.free.take(&nth);
        let taken = if its.is_none() {
            named.taken.take(&nth)
        } else {
            None
        };
        check(its.is_some() || taken.is_some(), "a pipe goes twice");
        named.count = named.count.saturating_sub(1);
        let was_last = (named.count == 0).then(|| named.gate.clone());
        let goes_now = was_last.is_some() && !wrong!(APipesNameGoesLater);
        Out {
            _its: its,
            _taken: taken,
            _name: goes_now.then(|| self.names.take(name)).flatten(),
            was_last,
        }
    }
    /// How a server's pipe is now, and how many of its name have a server.
    ///
    /// Bare: a count.
    fn how_is(&mut self, name: &K::Name, nth: Nth) -> (Is, u32) {
        // A name that begins behind it is a new one of the same letters.
        let named = self.names.find(name).filter(|its| its.begins <= nth);
        let Some(named) = named else {
            return (Is::Over, 0);
        };
        let is = if named.free.starting_at(&nth) == Some(&nth) {
            Is::Free
        } else if named.taken.starting_at(&nth) == Some(&nth) {
            Is::Taken
        } else {
            Is::Over
        };
        (is, named.count)
    }
    /// For whoever waits for the name. `None` if nobody has it, or if it's another one than the one that they wait for.
    fn asks(&mut self, name: &K::Name, waits_for: Option<Nth>) -> Option<Found<K>> {
        let named = self.names.find(name)?;
        let is_another = waits_for.is_some_and(|its| its != named.begins);
        if is_another && !wrong!(WhoeverWaitsTakesAnyName) {
            return None;
        }
        Some(Found {
            begins: named.begins,
            patience: named.patience,
            gate: named.gate.clone(),
            has_a_free_one: named.free.starting_at(&Nth::FIRST).is_some(),
        })
    }
}

/// Which news somebody has heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heard(u64);
/// What a name's gate has: how often there was news.
///
/// **So many hear of it in one hold, and the last of them lets the next ones go in a hold of its own.** Nobody is woken who doesn't come to that: a thread that
/// is killed as it wakes is still on its way through here. While nobody more may go, there's always one who will say that others may.
#[derive(Debug)]
pub(crate) struct News {
    count: Heard,
    /// Bare: so many more may go.
    more: u32,
}
/// Whether whoever has heard it was the last one of a hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    GoesOn,
    LetsOthersGo,
}
impl News {
    /// Bare: a count of threads. A test is over sooner with few.
    const IN_ONE_HOLD: u32 = if cfg!(test) { 1 } else { 64 };
    pub(crate) const NONE: News = News {
        count: Heard(0),
        more: News::IN_ONE_HOLD,
    };
    pub(crate) fn is_new(&self, to: Heard) -> bool {
        self.more > 0 && self.count != to
    }
    /// Only if it [is new](Self::is_new).
    pub(crate) fn is_heard(&mut self) -> Then {
        self.more = self.more.saturating_sub(1);
        if self.more == 0 {
            Then::LetsOthersGo
        } else {
            Then::GoesOn
        }
    }
    fn comes(&mut self) {
        // Nobody lives until it's the same again.
        self.count = Heard(self.count.0.wrapping_add(1));
        self.goes_on()
    }
    fn goes_on(&mut self) {
        self.more = News::IN_ONE_HOLD
    }
}

/// The lock of a list, and that of a name's gate. Nobody has two of them at once.
pub(crate) trait Holds<K: Kinds> {
    fn with<R>(&mut self, run: impl FnOnce(&mut PipeNames<K>) -> R) -> R;
    /// Whoever sleeps there and may go is awake after it.
    fn news<R>(&mut self, gate: &K::Gate, run: impl FnOnce(&mut News) -> R) -> R;
}
/// Somebody who can sleep.
pub(crate) trait Sleeps<K: Kinds>: Holds<K> {
    /// The time is over, or the thread has to go.
    type Ends;
    /// From now on it sleeps for so long at most, in all.
    fn begins(&mut self, patience: Patience);
    /// Until there's other news than this.
    fn sleeps(&mut self, gate: &K::Gate, heard: Heard) -> Result<Then, Self::Ends>;
}
/// One more pipe of this name. If there is none, everything for it goes behind the hold.
pub(crate) fn makes<K: Kinds>(
    list: &mut impl Holds<K>,
    name: &K::Name,
    asks: Asks,
    new: New<K>,
) -> Result<Made<K>, NotMade> {
    let made = list.with(|all| all.makes(name, asks, new));
    let made = made.map_err(|(why, _new)| why)?;
    if !wrong!(ANewPipeTellsNobody) {
        list.news(&made.gate, News::comes)
    }
    Ok(made)
}
/// Somebody comes. `room` is all that they need for it and might not get: without that, nobody takes a pipe that would never be free again. `signs` runs
/// before the server can hear of it.
pub(crate) fn comes<K: Kinds, L: Holds<K>, R, E: From<NotCome>>(
    list: &mut L,
    name: &K::Name,
    wants: Wants,
    mut room: impl FnMut(&mut L) -> Result<R, E>,
    signs: impl FnOnce(&mut L, &K::Side),
) -> Result<(K::Side, R), E> {
    let has = if wrong!(WhoeverComesLooksForRoomLast) {
        None
    } else {
        Some(room(list)?)
    };
    let (left, side, door) = if wrong!(TwoComeToOnePipe) {
        let nth = list.with(|all| all.finds(name, wants))?;
        let its = list.with(|all| all.takes(name, nth));
        must(its, "two have come to one pipe")
    } else {
        list.with(|all| {
            let nth = all.finds(name, wants)?;
            let its = all.takes(name, nth);
            Ok::<_, NotCome>(must(its, "it was free in this very hold"))
        })?
    };
    drop(left);
    signs(list, &side);
    // Whoever waits at the door hears that somebody has come. That can't fail, and a kill doesn't stop it.
    if wrong!(TheDoorStaysOpen) {
        #[expect(clippy::mem_forget, reason = "that's the mistake")]
        core::mem::forget(door)
    } else {
        drop(door)
    }
    let has = match has {
        Some(has) => has,
        None => room(list)?,
    };
    Ok((side, has))
}
/// The server has let go of its last handle. First its pipe leaves the list, and is over by that. Then whoever waits hears it, for the name and at the door. Only
/// then `closes` closes the server's ends. So whoever comes gets one whose server is still there, or none.
pub(crate) fn goes<K: Kinds>(
    list: &mut impl Holds<K>,
    name: &K::Name,
    nth: Nth,
    closes: impl FnOnce(),
) {
    if wrong!(APipeGoesBeforeItsName) {
        closes();
        drop(list.with(|all| all.goes(name, nth)));
        return;
    }
    let mut out = list.with(|all| all.goes(name, nth));
    if let Some(gate) = out.was_last.take() {
        if wrong!(APipesNameGoesLater) {
            drop(list.with(|all| all.names.take(name)))
        }
        if !wrong!(TheLastServerTellsNobody) {
            list.news(&gate, News::comes)
        }
    }
    drop(out);
    closes()
}

/// Why `ConnectNamedPipe` doesn't say yes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotMet<E> {
    /// Somebody has come before.
    IsThere,
    /// And has gone again. Bytes of theirs may still be there.
    HasGone,
    /// The server's last handle has gone.
    Over,
    Ends(E),
}
/// How a server's own pipe looks to whoever waits at its door.
pub(crate) trait AtTheDoor<L, E> {
    /// Nobody has its writing end any more: somebody has come, or the server has gone.
    fn is_closed(&mut self, list: &mut L) -> bool;
    /// Whoever has come has closed their ends.
    fn others_gone(&mut self, list: &mut L) -> bool;
    /// Until it's closed.
    fn sleeps(&mut self, list: &mut L) -> Result<(), E>;
}
/// A server waits for somebody. **The door says only that it's over, and the list says how.**
pub(crate) fn meets<K: Kinds, L: Holds<K>, E>(
    list: &mut L,
    name: &K::Name,
    nth: Nth,
    mut door: impl AtTheDoor<L, E>,
) -> Result<(), NotMet<E>> {
    let came_before = door.is_closed(list);
    if !came_before {
        door.sleeps(list).map_err(NotMet::Ends)?
    }
    let (is, _) = list.with(|all| all.how_is(name, nth));
    let is = if wrong!(ADoorThatClosesIsAYes) {
        Is::Taken
    } else {
        is
    };
    check(is != Is::Free, "the door of a free pipe is closed");
    if is == Is::Over {
        return Err(NotMet::Over);
    }
    if !came_before {
        return Ok(());
    }
    Err(
        if door.others_gone(list) && !wrong!(OnlyTheDoorIsLookedAt) {
            NotMet::HasGone
        } else {
            NotMet::IsThere
        },
    )
}

/// Why nobody has to wait for a name any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NotFree<E> {
    /// Nobody has it, or its last server has gone. A new one may have the same letters by now.
    Nobody,
    Ends(E),
}
/// Somebody who waits for this name, and for no other of the same letters.
pub(crate) struct Waits<'n, K: Kinds> {
    name: &'n K::Name,
    begins: Nth,
    gate: K::Gate,
}
/// Whoever waits for a name begins here. `None` if one is free already.
pub(crate) fn begins_to_wait<'n, K: Kinds, L: Sleeps<K>>(
    list: &mut L,
    name: &'n K::Name,
    patience: Option<Patience>,
) -> Result<Option<Waits<'n, K>>, NotFree<L::Ends>> {
    let found = list.with(|all| all.asks(name, None));
    let found = found.ok_or(NotFree::Nobody)?;
    if found.has_a_free_one {
        return Ok(None);
    }
    list.begins(patience.unwrap_or(found.patience));
    Ok(Some(Waits {
        name,
        begins: found.begins,
        gate: found.gate,
    }))
}
/// Until one is free. It takes nothing, so somebody else may be faster than whoever has waited.
pub(crate) fn waits<K: Kinds, L: Sleeps<K>>(
    list: &mut L,
    its: Waits<'_, K>,
) -> Result<(), NotFree<L::Ends>> {
    let Waits { name, begins, gate } = its;
    let asks = |list: &mut L| {
        let found = list.with(|all| all.asks(name, Some(begins)));
        found.map_or(Err(NotFree::Nobody), |its| Ok(its.has_a_free_one))
    };
    let count = |list: &mut L| list.news(&gate, |news| news.count);
    loop {
        let heard = if wrong!(TheListIsAskedBeforeTheNews) {
            let is_free = asks(list)?;
            let heard = count(list);
            if is_free {
                return Ok(());
            }
            heard
        } else {
            let heard = count(list);
            if asks(list)? {
                return Ok(());
            }
            heard
        };
        let then = list.sleeps(&gate, heard).map_err(NotFree::Ends)?;
        if then == Then::LetsOthersGo && !wrong!(TheNewsStopsWithTheFirst) {
            list.news(&gate, News::goes_on)
        }
    }
}

//! The names of pipes: who may make one more of a name, who gets which, and when a name goes.
//!
//! **A server's pipe is in the list for as long as its server has it.** It's free until somebody comes, and then it's taken for good. Whoever comes
//! gets it in the hold in which it stops being free. So two never get the same one, and nobody gets one whose server has gone.
//!
//! **All that needs memory or can fail comes before the hold,** and all that the list doesn't need any more goes behind it. No hold walks a list: a name is
//! found by its letters, and the free pipes of a name are a list of their own.
//!
//! The rules are written once, for any memory and any lock. The kernel runs them with its own (`ours`), and `model` with loom's.
use carrick_wire::{InARow, check, must, wrong};
use core::num::NonZeroU32;

#[cfg(test)]
mod model;
mod ours;
#[cfg(test)]
mod tests;
pub(crate) use ours::{Door, NamedPipes, Server, Side};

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
    pub(crate) direction: Direction,
    /// `FILE_FLAG_FIRST_PIPE_INSTANCE`: nobody else may have the name.
    pub(crate) is_first: bool,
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
}
/// It's in the list.
pub(crate) struct Made<K: Kinds> {
    pub(crate) nth: Nth,
    /// `Some` if the name was there already, and then nobody needs this memory.
    was_there: Option<NameRoom<K>>,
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
    /// It was the only one with its name.
    was_last: bool,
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
        } = new;
        let its = Free { side, door, room };
        let was_there = match there {
            Some(named) => {
                named.count = named.count.saturating_add(1);
                named.free.put(free_room, nth, its);
                Some(name_room)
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
                };
                self.names.put(name_room, name.clone(), named);
                None
            }
        };
        Ok(Made { nth, was_there })
    }
    /// The one that has been free for longest.
    fn finds(&mut self, name: &K::Name, wants: Wants) -> Result<Nth, NotCome> {
        let named = self.names.find(name).ok_or(NotCome::Nobody)?;
        let nth = *named
            .free
            .starting_at(&Nth::FIRST)
            .ok_or(NotCome::NoneFree)?;
        if named.direction.has(wants) {
            Ok(nth)
        } else {
            Err(NotCome::WrongDirection)
        }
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
        let was_last = named.count == 0;
        let goes_now = was_last && !wrong!(APipesNameGoesLater);
        Out {
            _its: its,
            _taken: taken,
            _name: goes_now.then(|| self.names.take(name)).flatten(),
            was_last,
        }
    }
}

/// The lock of a list. Nobody has another one with it.
pub(crate) trait Holds<K: Kinds> {
    fn with<R>(&mut self, run: impl FnOnce(&mut PipeNames<K>) -> R) -> R;
}
/// One more pipe of this name. If there is none, everything for it goes behind the hold.
pub(crate) fn makes<K: Kinds>(
    list: &mut impl Holds<K>,
    name: &K::Name,
    asks: Asks,
    new: New<K>,
) -> Result<Made<K>, NotMade> {
    let made = list.with(|all| all.makes(name, asks, new));
    made.map_err(|(why, _new)| why)
}
/// Somebody comes. `room` is all that they need for it and might not get: without that, nobody takes a pipe that would never be free again.
pub(crate) fn comes<K: Kinds, R, E: From<NotCome>>(
    list: &mut impl Holds<K>,
    name: &K::Name,
    wants: Wants,
    mut room: impl FnMut() -> Result<R, E>,
) -> Result<(K::Side, R), E> {
    let has = if wrong!(WhoeverComesLooksForRoomLast) {
        None
    } else {
        Some(room()?)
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
    // Whoever waits at the door hears that somebody has come. That can't fail, and a kill doesn't stop it.
    if wrong!(TheDoorStaysOpen) {
        #[expect(clippy::mem_forget, reason = "that's the mistake")]
        core::mem::forget(door)
    } else {
        drop(door)
    }
    let has = match has {
        Some(has) => has,
        None => room()?,
    };
    Ok((side, has))
}
/// The server has let go of its last handle. First its pipe leaves the list, and only then `closes` closes the server's ends. So whoever comes gets one
/// whose server is still there, or none.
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
    let out = list.with(|all| all.goes(name, nth));
    if out.was_last && wrong!(APipesNameGoesLater) {
        drop(list.with(|all| all.names.take(name)))
    }
    closes();
    drop(out)
}

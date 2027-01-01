//! News of names on their way up to whoever watches all below a folder.
//!
//! **A change writes one record into the log of its own folder,** in the tree's hold that makes it. After that hold whoever has made it takes the log's news up, [one folder after the other](goes_up), in a
//! hold for each. What is there from others goes first. Both logs are in the same hold, so nobody can turn the order round.
//!
//! **Each folder on the way puts its name before the news, and that name is asked without a lock.** It's still right in the hold, because a folder isn't renamed while something in it is open, or has just left
//! and its news aren't up yet ([`Leaving`]).
//!
//! **Whoever begins to watch hears of nothing that was before.** Such news may still be on their way up then, and of a move maybe only one half. So each has the [number](When) of the hold in which it was
//! written, and both halves of a move have the same one. Whether anybody watches is asked in that hold too.
//!
//! A log never grows. Whoever reads it too late hears that [something is lost](Heard::SomeAreLost), and on the way up that is news like any other.
use super::{Name, OpenNames, Records, Table, TheName, settles};
use crate::changes::Whole;
use carrick_nt_abi::NtStatus;
use carrick_wire::wrong;
use core::ops::DerefMut;

/// So many news are in a folder's log.
///
/// Bare: a count.
pub const IN_A_LOG: usize = 16;
/// What has happened, and the way to it from the folder whose log it's in.
pub trait Tale: Clone {
    /// A folder's name, and room for it. It's made without a lock.
    type Link;
    /// The same, as the folder above sees it. It takes no memory.
    #[must_use]
    fn inside(self, folder: Self::Link) -> Self;
}
/// What a reader finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard<T> {
    /// This is next.
    This(T),
    /// There was more than the log has room for. What follows is right, but something before it is missing.
    SomeAreLost,
}
/// How far somebody has read a log, or has written it.
///
/// Bare: a count of news since the log began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place(u64);
impl Place {
    fn next(self) -> Place {
        Place(self.0.saturating_add(1))
    }
    fn slot(self) -> usize {
        let many = u64::try_from(IN_A_LOG).unwrap_or(u64::MAX);
        usize::try_from(self.0.checked_rem(many).unwrap_or(0)).unwrap_or(0)
    }
}
/// In which hold something was written. They are counted for the whole table.
///
/// Bare: a count of holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct When(u64);
#[derive(Clone, Debug)]
struct Entry<T> {
    when: When,
    heard: Heard<T>,
}
/// Somebody who watches a folder: how far they have read, and since when.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "it counts until it ends"]
pub struct Reader {
    folder: Option<TheName>,
    whole: Whole,
    from: Place,
    since: When,
}
/// Who watches in the whole table, and the number of the last hold in which something was written.
#[derive(Debug, Default)]
pub(super) struct Watched {
    all_below_count: u32,
    last: When,
}
/// The news of one folder, the last ones only.
#[derive(Debug)]
pub struct Log<T> {
    ring: [Option<Entry<T>>; IN_A_LOG],
    /// How many watch this folder.
    readers_count: u32,
    /// Behind the last one.
    end: Place,
    /// As far as they have gone up.
    up: Place,
}
impl<T> Default for Log<T> {
    fn default() -> Self {
        Log {
            ring: [const { None }; IN_A_LOG],
            readers_count: 0,
            end: Place(0),
            up: Place(0),
        }
    }
}
impl<T: Clone> Log<T> {
    /// What had to go for it is dropped after the hold.
    fn comes(&mut self, its: Entry<T>) -> Option<Entry<T>> {
        let old = self.ring.get_mut(self.end.slot());
        let old = old.and_then(|slot| slot.replace(its));
        self.end = self.end.next();
        old
    }
    /// The next one from that place. `None` if there is none yet.
    fn read(&self, from: &mut Place) -> Option<Entry<T>> {
        let many = u64::try_from(IN_A_LOG).unwrap_or(u64::MAX);
        let first = Place(self.end.0.saturating_sub(many));
        if *from < first {
            *from = first;
            if !wrong!(NobodyHearsOfALoss) {
                // Nobody knows any more when they were written. So everybody hears of it.
                return Some(Entry {
                    when: When(u64::MAX),
                    heard: Heard::SomeAreLost,
                });
            }
        }
        if *from >= self.end {
            return None;
        }
        let its = self.ring.get(from.slot())?.clone();
        *from = from.next();
        its
    }
    fn goes_up(&mut self) -> Option<Entry<T>> {
        let mut up = self.up;
        let its = self.read(&mut up);
        self.up = up;
        its
    }
}
/// What a table needs for its news.
pub trait Tells {
    /// What is told.
    type Tale: Tale;
    /// A log, and its memory.
    type Log: DerefMut<Target = Log<Self::Tale>>;
}
type Link<L> = <<L as Tells>::Tale as Tale>::Link;
type EntryOf<L> = Entry<<L as Tells>::Tale>;
type Gone<L> = Option<EntryOf<L>>;
/// Somebody's news: in whose log they are, and how far that has to go up. `None` is the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "nobody above hears of it until they go up"]
pub struct Written {
    log: Option<TheName>,
    upto: Place,
}
/// A name has gone from this folder, which keeps its own name until [the news are up](Leaving::ends).
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the folder keeps its name until this ends"]
pub struct Leaving(pub(super) TheName);
impl Leaving {
    /// The folder.
    pub fn folder(&self) -> TheName {
        self.0
    }
    /// The news are up, and nobody holds a lock.
    pub fn ends(self, table: &mut impl Table) {
        let Leaving(folder) = self;
        table.with(|all| {
            if let Some(its) = all.names.find(&folder.key()) {
                its.leaving = its.leaving.saturating_sub(1)
            }
        });
        settles(table, Some(folder))
    }
}
/// What a step up has done.
enum Step {
    /// There is more before the caller's own news, or these are next.
    OneMore,
    Up(Written),
    /// The folder has gone. Whoever has removed it has taken its news up.
    NobodyIsAbove,
}
impl<L: super::Lists> OpenNames<L> {
    fn log(&mut self, of: Option<TheName>) -> Option<&mut Option<L::Log>> {
        match of {
            None => Some(&mut self.top),
            Some(name) => self.names.find(&name.key()).map(|its| &mut its.log),
        }
    }
    /// Without room the news are lost, and nobody is told. So whoever has none makes no change.
    fn writes(
        &mut self,
        folder: Option<TheName>,
        room: &mut Option<L::Log>,
        its: EntryOf<L>,
    ) -> (Option<Written>, Gone<L>) {
        let Some(log) = self.log(folder) else {
            return (None, None);
        };
        if log.is_none() {
            *log = room.take()
        }
        let Some(log) = log else {
            return (None, None);
        };
        let old = log.comes(its);
        let written = Written {
            log: folder,
            upto: log.end,
        };
        (Some(written), old)
    }
    /// The next one of a folder's news goes up, by the folder's name.
    fn steps_up(
        &mut self,
        (from, upto): (TheName, Place),
        link: Option<Link<L>>,
        room: &mut Option<L::Log>,
    ) -> (Step, Gone<L>) {
        let Some(its) = self.names.find(&from.key()) else {
            return (Step::NobodyIsAbove, None);
        };
        if its.is == Name::Gone {
            return (Step::NobodyIsAbove, None);
        }
        let above = its.above;
        let Some(log) = &mut its.log else {
            return (Step::NobodyIsAbove, None);
        };
        // Another one may have taken them along already.
        let next = if log.up < upto { log.goes_up() } else { None };
        let are_up = log.up >= upto;
        let old = next.and_then(|next| self.writes(above, room, goes_inside::<L>(next, link)).1);
        if !are_up {
            return (Step::OneMore, old);
        }
        let end = self
            .log(above)
            .and_then(|log| log.as_ref().map(|it| it.end));
        let written = Written {
            log: above,
            upto: end.unwrap_or_default(),
        };
        (Step::Up(written), old)
    }
}
#[cfg(carrick_planted)]
impl<L: super::Lists> OpenNames<L> {
    /// The mistake: the next one is in no log for a while.
    fn takes(&mut self, (from, upto): (TheName, Place)) -> Option<(Option<TheName>, EntryOf<L>)> {
        let its = self.names.find(&from.key())?;
        let log = its.log.as_mut().filter(|log| log.up < upto)?;
        log.goes_up().map(|next| (its.above, next))
    }
}
/// Without memory for the name nobody can say where it is.
fn goes_inside<L: Tells>(its: EntryOf<L>, link: Option<Link<L>>) -> EntryOf<L> {
    let Entry { when, heard } = its;
    let heard = match (heard, link) {
        (Heard::This(its), Some(link)) => Heard::This(its.inside(link)),
        (Heard::This(_), None) | (Heard::SomeAreLost, _) => Heard::SomeAreLost,
    };
    Entry { when, heard }
}
/// One half of a change: in which folder, and what. `None` is the top.
pub type Half<L> = (Option<TheName>, <L as Tells>::Tale);
/// A change, in the tree's hold that makes it. A move out of a folder has two halves, and nobody begins to watch between them. Only what somebody above may want to hear has to [go up](goes_up).
pub fn writes<T: Table>(
    table: &mut T,
    rooms: [Option<<T::Lists as Tells>::Log>; 2],
    halves: [Option<Half<T::Lists>>; 2],
) -> [Option<Written>; 2] {
    let (mut rooms, mut halves) = (rooms, halves);
    let (written, _old) = table.with(|all| {
        let when = When(all.watched.last.0.saturating_add(1));
        all.watched.last = when;
        let goes_up = all.watched.all_below_count != 0;
        let [first, second] = &mut rooms;
        let [one, other] = &mut halves;
        let mut writes = |room: &mut Option<<T::Lists as Tells>::Log>,
                          half: &mut Option<Half<T::Lists>>| {
            let Some((folder, tale)) = half.take() else {
                return (None, None);
            };
            let log = all.log(folder).and_then(|log| log.as_ref());
            if !goes_up && log.is_none_or(|log| log.readers_count == 0) {
                return (None, None);
            }
            let heard = Heard::This(tale);
            let (written, old) = all.writes(folder, room, Entry { when, heard });
            (written.filter(|_| goes_up), old)
        };
        let (first, old) = writes(first, one);
        let (second, older) = writes(second, other);
        ([first, second], (old, older))
    });
    written
}
impl Reader {
    /// Somebody begins to watch a folder that they have open, and hears of what happens from now on. Without a record of it, it has gone.
    pub fn begins<T: Table>(
        table: &mut T,
        folder: Option<TheName>,
        whole: Whole,
        room: <T::Lists as Tells>::Log,
    ) -> Result<Reader, NtStatus> {
        let mut room = Some(room);
        table.with(|all| {
            let log = all.log(folder).ok_or(NtStatus::STATUS_DELETE_PENDING)?;
            if log.is_none() {
                *log = room.take()
            }
            let log = log
                .as_mut()
                .ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES)?;
            log.readers_count = log.readers_count.saturating_add(1);
            let from = log.end;
            if whole == Whole::Yes {
                let count = &mut all.watched.all_below_count;
                *count = count.saturating_add(1)
            }
            Ok(Reader {
                folder,
                whole,
                from,
                since: all.watched.last,
            })
        })
    }
    /// What is next for it. `None` if there is nothing yet.
    pub fn reads<T: Table>(&mut self, table: &mut T) -> Option<Heard<<T::Lists as Tells>::Tale>> {
        table.with(|all| {
            let log = all.log(self.folder)?.as_ref()?;
            // No more than what fits into a log is older.
            loop {
                let its = log.read(&mut self.from)?;
                if its.when > self.since || wrong!(AWatchHearsOfWhatWasBefore) {
                    return Some(its.heard);
                }
            }
        })
    }
    /// It doesn't watch any more.
    pub fn ends(self, table: &mut impl Table) {
        table.with(|all| {
            if let Some(Some(log)) = all.log(self.folder) {
                log.readers_count = log.readers_count.saturating_sub(1)
            }
            if self.whole == Whole::Yes {
                let count = &mut all.watched.all_below_count;
                *count = count.saturating_sub(1)
            }
        })
    }
}
/// What a folder needs to hand over its own news if it goes. It's made before the hold, and dropped after it.
pub struct HandsOver<L: Tells> {
    room: Option<L::Log>,
    links: [Option<Link<L>>; IN_A_LOG],
    /// One more than the log has, for the word that some are lost.
    old: [Gone<L>; IN_A_LOG + 1],
}
impl<L: Tells> HandsOver<L> {
    /// Room for a log, and the folder's name once for each of its news.
    pub fn of(room: Option<L::Log>, links: [Option<Link<L>>; IN_A_LOG]) -> HandsOver<L> {
        HandsOver {
            room,
            links,
            old: [const { None }; IN_A_LOG + 1],
        }
    }
}
impl<L: super::Lists> OpenNames<L> {
    /// The folder goes, and its own news go up before those of its end. **That is in the very hold in which its name goes:** whoever is on the way through it stops from then on, and the record may go with the
    /// next one who leaves.
    pub(super) fn hands_over(&mut self, folder: TheName, by: &mut HandsOver<L>) {
        if wrong!(ARemovedFolderKeepsItsNews) {
            return;
        }
        let HandsOver { room, links, old } = by;
        let above = self.names.find(&folder.key()).and_then(|its| its.above);
        let mut links = links.iter_mut();
        for old in old {
            let log = self.log(Some(folder)).and_then(|log| log.as_mut());
            let Some(next) = log.and_then(|log| log.goes_up()) else {
                return;
            };
            let link = match next.heard {
                Heard::This(_) => links.next().and_then(Option::take),
                Heard::SomeAreLost => None,
            };
            *old = self.writes(above, room, goes_inside::<L>(next, link)).1
        }
    }
}
/// Somebody's news go up to the top, and all that were written before them. Nobody holds a lock. All folders on the way know that something in them is open, or is [leaving](Leaving).
pub fn goes_up<T: Table>(
    table: &mut T,
    its: Written,
    mut called: impl FnMut(TheName) -> Option<Link<T::Lists>>,
    mut room: impl FnMut() -> Option<<T::Lists as Tells>::Log>,
) {
    let mut its = its;
    while let Some(from) = its.log {
        let (link, mut room) = (called(from), room());
        if link.is_none() && wrong!(AnEndedProgramTellsNobody) {
            return;
        }
        #[cfg(carrick_planted)]
        if wrong!(NewsLieNowhereOnTheirWay)
            && let Some((above, next)) = table.with(|all| all.takes((from, its.upto)))
        {
            let next = goes_inside::<T::Lists>(next, link);
            let _written = table.with(|all| all.writes(above, &mut room, next));
            continue;
        }
        let (step, _old) = table.with(|all| all.steps_up((from, its.upto), link, &mut room));
        match step {
            Step::OneMore => {}
            Step::Up(next) => its = next,
            Step::NobodyIsAbove => return,
        }
    }
}

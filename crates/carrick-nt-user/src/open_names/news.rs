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
//! A log never grows. Whoever reads it too late hears that [something is lost](Heard::SomeAreLost), and on the way up that is news like any other. The same is said where nobody has memory for a
//! log, and that word needs none. So whoever watches has a true story, or hears that some of it is missing.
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
pub(super) struct Entry<T> {
    when: When,
    heard: Heard<T>,
}
impl<T> Entry<T> {
    /// Nobody knows any more when the lost ones were written. So everybody hears of it.
    const LOST: Entry<T> = Entry {
        when: When(u64::MAX),
        heard: Heard::SomeAreLost,
    };
}
/// Somebody who watches a folder: how far they have read, and since when.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "it counts until it ends"]
pub struct Reader {
    nr: WatchNr,
    folder: Option<TheName>,
    whole: Whole,
    from: Place,
    since: When,
}
/// So many watch one folder at most.
///
/// Bare: a count.
pub const OF_A_FOLDER: u32 = 64;
/// So many of a container's watches hear of all below their folder at most.
///
/// Bare: a count.
pub const OF_ALL_BELOW: u32 = 64;
/// Which watch. No other one ever has the same.
///
/// Bare: a count of watches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct WatchNr(u64);
impl WatchNr {
    fn after(self) -> WatchNr {
        WatchNr(self.0.saturating_add(1))
    }
}
/// By this a folder's watches are found, one after the other.
pub type WatchKey = (Option<TheName>, WatchNr);
type WatchRoom<L> = <<L as super::Lists>::Watches as Records<WatchKey, <L as Tells>::Watch>>::Room;
/// Who watches in the whole table, and the number of the last hold in which something was written.
#[derive(Debug, Default)]
pub(super) struct Watched {
    /// How many watch at all.
    count: u32,
    all_below_count: u32,
    last: When,
    next: WatchNr,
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
                return Some(Entry::LOST);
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
/// What a folder keeps of its news.
///
/// Bare: a log, as the table [has it](Tells).
#[derive(Debug)]
pub(super) enum News<G> {
    /// Nobody has written anything, or all of it is up.
    Nothing,
    /// There was something, and no memory for a log. This needs none. It goes up like a record, and a log that comes later begins with it.
    SomeAreLost,
    Log(G),
}
impl<G: DerefMut<Target = Log<T>>, T: Clone> News<G> {
    fn log(&self) -> Option<&Log<T>> {
        match self {
            News::Nothing | News::SomeAreLost => None,
            News::Log(log) => Some(log),
        }
    }
    fn log_mut(&mut self) -> Option<&mut Log<T>> {
        match self {
            News::Nothing | News::SomeAreLost => None,
            News::Log(log) => Some(log),
        }
    }
    /// From here on there is a log, if there is room for one.
    fn has_a_log(&mut self, room: &mut Option<G>) {
        let has_lost = match self {
            News::Nothing => false,
            News::SomeAreLost => true,
            News::Log(_) => return,
        };
        let Some(mut log) = room.take() else { return };
        if has_lost && !wrong!(ANewLogForgetsALoss) {
            // It's empty, so nothing has to go for this.
            let _nothing = log.comes(Entry::LOST);
        }
        *self = News::Log(log)
    }
    /// What had to go, or has no place, is dropped after the hold.
    fn comes(&mut self, room: &mut Option<G>, its: Entry<T>) -> Option<Entry<T>> {
        self.has_a_log(room);
        match self {
            News::Log(log) => log.comes(its),
            News::Nothing | News::SomeAreLost => {
                if !wrong!(NewsWithoutMemoryVanish) {
                    *self = News::SomeAreLost
                }
                Some(its)
            }
        }
    }
    /// Behind the last one. The word that some are lost is the first in a log that comes later.
    fn end(&self) -> Place {
        match self {
            News::Nothing => Place::default(),
            News::SomeAreLost => Place::default().next(),
            News::Log(log) => log.end,
        }
    }
    /// Another one may have taken them along, and a log that came later counts anew. So nothing is left if all that is there is up.
    fn are_up(&self, upto: Place) -> bool {
        match self {
            News::Nothing => true,
            News::SomeAreLost => false,
            News::Log(log) => log.up >= upto.min(log.end),
        }
    }
    fn goes_up(&mut self) -> Option<Entry<T>> {
        match self {
            News::Nothing => None,
            News::SomeAreLost => {
                *self = News::Nothing;
                Some(Entry::LOST)
            }
            News::Log(log) => log.goes_up(),
        }
    }
}
/// What a table needs for its news.
pub trait Tells {
    /// Somebody who watches, as whoever has news finds them.
    type Watch: Clone;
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
    goes: Goes,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goes {
    Up,
    /// Nobody watches all below a folder, so only its own folder hears of it.
    NoFurther,
}
/// A name has gone from this folder, which keeps its own name until [the news are up](Leaving::ends).
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the folder keeps its name until this ends"]
pub struct Leaving(pub(super) TheName);
impl Written {
    /// Whether folders above hear of it too. Then whoever [takes it up](goes_up) needs their names.
    pub fn goes_further(&self) -> bool {
        self.goes == Goes::Up && self.log.is_some()
    }
}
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
    fn news(&mut self, of: Option<TheName>) -> Option<&mut News<L::Log>> {
        match of {
            None => Some(&mut self.top),
            Some(name) => self.names.find(&name.key()).map(|its| &mut its.news),
        }
    }
    /// All that is in a folder's log so far.
    pub(super) fn all_of(&mut self, folder: Option<TheName>) -> Option<Written> {
        let upto = self.news(folder)?.end();
        let goes = Goes::NoFurther;
        Some(Written {
            log: folder,
            upto,
            goes,
        })
    }
    fn next_watch(&self, of: Option<TheName>, from: WatchNr) -> Option<(WatchNr, L::Watch)> {
        let ((folder, nr), watch) = self.watches.starting_at(&(of, from))?;
        (*folder == of).then(|| (*nr, watch.clone()))
    }
    /// Without room only the word that [some are lost](News::SomeAreLost) is written.
    fn writes(
        &mut self,
        folder: Option<TheName>,
        room: &mut Option<L::Log>,
        its: EntryOf<L>,
    ) -> (Option<Written>, Gone<L>) {
        let Some(news) = self.news(folder) else {
            return (None, Some(its));
        };
        let old = news.comes(room, its);
        let written = Written {
            log: folder,
            upto: news.end(),
            goes: Goes::Up,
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
        let next = if its.news.are_up(upto) {
            None
        } else {
            its.news.goes_up()
        };
        let are_up = its.news.are_up(upto);
        let old = next.and_then(|next| self.writes(above, room, goes_inside::<L>(next, link)).1);
        if !are_up {
            return (Step::OneMore, old);
        }
        let end = self.news(above).map(|news| news.end());
        let written = Written {
            log: above,
            upto: end.unwrap_or_default(),
            goes: Goes::Up,
        };
        (Step::Up(written), old)
    }
}
#[cfg(carrick_planted)]
impl<L: super::Lists> OpenNames<L> {
    /// The mistake: the next one is in no log for a while.
    fn takes(&mut self, (from, upto): (TheName, Place)) -> Option<(Option<TheName>, EntryOf<L>)> {
        let its = self.names.find(&from.key())?;
        if its.news.are_up(upto) {
            return None;
        }
        its.news.goes_up().map(|next| (its.above, next))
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
            let log = all.news(folder).and_then(|news| news.log());
            if !goes_up && log.is_none_or(|log| log.readers_count == 0) {
                return (None, None);
            }
            let heard = Heard::This(tale);
            let (written, old) = all.writes(folder, room, Entry { when, heard });
            if !goes_up {
                if let Some(log) = all.news(folder).and_then(|news| news.log_mut())
                    && !wrong!(OldNewsGoUpLater)
                {
                    // Whoever begins to watch from further up isn't to hear of it, also not that it's lost.
                    log.up = log.end
                }
                let goes = Goes::NoFurther;
                return (written.map(|its| Written { goes, ..its }), old);
            }
            (written, old)
        };
        let (first, old) = writes(first, one);
        let (second, older) = writes(second, other);
        ([first, second], (old, older))
    });
    written
}
/// Whether anybody watches anything now. Whoever is about to make a change asks before it, because news take memory, and there is none to be had in the hold. Without news, somebody who begins
/// to watch between the two hears that something is lost.
pub fn anybody_watches(table: &mut impl Table) -> bool {
    table.with(|all| all.watched.count != 0)
}
/// Where somebody is in a folder's log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Looks {
    folder: Option<TheName>,
    from: Place,
    since: When,
}
/// What is there, and the place behind it. `None` is something from before the watch.
type Looked<L> = (Option<Heard<<L as Tells>::Tale>>, Place);
impl Looks {
    /// The next one up to these, if they are in that folder's log. It may be older than the watch.
    pub(super) fn looks<T: Table>(self, table: &mut T, upto: Written) -> Option<Looked<T::Lists>> {
        table.with(|all| {
            let log = all.news(self.folder)?.log()?;
            let mut from = self.from;
            if upto.log != self.folder || from >= upto.upto {
                return None;
            }
            let its = log.read(&mut from)?;
            let is_new = its.when > self.since || wrong!(AWatchHearsOfWhatWasBefore);
            Some((is_new.then_some(its.heard), from))
        })
    }
}
impl Reader {
    pub(super) fn at(&self) -> Looks {
        Looks {
            folder: self.folder,
            from: self.from,
            since: self.since,
        }
    }
    pub(super) fn is_at(&mut self, place: Place) {
        self.from = place
    }
    /// Somebody begins to watch a folder that they have open, and hears of what happens from now on. Without a record of it, it has gone.
    pub fn begins<T: Table>(
        table: &mut T,
        folder: Option<TheName>,
        whole: Whole,
        room: <T::Lists as Tells>::Log,
    ) -> Result<Reader, NtStatus> {
        let mut room = Some(room);
        table.with(|all| {
            let all_below_count = all.watched.all_below_count;
            let news = all.news(folder).ok_or(NtStatus::STATUS_DELETE_PENDING)?;
            news.has_a_log(&mut room);
            let log = news
                .log_mut()
                .ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES)?;
            let are_too_many = log.readers_count >= OF_A_FOLDER
                || whole == Whole::Yes && all_below_count >= OF_ALL_BELOW;
            if are_too_many && !wrong!(AnyNumberWatches) {
                return Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
            }
            log.readers_count = log.readers_count.saturating_add(1);
            let from = log.end;
            all.watched.count = all.watched.count.saturating_add(1);
            if whole == Whole::Yes {
                let count = &mut all.watched.all_below_count;
                *count = count.saturating_add(1)
            }
            let nr = all.watched.next;
            all.watched.next = nr.after();
            Ok(Reader {
                nr,
                folder,
                whole,
                from,
                since: all.watched.last,
            })
        })
    }
    /// By this the table [finds](is_found) its watch.
    pub fn key(&self) -> WatchKey {
        (self.folder, self.nr)
    }
    /// What is next for it. `None` if there is nothing yet.
    pub fn reads<T: Table>(&mut self, table: &mut T) -> Option<Heard<<T::Lists as Tells>::Tale>> {
        table.with(|all| {
            let log = all.news(self.folder)?.log()?;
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
        let _left = table.with(|all| {
            let left = all.watches.take(&(self.folder, self.nr));
            if let Some(log) = all.news(self.folder).and_then(|news| news.log_mut()) {
                log.readers_count = log.readers_count.saturating_sub(1)
            }
            all.watched.count = all.watched.count.saturating_sub(1);
            if self.whole == Whole::Yes {
                let count = &mut all.watched.all_below_count;
                *count = count.saturating_sub(1)
            }
            left
        });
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
    /// Room for a log, and the folder's name once for each of its news. What isn't there is missing in the story, and that is said.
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
    ///
    /// Without what it needs only the word that some are lost goes up.
    pub(super) fn hands_over(&mut self, folder: TheName, by: Option<&mut HandsOver<L>>) -> Gone<L> {
        if wrong!(ARemovedFolderKeepsItsNews) {
            return None;
        }
        let its = self.names.find(&folder.key())?;
        let above = its.above;
        let Some(HandsOver { room, links, old }) = by else {
            if its.news.are_up(its.news.end()) {
                return None;
            }
            return self.writes(above, &mut None, Entry::LOST).1;
        };
        let mut links = links.iter_mut();
        for old in old {
            let next = self.news(Some(folder))?.goes_up()?;
            let link = match next.heard {
                Heard::This(_) => links.next().and_then(Option::take),
                Heard::SomeAreLost => None,
            };
            *old = self.writes(above, room, goes_inside::<L>(next, link)).1
        }
        None
    }
}
/// From here on whoever has news finds this watch. What was written since its reader began is to be brought to it by whoever has made it.
pub fn is_found<T: Table>(
    table: &mut T,
    key: WatchKey,
    room: WatchRoom<T::Lists>,
    watch: <T::Lists as Tells>::Watch,
) -> Option<Written> {
    table.with(|all| {
        all.watches.put(room, key, watch);
        let (folder, _) = key;
        all.all_of(folder)
    })
}
/// Whoever watches the folder in whose log these are, one after the other. Nobody holds a lock.
///
/// A watch that comes meanwhile isn't among them: it [looks for itself](is_found).
fn each_watch<T: Table>(
    table: &mut T,
    its: Written,
    brings: &mut impl FnMut(&mut T, <T::Lists as Tells>::Watch, Written),
) {
    let (mut from, end) = (WatchNr::default(), table.with(|all| all.watched.next));
    while let Some((nr, watch)) = table.with(|all| all.next_watch(its.log, from)) {
        if nr >= end {
            return;
        }
        from = nr.after();
        brings(table, watch, its)
    }
}
/// Somebody's news go up to the top, and all that were written before them. Nobody holds a lock. All folders on the way know that something in them is open, or is [leaving](Leaving).
pub fn goes_up<T: Table>(
    table: &mut T,
    its: Written,
    mut called: impl FnMut(&mut T, TheName) -> Option<Link<T::Lists>>,
    mut room: impl FnMut(&mut T) -> Option<<T::Lists as Tells>::Log>,
    mut brings: impl FnMut(&mut T, <T::Lists as Tells>::Watch, Written),
) {
    let mut its = its;
    each_watch(table, its, &mut brings);
    while let Some(from) = its.log {
        if its.goes == Goes::NoFurther {
            return;
        }
        let (link, mut room) = (called(table, from), room(table));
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
            Step::Up(next) => {
                its = next;
                each_watch(table, its, &mut brings)
            }
            Step::NobodyIsAbove => return,
        }
    }
}

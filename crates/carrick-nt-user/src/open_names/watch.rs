//! Somebody who watches a folder, and the one read that waits for its news.
//!
//! **All that a read will hear stands in its [`Watch`],** under the watch's own lock. A [`Door`](Watching::Door) only says that it's over: whoever ends the read takes the door out in that hold, and opens it
//! after that. So it's opened once, by one.
//!
//! **Whoever has written news [brings] them to the watch,** as soon as they are in the log of its folder. Two may do that at once. The watch has its place in the log, and news count only if they are
//! the next ones from there. So each comes once, and in the log's order.
//!
//! **Nothing goes in the watch's hold,** neither a door nor the memory of news. Whoever had the hold gets it back, and lets it go [behind](Behind) that.
//!
//! **A read that is taken back loses nothing.** News that have ended it meanwhile lie before all others again.
use super::news::{Heard, Looks, Place, Reader, Written};
use super::{Table, news};
use crate::changes::{Comes, Kept, NewsLen, ReadEnds, Watches};
use carrick_nt_abi::UserLength;
use carrick_wire::wrong;
use core::mem::{replace, take};

#[cfg(test)]
pub(super) mod model;

/// What one record says to somebody: no change has more news.
///
/// Bare: a count.
pub const IN_A_RECORD: usize = 6;
/// What news and doors are.
pub trait Watching: Sized {
    /// Whoever waits hears it if this is opened, or dropped.
    type Door;
    /// One of the news, as the program will read it.
    type Piece;
    /// Some of them, in order. It takes no memory in a hold.
    type Pieces: Default;
    /// The last one.
    fn puts(all: &mut Self::Pieces, piece: Self::Piece);
    /// These come before all that are there. Nobody has called this for `all` since it was empty.
    fn puts_before(all: &mut Self::Pieces, first: Self::Pieces);
}
/// What one record says to this watch. It's made without a lock.
pub enum Spelt<K: Watching> {
    /// Each with its length.
    These([Option<(NewsLen, K::Piece)>; IN_A_RECORD]),
    /// There is no memory for them.
    SomeAreLost,
}
/// The end of a read, and its news.
pub struct End<K: Watching> {
    /// What the program hears.
    pub how: ReadEnds,
    /// So much as `how` says.
    pub news: K::Pieces,
}
impl<K: Watching> End<K> {
    fn without(how: ReadEnds) -> Self {
        End {
            how,
            news: K::Pieces::default(),
        }
    }
}
enum Read<K: Watching> {
    Nobody,
    Waits(K::Door, UserLength),
    /// The door is open, and whoever waited hasn't been here yet.
    IsOver(End<K>),
}
/// One open folder that somebody watches. All its handles have one together.
pub struct Watch<K: Watching> {
    /// Until the last handle goes.
    reader: Option<Reader>,
    watches: Watches,
    kept: Kept,
    news: K::Pieces,
    read: Read<K>,
    has_gone: bool,
}
/// What goes behind the hold: a door is opened by that, and the rest is memory.
#[must_use = "somebody waits behind the door"]
pub struct Behind<K: Watching>(Option<K::Door>, K::Pieces);
impl<K: Watching> Behind<K> {
    fn nothing() -> Self {
        Behind(None, K::Pieces::default())
    }
}
/// What a read finds.
pub enum Asks<K: Watching> {
    /// It's in the watch, and whoever asked goes to its door. If there was something for it, that opens with this, and [`Watch::is_over`] has the end.
    Begins(Behind<K>),
    /// A read waits already, and nobody gets in line behind it.
    SomebodyWaits(Behind<K>),
}
/// The watch and its lock. Whoever has the table may take it, but never both at once.
pub trait HasWatch<T> {
    /// Of which kind.
    type Kind: Watching;
    /// In one hold.
    fn with<R>(&self, by: &mut T, run: impl FnOnce(&mut Watch<Self::Kind>) -> R) -> R;
}
impl<K: Watching> Watch<K> {
    /// With the first read, which says how much is [kept](Kept::new).
    pub fn new(reader: Reader, watches: Watches, room: UserLength) -> Self {
        Watch {
            reader: Some(reader),
            watches,
            kept: Kept::new(room),
            news: K::Pieces::default(),
            read: Read::Nobody,
            has_gone: false,
        }
    }
    /// The last handle goes. Nothing comes any more, also from whoever is here with news just now. The reader [ends](Reader::ends) after this hold.
    ///
    /// A read that waits hears it from the core, and [is over](Self::is_over) like one that is taken back.
    #[must_use = "the folder's log counts it until it ends"]
    pub fn closes(&mut self) -> (Option<Reader>, K::Pieces) {
        (self.reader.take(), take(&mut self.news))
    }
    fn at(&self) -> Option<Looks> {
        self.reader.as_ref().map(Reader::at)
    }
    /// A read with so much room. In this one hold it finds something, or waits. Either way it's [over](Self::is_over) at its door, so a read that is taken back at once loses nothing either.
    ///
    /// Only one waits at a time.
    pub fn asks(&mut self, watches: Watches, room: UserLength, door: K::Door) -> Asks<K> {
        let mut behind = Behind(Some(door), K::Pieces::default());
        if !matches!(self.read, Read::Nobody) {
            return Asks::SomebodyWaits(behind);
        }
        self.watches = watches;
        if self.has_gone {
            if wrong!(ADoorGoesInTheHold) {
                behind.0 = None
            }
            self.read = Read::IsOver(End::without(ReadEnds::TheFolderGoes));
            return Asks::Begins(behind);
        }
        if let Some(how) = self.kept.is_read(room) {
            let mut end = End::without(how);
            match how {
                ReadEnds::With(_) => end.news = take(&mut self.news),
                // They are more than its room.
                ReadEnds::WithoutNews
                | ReadEnds::TakenBack
                | ReadEnds::Closed
                | ReadEnds::TheFolderGoes => behind.1 = take(&mut self.news),
            }
            self.read = Read::IsOver(end);
            return Asks::Begins(behind);
        }
        if let Some(door) = behind.0.take() {
            self.read = Read::Waits(door, room)
        }
        Asks::Begins(behind)
    }
    /// Whoever waited is here. `Some` says why it's over, if that isn't the door: the read is taken back, or the last handle has gone. Also if nobody will tell the program, because that has gone.
    ///
    /// It comes once for each read that has waited.
    pub fn is_over(&mut self, otherwise: Option<ReadEnds>) -> (End<K>, Behind<K>) {
        let mut behind = Behind::nothing();
        let (door, end) = match replace(&mut self.read, Read::Nobody) {
            Read::Nobody => (None, None),
            Read::Waits(door, _) => (Some(door), None),
            Read::IsOver(end) => (None, Some(end)),
        };
        behind.0 = door;
        let Some(how) = otherwise else {
            // Nobody but the watch opens a door, and it says first why.
            let end = end.unwrap_or_else(|| End::without(ReadEnds::WithoutNews));
            return (end, behind);
        };
        if let Some(end) = end {
            let is_lost = self.reader.is_none() || wrong!(ACancelTakesNewsAlong);
            if !is_lost && self.kept.comes_back(end.how) {
                K::puts_before(&mut self.news, end.news)
            } else {
                if !is_lost {
                    // All are lost then, and not only these.
                    behind.1 = take(&mut self.news)
                }
                K::puts_before(&mut behind.1, end.news)
            }
        }
        (End::without(how), behind)
    }
    /// The folder itself goes. Whoever waits hears it, and each later read.
    pub fn goes(&mut self) -> Behind<K> {
        self.has_gone = true;
        let door = match &self.read {
            Read::Waits(..) if !wrong!(AReadOutlivesItsFolder) => {
                self.opens(End::without(ReadEnds::TheFolderGoes))
            }
            Read::Waits(..) | Read::Nobody | Read::IsOver(_) => None,
        };
        Behind(door, take(&mut self.news))
    }
    fn opens(&mut self, end: End<K>) -> Option<K::Door> {
        match replace(&mut self.read, Read::IsOver(end)) {
            Read::Waits(door, _) => Some(door),
            Read::Nobody | Read::IsOver(_) => None,
        }
    }
    fn waits(&self) -> Option<UserLength> {
        match &self.read {
            Read::Waits(_, room) => Some(*room),
            Read::Nobody | Read::IsOver(_) => None,
        }
    }
    /// The first of these ends a read that waits, and the others are kept for the next one.
    fn comes(&mut self, next: Place, its: Spelt<K>) -> Behind<K> {
        if let Some(reader) = &mut self.reader {
            reader.is_at(next)
        }
        let mut behind = Behind::nothing();
        let Spelt::These(all) = its else {
            if self.has_gone {
                return behind;
            }
            if self.kept.loses(self.waits()) {
                behind.0 = self.opens(End::without(ReadEnds::WithoutNews))
            } else {
                behind.1 = take(&mut self.news)
            }
            return behind;
        };
        for (len, piece) in all.into_iter().flatten() {
            if self.has_gone {
                K::puts(&mut behind.1, piece);
                continue;
            }
            match self.kept.comes(len, self.waits()) {
                Comes::AreKept(_) => K::puts(&mut self.news, piece),
                Comes::EndTheRead(how) => {
                    let mut end = End::without(how);
                    if let ReadEnds::With(_) = how {
                        K::puts(&mut end.news, piece)
                    } else {
                        K::puts(&mut behind.1, piece)
                    }
                    behind.0 = self.opens(end)
                }
                Comes::AreLost => {
                    // The older ones are behind already if there were two losses.
                    let old = take(&mut self.news);
                    K::puts_before(&mut behind.1, old);
                    K::puts(&mut behind.1, piece)
                }
            }
        }
        behind
    }
}
/// Somebody's news are in the log of a folder, and this watches it. All that are there before them come too, and nothing that others write meanwhile. So that is a log's length at most.
///
/// **Whoever brings them waits for nobody,** and only the watch's lock is between them and the other program. If their own program is ended meanwhile, they go on to the end all the same: they have no memory then,
/// so the other one hears that something is lost. A door that is out of the watch is opened on every way from there.
pub fn brings<H: HasWatch<T>, T: Table>(
    watch: &H,
    table: &mut T,
    its: Written,
    mut spells: impl FnMut(&mut T, &<T::Lists as news::Tells>::Tale, Watches) -> Spelt<H::Kind>,
) {
    loop {
        let (at, watches) = watch.with(table, |its| (its.at(), its.watches));
        let Some((heard, next)) = at.and_then(|at| at.looks(table, its)) else {
            return;
        };
        let spelt = match heard {
            None => Spelt::These([const { None }; IN_A_RECORD]),
            Some(Heard::This(tale)) => spells(table, &tale, watches),
            Some(Heard::SomeAreLost) => Spelt::SomeAreLost,
        };
        #[cfg(carrick_planted)]
        let has_no_memory = matches!(spelt, Spelt::SomeAreLost);
        let behind = watch.with(table, |its| {
            // Otherwise somebody else has brought them, or the last handle has gone.
            if its.at() == at || wrong!(NewsComeTwice) {
                Ok(its.comes(next, spelt))
            } else {
                Err(spelt)
            }
        });
        #[cfg(carrick_planted)]
        if has_no_memory && wrong!(AnEndedProgramOpensNoDoor) {
            core::mem::forget(behind);
            return;
        }
        drop(behind)
    }
}

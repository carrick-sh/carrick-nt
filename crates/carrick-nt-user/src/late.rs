//! Libraries that come while the program runs: who may count, who begins and ends one, and what is left to do if something goes wrong.
//!
//! **There is one lock, and only its owner changes the table.** Everybody else reads it, and counts. A library's place in the table and its [`Stage`] say
//! what is still to be done for it. So nobody keeps a list of that anywhere else: a load that has failed, a last free, and a thread that ended in the middle
//! of a library's own function all leave the same work, and [`next`] says what comes next.
//!
//! - **Up:** anybody, for a library that has begun, and never from 0. So whoever is up knows that the library stays.
//! - **Down:** anybody, but only the lock's owner to 0. From there nobody comes up again.
//! - **A library at 0 goes:** its function hears of the end if it has come back from the beginning, also with a no. Then it leaves the table, what it needs counts down, and its memory
//!   goes.
//!
//! `late/model.rs` takes these very functions through every order of a few threads.
use carrick_wire::wrong;

/// How far a library in the table is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// It lies in memory and could run. Only the lock's owner may use it.
    Bound,
    /// Its function hears that it begins, and hasn't come back.
    Beginning,
    /// Its function has said yes.
    Begun,
    /// Its count was 0, or the program ends. It has heard so, or is just hearing it.
    Ending,
    /// The thread that began or ended it has ended itself in the middle. It stays in memory for good and hears nothing any more.
    Left,
}
/// Which library came first. A later one has a higher number.
///
/// Bare: a count of all that have come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Born(pub u32);

/// Who wants a library to stay. All of it changes in one step, so it's one word for the machine.
///
/// **A program's loads don't count together with what other libraries need.** A program may free one more often than it has loaded it. It hears that this worked, and the library stays as
/// long as another one needs it (`late_libraries.json`).
///
/// **Each of the three has an end, and never runs into its neighbour.** The program's stays at the top. A load that would be one too many for a library that others need is refused, and
/// a reader too many waits for the lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Count {
    /// How often the program has loaded it. At the top it has a pin, and is never freed.
    ///
    /// Bare: a count, as the others.
    pub loads: u32,
    /// How many other libraries need it.
    pub needed: u16,
    /// How many threads are reading in it.
    pub readers: u16,
}
impl Count {
    /// Bare: the three in one word.
    pub fn word(self) -> u64 {
        u64::from(self.loads) | u64::from(self.needed) << 32 | u64::from(self.readers) << 48
    }
    /// The same back.
    ///
    /// Bare: as above.
    pub fn of(word: u64) -> Count {
        let part = |from: u32| u16::try_from(word >> from & 0xffff).unwrap_or(u16::MAX);
        Count {
            loads: u32::try_from(word & 0xffff_ffff).unwrap_or(u32::MAX),
            needed: part(32),
            readers: part(48),
        }
    }
    fn is_nothing(self) -> bool {
        self == Count::default()
    }
}
/// For whom somebody counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum For {
    /// The program has loaded it, or frees it.
    TheProgram,
    /// Another library needs it.
    Another,
    /// This thread reads in it for a moment.
    Reading,
}

/// The libraries that are there. The changes are for the lock's owner, but for [`swaps`](Table::swaps).
pub trait Table {
    /// One of them.
    type Its: Copy + PartialEq;
    /// All that are in the table, in any order.
    fn all(&self) -> impl Iterator<Item = Self::Its>;
    /// When it came.
    fn born(&self, its: Self::Its) -> Born;
    /// How far it is.
    fn stage(&self, its: Self::Its) -> Stage;
    /// It's this far now.
    fn moves(&mut self, its: Self::Its, to: Stage);
    /// Who wants it to stay.
    fn count(&self, its: Self::Its) -> Count;
    /// The count becomes `to` if it's still `from`. Whether it was. In one step for everybody.
    #[must_use]
    fn swaps(&mut self, its: Self::Its, from: Count, to: Count) -> bool;
}
/// Who asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// It has the lock.
    Owner,
    /// It has no lock.
    Anybody,
}
/// Whether somebody could count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Counted {
    /// It has counted.
    Yes,
    /// Nobody can count up here any more.
    Gone,
    /// Only the lock's owner knows.
    TakeTheLock,
    /// So many others need it that nobody can count one more. The load is refused.
    Full,
}
/// One more wants it to stay.
pub fn up<T: Table>(table: &mut T, its: T::Its, what: For, who: Who) -> Counted {
    loop {
        let is_ready = table.stage(its) == Stage::Begun || wrong!(AnybodyHasAnUnbegunOne);
        let count = table.count(its);
        if count.is_nothing() && !wrong!(ALibraryComesBackFromNothing) {
            return Counted::Gone;
        }
        if who == Who::Anybody && !is_ready {
            return Counted::TakeTheLock;
        }
        let mut more = count;
        match what {
            _ if wrong!(ACountRunsIntoItsNeighbour) => {
                let one = match what {
                    For::TheProgram => 1,
                    For::Another => 1 << 32,
                    For::Reading => 1 << 48,
                };
                more = Count::of(count.word().wrapping_add(one))
            }
            // At the top it stays there for good.
            For::TheProgram => more.loads = count.loads.saturating_add(1),
            For::Another => match count.needed.checked_add(1) {
                Some(needed) => more.needed = needed,
                None => return Counted::Full,
            },
            For::Reading => match count.readers.checked_add(1) {
                Some(readers) => more.readers = readers,
                // Whoever has the lock needs no count to read.
                None => return Counted::TakeTheLock,
            },
        }
        if table.swaps(its, count, more) {
            return Counted::Yes;
        }
    }
}
/// One less wants it to stay. If that was the last one, the lock's owner has work to do ([`next`]).
pub fn down<T: Table>(table: &mut T, its: T::Its, what: For, who: Who) -> Counted {
    loop {
        let count = table.count(its);
        if count.is_nothing() {
            return Counted::Gone;
        }
        let mut less = count;
        match what {
            For::TheProgram if count.loads == u32::MAX => {}
            For::TheProgram if wrong!(AFreeTakesWhatOthersNeed) && count.loads == 0 => {
                less.needed = count.needed.saturating_sub(1)
            }
            For::TheProgram => less.loads = count.loads.saturating_sub(1),
            For::Another => less.needed = count.needed.saturating_sub(1),
            For::Reading => less.readers = count.readers.saturating_sub(1),
        }
        let is_last = less.is_nothing() && !wrong!(AnybodyTakesTheLastOne);
        if who == Who::Anybody && (is_last || table.stage(its) != Stage::Begun) {
            return Counted::TakeTheLock;
        }
        if table.swaps(its, count, less) {
            return Counted::Yes;
        }
    }
}
/// It stays for good (`GET_MODULE_HANDLE_EX_FLAG_PIN`).
pub fn pin<T: Table>(table: &mut T, its: T::Its, who: Who) -> Counted {
    loop {
        let count = table.count(its);
        if count.is_nothing() {
            return Counted::Gone;
        }
        if who == Who::Anybody && table.stage(its) != Stage::Begun {
            return Counted::TakeTheLock;
        }
        let pinned = Count {
            loads: u32::MAX,
            ..count
        };
        if table.swaps(its, count, pinned) {
            return Counted::Yes;
        }
    }
}
/// What the lock's owner has to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next<Its> {
    /// Its function hears that it ends. Then it goes.
    Ends(Its),
    /// It leaves the table, what it needs counts down, and its memory goes.
    Goes(Its),
}
/// `None` if there is nothing more to do. What has never begun goes first, and nobody hears that. Then the one that came first. What a library needs still counts until that one has
/// gone, so it comes later. Windows has this order for a free and for a load that has failed (`late_libraries.json`).
///
/// Whoever is told of one does all of it before asking again. Its function may load and free others meanwhile, and asks for itself.
pub fn next<T: Table>(table: &mut T) -> Option<Next<T::Its>> {
    let goes = |its: &T::Its| {
        table.count(*its).is_nothing() && matches!(table.stage(*its), Stage::Bound | Stage::Begun)
    };
    let order = |its: &T::Its| (table.stage(*its), table.born(*its));
    let its = if wrong!(TheLatestGoesFirst) {
        table.all().filter(goes).max_by_key(order)
    } else {
        table.all().filter(goes).min_by_key(order)
    }?;
    let has_begun = table.stage(its) == Stage::Begun;
    table.moves(its, Stage::Ending);
    Some(if has_begun {
        Next::Ends(its)
    } else {
        Next::Goes(its)
    })
}
/// The program ends, and this one hears of it next: the latest one that has begun and hasn't heard of its end.
pub fn next_at_the_end<T: Table>(table: &mut T) -> Option<T::Its> {
    let its = latest(table, |table, its| table.stage(*its) == Stage::Begun)?;
    if !wrong!(AnEndIsHeardTwice) {
        table.moves(its, Stage::Ending)
    }
    Some(its)
}
fn latest<T: Table>(table: &T, wanted: impl Fn(&T, &T::Its) -> bool) -> Option<T::Its> {
    let all = table.all().filter(|its| wanted(table, its));
    if wrong!(TheFirstOneGoesFirst) {
        all.min_by_key(|its| table.born(*its))
    } else {
        all.max_by_key(|its| table.born(*its))
    }
}
/// Which one of a load begins now: what is needed came before whoever needs it. `since` is the first one of this load.
pub fn next_to_begin<T: Table>(table: &mut T, since: Born) -> Option<T::Its> {
    let waits = |its: &T::Its| table.stage(*its) == Stage::Bound && table.born(*its) >= since;
    let its = table
        .all()
        .filter(waits)
        .min_by_key(|its| table.born(*its))?;
    table.moves(its, Stage::Beginning);
    Some(its)
}
/// Whether a load that begins with `since` may need this one, which is there already. One that hasn't begun belongs to a load further out: its own function has asked for
/// something that needs it. If it said no after that, somebody would go on without it. So that's a circle, and is refused like one.
pub fn may_be_needed<T: Table>(table: &T, its: T::Its) -> bool {
    table.stage(its) == Stage::Begun || wrong!(ALoadNeedsWhatHasNotBegun)
}
/// One of a load has said no, and nobody gets any that hasn't begun. Nobody but the lock's owner could count there. Those that have begun go if nobody else wants
/// them. The one that said no hears of its end too (`late_libraries.json`). [`next`] says all that.
pub fn fails<T: Table>(table: &mut T, since: Born) {
    let waits = |table: &T, its: &T::Its| {
        let is_early = matches!(table.stage(*its), Stage::Bound | Stage::Beginning);
        is_early && table.born(*its) >= since && !table.count(*its).is_nothing()
    };
    while let Some(its) = latest(table, waits) {
        let count = table.count(its);
        // Nobody else can count here, so it's the same number.
        let (true | false) = table.swaps(its, count, Count::default());
        if table.stage(its) == Stage::Beginning {
            table.moves(
                its,
                if wrong!(WhoeverSaidNoHearsNothing) {
                    Stage::Bound
                } else {
                    Stage::Begun
                },
            )
        }
    }
}
/// Somebody takes the lock, and didn't have it before. Whoever had it last did all of its work, or has ended itself in the middle of it. Those that it leaves behind
/// stay for good.
pub fn takes_over<T: Table>(table: &mut T) {
    let is_left = |table: &T, its: &T::Its| {
        matches!(
            table.stage(*its),
            Stage::Bound | Stage::Beginning | Stage::Ending
        )
    };
    while let Some(its) = latest(table, is_left).filter(|_| !wrong!(NobodyLooksWhatIsLeft)) {
        table.moves(its, Stage::Left)
    }
}

#[cfg(test)]
mod model;

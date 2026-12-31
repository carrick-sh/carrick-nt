//! Libraries that come while the program runs: who may count, who begins and ends one, and what is left to do if something goes wrong.
//!
//! **There is one lock, and only its owner changes the table.** Everybody else reads it, and counts. A library's place in the table and its [`Stage`] say
//! what is still to be done for it. So nobody keeps a list of that anywhere else: a load that has failed, a last free, and a thread that ended in the middle
//! of a library's own function all leave the same work, and [`next`] says what comes next.
//!
//! - **Up:** anybody, for a library that has begun, and never from 0. So whoever is up knows that the library stays.
//! - **Down:** anybody, but only the lock's owner to 0. From there nobody comes up again.
//! - **Whoever reads in a library shares a small lock,** as for the address of a function, and no library's function ever runs under that one. Whoever has it reads only where [`may_read`] says so.
//!   For any other library it lets go, and takes the lock for the table. So only a question about a library that is just beginning waits for a library's function (`late_ends.json`).
//! - **One that is going is still found by who only looks** ([`seen`], `late_goes.json`). Its own function runs in the thread that has the lock, and finds the library by its name, by an
//!   address, and its functions. Any other thread hears of it by an address, and doesn't wait. By its name that thread waits for the lock, and then finds nobody. It gets no function: whoever reads
//!   there would hold up the end. Nobody counts there any more, and one more free changes nothing.
//!   A library leaves the table with the small lock taken alone, and its memory goes after that.
//! - **No reader counts.** So the last free is over only when the library has heard its end.
//! - **Once the program ends, nothing goes any more** ([`Table::end`]). A free says yes and changes nothing, and who comes only then doesn't hear of the end.
//! - **A library at 0 goes:** its function hears of the end if it has come back from the beginning, also with a no. Then it leaves the table, what it needs counts down, and its memory
//!   goes.
//!
//! `late/model.rs` takes these very functions through every order of a few threads.
use carrick_wire::wrong;

pub mod data;

/// How far a library in the table is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// It lies in memory and could run. Only the lock's owner may use it.
    Bound,
    /// Its function hears that it begins, and hasn't come back.
    Beginning,
    /// Its function has said yes.
    Begun,
    /// Its function has said no. Nobody finds it by its name any more, and whoever needs it never begins. It stays as long as somebody counts there.
    SaidNo,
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
/// **Each of the two has an end, and never runs into its neighbour.** The program's stays at the top. A load that would be one too many for a library that others need is refused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Count {
    /// How often the program has loaded it. At the top it has a pin, and is never freed.
    ///
    /// Bare: a count, as the others.
    pub loads: u32,
    /// How many other libraries need it.
    pub needed: u16,
}
impl Count {
    /// Bare: both in one word.
    pub fn word(self) -> u64 {
        u64::from(self.loads) | u64::from(self.needed) << 32
    }
    /// The same back.
    ///
    /// Bare: as above.
    pub fn of(word: u64) -> Count {
        Count {
            loads: u32::try_from(word & 0xffff_ffff).unwrap_or(u32::MAX),
            needed: u16::try_from(word >> 32 & 0xffff).unwrap_or(u16::MAX),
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
    /// Whether `its` can't run without `other`, which its own file names.
    fn needs(&self, its: Self::Its, other: Self::Its) -> bool;
    /// `None` until somebody has begun to tell the end of the program. Then only those that came before this one hear of it.
    fn end(&self) -> Option<Born>;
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
                };
                more = Count::of(count.word().wrapping_add(one))
            }
            // At the top it stays there for good.
            For::TheProgram => more.loads = count.loads.saturating_add(1),
            For::Another => match count.needed.checked_add(1) {
                Some(needed) => more.needed = needed,
                None => return Counted::Full,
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
/// Whether its last free has come, or a load of it has failed, and it's still there. Its function hears that it goes, or has heard, or will next.
fn is_going<T: Table>(table: &T, its: T::Its) -> bool {
    let has_begun = match table.stage(its) {
        Stage::Begun | Stage::SaidNo | Stage::Ending => true,
        Stage::Bound | Stage::Beginning | Stage::Left => false,
    };
    has_begun && table.count(its).is_nothing()
}
/// The program frees one (`FreeLibrary`). As it ends, this says yes and changes nothing: all libraries are still there for whoever hears of the end later (`late_ends.json`).
/// The same for one that is going already (`late_goes.json`).
pub fn frees<T: Table>(table: &mut T, its: T::Its, who: Who) -> Counted {
    if table.end().is_some() && !wrong!(AFreeAtTheEndCounts) {
        if wrong!(OneThatIsFreedAtTheEndHearsNothing) {
            table.moves(its, Stage::Ending)
        }
        return Counted::Yes;
    }
    if is_going(table, its) && !wrong!(OneThatGoesCannotBeFreed) {
        return Counted::Yes;
    }
    down(table, its, For::TheProgram, who)
}
/// How the program asks for a library that is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    /// Its name or its path.
    Name,
    /// An address in it.
    Address,
}
/// The program asks whether it's there, and doesn't count. It hears so also of one that is just beginning, and doesn't wait for that (`late_ends.json`). For one that is going it depends on
/// how somebody asks (`late_goes.json`).
pub fn looks<T: Table>(table: &T, its: T::Its, by: By, who: Who) -> Counted {
    if who == Who::Owner {
        return Counted::Yes;
    }
    if is_going(table, its) {
        let is_at_once = match by {
            By::Name => wrong!(ANameDoesNotWaitForAnEnd),
            By::Address => !wrong!(AnAddressWaitsForAnEnd),
        };
        return if is_at_once {
            Counted::Yes
        } else {
            Counted::TakeTheLock
        };
    }
    match table.stage(its) {
        Stage::Begun => Counted::Yes,
        Stage::Beginning if !wrong!(ALookWaitsForABeginning) => Counted::Yes,
        Stage::Bound | Stage::Beginning | Stage::SaidNo | Stage::Ending | Stage::Left => {
            Counted::TakeTheLock
        }
    }
}
/// Whether somebody may read in a library now, for the address of a function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Reads {
    /// As long as this thread shares the small lock.
    Now,
    /// Only the lock's owner may.
    WithTheLock,
    /// It's going, and this thread isn't the one in which it hears so.
    Never,
}
/// Whether this thread may read in it now.
pub fn may_read<T: Table>(table: &T, its: T::Its, who: Who) -> Reads {
    if wrong!(EachQuestionTakesTheLock) {
        return Reads::WithTheLock;
    }
    if is_going(table, its) {
        return if who == Who::Owner || wrong!(AQuestionWaitsForAnEnd) {
            Reads::WithTheLock
        } else {
            Reads::Never
        };
    }
    if table.stage(its) == Stage::Begun || wrong!(AQuestionDoesNotWaitForABeginning) {
        Reads::Now
    } else {
        Reads::WithTheLock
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
        table.count(*its).is_nothing()
            && matches!(
                table.stage(*its),
                Stage::Bound | Stage::Begun | Stage::SaidNo
            )
    };
    let order = |its: &T::Its| (table.stage(*its) != Stage::Bound, table.born(*its));
    let its = if wrong!(TheLatestGoesFirst) {
        table.all().filter(goes).max_by_key(order)
    } else {
        table.all().filter(goes).min_by_key(order)
    }?;
    let hears = match table.stage(its) {
        Stage::Begun => true,
        Stage::SaidNo => !wrong!(WhoeverSaidNoHearsNothing),
        Stage::Bound | Stage::Beginning | Stage::Ending | Stage::Left => false,
    };
    table.moves(its, Stage::Ending);
    Some(if hears {
        Next::Ends(its)
    } else {
        Next::Goes(its)
    })
}
/// The program ends, and this one hears of it next: the latest one that has begun and hasn't heard of its end. One that has come since doesn't hear of it (`late_ends.json`).
pub fn next_at_the_end<T: Table>(table: &mut T) -> Option<T::Its> {
    let end = table.end().filter(|_| !wrong!(WhoComesAtTheEndHearsOfIt));
    let was_there = |its| end.is_none_or(|end| table.born(its) < end);
    let its = latest(table, |table, its| {
        table.stage(*its) == Stage::Begun && was_there(*its)
    })?;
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
/// A table has no more than this.
pub const MOST: usize = 256;
/// Some of a table's libraries, by their places in it. The table must not change meanwhile.
struct Those([bool; MOST]);
impl Those {
    /// `wanted`, and all that it needs and that hasn't begun or has said no, also what that needs.
    fn that_wait_for<T: Table>(table: &T, wanted: T::Its) -> Those {
        let waits = |its: &(usize, T::Its)| table.stage(its.1) == Stage::Bound;
        let is_missing =
            |its: &(usize, T::Its)| matches!(table.stage(its.1), Stage::Bound | Stage::SaidNo);
        let mut some = Those([false; MOST]);
        for (at, _) in table.all().enumerate().filter(|its| its.1 == wanted) {
            some.adds(at)
        }
        loop {
            let mut is_new = false;
            for (at, its) in table.all().enumerate().filter(waits) {
                if !some.has(at) {
                    continue;
                }
                for (other, its_need) in table.all().enumerate().filter(is_missing) {
                    if table.needs(its, its_need) && !some.has(other) {
                        some.adds(other);
                        is_new = true
                    }
                }
            }
            if !is_new {
                return some;
            }
        }
    }
    fn adds(&mut self, at: usize) {
        if let Some(its) = self.0.get_mut(at) {
            *its = true
        }
    }
    fn has(&self, at: usize) -> bool {
        self.0.get(at).is_some_and(|its| *its)
    }
}
/// The one that somebody gets who asks for one of these, by its name or an address in it. Of two with one name it's the one that came first (`late_libraries.json`). One that a thread has
/// left behind is never found.
pub fn found<T: Table>(table: &T, is: impl Fn(T::Its) -> bool) -> Option<T::Its> {
    let all = table.all().filter(|its| {
        !table.count(*its).is_nothing() && table.stage(*its) != Stage::Left && is(*its)
    });
    if wrong!(TheLaterOneIsFound) {
        all.max_by_key(|its| table.born(*its))
    } else {
        all.min_by_key(|its| table.born(*its))
    }
}
/// The one that somebody gets who only looks. One that is going is found too, if there's no other one.
pub fn seen<T: Table>(table: &T, is: impl Fn(T::Its) -> bool) -> Option<T::Its> {
    let goes = |its: &T::Its| is_going(table, *its) && is(*its) && !wrong!(NobodyFindsWhatGoes);
    let its = found(table, &is);
    its.or_else(|| table.all().filter(goes).min_by_key(|its| table.born(*its)))
}
/// The next one in the list of all that are there, in the order in which they have come (`K32EnumProcessModules`). It has everybody whom [`seen`] could find.
pub fn listed<T: Table>(table: &T, last: Option<Born>) -> Option<T::Its> {
    let is_next = |its: &T::Its| last.is_none_or(|last| table.born(*its) > last);
    let is_there = |its: &T::Its| {
        let can_run = !table.count(*its).is_nothing() && table.stage(*its) != Stage::Left;
        can_run || is_going(table, *its) || wrong!(WhatIsLeftBehindIsListed)
    };
    let all = table.all().filter(is_next).filter(is_there);
    all.min_by_key(|its| table.born(*its))
}
/// Which one begins now, in a load of `wanted`. If there is a choice, it's the one that came first.
///
/// **A library's own function can load others while it begins.** That inner load begins what it wants and what that needs, also if an outer one has brought it. It passes over whoever
/// itself needs one that is just beginning, and it says yes all the same. Whoever needs only one that has been passed over begins, and doesn't wait for that. Whoever has been passed over
/// begins later: the outermost load leaves nobody behind (`late_data.json`, `late_orders.json`).
///
/// A load that has failed wants nothing any more. If it's the outermost one, it still begins what others inside have been promised.
pub fn next_to_begin<T: Table>(table: &mut T, wanted: Option<T::Its>) -> Option<T::Its> {
    let some = wanted.map(|wanted| Those::that_wait_for(table, wanted));
    let is_inside = table.all().any(|its| table.stage(its) == Stage::Beginning);
    let takes_all = if is_inside {
        wrong!(AnInnerLoadBeginsAll)
    } else {
        !wrong!(NobodyBeginsWhatWasPassedOver)
    };
    let needs = |its, is: &dyn Fn(T::Its) -> bool| {
        let mut all = table.all();
        all.any(|other| table.needs(its, other) && is(other))
    };
    let is_passed_over = |its| {
        needs(its, &|other| table.stage(other) == Stage::Beginning)
            && !wrong!(NobodyWaitsForWhatIsBeginning)
    };
    let waits_for = |its| {
        table.stage(its) == Stage::Bound
            && (!is_passed_over(its) || wrong!(ItWaitsForWhoeverWasPassedOver))
    };
    let its = table
        .all()
        .enumerate()
        .filter(|(at, its)| {
            let its = *its;
            table.stage(its) == Stage::Bound
                && !table.count(its).is_nothing()
                && (takes_all || some.as_ref().is_some_and(|some| some.has(*at)))
                && can_run(table, its)
                && !is_passed_over(its)
                && !needs(its, &waits_for)
        })
        .map(|(_, its)| its)
        .min_by_key(|its| table.born(*its))?;
    table.moves(its, Stage::Beginning);
    Some(its)
}
/// Whether nobody has said no: neither this one, nor any other that it can't run without. If not, no load of it can come to a good end, and nobody finds it by its name.
pub fn can_run<T: Table>(table: &T, its: T::Its) -> bool {
    let needed = Those::that_wait_for(table, its);
    let mut all = table.all().enumerate();
    !all.any(|(at, its)| needed.has(at) && table.stage(its) == Stage::SaidNo)
        || wrong!(WhoeverNeedsItBegins)
}
/// Whether a load can still get what it wants. It asks before each one that begins.
pub fn can_come<T: Table>(table: &T, wanted: T::Its) -> bool {
    !table.count(wanted).is_nothing() && can_run(table, wanted)
}
/// A load gets nothing, because somebody has said no. **It takes back its own count and no other.** If a library's own function has loaded the same one and has heard yes, that one stays,
/// with all that it needs, until somebody frees it (`late_orders.json`). [`next`] says who goes now.
pub fn fails<T: Table>(table: &mut T, wanted: T::Its) {
    if wrong!(AFailedLoadTakesAllBack) {
        let (true | false) = table.swaps(wanted, table.count(wanted), Count::default());
    }
    // It has nothing left if its own function has freed it once too often.
    let (Counted::Yes | Counted::Gone | Counted::TakeTheLock | Counted::Full) =
        down(table, wanted, For::TheProgram, Who::Owner);
}
/// Somebody takes the lock, and didn't have it before. Whoever had it last did all of its work, or has ended itself in the middle of it. Those that it leaves behind
/// stay for good. One that can never begin isn't left: somebody still counts there, and can free it.
pub fn takes_over<T: Table>(table: &mut T) {
    let is_left = |table: &T, its: &T::Its| match table.stage(*its) {
        Stage::Beginning | Stage::Ending => true,
        Stage::Bound => can_run(table, *its) || wrong!(WhoeverCanNeverBeginIsLeft),
        Stage::Begun | Stage::SaidNo | Stage::Left => false,
    };
    while let Some(its) = latest(table, is_left).filter(|_| !wrong!(NobodyLooksWhatIsLeft)) {
        table.moves(its, Stage::Left)
    }
}

#[cfg(test)]
mod model;

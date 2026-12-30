//! The data that each thread has of its own because a library's file says so ("The .tls Section" in "PE Format"), if the library comes while the program runs.
//!
//! **A thread's code reads its list at any moment, without a lock:** `gs:[0x58]`, and there the word with the library's number. So a list never moves and never grows. It has a word for each file
//! that a program can have, and numbers can't run out before the files do.
//!
//! **All lists hang in one chain, and one lock guards it.** Whoever has that lock also knows which numbers are given. Each function here is one hold of it, from its first line to its last.
//! So in between, and that's all that anybody else can see, each list in the chain has a whole block for each number that is given, and nothing for the others.
//!
//! - A thread's **creator** makes its list. A new thread has all its data at its first step, and never asks anybody.
//! - A **library's** loader makes a block for each list that is there. A thread that comes before this is in the chain, and one that comes after it finds the number.
//! - A thread that **ends** puts its own list away in its turn, the lock for loads ([`Leaving`]). Whoever ends the program waits for that. So only a creator can be gone with the chain's lock.
//! - A library's **memory goes after its number.** A creator has only this lock. Until the number is free it copies the library's first bytes.
//!
//! **The lock is a small one, like a program's own `SRWLOCK`.** If the program ends while a creator has it, that thread is gone. Then whoever wants it ends the program right there, as with any
//! small lock (`left_behind-lock.json`), so nobody waits for good.
//!
//! Files that are there from the start have the first numbers for good, and nobody here touches those words. The thread itself fills them.
//!
//! No function of a library ever runs under this lock. The lock for loads comes before it, and only our kernel after it.
//!
//! `data/model.rs` takes these very functions through every order of a few threads.
use carrick_wire::wrong;

/// Which file it is, as each thread's list counts them.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Number(u16);
impl Number {
    /// As many as there can be files: the program, and as many libraries as a table has.
    ///
    /// Bare: a count.
    pub const ALL: usize = super::MOST + 1;
    /// `None` if no list has so many words.
    ///
    /// Bare: a count, as a file or a list has it.
    pub fn of(nth: usize) -> Option<Number> {
        let its = u16::try_from(nth).ok()?;
        (nth < Number::ALL).then_some(Number(its))
    }
    /// Bare: its place in a list, or among all numbers.
    pub fn place(self) -> usize {
        self.0.into()
    }
    /// Those for libraries that come late.
    fn late<C: Chain>(chain: &C) -> impl Iterator<Item = Number> + use<C> {
        (chain.first_late()..Number::ALL).filter_map(Number::of)
    }
}

/// Whatever the lock guards. Only whoever has it asks for any of this.
pub trait Chain {
    /// A thread's list. It has its words, and says which one is behind it.
    type List: Copy + PartialEq;
    /// Which bytes a file's data begins with.
    type File: Copy;
    /// One thread's data for one file.
    type Block: Copy;
    /// How many files from the start have data. Theirs are the first numbers.
    ///
    /// Bare: a count.
    fn first_late(&self) -> usize;
    /// Whose number it is.
    fn given(&self, number: Number) -> Option<Self::File>;
    /// It belongs to this one now, or to nobody.
    fn gives(&mut self, number: Number, to: Option<Self::File>);
    /// The list behind this one. Behind `None` is the first.
    fn behind(&self, list: Option<Self::List>) -> Option<Self::List>;
    /// The second one is right behind the first now. `None` is the chain's beginning, or its end. One store.
    fn joins(&mut self, before: Option<Self::List>, behind: Option<Self::List>);
    /// New memory with the file's first bytes in it, and zeros behind them. `None` if there is no memory.
    fn makes(&mut self, its: Self::File) -> Option<Self::Block>;
    /// The memory goes back.
    fn gives_back(&mut self, block: Self::Block);
    /// What the list has there.
    fn word(&self, list: Self::List, number: Number) -> Option<Self::Block>;
    /// One store, because the list's thread may read it at the same time.
    fn stores(&mut self, list: Self::List, number: Number, block: Option<Self::Block>);
}
/// A file comes, and all threads that are there get their data for it. `None` if the memory isn't there. Then nothing has changed.
pub fn a_file_comes<C: Chain>(chain: &mut C, its: C::File) -> Option<Number> {
    let number = Number::late(chain).find(|number| chain.given(*number).is_none())?;
    let mut at = chain.behind(None);
    while let Some(list) = at {
        let Some(block) = chain.makes(its) else {
            if !wrong!(AFailedLoadKeepsItsBlocks) {
                takes_back(chain, number)
            }
            return None;
        };
        chain.stores(list, number, Some(block));
        at = chain.behind(Some(list))
    }
    chain.gives(number, Some(its));
    Some(number)
}
/// A file goes. Nobody runs its code any more. The number is free after this, and the next file may get it at once.
pub fn a_file_goes<C: Chain>(chain: &mut C, number: Number) {
    takes_back(chain, number);
    chain.gives(number, None)
}
fn takes_back<C: Chain>(chain: &mut C, number: Number) {
    let mut at = chain.behind(None);
    while let Some(list) = at {
        block_goes(chain, list, number);
        at = chain.behind(Some(list))
    }
}
/// First nobody finds it any more.
fn block_goes<C: Chain>(chain: &mut C, list: C::List, number: Number) {
    if let Some(block) = chain.word(list, number) {
        if !wrong!(AWordOutlivesItsBlock) {
            chain.stores(list, number, None)
        }
        chain.gives_back(block)
    }
}
/// A thread will come, and this is its list: new, and empty. Whether the memory is there for all of its data. If not, the list has nothing, and hangs nowhere.
#[must_use]
pub fn a_thread_comes<C: Chain>(chain: &mut C, list: C::List) -> bool {
    for number in Number::late(chain) {
        let Some(its) = chain.given(number) else {
            continue;
        };
        if wrong!(ANewThreadHasOnlyTheFirstData) {
            continue;
        }
        let Some(block) = chain.makes(its) else {
            its_data_goes(chain, list);
            return false;
        };
        chain.stores(list, number, Some(block))
    }
    if !wrong!(ANewListHangsNowhere) {
        let first = chain.behind(None);
        chain.joins(Some(list), first);
        chain.joins(None, Some(list))
    }
    true
}
/// The thread has ended, or never came. Its list has nothing after this, and hangs nowhere, so its memory can go.
pub fn a_thread_goes<C: Chain>(chain: &mut C, list: C::List) {
    if !wrong!(AListOutlivesItsThread) {
        leaves(chain, list)
    }
    its_data_goes(chain, list)
}
fn leaves<C: Chain>(chain: &mut C, list: C::List) {
    let mut before = None;
    while let Some(its) = chain.behind(before) {
        if its == list {
            let behind = chain.behind(Some(list));
            return chain.joins(before, behind);
        }
        before = Some(its)
    }
}
fn its_data_goes<C: Chain>(chain: &mut C, list: C::List) {
    for number in Number::late(chain) {
        block_goes(chain, list, number)
    }
}

/// What is to do when a library goes, after its function has heard of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Going {
    /// Nobody finds it any more.
    LeavesTheTable,
    /// What it needs has one less who needs it.
    NeedsNothing,
    /// [`a_file_goes`].
    DataGoes,
    /// Its bytes go.
    MemoryGoes,
}
impl Going {
    /// In this order, for a last free and for a load that has failed.
    pub fn steps() -> [Going; 4] {
        if wrong!(TheMemoryGoesBeforeTheNumber) {
            return [
                Going::LeavesTheTable,
                Going::NeedsNothing,
                Going::MemoryGoes,
                Going::DataGoes,
            ];
        }
        [
            Going::LeavesTheTable,
            Going::NeedsNothing,
            Going::DataGoes,
            Going::MemoryGoes,
        ]
    }
}
/// What is left to do when a thread ends, after its functions have heard of it. All of it is one turn: nobody can end the program or load a library meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    /// It says so to our kernel, and hears whether it was the last one. The last one doesn't go on here: it ends the program, and whoever hears of that still finds this thread's data.
    IsDone,
    /// [`a_thread_goes`]. Nothing of the program's runs on this thread any more.
    ListGoes,
    /// The next one gets its turn.
    TurnGoesOn,
}
impl Leaving {
    /// In this order. Whoever ends the program has the turn, so no thread that ends is gone with the chain's lock in its hand.
    pub fn steps() -> [Leaving; 3] {
        let (done, list, turn) = (Leaving::IsDone, Leaving::ListGoes, Leaving::TurnGoesOn);
        if wrong!(TheListGoesAfterTheTurn) {
            return [done, turn, list];
        }
        if wrong!(TheLastOneHasNoData) {
            return [list, done, turn];
        }
        [done, list, turn]
    }
}

#[cfg(test)]
mod model;

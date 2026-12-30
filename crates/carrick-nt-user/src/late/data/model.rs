//! The rules of [`data`](super) themselves, taken through every order in which a few threads can load and free libraries with data, make threads, end, and end each other.
//!
//! **What is one step:** one hold of the chain's lock; whoever takes the lock for loads or gives it back; each thing that is to do for a library that goes; what our kernel says to a creator; and a
//! thread's word at `gs:[0x58]`. Between any two of them everybody else may run, or stand still for good. Memory can run out at each block of each hold.
//!
//! **Threads read without the lock,** so they can do that in the middle of a hold too. After each single change in a hold the model looks whether every thread still has its data for every library
//! that somebody may use.
//!
//! **The end of the program cuts a hold in two.** Whoever ends it has the lock for loads, so only a creator can be in a hold then. The model ends the program after each single
//! change that a creator makes, and looks that nobody else can be cut so. If a library still loads or frees after that, the program is over right there.
//!
//! **Where the code could differ, and nothing here would show it:** `TerminateThread` in the middle of a hold. Then the lock stays taken until the program ends. And the lock for loads is only one deep
//! here.
extern crate std;
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    vec,
    vec::Vec,
};

type Id = usize;
type Name = u8;
/// So many files were there from the start. Nobody touches their words here.
const FROM_THE_START: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    /// The library with this name, and whether its function says yes.
    Loads(Name, bool),
    /// The one that it has loaded last. Nothing if that didn't come.
    Frees,
    /// The thread with this number.
    Makes(Id),
    /// `ExitThread`.
    Ends,
    /// `TerminateThread`, at whatever the other one is just doing.
    Terminates(Id),
    /// `ExitProcess`. What comes behind it is what libraries do as they hear of the end.
    Exits,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Library {
    name: Name,
    number: Option<Number>,
    in_memory: bool,
    /// Somebody may run its code.
    in_use: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Block {
    of: Id,
    is_there: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct List {
    words: BTreeMap<Number, Id>,
    behind: Option<Id>,
    is_there: bool,
    /// Its thread was ended by another one, before or after its first step. Or its creator was.
    is_lost: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    /// It hasn't been made.
    Nowhere,
    Between,
    /// It waits for the lock for loads.
    Loads(Name, bool),
    Data(Id, bool),
    Begins(Id, bool),
    Unlocks,
    Frees(Id),
    /// How many of the steps are done.
    Goes(Id, usize),
    /// The list hangs in the chain, and our kernel hasn't answered.
    Makes(Id, Id),
    /// It waits for the lock for loads, and then its functions hear that it ends.
    WantsToEnd,
    /// They have heard, and it has that lock. How many of the steps are done.
    Ends(usize),
    Gone,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Thread {
    at: At,
    does: usize,
    has: Vec<Id>,
    /// What `gs:[0x58]` says.
    list: Option<Id>,
    /// Our kernel knows that it has ended.
    is_done: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    libraries: Vec<Library>,
    blocks: Vec<Block>,
    lists: Vec<List>,
    first: Option<Id>,
    given: BTreeMap<Number, Id>,
    threads: Vec<Thread>,
    /// Who has the lock for loads.
    owner: Option<Id>,
    /// The program ends, and only this one is left.
    ends: Option<Id>,
    /// Somebody was ended in the middle of a hold, and had the chain's lock.
    is_cut: bool,
}
/// One hold of the chain's lock. After so many blocks the memory runs out.
struct Hold<'a> {
    state: &'a mut State,
    left: Option<u32>,
    ran_out: bool,
    /// What there was after each single change.
    seen: Vec<State>,
}
impl Hold<'_> {
    fn has_changed(&mut self) {
        self.everybody_reads();
        self.seen.push(self.state.clone())
    }
    /// Another thread may read right now.
    fn everybody_reads(&self) {
        let state = &self.state;
        for thread in state.threads.iter() {
            let is_there = !matches!(thread.at, At::Nowhere | At::Gone);
            let Some(list) = thread.list.filter(|_| is_there) else {
                continue;
            };
            let list = &state.lists[list];
            assert!(list.is_there, "it reads a list that has gone");
            for (id, its) in state.libraries.iter().enumerate() {
                let Some(number) = its.number.filter(|_| its.in_use) else {
                    continue;
                };
                let block = list.words.get(&number);
                let block = block.expect("a thread has no data for a library that is there");
                let block = &state.blocks[*block];
                assert!(block.is_there, "it reads data that has gone");
                assert_eq!(block.of, id, "it reads another library's data");
            }
        }
    }
}
impl Chain for Hold<'_> {
    type List = Id;
    type File = Id;
    type Block = Id;
    fn first_late(&self) -> usize {
        FROM_THE_START
    }
    fn given(&self, number: Number) -> Option<Id> {
        self.state.given.get(&number).copied()
    }
    fn gives(&mut self, number: Number, to: Option<Id>) {
        match to {
            Some(its) => self.state.given.insert(number, its),
            None => self.state.given.remove(&number),
        };
        self.has_changed()
    }
    fn behind(&self, list: Option<Id>) -> Option<Id> {
        let its = match list {
            Some(list) => self.state.lists[list].behind,
            None => self.state.first,
        };
        let is_there = its.is_none_or(|its| self.state.lists[its].is_there);
        assert!(is_there, "a list that has gone is still in the chain");
        its
    }
    fn joins(&mut self, before: Option<Id>, behind: Option<Id>) {
        match before {
            Some(its) => self.state.lists[its].behind = behind,
            None => self.state.first = behind,
        }
        self.has_changed()
    }
    fn makes(&mut self, its: Id) -> Option<Id> {
        assert!(
            self.state.libraries[its].in_memory,
            "it copies from a library that has gone"
        );
        if self.left == Some(0) {
            self.ran_out = true;
            return None;
        }
        self.left = self.left.map(|left| left - 1);
        self.state.blocks.push(Block {
            of: its,
            is_there: true,
        });
        Some(self.state.blocks.len() - 1)
    }
    fn gives_back(&mut self, block: Id) {
        let was = core::mem::replace(&mut self.state.blocks[block].is_there, false);
        assert!(was, "it gives a block back twice");
        self.has_changed()
    }
    fn word(&self, list: Id, number: Number) -> Option<Id> {
        self.state.lists[list].words.get(&number).copied()
    }
    fn stores(&mut self, list: Id, number: Number, block: Option<Id>) {
        let words = &mut self.state.lists[list].words;
        match block {
            Some(block) => words.insert(number, block),
            None => words.remove(&number),
        };
        self.has_changed()
    }
}
impl State {
    /// This hold, with memory enough, and with too little for each of its blocks in turn. Somebody else may end the program in the middle.
    fn holds<T>(
        &self,
        scripts: &[&[Does]],
        me: Id,
        does: impl Fn(&mut Hold<'_>) -> T,
        then: impl Fn(&mut State, T),
    ) -> Vec<State> {
        // The lock is nobody's, and our kernel ends the program here. Nobody else is left.
        if self.is_cut {
            assert_eq!(self.ends, Some(me), "it waits for good");
            let mut then = self.clone();
            then.threads[me].at = At::Gone;
            return vec![then];
        }
        let mut all = vec![];
        for left in (0..).map(Some) {
            let mut its = self.clone();
            let mut hold = Hold {
                state: &mut its,
                left,
                ran_out: false,
                seen: vec![],
            };
            let said = does(&mut hold);
            let ran_out = hold.ran_out;
            for mut half in hold.seen {
                half.is_cut = true;
                let others = (0..scripts.len()).filter(|other| *other != me);
                let before = all.len();
                all.extend(others.filter_map(|other| half.exits(scripts, other)));
                let ends = matches!(self.threads[me].at, At::Ends(_));
                assert!(
                    all.len() == before || !ends,
                    "a thread that ends is gone with the lock"
                )
            }
            then(&mut its, said);
            all.push(its);
            if !ran_out {
                return all;
            }
        }
        unreachable!("no hold makes blocks without an end")
    }
    /// This thread ends the program next, if it can: it waits for the lock for loads first. Then all others are gone.
    fn exits(&self, scripts: &[&[Does]], me: Id) -> Option<State> {
        let its = &self.threads[me];
        let wants = scripts[me].get(its.does) == Some(&Does::Exits);
        if its.at != At::Between || !wants || self.owner.is_some() {
            return None;
        }
        let mut then = self.clone();
        then.threads[me].does += 1;
        then.ends = Some(me);
        for other in (0..scripts.len()).filter(|other| *other != me) {
            if !matches!(self.threads[other].at, At::Nowhere | At::Gone) {
                then.is_ended(other)
            }
        }
        Some(then)
    }
    /// All others have said that they are done. The libraries hear that the program ends, and that is the rest of its script.
    fn is_the_last(&mut self, me: Id) {
        let has_data = self.threads[me].list.is_some();
        assert!(has_data, "it hears of the end without its data");
        for other in (0..self.threads.len()).filter(|other| *other != me) {
            if !matches!(self.threads[other].at, At::Nowhere | At::Gone) {
                self.is_ended(other)
            }
        }
        self.ends = Some(me);
        self.owner = None;
        self.threads[me].at = At::Between
    }
    fn is_ended(&mut self, thread: Id) {
        let its = &mut self.threads[thread];
        let was = core::mem::replace(&mut its.at, At::Gone);
        let list = its.list;
        // Whoever has the lock and ends: the kernel gives it on. What it left half done stays for good.
        if self.owner == Some(thread) {
            self.owner = None
        }
        match was {
            At::Makes(_, list) => self.lists[list].is_lost = true,
            At::Nowhere
            | At::Between
            | At::Loads(..)
            | At::Data(..)
            | At::Begins(..)
            | At::Unlocks
            | At::Frees(_)
            | At::Goes(..)
            | At::WantsToEnd
            | At::Ends(_)
            | At::Gone => {}
        }
        if let Some(list) = list {
            self.lists[list].is_lost = true
        }
    }
    fn step(&self, scripts: &[&[Does]], me: Id) -> Vec<State> {
        let mut then = self.clone();
        let is_free = self.owner.is_none();
        match self.threads[me].at.clone() {
            At::Nowhere | At::Gone => return vec![],
            At::Between => {
                let Some(does) = scripts[me].get(self.threads[me].does) else {
                    return vec![];
                };
                if *does == Does::Exits {
                    return self.exits(scripts, me).into_iter().collect();
                }
                then.threads[me].does += 1;
                match *does {
                    Does::Exits => unreachable!("that was above"),
                    Does::Loads(name, yes) => then.threads[me].at = At::Loads(name, yes),
                    Does::Frees => {
                        if let Some(its) = then.threads[me].has.pop() {
                            then.threads[me].at = At::Frees(its)
                        }
                    }
                    Does::Terminates(other) => {
                        if !matches!(self.threads[other].at, At::Nowhere | At::Gone) {
                            then.is_ended(other)
                        }
                    }
                    Does::Ends => then.threads[me].at = At::WantsToEnd,
                    // In one hold: the list's own memory, and whatever is in it.
                    Does::Makes(new) => {
                        // If there is no memory for the list itself, nothing happens at all.
                        let mut all = vec![then.clone()];
                        then.lists.push(List {
                            is_there: true,
                            ..List::default()
                        });
                        let list = then.lists.len() - 1;
                        all.extend(then.holds(
                            scripts,
                            me,
                            |hold| a_thread_comes(hold, list),
                            |state, came| {
                                if came {
                                    state.threads[me].at = At::Makes(new, list)
                                } else {
                                    state.lists[list].is_there = false
                                }
                            },
                        ));
                        return all;
                    }
                }
            }
            At::Loads(..) | At::Frees(_) | At::WantsToEnd if !is_free => return vec![],
            At::Loads(name, yes) => {
                then.owner = Some(me);
                then.libraries.push(Library {
                    name,
                    number: None,
                    in_memory: true,
                    in_use: false,
                });
                then.threads[me].at = At::Data(then.libraries.len() - 1, yes)
            }
            At::Data(its, yes) => {
                return self.holds(
                    scripts,
                    me,
                    |hold| a_file_comes(hold, its),
                    |state, number| {
                        state.libraries[its].number = number;
                        // Its own function comes next, and may read its data at once.
                        state.libraries[its].in_use = number.is_some();
                        state.threads[me].at = match number {
                            Some(_) => At::Begins(its, yes),
                            None => At::Goes(its, 0),
                        }
                    },
                );
            }
            At::Begins(its, true) => {
                then.threads[me].has.push(its);
                then.threads[me].at = At::Unlocks
            }
            At::Begins(its, false) => then.threads[me].at = At::Goes(its, 0),
            At::Unlocks => {
                then.owner = None;
                then.threads[me].at = At::Between
            }
            At::Frees(its) => {
                then.owner = Some(me);
                then.threads[me].at = At::Goes(its, 0)
            }
            At::Goes(its, nth) => {
                then.threads[me].at = At::Goes(its, nth + 1);
                match Going::steps().get(nth) {
                    Some(Going::LeavesTheTable) => then.libraries[its].in_use = false,
                    Some(Going::NeedsNothing) => {}
                    Some(Going::DataGoes) => {
                        if let Some(number) = self.libraries[its].number {
                            return then.holds(
                                scripts,
                                me,
                                |hold| a_file_goes(hold, number),
                                |state, ()| state.libraries[its].number = None,
                            );
                        }
                    }
                    Some(Going::MemoryGoes) => then.libraries[its].in_memory = false,
                    None => then.threads[me].at = At::Unlocks,
                }
            }
            At::Makes(new, list) => {
                then.threads[me].at = At::Between;
                // The kernel says yes, or no.
                let no = then.holds(
                    scripts,
                    me,
                    |hold| a_thread_goes(hold, list),
                    |state, ()| state.lists[list].is_there = false,
                );
                then.threads[new].at = At::Between;
                then.threads[new].list = Some(list);
                return no.into_iter().chain([then]).collect();
            }
            At::WantsToEnd => {
                then.owner = Some(me);
                then.threads[me].at = At::Ends(0)
            }
            At::Ends(nth) => {
                then.threads[me].at = At::Ends(nth + 1);
                match Leaving::steps().get(nth) {
                    Some(Leaving::IsDone) => {
                        then.threads[me].is_done = true;
                        let is_over =
                            |its: &Thread| its.is_done || matches!(its.at, At::Nowhere | At::Gone);
                        if then.threads.iter().all(is_over) {
                            then.is_the_last(me)
                        }
                    }
                    Some(Leaving::ListGoes) => {
                        let list = then.threads[me].list.take().expect("it has one");
                        return then.holds(
                            scripts,
                            me,
                            |hold| a_thread_goes(hold, list),
                            |state, ()| state.lists[list].is_there = false,
                        );
                    }
                    Some(Leaving::TurnGoesOn) => then.owner = None,
                    None => then.threads[me].at = At::Gone,
                }
            }
        }
        vec![then]
    }
    /// What is so in every state. No hold is half done, unless the program ends.
    fn is_right(&mut self) {
        let hold = Hold {
            state: self,
            left: None,
            ran_out: false,
            seen: vec![],
        };
        hold.everybody_reads();
        let mut chained = BTreeSet::new();
        let mut at = hold.behind(None);
        while let Some(list) = at {
            assert!(chained.insert(list), "the chain is a circle");
            at = hold.behind(at)
        }
        // A block can be lost then, or a word say something for a number that is free. The program is ending.
        if self.ends.is_some() {
            return;
        }
        let mut found = BTreeSet::new();
        for list in &chained {
            let words = &self.lists[*list].words;
            for (number, block) in words {
                let its = self.given.get(number);
                assert!(its.is_some(), "a list has something for a free number");
                let block_of = self.blocks[*block].of;
                assert_eq!(Some(&block_of), its, "a list has another library's data");
                assert!(found.insert(*block), "two threads have one block");
            }
            let all = self.given.len();
            assert_eq!(
                words.len(),
                all,
                "a thread has no data for a library that is there"
            );
        }
        for (id, its) in self.lists.iter().enumerate() {
            assert_eq!(its.is_there, chained.contains(&id), "a list hangs nowhere");
        }
        for (id, its) in self.blocks.iter().enumerate() {
            assert_eq!(its.is_there, found.contains(&id), "a block is lost");
        }
    }
    /// Nobody can do anything more.
    fn is_over(&self, scripts: &[&[Does]]) {
        for (me, its) in self.threads.iter().enumerate() {
            let is_done = match its.at {
                At::Nowhere | At::Gone => true,
                At::Between => its.does == scripts[me].len(),
                At::Loads(..)
                | At::Data(..)
                | At::Begins(..)
                | At::Unlocks
                | At::Frees(_)
                | At::Goes(..)
                | At::Makes(..)
                | At::WantsToEnd
                | At::Ends(_) => false,
            };
            assert!(is_done, "it waits for good");
        }
        if self.ends.is_some() {
            return;
        }
        for (id, its) in self.lists.iter().enumerate().filter(|its| its.1.is_there) {
            let is_someones = self.threads.iter().any(|thread| thread.list == Some(id));
            assert!(is_someones || its.is_lost, "a list has no thread");
        }
    }
}
/// Goes through all orders. How many states there are, and those at the end.
fn all_orders(scripts: &[&[Does]]) -> (usize, Vec<State>) {
    let thread = |at, list| Thread {
        at,
        does: 0,
        has: vec![],
        list,
        is_done: false,
    };
    // The first thread's list comes in the same way.
    let mut first = State {
        libraries: vec![],
        blocks: vec![],
        lists: vec![List {
            is_there: true,
            ..List::default()
        }],
        first: None,
        given: BTreeMap::new(),
        threads: vec![thread(At::Nowhere, None); scripts.len()],
        owner: None,
        ends: None,
        is_cut: false,
    };
    let mut hold = Hold {
        state: &mut first,
        left: None,
        ran_out: false,
        seen: vec![],
    };
    assert!(a_thread_comes(&mut hold, 0));
    first.threads[0] = thread(At::Between, Some(0));
    let (mut seen, mut open, mut last) = (BTreeSet::new(), vec![first], vec![]);
    while let Some(mut state) = open.pop() {
        if !seen.insert(state.clone()) {
            continue;
        }
        assert!(seen.len() < 3_000_000, "it goes on without an end");
        state.is_right();
        let next: Vec<_> = (0..scripts.len())
            .flat_map(|me| state.step(scripts, me))
            .collect();
        if next.is_empty() {
            state.is_over(scripts);
            last.push(state)
        }
        open.extend(next)
    }
    std::println!("{} states, {} ends", seen.len(), last.len());
    (seen.len(), last)
}
use Does::*;

/// Two libraries with data come and go while threads do. The second one can get the first one's number.
#[test]
fn threads_and_libraries_come_and_go() {
    let (_, last) = all_orders(&[
        &[Makes(1), Loads(1, true), Frees, Loads(2, true)],
        &[Makes(2), Loads(1, true), Frees, Ends],
        &[Ends],
    ]);
    let of = |its: &State, number| {
        let its = its.given.get(&Number::of(number).expect("a number"));
        its.is_some()
    };
    assert!(
        last.iter().any(|its| of(its, 1) && !of(its, 2)),
        "no number was given twice"
    );
}
/// Somebody says no, and a creator is there at each step of what follows.
#[test]
fn a_load_with_data_fails() {
    all_orders(&[
        &[Makes(1), Loads(1, false), Loads(2, true)],
        &[Makes(2), Ends],
        &[Loads(1, true), Ends],
    ]);
}
/// It's ended wherever it is. Its list stays, whole, so whoever goes through the chain later finds good memory.
#[test]
fn a_thread_with_data_is_terminated() {
    let (_, last) = all_orders(&[
        &[
            Makes(1),
            Loads(2, true),
            Terminates(1),
            Loads(1, true),
            Frees,
        ],
        &[Makes(2), Loads(1, true), Frees, Ends],
        &[Ends],
    ]);
    let lost = |its: &State| its.lists.iter().any(|its| its.is_lost && its.is_there);
    assert!(last.iter().any(lost), "nobody was ended in the middle");
}
/// The program ends while another thread is in the middle of a hold. Then a library that hears of the end brings another one, and puts one away.
#[test]
fn the_program_ends_in_the_middle_of_a_hold() {
    let (_, last) = all_orders(&[
        &[
            Makes(1),
            Loads(1, true),
            Exits,
            Loads(2, true),
            Frees,
            Frees,
        ],
        &[Makes(2), Ends],
        &[Ends],
    ]);
    for is_cut in [true, false] {
        let some = last.iter().filter(|its| its.is_cut == is_cut);
        assert!(some.count() > 0, "no end with the hold cut: {is_cut}");
    }
}
/// Whoever is the last to say that it ends tells the libraries of the program's end. It still has its data, and a library that hears can bring another one with data.
#[test]
fn the_last_thread_ends_the_program() {
    let after = [Loads(2, true), Frees, Frees];
    let first = [&[Makes(1), Loads(1, true), Ends][..], &after].concat();
    let second = [&[Ends][..], &after].concat();
    let (_, last) = all_orders(&[&first, &second]);
    for me in 0..2 {
        let some = last.iter().filter(|its| its.ends == Some(me));
        assert!(some.count() > 0, "thread {me} was never the last one");
    }
    let is_cut = last.iter().any(|its| its.is_cut);
    assert!(!is_cut, "somebody has left the lock behind");
}

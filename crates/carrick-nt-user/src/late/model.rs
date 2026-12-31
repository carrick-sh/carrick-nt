//! The rules of [`late`](super) themselves, taken through every order in which a few threads can load, free, look and end.
//!
//! **What is one step:** each look at a count together with its change ([`up`] and [`down`]); a store into the table or out of it; a look into the table; one call of a
//! library's function; memory that comes or goes; and whoever takes the lock or lets it go. Between any two of them everybody else may run, or stand still for good:
//! an order in which one thread does nothing while the others come to their end is among all orders. What the lock's owner changes where nobody else can look is in the
//! step beside it.
//!
//! **Where the code could differ, and nothing here would show it:** the end of the program holds the lock here, one deep, and whatever a library does as it hears of that is inside. In the code that is `tells_the_end`
//! in `carrick-ntdll`, and `late_libraries.rs` has a test for it. A library that hears of a thread isn't here, nor any that is there from the start.
//!
//! The search sees every state that can come of that, so it's complete for these few calls. Reading and checking files isn't in it: nobody else sees that.
extern crate std;
use super::{data::Going, *};
use std::{collections::BTreeSet, vec, vec::Vec};

/// A library by its name, and one that has come.
type Name = usize;
type Id = usize;

/// What a library's function does as it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begins {
    Yes,
    No,
    /// It ends its thread.
    Leaves,
    /// It loads another one, and then says yes or no.
    LoadsAnd(Name, bool),
    /// It ends the program.
    Exits,
}
/// And as it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ends {
    Quietly,
    Leaves,
    /// It asks for another one, loads it, or puts it away.
    Asks(Name),
    Loads(Name),
    Frees(Name),
    FreesAndLoads(Name),
    /// It only looks whether one is there.
    Looks(Name, By),
}
struct Library {
    needs: &'static [Name],
    begins: Begins,
    ends: Ends,
}
const fn library(needs: &'static [Name], begins: Begins) -> Library {
    Library {
        needs,
        begins,
        ends: Ends::Quietly,
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Loads(Name),
    /// What it loaded last and still has. Nothing if that didn't come.
    Frees,
    /// The address of a function, without having loaded the library.
    Asks(Name),
    /// Whether it's there.
    Looks(Name, By),
    /// What a library's function has loaded as it began, if that came.
    FreesKept,
    /// It frees one that it hasn't loaded.
    FreesOthers(Name),
    /// It has an exception in this library, and looks for it.
    Fails(Name),
    Exits,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Record {
    name: Name,
    born: Born,
    stage: Stage,
    count: Count,
    needs: Vec<Id>,
    in_table: bool,
    in_memory: bool,
    has_begun: bool,
    /// From its beginning.
    has_come_back: bool,
    said_yes: bool,
    ends: u32,
    /// Loads of a library's own function, which stay unless [`Does::FreesKept`] comes.
    kept: u32,
}
struct View<'a>(&'a mut Vec<Record>, Option<Born>);
impl Table for View<'_> {
    type Its = Id;
    fn all(&self) -> impl Iterator<Item = Id> {
        (0..self.0.len()).filter(|id| self.0[*id].in_table)
    }
    fn born(&self, its: Id) -> Born {
        self.0[its].born
    }
    fn stage(&self, its: Id) -> Stage {
        self.0[its].stage
    }
    fn moves(&mut self, its: Id, to: Stage) {
        self.0[its].stage = to
    }
    fn needs(&self, its: Id, other: Id) -> bool {
        self.0[its].needs.contains(&other)
    }
    fn end(&self) -> Option<Born> {
        self.1
    }
    fn count(&self, its: Id) -> Count {
        self.0[its].count
    }
    fn swaps(&mut self, its: Id, from: Count, to: Count) -> bool {
        assert_eq!(self.0[its].count, from, "nobody comes between them here");
        self.0[its].count = to;
        true
    }
}
/// Where a thread is in a call. One call can be inside another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    Looks,
    Locks,
    /// It has the lock, and has done what was left to do.
    Again,
    Publishes(Born, Id),
    /// `None` once it has failed.
    Begins(Option<Id>),
    Unlocks(Option<Id>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Frame {
    Loads(Name, At),
    Frees(Id, For, At),
    Asks(Id, At),
    Looks(Name, By, At),
    /// It shares the small lock, and reads in this one.
    Reads(Id),
    /// It shares the small lock, and wants the other one too. Only a mistake does that.
    WantsBoth(Id),
    Unwinds(Id),
    Exits(bool),
    /// It does whatever [`next`] says.
    Settles,
    /// A library's function runs. Whether it has done already what it does beside giving an answer.
    Begins(Id, bool),
    /// The same for its end.
    Ends(Id, bool),
    /// How many of [`Going::steps`] are done.
    Goes(Id, usize),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Thread {
    does: usize,
    frames: Vec<Frame>,
    has: Vec<Option<Id>>,
    is_gone: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    records: Vec<Record>,
    threads: Vec<Thread>,
    /// Who has the lock, and how often.
    owner: Option<(usize, u32)>,
    is_over: bool,
    /// As far as libraries had come when somebody began to tell the program's end.
    end: Option<Born>,
    /// A thread has ended in the middle of a library's function.
    is_spoilt: bool,
    /// The program ended while a thread shared the small lock, and somebody wanted it alone. It is over there.
    is_cut_short: bool,
    /// Who has begun, in this order.
    began: Vec<Name>,
    /// Who has heard of the end, in this order.
    ended: Vec<Name>,
}
struct Case<'a> {
    libraries: &'a [Library],
    scripts: &'a [&'a [Does]],
}
impl State {
    fn view(&mut self) -> View<'_> {
        View(&mut self.records, self.end)
    }
    fn who(&self, me: usize) -> Who {
        if self.owner.is_some_and(|(its, _)| its == me) {
            Who::Owner
        } else {
            Who::Anybody
        }
    }
    fn locks(&mut self, me: usize) {
        let (_, times) = self.owner.get_or_insert((me, 0));
        *times += 1;
        if *times == 1 {
            takes_over(&mut self.view())
        }
    }
    fn unlocks(&mut self, me: usize) {
        let (its, times) = self.owner.expect("somebody has it");
        assert_eq!(its, me);
        let stays = times > 1 || wrong!(TheEndHasOnlyTheTurn) && self.has_the_end(me);
        self.owner = stays.then_some((me, times - 1))
    }
    fn has_the_end(&self, me: usize) -> bool {
        self.threads[me].frames.contains(&Frame::Exits(true))
    }
    /// The one with this name that somebody may find.
    fn finds(&self, name: Name) -> Option<Id> {
        let is_it = |id: &Id| {
            let its = &self.records[*id];
            its.in_table && its.name == name && its.stage != Stage::Left && !self.never_runs(*id)
        };
        (0..self.records.len()).find(is_it)
    }
    /// It has said no, or it hasn't begun and one that it needs has.
    fn never_runs(&self, id: Id) -> bool {
        let its = &self.records[id];
        if its.has_begun {
            its.has_come_back && !its.said_yes
        } else {
            its.needs.iter().any(|need| self.never_runs(*need))
        }
    }
    /// It may begin now: whatever it needs has begun, or has been passed over because it needs one that is just beginning.
    fn may_begin(&self, id: Id) -> bool {
        self.records[id].needs.iter().all(|need| {
            let its = &self.records[*need];
            let is_beginning = |its: &Record| its.has_begun && !its.has_come_back;
            let waits = its
                .needs
                .iter()
                .any(|its| is_beginning(&self.records[*its]));
            its.in_memory && (its.said_yes || !its.has_begun && waits && !self.never_runs(*need))
        })
    }
    /// The thread ends itself in a library's function. The kernel gives the lock on.
    fn leaves(&mut self, me: usize) {
        // If it's the one that ends the program, nobody else is left. So it goes on with that.
        if self.has_the_end(me) {
            self.threads[me].frames = vec![Frame::Exits(true)];
            return;
        }
        self.threads[me].frames.clear();
        self.threads[me].is_gone = true;
        self.owner = None;
        self.is_spoilt = true
    }
    /// Its last free has come, and it's still there.
    fn goes(&self, id: Id) -> bool {
        let its = &self.records[id];
        its.in_table && its.has_come_back && its.stage != Stage::Left && its.count.is_nothing()
    }
    /// Whether this thread is in a function that hears of an end, of this library or of any.
    fn is_inside(&self, me: usize, name: Option<Name>) -> bool {
        self.threads[me].frames.iter().any(|frame| {
            let Frame::Ends(its, _) = frame else {
                return false;
            };
            name.is_none_or(|name| self.records[*its].name == name)
        })
    }
    fn becomes(&mut self, me: usize, frame: Frame) {
        *self.threads[me].frames.last_mut().expect("it's in a call") = frame
    }
    fn calls(&mut self, me: usize, frame: Frame) {
        self.threads[me].frames.push(frame)
    }
    fn returns(&mut self, me: usize) {
        self.threads[me].frames.pop();
    }
    /// All of a load: what isn't there comes, what is needed before who needs it. `None` if it's a circle.
    fn comes(&mut self, case: &Case<'_>, name: Name, since: Born) -> Option<Id> {
        let mut needs = vec![];
        for need in case.libraries[name].needs {
            let its = match self.finds_of_load(*need, since) {
                Some(its) => its,
                None => self.comes(case, *need, since)?,
            };
            needs.push(its)
        }
        for its in &needs {
            // One of this load has nobody else who counts.
            if self.records[*its].born >= since {
                self.records[*its].count.needed += 1
            } else {
                assert_eq!(
                    up(&mut self.view(), *its, For::Another, Who::Owner),
                    Counted::Yes
                );
            }
        }
        self.records.push(Record {
            name,
            born: Born(self.records.len() as u32),
            stage: Stage::Bound,
            count: Count::default(),
            needs,
            in_table: false,
            in_memory: true,
            has_begun: false,
            has_come_back: false,
            said_yes: false,
            ends: 0,
            kept: 0,
        });
        Some(self.records.len() - 1)
    }
    fn finds_of_load(&self, name: Name, since: Born) -> Option<Id> {
        let of_load = |its: &Record| its.name == name && its.born >= since;
        let of_load = self.records.iter().position(of_load);
        of_load.or_else(|| self.finds(name))
    }
    /// What this thread does next. `None` if it waits, or has nothing more to do.
    fn step(&self, case: &Case<'_>, me: usize) -> Option<State> {
        let mut then = self.clone();
        let thread = &self.threads[me];
        if self.is_over || thread.is_gone {
            return None;
        }
        let Some(frame) = thread.frames.last() else {
            let does = case.scripts[me].get(thread.does)?;
            then.threads[me].does += 1;
            match *does {
                Does::Loads(name) => then.calls(me, Frame::Loads(name, At::Looks)),
                Does::Frees => {
                    if let Some(its) = then.threads[me].has.pop().expect("it has loaded one") {
                        then.calls(me, Frame::Frees(its, For::TheProgram, At::Looks))
                    }
                }
                Does::Asks(name) => {
                    if let Some(its) = self.finds(name) {
                        then.calls(me, Frame::Asks(its, At::Looks))
                    }
                }
                Does::Looks(name, by) => then.calls(me, Frame::Looks(name, by, At::Looks)),
                Does::FreesKept => {
                    if let Some(its) = self.records.iter().position(|its| its.kept > 0) {
                        then.records[its].kept -= 1;
                        then.calls(me, Frame::Frees(its, For::TheProgram, At::Looks))
                    }
                }
                Does::FreesOthers(name) => {
                    if let Some(its) = self.finds(name) {
                        then.calls(me, Frame::Frees(its, For::TheProgram, At::Looks))
                    }
                }
                Does::Fails(name) => {
                    if let Some(its) = self.finds(name) {
                        then.calls(me, Frame::Unwinds(its))
                    }
                }
                Does::Exits => then.calls(me, Frame::Exits(false)),
            }
            return Some(then);
        };
        let who = self.who(me);
        let can_lock = self.owner.is_none() || who == Who::Owner;
        match *frame {
            Frame::Loads(_, At::Locks)
            | Frame::Frees(_, _, At::Locks)
            | Frame::Asks(_, At::Locks)
            | Frame::Looks(_, _, At::Locks)
                if !can_lock =>
            {
                return None;
            }
            Frame::Loads(name, At::Locks) => {
                then.locks(me);
                then.becomes(me, Frame::Loads(name, At::Again));
                then.calls(me, Frame::Settles)
            }
            Frame::Frees(its, what, At::Locks) => {
                then.locks(me);
                then.becomes(me, Frame::Frees(its, what, At::Again));
                then.calls(me, Frame::Settles)
            }
            Frame::Asks(its, At::Locks) => {
                then.locks(me);
                then.becomes(me, Frame::Asks(its, At::Again));
                then.calls(me, Frame::Settles)
            }
            Frame::Looks(name, by, At::Locks) => {
                then.locks(me);
                then.becomes(me, Frame::Looks(name, by, At::Again));
                then.calls(me, Frame::Settles)
            }
            Frame::Looks(name, by, at @ (At::Looks | At::Again)) => {
                let view = then.view();
                let its = seen(&view, |id| view.0[id].name == name && can_run(&view, id));
                let its = its.map(|its| (its, looks(&view, its, by, who)));
                let may_wait = by == By::Name || !its.is_some_and(|(its, _)| self.goes(its));
                let waits = matches!(its, Some((_, Counted::TakeTheLock)));
                assert!(
                    may_wait || !waits,
                    "it has an address, and waits for the end"
                );
                if waits {
                    then.becomes(me, Frame::Looks(name, by, At::Locks));
                    return Some(then);
                }
                if let Some((its, _)) = its {
                    let may_find = by == By::Address || self.is_inside(me, None);
                    assert!(
                        may_find || !self.goes(its),
                        "another thread finds one that goes"
                    )
                } else {
                    assert!(!self.is_inside(me, Some(name)), "it doesn't find itself")
                }
                if at == At::Again {
                    then.becomes(me, Frame::Looks(name, by, At::Unlocks(None)))
                } else {
                    then.returns(me)
                }
            }
            Frame::Loads(name, At::Looks) => {
                let found = self.finds(name).filter(|_| who == Who::Anybody);
                match found.map(|its| (its, up(&mut then.view(), its, For::TheProgram, who))) {
                    Some((its, Counted::Yes)) => then.has(me, Some(its)),
                    Some((_, Counted::Gone | Counted::TakeTheLock | Counted::Full)) | None => {
                        then.becomes(me, Frame::Loads(name, At::Locks))
                    }
                }
            }
            Frame::Loads(name, At::Again) => {
                let at = if let Some(its) = self
                    .finds(name)
                    .filter(|its| !self.records[*its].count.is_nothing())
                {
                    assert_eq!(
                        up(&mut then.view(), its, For::TheProgram, who),
                        Counted::Yes
                    );
                    At::Begins(Some(its))
                } else {
                    let since = Born(self.records.len() as u32);
                    let its = then.comes(case, name, since).expect("it's no circle");
                    then.records[its].count.loads += 1;
                    At::Publishes(since, its)
                };
                then.becomes(me, Frame::Loads(name, at))
            }
            Frame::Loads(name, At::Publishes(since, its)) => {
                let is_next = |its: &Record| its.born >= since && !its.in_table;
                match self.records.iter().position(is_next) {
                    Some(next) => then.records[next].in_table = true,
                    None => then.becomes(me, Frame::Loads(name, At::Begins(Some(its)))),
                }
            }
            Frame::Loads(name, At::Begins(Some(its))) if !can_come(&then.view(), its) => {
                fails(&mut then.view(), its);
                then.becomes(me, Frame::Loads(name, At::Begins(None)));
                then.calls(me, Frame::Settles)
            }
            Frame::Loads(name, At::Begins(its)) => match next_to_begin(&mut then.view(), its) {
                Some(next) => {
                    assert!(!self.records[next].has_begun, "it begins twice");
                    assert!(self.may_begin(next), "it goes on without what it needs");
                    then.records[next].has_begun = true;
                    then.began.push(self.records[next].name);
                    then.calls(me, Frame::Begins(next, false))
                }
                None => {
                    then.becomes(me, Frame::Loads(name, At::Unlocks(its)));
                    // One that an inner load took down while it was beginning goes only now.
                    then.calls(me, Frame::Settles)
                }
            },
            Frame::Loads(_, At::Unlocks(its)) => {
                then.unlocks(me);
                then.has(me, its)
            }
            Frame::Frees(its, what, At::Looks) => match less(&mut then.view(), its, what, who) {
                Counted::Yes => then.returns(me),
                Counted::TakeTheLock => then.becomes(me, Frame::Frees(its, what, At::Locks)),
                // Only one that nobody has loaded, or an address that nobody has any more.
                Counted::Gone => then.returns(me),
                Counted::Full => panic!("nobody counts that far here"),
            },
            Frame::Frees(its, what, At::Again) => {
                let counted = less(&mut then.view(), its, what, who);
                assert_ne!(counted, Counted::TakeTheLock, "it has the lock");
                then.becomes(me, Frame::Frees(its, what, At::Unlocks(None)));
                then.calls(me, Frame::Settles)
            }
            Frame::Frees(_, _, At::Unlocks(_))
            | Frame::Asks(_, At::Unlocks(_))
            | Frame::Looks(_, _, At::Unlocks(_)) => {
                then.unlocks(me);
                then.returns(me)
            }
            Frame::Asks(its, At::Looks)
                if self.records[its].in_table && may_read(&then.view(), its, who) == Reads::Now =>
            {
                assert!(self.records[its].said_yes, "it reads before that has begun");
                then.becomes(me, Frame::Reads(its))
            }
            Frame::Asks(its, At::Looks) if wrong!(AReaderWaitsForTheTurn) => {
                then.becomes(me, Frame::WantsBoth(its))
            }
            Frame::Asks(its, At::Looks)
                if self.records[its].in_table
                    && may_read(&then.view(), its, who) == Reads::Never =>
            {
                assert!(!self.is_inside(me, None), "it gets no function of its own");
                then.returns(me)
            }
            Frame::Asks(its, At::Looks) => {
                assert!(
                    !self.goes(its) || who == Who::Owner,
                    "it wants a function, and waits for the end"
                );
                then.becomes(me, Frame::Asks(its, At::Locks))
            }
            Frame::WantsBoth(_) if !can_lock => return None,
            Frame::WantsBoth(its) => {
                then.locks(me);
                then.becomes(me, Frame::Asks(its, At::Again));
                then.calls(me, Frame::Settles)
            }
            // It may have gone meanwhile.
            Frame::Asks(its, At::Again) => {
                assert!(!self.records[its].in_table || self.records[its].in_memory);
                then.becomes(me, Frame::Asks(its, At::Unlocks(None)))
            }
            Frame::Reads(its) => {
                assert!(self.records[its].in_memory, "it reads where nothing is");
                then.returns(me)
            }
            // It takes no lock. If the memory has gone, there is no function.
            Frame::Unwinds(_) => then.returns(me),
            Frame::Frees(_, _, At::Publishes(..) | At::Begins(_))
            | Frame::Asks(_, At::Publishes(..) | At::Begins(_))
            | Frame::Looks(_, _, At::Publishes(..) | At::Begins(_)) => {
                unreachable!("only a load does that")
            }
            Frame::Exits(false) if !can_lock => return None,
            Frame::Exits(false) => {
                then.locks(me);
                for (nth, thread) in then.threads.iter_mut().enumerate() {
                    thread.is_gone |= nth != me
                }
                if wrong!(TheEndHasOnlyTheTurn) {
                    let (its, times) = then.owner.expect("it has it");
                    then.owner = Some((its, times - 1))
                }
                then.end = Some(Born(self.records.len() as u32));
                then.becomes(me, Frame::Exits(true))
            }
            Frame::Exits(true) => match next_at_the_end(&mut then.view()) {
                Some(its) => then.calls(me, Frame::Ends(its, false)),
                None => then.is_over = true,
            },
            Frame::Settles => match next(&mut then.view()) {
                Some(Next::Ends(its)) => {
                    let mut both = [Frame::Goes(its, 0), Frame::Ends(its, false)];
                    if wrong!(ALibraryLeavesBeforeItsEnd) {
                        both.reverse()
                    }
                    for frame in both {
                        then.calls(me, frame)
                    }
                }
                Some(Next::Goes(its)) => then.calls(me, Frame::Goes(its, 0)),
                None => then.returns(me),
            },
            Frame::Goes(its, nth) => {
                then.becomes(me, Frame::Goes(its, nth + 1));
                match Going::steps().get(nth) {
                    Some(Going::LeavesTheTable) => {
                        // Alone, so whoever reads anywhere has to be through.
                        let reads = |its: &&Thread| {
                            let last = its.frames.last();
                            matches!(last, Some(Frame::Reads(_) | Frame::WantsBoth(_)))
                        };
                        let mut readers = self.threads.iter().filter(reads).peekable();
                        if readers.peek().is_some() && !wrong!(NobodyWaitsForReaders) {
                            if !readers.any(|its| its.is_gone) {
                                return None;
                            }
                            then.is_over = true;
                            then.is_cut_short = true;
                            return Some(then);
                        }
                        then.records[its].in_table = false
                    }
                    Some(Going::NeedsNothing) => {
                        for need in &self.records[its].needs {
                            let counted = down(&mut then.view(), *need, For::Another, who);
                            assert_eq!(counted, Counted::Yes, "it has counted there");
                        }
                    }
                    // The model beside `data` looks at this one.
                    Some(Going::DataGoes) => {}
                    Some(Going::MemoryGoes) => then.records[its].in_memory = false,
                    None => then.returns(me),
                }
            }
            Frame::Ends(_, true) => then.returns(me),
            Frame::Ends(its, false) => {
                let is_there = self.records[its].in_table && self.records[its].in_memory;
                assert!(is_there, "it hears its end, and isn't there any more");
                then.records[its].ends += 1;
                then.ended.push(self.records[its].name);
                then.becomes(me, Frame::Ends(its, true));
                match case.libraries[self.records[its].name].ends {
                    Ends::Quietly => {}
                    Ends::Leaves => then.leaves(me),
                    Ends::Loads(name) => then.calls(me, Frame::Loads(name, At::Looks)),
                    Ends::Asks(name) => {
                        if let Some(its) = self.finds(name) {
                            then.calls(me, Frame::Asks(its, At::Looks))
                        }
                    }
                    Ends::Looks(name, by) => then.calls(me, Frame::Looks(name, by, At::Looks)),
                    Ends::FreesAndLoads(name) => {
                        let its = self.finds(name).expect("it's there");
                        then.calls(me, Frame::Loads(name, At::Looks));
                        then.calls(me, Frame::Frees(its, For::TheProgram, At::Looks))
                    }
                    Ends::Frees(name) => {
                        if let Some(its) = self.finds(name) {
                            let kept = &mut then.records[its].kept;
                            *kept = kept.saturating_sub(1);
                            then.calls(me, Frame::Frees(its, For::TheProgram, At::Looks))
                        }
                    }
                }
            }
            Frame::Begins(its, has_done) => {
                let is_yes = match case.libraries[self.records[its].name].begins {
                    Begins::Yes => true,
                    Begins::No => false,
                    Begins::Leaves => {
                        then.leaves(me);
                        return Some(then);
                    }
                    Begins::Exits => {
                        then.calls(me, Frame::Exits(false));
                        return Some(then);
                    }
                    Begins::LoadsAnd(name, _) if !has_done => {
                        then.becomes(me, Frame::Begins(its, true));
                        then.calls(me, Frame::Loads(name, At::Looks));
                        return Some(then);
                    }
                    Begins::LoadsAnd(_, is_yes) => is_yes,
                };
                then.returns(me);
                then.records[its].has_come_back = true;
                if is_yes {
                    then.records[its].said_yes = true;
                    then.view().moves(its, Stage::Begun)
                } else {
                    then.view().moves(its, Stage::SaidNo)
                }
            }
        }
        Some(then)
    }
    /// A load has come to its end.
    fn has(&mut self, me: usize, its: Option<Id>) {
        self.returns(me);
        if self.threads[me].frames.is_empty() {
            self.threads[me].has.push(its)
        } else if let Some(its) = its {
            self.records[its].kept += 1
        }
    }
    /// What is so in every state.
    fn is_right(&self) {
        for (id, its) in self.records.iter().enumerate() {
            assert!(its.ends <= 1, "it hears twice that it ends");
            assert!(
                its.ends == 0 || its.has_come_back,
                "one that hasn't begun hears of an end"
            );
            assert!(!its.in_table || its.in_memory, "nothing lies there");
            assert!(
                its.stage != Stage::Left || self.is_spoilt,
                "it looks as if somebody has left it"
            );
            if its.in_table && its.stage == Stage::Begun {
                for need in &self.records[id].needs {
                    let never_runs = self.never_runs(*need);
                    let need = &self.records[*need];
                    assert!(
                        need.in_memory && (need.said_yes || never_runs || self.owner.is_some()),
                        "it goes on without what it needs"
                    );
                    assert_eq!(need.ends, 0, "what it needs has ended");
                }
            }
        }
        for thread in &self.threads {
            for its in thread.has.iter().flatten() {
                let its = &self.records[*its];
                let is_there = its.in_table && its.said_yes && !its.count.is_nothing();
                assert!(is_there, "somebody has it, and it isn't there");
                assert!(
                    its.ends == 0 || self.is_over || self.owner.is_some(),
                    "it has ended"
                );
            }
        }
    }
    /// What is so when nobody can do anything more.
    fn is_over(&self, case: &Case<'_>) {
        for (thread, script) in self.threads.iter().zip(case.scripts) {
            let is_done = thread.frames.is_empty() && thread.does == script.len();
            assert!(
                is_done || thread.is_gone || self.is_over,
                "it waits for good"
            );
        }
        if self.is_cut_short {
            return;
        }
        for (id, its) in self.records.iter().enumerate() {
            if self.end.is_some_and(|end| its.born >= end) {
                // If it says no it goes, and hears of that.
                let hears = u32::from(its.has_come_back && !its.said_yes);
                assert_eq!(its.ends, hears, "it came at the end, and hears of it");
                continue;
            }
            if self.is_over {
                let is_told = its.ends == u32::from(its.said_yes)
                    || matches!(its.stage, Stage::SaidNo | Stage::Left)
                    || its.has_come_back && its.ends == 1;
                assert!(is_told, "it doesn't hear that the program ends");
                continue;
            }
            if self.is_spoilt {
                continue;
            }
            let has = self.threads.iter().flat_map(|its| its.has.iter().flatten());
            let has = has.filter(|its| **its == id).count();
            let needs = self.records.iter().filter(|its| its.in_table);
            let needs = needs.filter(|its| its.needs.contains(&id)).count();
            let wanted = Count {
                loads: has as u32 + its.kept,
                needed: needs as u16,
            };
            let is_wanted = !wanted.is_nothing();
            let can_begin = !self.never_runs(id);
            assert!(!is_wanted || its.said_yes || !can_begin, "it never begins");
            assert_eq!(its.in_table, is_wanted, "it's there and nobody wants it");
            assert_eq!(its.in_memory, its.in_table, "its memory is still there");
            assert_eq!(its.count, wanted, "as many as want it");
            assert!(
                its.in_table || its.ends == u32::from(its.has_come_back),
                "it goes and hears nothing"
            );
        }
        assert!(
            self.owner.is_none() || self.is_over,
            "somebody keeps the lock"
        );
    }
}
/// Goes through all orders. Gives back how many states there are, and those at the end.
fn all_orders(case: &Case<'_>) -> (usize, Vec<State>) {
    let thread = Thread {
        does: 0,
        frames: vec![],
        has: vec![],
        is_gone: false,
    };
    let first = State {
        records: vec![],
        threads: vec![thread; case.scripts.len()],
        owner: None,
        is_over: false,
        end: None,
        is_spoilt: false,
        is_cut_short: false,
        began: vec![],
        ended: vec![],
    };
    let (mut seen, mut open, mut last) = (BTreeSet::new(), vec![first], vec![]);
    while let Some(state) = open.pop() {
        if !seen.insert(state.clone()) {
            continue;
        }
        assert!(seen.len() < 3_000_000, "it goes on without an end");
        state.is_right();
        let next: Vec<_> = (0..case.scripts.len())
            .filter_map(|me| state.step(case, me))
            .collect();
        if next.is_empty() {
            state.is_over(case);
            last.push(state)
        }
        open.extend(next)
    }
    (seen.len(), last)
}
use Begins::{Leaves, LoadsAnd, No, Yes};
use Does::*;

fn less(view: &mut View<'_>, its: Id, what: For, who: Who) -> Counted {
    match what {
        For::TheProgram => frees(view, its, who),
        For::Another => down(view, its, what, who),
    }
}

/// Two libraries need a third one. Whoever comes late finds it or brings it again, and nobody goes without it.
#[test]
fn two_loads_and_two_frees() {
    let case = Case {
        libraries: &[library(&[2], Yes), library(&[2], Yes), library(&[], Yes)],
        scripts: &[
            &[Loads(0), Frees, Loads(1), Frees],
            &[Loads(1), Fails(2), Frees],
            &[Asks(2), Asks(1)],
        ],
    };
    let (states, last) = all_orders(&case);
    std::println!("{states} states, {} ends", last.len());
    assert!(
        last.iter().any(|its| its.records.len() > 3),
        "none came twice"
    );
}
/// The third one of a load says no, while another thread loads one of the others, or ends the program.
#[test]
fn a_load_fails() {
    let libraries = &[
        library(&[1, 2, 3], Yes),
        library(&[], Yes),
        library(&[], Yes),
        library(&[], No),
    ];
    for scripts in [
        &[
            &[Loads(0)][..],
            &[Loads(1), Fails(3), Frees],
            &[Asks(3), Asks(1)],
        ],
        &[&[Loads(0)][..], &[Loads(2)], &[Exits]],
    ] {
        let (states, last) = all_orders(&Case { libraries, scripts });
        std::println!("{states} states, {} ends", last.len());
        for its in last {
            let came = its.records.iter().any(|its| its.name == 0 && its.has_begun);
            assert!(!came, "it begins without what it needs");
        }
    }
}
/// One thread alone, so there is one order. It's in `late_libraries.json` under "a library goes with what it needs", "the third of what it needs says no" and "the program ends with
/// libraries that it has loaded".
#[test]
fn the_ends_have_the_order_of_windows() {
    let alone = |last, script: &[Does]| {
        let libraries = &[
            library(&[1, 2, 3], Yes),
            library(&[], Yes),
            library(&[], Yes),
            library(&[], last),
        ];
        let scripts = &[script];
        let (_, last) = all_orders(&Case { libraries, scripts });
        let [last] = &last[..] else { panic!("one end") };
        last.ended.clone()
    };
    assert_eq!(
        alone(Yes, &[Loads(0), Frees]),
        [0, 1, 2, 3],
        "as Windows does it"
    );
    assert_eq!(alone(No, &[Loads(0)]), [1, 2, 3], "as Windows does it");
    assert_eq!(
        alone(No, &[Loads(2), Loads(0), Frees]),
        [1, 3],
        "one was there before"
    );
    assert_eq!(
        alone(Yes, &[Loads(0), Exits]),
        [0, 3, 2, 1],
        "the program's end goes back"
    );
}
/// A program frees what only another library needs. It hears that this worked, and nothing changes.
#[test]
fn a_library_is_freed_too_often() {
    let case = Case {
        libraries: &[library(&[1], Yes), library(&[], Yes)],
        scripts: &[
            &[Loads(0), FreesOthers(1), FreesOthers(1), Frees],
            &[Loads(0), Asks(1), Frees],
            &[FreesOthers(1), Asks(1)],
        ],
    };
    let (states, last) = all_orders(&case);
    std::println!("{states} states, {} ends", last.len());
}
/// The last free, against a load of the same library.
#[test]
fn a_last_free_meets_a_load() {
    let case = Case {
        libraries: &[library(&[], Yes)],
        scripts: &[
            &[Loads(0), Frees, Loads(0), Frees],
            &[Loads(0), Frees],
            &[Asks(0), Loads(0)],
        ],
    };
    let (states, last) = all_orders(&case);
    std::println!("{states} states, {} ends", last.len());
}
/// A library's function ends its own thread, at its beginning or at its end. The others go on, and that library stays.
#[test]
fn a_thread_ends_in_the_middle() {
    for leaves in [
        library(&[], Leaves),
        Library {
            ends: Ends::Leaves,
            ..library(&[], Yes)
        },
    ] {
        let libraries: &[Library] = &[library(&[1, 2], Yes), library(&[], Yes), leaves];
        for scripts in [
            &[&[Loads(0), Frees][..], &[Loads(1), Frees], &[Asks(2)]],
            &[&[Loads(0), Frees][..], &[Loads(1), Frees], &[Exits]],
        ] {
            let (states, last) = all_orders(&Case { libraries, scripts });
            std::println!("{states} states, {} ends", last.len());
            let is_left = |its: &State| its.records.iter().any(|its| its.stage == Stage::Left);
            assert!(last.iter().any(is_left), "none is left behind");
        }
    }
}
/// A library's function loads another one. That one may need the first, and then it's a circle. Or the function ends the program.
#[test]
fn a_function_loads_another_one() {
    for (begins, needs) in [
        (LoadsAnd(1, true), &[][..]),
        (LoadsAnd(1, false), &[]),
        (LoadsAnd(1, true), &[0]),
        (LoadsAnd(1, false), &[0]),
        (LoadsAnd(0, true), &[]),
        (Begins::Exits, &[]),
    ] {
        let libraries: &[Library] = &[
            library(&[2], begins),
            library(needs, Yes),
            library(&[], Yes),
        ];
        let scripts: &[&[Does]] = &[&[Loads(0), Frees], &[Loads(1), Frees], &[Loads(2), Asks(1)]];
        let (states, last) = all_orders(&Case { libraries, scripts });
        std::println!("{states} states, {} ends", last.len());
    }
}
/// One thread alone again: a program loads `p`, which needs `q` and `r`, and `q` loads something as it begins. Who begins, and who has heard an end by then.
fn as_q_begins(q: Begins, r: Begins, more: Library, then: &[Does]) -> [Vec<Name>; 2] {
    let libraries = &[
        library(&[Q, R], Yes),
        library(&[], q),
        library(&[], r),
        more,
    ];
    let does = [&[Loads(P)], then].concat();
    let scripts: &[&[Does]] = &[&does];
    let (_, last) = all_orders(&Case { libraries, scripts });
    let [last] = &last[..] else { panic!("one end") };
    [last.began.clone(), last.ended.clone()]
}
const P: Name = 0;
const Q: Name = 1;
const R: Name = 2;
const S: Name = 3;
/// `late_data.json` has these three orders.
#[test]
fn a_function_loads_what_it_belongs_to() {
    let began = |loads| {
        let more = library(&[R], Yes);
        let [began, _] = as_q_begins(LoadsAnd(loads, true), Yes, more, &[]);
        began
    };
    assert_eq!(began(R), [Q, R, P], "as Windows does it");
    assert_eq!(began(S), [Q, R, S, P], "as Windows does it");
    assert_eq!(began(P), [Q, R, P], "as Windows does it");
}
/// `late_orders.json`: who begins, who has heard an end after the load of `p`, and who hears one after what `q` has loaded is freed, and then `p`.
#[test]
fn an_inner_load_and_somebody_says_no() {
    // `s` needs nobody, and `w` needs `p`.
    let s = |says| library(&[], says);
    let w = || library(&[P], Yes);
    let q_loads = |name| LoadsAnd(name, true);
    let says_no = |name| LoadsAnd(name, false);
    let orders: [(_, _, _, &[Name], &[Name], &[Name]); 8] = [
        (q_loads(S), Yes, s(Yes), &[Q, S, R, P], &[], &[S, P, Q, R]),
        (q_loads(S), Yes, w(), &[Q, R, S, P], &[], &[S, P, Q, R]),
        (says_no(P), Yes, w(), &[Q, R], &[], &[Q, R]),
        (says_no(S), Yes, w(), &[Q, R, S], &[], &[S, Q, R]),
        (q_loads(P), No, w(), &[Q, R], &[Q, R], &[Q, R]),
        (q_loads(S), No, s(Yes), &[Q, S, R], &[Q, R], &[Q, R, S]),
        (q_loads(S), Yes, s(No), &[Q, S, R, P], &[S], &[S, P, Q, R]),
        (says_no(S), Yes, s(Yes), &[Q, S], &[Q], &[Q, S]),
    ];
    for (nth, (q, r, more, began, first, then)) in orders.into_iter().enumerate() {
        let why = "as Windows does it";
        let more_of = || Library { ..more };
        let its = as_q_begins(q, r, more_of(), &[]);
        assert_eq!(its, [began, first], "the {nth}. order: {why}");
        let its = as_q_begins(q, r, more_of(), &[FreesKept, Frees]);
        assert_eq!(its, [began, then], "the {nth}. order: {why}");
    }
}
/// The same with others beside it. One thread frees what `q` was given, and the other one asks for all of them, loads `p` once more or ends the program.
#[test]
fn others_meet_a_load_that_fails() {
    for (loads, last, needs) in [(P, Q, &[P][..]), (S, Q, &[P]), (S, R, &[P]), (S, Q, &[Q])] {
        let r = if last == R { No } else { Yes };
        let q = LoadsAnd(loads, last != Q);
        let libraries: &[Library] = &[
            library(&[Q, R], Yes),
            library(&[], q),
            library(&[], r),
            library(needs, Yes),
        ];
        let others: [&[Does]; 3] = [&[Asks(R), Loads(R), Frees], &[Loads(P), Frees], &[Exits]];
        for other in others {
            let scripts: &[&[Does]] = &[&[Loads(P), FreesKept, Frees], other];
            let (states, last) = all_orders(&Case { libraries, scripts });
            std::println!("{states} states, {} ends", last.len());
        }
    }
}
/// One thread alone. As the first one hears of the program's end, the others have heard already. It asks for one, loads it or itself, or puts it away. All of them are still there, and nobody begins twice.
#[test]
fn a_function_asks_for_others_at_the_end() {
    for ends in [
        Ends::Asks(2),
        Ends::Loads(2),
        Ends::Loads(0),
        Ends::Frees(2),
        Ends::FreesAndLoads(1),
        Ends::FreesAndLoads(2),
        Ends::Quietly,
    ] {
        let first = Library {
            ends,
            ..library(&[], Yes)
        };
        let libraries = &[first, library(&[2], Yes), library(&[], Yes)];
        let scripts: &[&[Does]] = &[&[Loads(0), Loads(1), Loads(2), Exits]];
        let (_, last) = all_orders(&Case { libraries, scripts });
        let [last] = &last[..] else { panic!("one end") };
        assert_eq!(last.began, [0, 2, 1], "nobody begins twice");
        assert_eq!(last.ended, [1, 2, 0], "each hears once");
    }
}
/// Whoever hears of the program's end first frees the one that hears of it later (`late_ends.json`, "p frees q, which came before it").
#[test]
fn one_that_is_freed_at_the_end_still_hears_of_it() {
    let last = Library {
        ends: Ends::Frees(0),
        ..library(&[], Yes)
    };
    let case = Case {
        libraries: &[library(&[], Yes), last],
        scripts: &[&[Loads(0), Loads(1), Exits]],
    };
    let (_, last) = all_orders(&case);
    let [last] = &last[..] else { panic!("one end") };
    assert_eq!(last.ended, [1, 0], "both hear of the end")
}
/// The first one loads one that nobody has loaded, as it hears of the program's end. That begins, and never hears of the end. If it says no, it goes; and another thread may have been reading somewhere when the
/// program ended.
#[test]
fn a_function_loads_a_new_one_at_the_end() {
    for (says, asks) in [(Yes, false), (No, false), (No, true)] {
        let first = Library {
            ends: Ends::Loads(2),
            ..library(&[], Yes)
        };
        let libraries = &[first, library(&[], Yes), library(&[], says)];
        let loads: &[Does] = &[Loads(0), Loads(1), Exits];
        let both: &[&[Does]] = &[loads, &[Asks(1)]];
        let scripts = if asks { both } else { &both[..1] };
        let (_, last) = all_orders(&Case { libraries, scripts });
        for its in &last {
            assert_eq!(its.began, [0, 1, 2]);
            let ended: &[Name] = if says == No { &[1, 0, 2] } else { &[1, 0] };
            assert!(its.is_cut_short || its.ended == ended, "{:?}", its.ended);
        }
        let is_cut_short = last.iter().any(|its| its.is_cut_short);
        assert_eq!(is_cut_short, asks, "somebody was reading")
    }
}
/// `late_ends.json`, "a library begins in another thread", for one that is this far, and `late_goes.json` for one whose last free has come.
#[test]
fn who_waits_for_what() {
    use Counted::{TakeTheLock, Yes};
    use Reads::{Never, Now, WithTheLock};
    for (stage, look, read) in [
        (Stage::Bound, TakeTheLock, WithTheLock),
        (Stage::Beginning, Yes, WithTheLock),
        (Stage::Begun, Yes, Now),
        (Stage::SaidNo, TakeTheLock, WithTheLock),
        (Stage::Ending, TakeTheLock, WithTheLock),
        (Stage::Left, TakeTheLock, WithTheLock),
    ] {
        let its = Record { stage, ..begun(0) };
        let mut all = vec![its];
        let view = View(&mut all, None);
        for by in [By::Name, By::Address] {
            assert_eq!(looks(&view, 0, by, Who::Anybody), look, "a look: {stage:?}");
            assert_eq!(looks(&view, 0, by, Who::Owner), Yes);
        }
        let reads = may_read(&view, 0, Who::Anybody);
        assert_eq!(reads, read, "a question: {stage:?}")
    }
    let mut goes = vec![Record {
        stage: Stage::Ending,
        count: Count::default(),
        ..begun(0)
    }];
    let mut view = View(&mut goes, None);
    assert_eq!(looks(&view, 0, By::Name, Who::Anybody), TakeTheLock);
    assert_eq!(looks(&view, 0, By::Address, Who::Anybody), Yes);
    let read = [Who::Anybody, Who::Owner].map(|who| may_read(&view, 0, who));
    assert_eq!(read, [Never, WithTheLock]);
    assert_eq!(found(&view, |_| true), None, "nobody counts there any more");
    for who in [Who::Anybody, Who::Owner] {
        let freed = frees(&mut view, 0, who);
        assert_eq!(freed, Yes, "one more free changes nothing");
        assert_eq!(up(&mut view, 0, For::TheProgram, who), Counted::Gone);
        assert_eq!(pin(&mut view, 0, who), Counted::Gone);
        assert_eq!(view.count(0), Count::default())
    }
}
/// `late_goes.json`: a library's function asks for the library itself as it hears that it goes. Another thread does the same meanwhile, or loads it once more.
#[test]
fn a_library_that_goes_is_still_there() {
    let [name, address] = [By::Name, By::Address].map(|by| Does::Looks(0, by));
    for ends in [
        Ends::Looks(0, By::Name),
        Ends::Looks(0, By::Address),
        Ends::Looks(1, By::Name),
        Ends::Asks(0),
        Ends::Frees(0),
    ] {
        let first = Library {
            ends,
            ..library(&[1], Yes)
        };
        let libraries = &[first, library(&[], Yes)];
        for others in [
            &[&[name, address][..], &[Asks(0)]][..],
            &[&[Loads(0), Frees], &[address, Asks(0), name]],
            &[&[Does::Looks(1, By::Name), name], &[Exits]],
        ] {
            let scripts = &[&[&[Loads(0), Frees][..]], others].concat();
            let (states, last) = all_orders(&Case { libraries, scripts });
            std::println!("{states} states, {} ends", last.len());
        }
    }
}
/// The same with others beside it, and a library that does so as it is freed. The last one puts away what it has loaded as it began.
#[test]
fn a_function_asks_for_others_at_an_end() {
    for (begins, ends) in [
        (Yes, Ends::Asks(1)),
        (Yes, Ends::Loads(1)),
        (Yes, Ends::Loads(0)),
        (Yes, Ends::Frees(2)),
        (LoadsAnd(1, true), Ends::Frees(1)),
    ] {
        let first = Library {
            ends,
            ..library(&[2], begins)
        };
        let libraries = &[first, library(&[2], Yes), library(&[], Yes)];
        for other in [&[Loads(1), Frees][..], &[Loads(1), Exits]] {
            let scripts: &[&[Does]] = &[&[Loads(0), Frees], other];
            let (states, last) = all_orders(&Case { libraries, scripts });
            std::println!("{states} states, {} ends", last.len());
        }
    }
}
/// Three threads and two libraries that share a third one, and one thread ends the program at any moment. What others need hears of it after them.
#[test]
fn the_program_ends() {
    let case = Case {
        libraries: &[library(&[2], Yes), library(&[2], Yes), library(&[], Yes)],
        scripts: &[&[Loads(0), Frees], &[Loads(1), Loads(2)], &[Exits]],
    };
    let (states, last) = all_orders(&case);
    std::println!("{states} states, {} ends", last.len());
    assert!(last.iter().all(|its| its.is_over), "it doesn't end");
}

/// It has come as this one, and has begun. The program has loaded it once.
fn begun(born: u32) -> Record {
    Record {
        name: 0,
        born: Born(born),
        stage: Stage::Begun,
        count: Count {
            loads: 1,
            needed: 0,
        },
        needs: vec![],
        in_table: true,
        in_memory: true,
        has_begun: true,
        has_come_back: true,
        said_yes: true,
        ends: 0,
        kept: 0,
    }
}

/// Two files with one name, from two folders. As long as the first one is there it is found, and then the other one (`late_libraries.json`, "two files have one name").
#[test]
fn of_two_with_one_name_the_first_is_found() {
    // The place in the table says nothing: a later one may lie before it.
    let mut both = vec![begun(7), begun(3)];
    let finds = |both: &mut Vec<Record>| found(&View(both, None), |_| true);
    assert_eq!(finds(&mut both), Some(1), "the one that came first");
    both[1].stage = Stage::Left;
    assert_eq!(finds(&mut both), Some(0), "a thread has left that one");
    both[1].stage = Stage::Begun;
    both[1].count = Count::default();
    assert_eq!(finds(&mut both), Some(0), "it goes, and nobody gets it");
    both[0].count = Count::default();
    assert_eq!(finds(&mut both), None)
}

/// Each that can be found is in the list once, and the one that came first is the first one, wherever it lies in the table.
#[test]
fn a_list_goes_by_who_came_first() {
    let mut all = vec![begun(7), begun(3), begun(5), begun(9)];
    let list = |all: &mut Vec<Record>| {
        let view = View(all, None);
        let mut last = None;
        core::iter::from_fn(|| {
            let its = listed(&view, last)?;
            last = Some(view.born(its));
            Some(its)
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(list(&mut all), [1, 2, 0, 3]);
    all[2].count = Count::default();
    assert_eq!(list(&mut all), [1, 2, 0, 3], "one that goes is still there");
    all[0].stage = Stage::Left;
    assert_eq!(list(&mut all), [1, 2, 3], "a thread has left that one")
}
/// One library that has begun, and nobody else is there.
struct Alone(Count);
impl Table for Alone {
    type Its = ();
    fn all(&self) -> impl Iterator<Item = ()> {
        core::iter::once(())
    }
    fn born(&self, (): ()) -> Born {
        Born(0)
    }
    fn stage(&self, (): ()) -> Stage {
        Stage::Begun
    }
    fn moves(&mut self, (): (), _: Stage) {}
    fn needs(&self, (): (), (): ()) -> bool {
        false
    }
    fn end(&self) -> Option<Born> {
        None
    }
    fn count(&self, (): ()) -> Count {
        self.0
    }
    fn swaps(&mut self, (): (), from: Count, to: Count) -> bool {
        // As the machine has it: one word.
        let is_it = self.0 == from;
        if is_it {
            self.0 = Count::of(to.word())
        }
        is_it
    }
}
/// A program can load one library as often as it likes. A count that is full stays there or refuses, and the other one doesn't change.
#[test]
fn each_count_has_an_end() {
    let but_one = Count {
        loads: u32::MAX - 1,
        needed: u16::MAX - 1,
    };
    assert_eq!(Count::of(but_one.word()), but_one);
    let ends = [
        (For::TheProgram, Counted::Yes),
        (For::Another, Counted::Full),
    ];
    for (what, at_the_end) in ends {
        let mut table = Alone(but_one);
        let table = &mut table;
        assert_eq!(up(table, (), what, Who::Anybody), Counted::Yes);
        let full = table.0;
        for _ in 0..3 {
            let said = up(table, (), what, Who::Anybody);
            assert_eq!(table.0, full, "the others stay as they are");
            assert_eq!(said, at_the_end)
        }
        assert_eq!(down(table, (), what, Who::Anybody), Counted::Yes);
        // Nobody knows any more how often it was loaded, so it stays.
        let stays = Count {
            loads: if what == For::TheProgram {
                u32::MAX
            } else {
                but_one.loads
            },
            ..but_one
        };
        assert_eq!(table.0, stays)
    }
    // Nothing goes below 0 either, and takes nothing from the others.
    for what in [For::TheProgram, For::Another] {
        let mut its = Count {
            loads: 1,
            needed: 1,
        };
        match what {
            For::TheProgram => its.loads = 0,
            For::Another => its.needed = 0,
        }
        let mut table = Alone(its);
        assert_eq!(down(&mut table, (), what, Who::Anybody), Counted::Yes);
        assert_eq!(table.0, its, "the others stay as they are")
    }
}

/// One library, with loom's own words, and loom's mutex as the lock. Here a look and a change are two steps.
mod one {
    use super::*;
    use loom::{
        model::Builder,
        sync::Mutex,
        sync::atomic::{AtomicU32, AtomicU64, Ordering::*},
        thread,
    };
    use std::sync::Arc;

    struct One {
        lock: Mutex<()>,
        stage: AtomicU32,
        count: AtomicU64,
        in_memory: AtomicU32,
    }
    const STAGES: [Stage; 2] = [Stage::Begun, Stage::Ending];
    struct Its<'a>(&'a One);
    impl Table for Its<'_> {
        type Its = ();
        fn all(&self) -> impl Iterator<Item = ()> {
            core::iter::once(())
        }
        fn born(&self, (): ()) -> Born {
            Born(0)
        }
        fn stage(&self, (): ()) -> Stage {
            STAGES[self.0.stage.load(Acquire) as usize]
        }
        fn moves(&mut self, (): (), to: Stage) {
            let to = STAGES.iter().position(|its| *its == to);
            self.0
                .stage
                .store(to.expect("one of the two") as u32, Release)
        }
        fn needs(&self, (): (), (): ()) -> bool {
            false
        }
        fn end(&self) -> Option<Born> {
            None
        }
        fn count(&self, (): ()) -> Count {
            Count::of(self.0.count.load(Acquire))
        }
        fn swaps(&mut self, (): (), from: Count, to: Count) -> bool {
            let count = &self.0.count;
            count
                .compare_exchange(from.word(), to.word(), AcqRel, Acquire)
                .is_ok()
        }
    }
    impl One {
        fn frees(&self, what: For) {
            let its = &mut Its(self);
            if down(its, (), what, Who::Anybody) == Counted::TakeTheLock {
                let _lock = self.lock.lock().expect("nobody fails");
                assert_eq!(down(its, (), what, Who::Owner), Counted::Yes);
                if let Some(Next::Ends(()) | Next::Goes(())) = next(its) {
                    self.in_memory.store(0, Release)
                }
            }
        }
        /// Another load, and its free.
        fn loads(&self) {
            if up(&mut Its(self), (), For::TheProgram, Who::Anybody) == Counted::Yes {
                let is_there = self.in_memory.load(Acquire) == 1;
                assert!(is_there, "it was given one that has gone");
                self.frees(For::TheProgram)
            }
        }
    }
    /// The last free, while others count up, and down again.
    #[test]
    fn whoever_has_counted_has_one_that_is_there() {
        let mut builder = Builder::new();
        builder.preemption_bound = Some(3);
        builder.check(|| {
            let one = Arc::new(One {
                lock: Mutex::new(()),
                stage: AtomicU32::new(0),
                count: AtomicU64::new(1),
                in_memory: AtomicU32::new(1),
            });
            let others = [0, 1].map(|_| {
                let one = one.clone();
                thread::spawn(move || one.loads())
            });
            one.frees(For::TheProgram);
            for other in others {
                other.join().expect("it ends")
            }
            assert_eq!(one.count.load(Relaxed), 0, "nobody wants it");
            assert_eq!(one.in_memory.load(Relaxed), 0, "its memory is still there");
        })
    }
}

//! [`Calls`] and [`Writes`] themselves, taken through every order in which a few threads can use them.
//!
//! A step is what one thread does in one hold of a lock, or one page's move in the core's pipe. A thread sees a kill, or an alert, only where
//! it sleeps. The search has seen every state that can come of that, so it's complete for these few calls.
//!
//! **What is one hold there is one step here:** `begins`, `goes_on`, `is_cancelled`, `are_read`, `ends`, `cancels` and `closes` in the state of
//! an end; the word about how a call has ended, at its place; and the turn that is given on. Between any two of them everybody else may run. A kill
//! or a suspension may come before each step, and the thread learns of it only in one that waits.
//!
//! The core's gate and pipe are here as a few lines each: a queue in which the first one gets what is given on, and pages of one byte. In a
//! gate, a thread that leaves has either what it wanted or the reason why not, and never both.
extern crate std;
use super::call::*;
use crate::threads::ThreadNr;
use carrick_nt_abi::NtHandle;
use std::{collections::BTreeMap, panic, thread, vec, vec::Vec};

/// All of them are threads of one program. `carrick-nt`'s `a_pipes_call_is_its_programs` has two.
const PROGRAM: ThreadNr = ThreadNr::FIRST;
/// Bare: a handle's number.
fn by(handle: u64) -> By {
    By {
        program: PROGRAM,
        handle: NtHandle(handle),
    }
}
type Who = usize;
type Heard = usize;

/// What a thread does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Does {
    /// So many bytes, by this handle.
    Writes(u64, u64),
    /// So many at most, by this handle.
    Reads(u64, u64),
    CancelsWrite,
    CancelsRead,
    /// By this handle: until all is read.
    Flushes(u64),
    /// What this thread does, wherever that is.
    CancelsThread(Who),
    /// An operation without a turn puts so many bytes there, and nobody ever hears of them.
    Loses(u64),
    /// This handle of the writing end.
    Closes(u64),
    /// The last reader goes, or the last writer.
    ReadersGo,
    WritersGo,
}
impl Does {
    /// Whether it has the writing end's turn.
    fn is_write(self) -> bool {
        matches!(self, Does::Writes(..) | Does::Flushes(_))
    }
}
const ANOTHER: &str = "a cancel by thread meets another thread's call";
const SLEEPS_ON: &str = "a call sleeps on, and it's cancelled";
/// Where a thread is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    /// Before its next call, or after the last.
    Outside,
    InLine,
    /// It has the turn.
    Begins,
    TakesAlert,
    /// It's suspended, and looks at that when it goes on.
    Stands,
    Asks(In),
    Puts,
    PutsAtOnce,
    Waits,
    /// It has asked, and may take bytes.
    Takes,
    /// So many bytes are out of the pipe.
    HasRead(u64),
    /// The writer's side knows of them.
    HasCounted,
    /// The call has ended, and it says that there.
    Tells(Option<Heard>, How),
    GivesOn(How),
    /// It has seen that there is nothing to read for this call.
    Cancels(Number),
    Posts(Who, Heard),
    /// A flush counts, and goes on with what it has counted.
    Counts,
    Flushes(Option<u64>),
    /// It has seen that there is nothing to read for this thread's call.
    Marks(Number, Who),
    Alerts(Who),
    Hears(Heard),
    /// The reader's mark is set, and now the core's.
    Goes,
    Gone,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Thread {
    at: At,
    /// How many of its calls are over, and what they said.
    said: Vec<Said>,
    /// Bytes of this write that are in the pipe.
    put: u64,
    alert: bool,
    killed: bool,
    suspended: bool,
    /// Where it goes on after it was suspended.
    back: Option<Back>,
    /// Its signpost: the writing end or the reading one. Only the thread itself changes that.
    is_at: Option<End>,
    /// Whose call it has asked to end, and which of that thread's.
    meant: Option<(Who, usize)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    Writing,
    Reading,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Back {
    Line,
    Call,
    Hearing(Heard),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Said {
    Ended(How, u64),
    /// Nobody read any more as it began.
    TooLate,
    /// Error 1168.
    Nothing,
    /// The cancel has come true.
    Yes,
    Closed,
}
/// The gate of one end's turn.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Turn {
    taken: bool,
    line: Vec<Who>,
}
/// Whose byte it is, and which of its calls'.
type Byte = (Who, usize);
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    size: u64,
    threads: Vec<Thread>,
    writing: Turn,
    reading: Turn,
    writes: Writes<Who, Heard>,
    reads: Calls<Who, Heard>,
    heard: Vec<Option<How>>,
    pipe: Vec<Byte>,
    /// Calls whose bytes count for nobody.
    failed: Vec<Byte>,
    /// Every write that has begun, and every read.
    written: Vec<Byte>,
    reading_now: Vec<Byte>,
    /// How many bytes have ever been read, and how many have to be before the flush may be over.
    taken: usize,
    flushed_at: usize,
    readers_gone: bool,
    writers_gone: bool,
    kills: usize,
    suspends: usize,
}
/// One case: a pipe's size, what each thread does, and which ones may be killed or suspended once.
struct Case {
    size: u64,
    scripts: &'static [&'static [Does]],
    kills: &'static [Who],
    suspends: &'static [Who],
}
impl Case {
    /// With pages of one byte, a full pipe has just more than its size.
    fn room(&self) -> usize {
        usize::try_from(self.size + 1).unwrap()
    }
    fn begin(&self) -> State {
        let thread = Thread {
            at: At::Outside,
            said: vec![],
            put: 0,
            alert: false,
            killed: false,
            suspended: false,
            back: None,
            is_at: None,
            meant: None,
        };
        State {
            size: self.size,
            threads: vec![thread; self.scripts.len()],
            writing: Turn::default(),
            reading: Turn::default(),
            writes: Writes::new(self.size),
            reads: Calls::new(),
            heard: vec![],
            pipe: vec![],
            failed: vec![],
            written: vec![],
            reading_now: vec![],
            taken: 0,
            flushed_at: 0,
            readers_gone: false,
            writers_gone: false,
            kills: 0,
            suspends: 0,
        }
    }
    fn does(&self, state: &State, who: Who) -> Option<Does> {
        self.scripts[who]
            .get(state.threads[who].said.len())
            .copied()
    }

    /// All that can happen next.
    fn next(&self, state: &State) -> Vec<State> {
        let mut all = vec![];
        for who in 0..self.scripts.len() {
            all.extend(self.steps(state, who));
            let thread = &state.threads[who];
            let is_there = self.does(state, who).is_some() && thread.at != At::Gone;
            if is_there && !thread.killed && self.kills.contains(&who) && state.kills == 0 {
                let mut then = state.clone();
                then.kills += 1;
                then.threads[who].killed = true;
                all.push(then)
            }
            if is_there && self.suspends.contains(&who) && state.suspends == 0 {
                let mut then = state.clone();
                then.suspends += 1;
                then.threads[who].suspended = true;
                then.threads[who].alert = true;
                all.push(then)
            }
            if thread.suspended {
                let mut then = state.clone();
                then.threads[who].suspended = false;
                all.push(then)
            }
        }
        all
    }
    /// What this thread can do. Nothing, if it sleeps.
    fn steps(&self, state: &State, who: Who) -> Vec<State> {
        let mut then = state.clone();
        let Some(does) = self.does(state, who) else {
            return vec![];
        };
        let thread = &state.threads[who];
        let is_write = does.is_write();
        match thread.at {
            At::Outside if thread.killed => then.threads[who].at = At::Gone,
            At::Outside => match does {
                Does::Writes(..) | Does::Flushes(_) => {
                    then.threads[who].is_at = Some(End::Writing);
                    then.lines_up(who, true)
                }
                Does::Reads(..) => {
                    then.threads[who].is_at = Some(End::Reading);
                    then.lines_up(who, false)
                }
                Does::Loses(bytes) => {
                    assert!(state.pipe.len() < self.room(), "this case has room for it");
                    then.pipe.push((who, thread.said.len()));
                    then.threads[who].put += 1;
                    if then.threads[who].put == bytes {
                        then.says(who, Said::Closed)
                    }
                }
                Does::CancelsThread(whom) => self.looks_for(&mut then, who, whom),
                Does::CancelsWrite => {
                    then.heard.push(None);
                    let now = state.writes.calls.number(PROGRAM).and(state.written.last());
                    then.threads[who].meant = now.copied();
                    match then.writes.cancels(PROGRAM, state.heard.len()) {
                        Cancels::Nothing => then.says(who, Said::Nothing),
                        Cancels::Asked(whom, place) => {
                            then.threads[who].at = At::Posts(whom, place)
                        }
                    }
                }
                // The core's pipe says whether there is something. The next hold is for this very call only.
                Does::CancelsRead => {
                    let ends_anyway = !state.pipe.is_empty() || state.writers_gone;
                    match state.reads.number(PROGRAM) {
                        Some(number) if !ends_anyway || state.reads.is_cancelled() => {
                            then.threads[who].meant = state.reading_now.last().copied();
                            then.threads[who].at = At::Cancels(number)
                        }
                        now => {
                            then.threads[who].meant = now.and(state.reading_now.last()).copied();
                            then.says(who, Said::Nothing)
                        }
                    }
                }
                Does::Closes(handle) => {
                    then.heard.push(None);
                    match then.writes.calls.closes(by(handle), state.heard.len()) {
                        None => then.says(who, Said::Closed),
                        Some(place) => then.threads[who].at = At::Hears(place),
                    }
                }
                Does::ReadersGo => {
                    then.writes.nobody_reads();
                    then.threads[who].at = At::Goes
                }
                Does::WritersGo => {
                    then.writers_gone = true;
                    then.says(who, Said::Closed)
                }
            },
            At::Goes => {
                then.readers_gone = true;
                then.says(who, Said::Closed)
            }
            At::Gone => return vec![],
            // The three sleeps in which a thread is told by an alert or a kill, and the one in which it stands still.
            At::InLine | At::Waits | At::Hears(_) if thread.killed || thread.alert => {
                let has_it = if let At::Hears(place) = thread.at {
                    state.heard[place].is_some()
                } else {
                    thread.at == At::Waits && state.writes.is_over()
                };
                // Somebody may have been faster than the alert. Then the gate says so, and the thread hears of the alert later.
                let mut all = vec![];
                if has_it {
                    all.extend(self.wakes(state, who))
                }
                then.leaves(who, is_write);
                all.push(then);
                return all;
            }
            At::InLine => return vec![],
            At::Waits | At::Hears(_) => return self.wakes(state, who).into_iter().collect(),
            At::Stands if thread.killed => then.ends_killed(who, does),
            At::Stands if thread.suspended => return vec![],
            At::Stands => match thread.back.expect("it was somewhere") {
                Back::Line => then.lines_up(who, is_write),
                Back::Call => then.threads[who].at = At::TakesAlert,
                Back::Hearing(place) => then.threads[who].at = At::Hears(place),
            },
            At::Begins => match does {
                Does::Writes(len, handle) => {
                    if then.writes.begins(who, by(handle), len) {
                        then.written.push((who, thread.said.len()));
                        then.threads[who].at = At::TakesAlert
                    } else {
                        then.gives_on(true);
                        then.says(who, Said::TooLate)
                    }
                }
                Does::Reads(_, handle) => {
                    then.reads.begins(who, by(handle));
                    then.reading_now.push((who, thread.said.len()));
                    then.threads[who].at = At::TakesAlert
                }
                Does::Flushes(handle) => {
                    then.writes.begins_to_flush(who, by(handle));
                    then.written.push((who, thread.said.len()));
                    then.flushed_at = state.taken + state.pipe.len();
                    then.threads[who].at = At::TakesAlert
                }
                Does::CancelsWrite
                | Does::CancelsRead
                | Does::CancelsThread(_)
                | Does::Loses(_)
                | Does::Closes(_)
                | Does::ReadersGo
                | Does::WritersGo => unreachable!("it has no turn"),
            },
            At::TakesAlert => {
                then.threads[who].alert = false;
                if thread.killed || thread.suspended {
                    then.threads[who].back = Some(Back::Call);
                    then.threads[who].at = At::Stands
                } else if matches!(does, Does::Flushes(_)) {
                    then.threads[who].at = At::Flushes(None)
                } else {
                    then.threads[who].at = At::Asks(then.how_far(who, does))
                }
            }
            At::Flushes(left) => {
                then.threads[who].at = match then.writes.flushes_on(left) {
                    NextOfAFlush::Counts => At::Counts,
                    NextOfAFlush::Waits => At::Waits,
                    NextOfAFlush::Over(how, heard) => {
                        assert!(
                            how != How::Done || state.taken >= state.flushed_at,
                            "a flush is over too early"
                        );
                        assert!(
                            how != How::OthersGone || !state.pipe.is_empty(),
                            "a flush says that bytes are lost, and all are read"
                        );
                        At::Tells(heard, how)
                    }
                }
            }
            At::Counts => {
                let left = u64::try_from(state.pipe.len()).unwrap();
                then.threads[who].at = At::Flushes(Some(left))
            }
            At::Asks(_) if !is_write => {
                if then.reads.is_cancelled() {
                    let heard = then.reads.ends();
                    then.threads[who].at = At::Tells(heard, How::Cancelled)
                } else {
                    then.threads[who].at = At::Takes
                }
            }
            At::Asks(how_far) => {
                let put = thread.put;
                then.threads[who].at = match then.writes.goes_on(how_far, put) {
                    Next::Puts => At::Puts,
                    Next::PutsAtOnce => At::PutsAtOnce,
                    Next::Waits => At::Waits,
                    Next::Counts => panic!("every read here says how much it has"),
                    Next::Over(how, heard) => {
                        then.has_ended(who, does, how);
                        At::Tells(heard, how)
                    }
                }
            }
            At::Puts | At::PutsAtOnce => {
                let is_full = state.pipe.len() >= self.room();
                if state.readers_gone {
                    then.threads[who].at = At::Asks(In::Some)
                } else if !is_full {
                    then.pipe.push((who, thread.said.len()));
                    then.threads[who].put += 1;
                    if then.how_far(who, does) == In::All {
                        then.threads[who].at = At::Asks(In::All)
                    }
                } else if thread.at == At::PutsAtOnce {
                    then.threads[who].at = At::Asks(In::NoRoom)
                } else if thread.killed || thread.alert {
                    then.leaves(who, true)
                } else {
                    return vec![];
                }
            }
            At::Takes => {
                let Does::Reads(most, _) = does else {
                    unreachable!("it reads")
                };
                let n = state.pipe.len().min(usize::try_from(most).unwrap());
                if n > 0 {
                    then.pipe.drain(..n);
                    then.taken += n;
                    then.threads[who].at = At::HasRead(u64::try_from(n).unwrap())
                } else if state.writers_gone {
                    let heard = then.reads.ends();
                    then.threads[who].at = At::Tells(heard, How::OthersGone)
                } else if thread.killed || thread.alert {
                    then.leaves(who, false)
                } else {
                    return vec![];
                }
            }
            At::HasRead(n) => {
                then.threads[who].put = n;
                then.writes.are_read(n);
                then.threads[who].at = At::HasCounted
            }
            At::HasCounted => {
                let heard = then.reads.ends();
                then.threads[who].at = At::Tells(heard, How::Done)
            }
            At::Tells(heard, how) => {
                if let Some(heard) = heard {
                    assert_eq!(then.heard[heard], None, "it's told twice");
                    then.heard[heard] = Some(how)
                }
                then.threads[who].at = At::GivesOn(how)
            }
            At::GivesOn(how) => {
                then.gives_on(is_write);
                if thread.killed && how == How::CutOff {
                    then.threads[who].at = At::Gone
                } else {
                    then.says(who, Said::Ended(how, thread.put))
                }
            }
            At::Cancels(number) => {
                then.heard.push(None);
                match then.reads.cancels(number, state.heard.len()) {
                    Cancels::Nothing => {
                        then.threads[who].meant = None;
                        then.says(who, Said::Nothing)
                    }
                    Cancels::Asked(whom, place) => {
                        let its = state.reading_now.last().copied();
                        assert_eq!(its, thread.meant, "a cancel meets another call");
                        then.threads[who].at = At::Posts(whom, place)
                    }
                }
            }
            At::Marks(number, whom) => {
                if then.reads.is_marked(number) {
                    let its = (whom, state.threads[whom].said.len());
                    assert_eq!(state.reading_now.last(), Some(&its), "{ANOTHER}");
                    then.threads[who].at = At::Alerts(whom)
                } else {
                    then.says(who, Said::Nothing)
                }
            }
            At::Alerts(whom) => {
                then.threads[whom].alert = true;
                then.says(who, Said::Yes)
            }
            At::Posts(whom, place) => {
                then.threads[whom].alert = true;
                then.threads[who].at = At::Hears(place)
            }
        }
        vec![then]
    }
    /// A cancel by thread. It goes where the signpost says, and asks there.
    fn looks_for(&self, then: &mut State, who: Who, whom: Who) {
        let its = &then.threads[whom];
        let call = (whom, its.said.len());
        let sleeps = matches!(its.at, At::Waits | At::Takes);
        match its.is_at {
            Some(End::Writing) => {
                let is_over = then.writes.is_over();
                if then.writes.is_cancelled_for(|its| *its == whom) {
                    assert_eq!(then.written.last(), Some(&call), "{ANOTHER}");
                    then.threads[who].at = At::Alerts(whom)
                } else {
                    assert!(!sleeps || is_over, "a cancel misses a call that waits");
                    then.says(who, Said::Nothing)
                }
            }
            Some(End::Reading) => {
                let ends_anyway = !then.pipe.is_empty() || then.writers_gone;
                match then.reads.number_of(|its| *its == whom) {
                    Some(number) if !ends_anyway => then.threads[who].at = At::Marks(number, whom),
                    number => {
                        assert!(
                            !sleeps || number.is_some(),
                            "a cancel misses a call that waits"
                        );
                        then.says(who, Said::Nothing)
                    }
                }
            }
            None => {
                assert!(!sleeps, "a thread that waits has no signpost");
                then.says(who, Said::Nothing)
            }
        }
    }
    /// It gets what it has slept for, if that is there.
    fn wakes(&self, state: &State, who: Who) -> Option<State> {
        let mut then = state.clone();
        if let At::Hears(place) = state.threads[who].at {
            match (state.heard[place]?, self.does(state, who)) {
                (_, Some(Does::Closes(_))) => then.says(who, Said::Closed),
                (How::Cancelled, _) => then.says(who, Said::Yes),
                (How::Done | How::OthersGone | How::CutOff, _) => then.says(who, Said::Nothing),
            }
        } else if state.threads[who].at == At::Waits && state.writes.is_over() {
            then.threads[who].at = At::TakesAlert
        } else {
            return None;
        }
        Some(then)
    }

    /// Nothing can happen any more.
    fn ends(&self, state: &State) {
        let has = |who: Who, call: usize| state.threads[who].said.get(call).copied();
        for (who, thread) in state.threads.iter().enumerate() {
            let Some(does) = self.does(state, who) else {
                continue;
            };
            let call = thread.said.len();
            if matches!(thread.at, At::Waits | At::Puts) {
                assert!(!state.writes.calls.is_cancelled(), "{SLEEPS_ON}")
            }
            if thread.at == At::Takes {
                assert!(!state.reads.is_cancelled(), "{SLEEPS_ON}")
            }
            match thread.at {
                At::Gone => {}
                At::InLine => {
                    let turn = if does.is_write() {
                        &state.writing
                    } else {
                        &state.reading
                    };
                    assert!(turn.taken, "the turn is free, and somebody waits for it")
                }
                At::Waits if matches!(does, Does::Flushes(_)) => {
                    let is_over = state.pipe.is_empty() || state.readers_gone;
                    assert!(!is_over, "a flush waits for nothing")
                }
                At::Waits => {
                    let unread = state.unread();
                    assert!(unread > self.size, "a write waits that is over on Windows")
                }
                At::Puts => assert!(
                    state.unread() + self.left(state, who, call) > self.size
                        || !state.failed.is_empty(),
                    "a write waits for a page, and it's over on Windows"
                ),
                At::Takes => assert!(state.pipe.is_empty(), "a read waits beside bytes"),
                At::Hears(place) => {
                    assert!(
                        state.heard[place].is_none(),
                        "it doesn't hear what is there"
                    );
                    let calls = [
                        state.writes.calls.number(PROGRAM),
                        state.reads.number(PROGRAM),
                    ];
                    assert!(
                        calls.iter().any(Option::is_some),
                        "nobody will ever tell it"
                    );
                    assert!(
                        matches!(does, Does::Closes(_)),
                        "a cancel waits for a call that sleeps"
                    )
                }
                At::Outside
                | At::Begins
                | At::TakesAlert
                | At::Stands
                | At::Asks(_)
                | At::PutsAtOnce
                | At::HasRead(_)
                | At::HasCounted
                | At::Tells(..)
                | At::GivesOn(_)
                | At::Cancels(_)
                | At::Posts(..)
                | At::Counts
                | At::Flushes(_)
                | At::Marks(..)
                | At::Alerts(_)
                | At::Goes => panic!("it stops at {:?}", thread.at),
            }
        }
        for thread in &state.threads {
            let Some((whom, call)) = thread.meant else {
                continue;
            };
            match (thread.said.last(), has(whom, call)) {
                (Some(Said::Yes), Some(its)) => {
                    assert!(
                        matches!(its, Said::Ended(How::Cancelled, _)),
                        "two answers: yes, {its:?}"
                    )
                }
                // A read may have been cancelled by somebody who had looked before its bytes came. That is as if they had come one after the other.
                (Some(Said::Nothing), Some(Said::Ended(How::Cancelled, _))) => {
                    let is_read = matches!(self.scripts[whom][call], Does::Reads(..));
                    let by_another = state.threads.iter().any(|its| {
                        let has_ended_it =
                            its.said.last() == Some(&Said::Yes) || its.at == At::Gone;
                        its.meant == thread.meant && has_ended_it
                    });
                    assert!(
                        is_read && by_another,
                        "two answers: 1168, and it's cancelled"
                    )
                }
                _ => {}
            }
        }
    }
    /// Bytes of this write that aren't in the pipe yet.
    fn left(&self, state: &State, who: Who, call: usize) -> u64 {
        if let Does::Writes(len, _) = self.scripts[who][call] {
            len - state.threads[who].put
        } else {
            0
        }
    }
}
impl State {
    /// What Windows would still have in the pipe.
    fn unread(&self) -> u64 {
        let good = self.pipe.iter().filter(|byte| !self.failed.contains(byte));
        u64::try_from(good.count()).unwrap()
    }
    fn how_far(&self, who: Who, does: Does) -> In {
        if matches!(does, Does::Writes(len, _) if self.threads[who].put == len) {
            In::All
        } else {
            In::Some
        }
    }
    fn turn(&mut self, is_write: bool) -> &mut Turn {
        if is_write {
            &mut self.writing
        } else {
            &mut self.reading
        }
    }
    fn lines_up(&mut self, who: Who, is_write: bool) {
        let turn = self.turn(is_write);
        if turn.taken {
            turn.line.push(who);
            self.threads[who].at = At::InLine
        } else {
            turn.taken = true;
            self.threads[who].at = At::Begins
        }
    }
    fn gives_on(&mut self, is_write: bool) {
        let turn = self.turn(is_write);
        assert!(turn.taken, "it gives on what it hasn't got");
        if turn.line.is_empty() {
            turn.taken = false
        } else {
            let next = turn.line.remove(0);
            self.threads[next].at = At::Begins
        }
    }
    fn says(&mut self, who: Who, said: Said) {
        let thread = &mut self.threads[who];
        thread.said.push(said);
        (thread.at, thread.put, thread.is_at) = (At::Outside, 0, None)
    }
    /// A sleep of a thread's ends without what it slept for.
    fn leaves(&mut self, who: Who, is_write: bool) {
        let back = if let At::Hears(place) = self.threads[who].at {
            Back::Hearing(place)
        } else if self.threads[who].at == At::InLine {
            self.turn(is_write).line.retain(|its| *its != who);
            Back::Line
        } else {
            Back::Call
        };
        let thread = &mut self.threads[who];
        (thread.alert, thread.back, thread.at) = (false, Some(back), At::Stands)
    }
    fn ends_killed(&mut self, who: Who, does: Does) {
        let is_write = does.is_write();
        self.threads[who].at = match self.threads[who].back {
            Some(Back::Call) => {
                let heard = if is_write {
                    let put = self.threads[who].put;
                    self.has_ended(who, does, How::CutOff);
                    self.writes.ends(How::CutOff, put)
                } else {
                    self.reads.ends()
                };
                At::Tells(heard, How::CutOff)
            }
            Some(Back::Line | Back::Hearing(_)) | None => At::Gone,
        }
    }
    /// The last reader is about to go.
    fn is_leaving(&self) -> bool {
        self.threads.iter().any(|its| its.at == At::Goes)
    }
    /// A write has just ended.
    fn has_ended(&mut self, who: Who, does: Does, how: How) {
        let its = (who, self.threads[who].said.len());
        if matches!(how, How::Cancelled | How::CutOff) {
            self.failed.push(its)
        }
        if how == How::Done && self.failed.is_empty() && matches!(does, Does::Writes(..)) {
            assert!(self.unread() <= self.size, "a write is over too early")
        }
        if how == How::Done && !self.readers_gone && !self.is_leaving() {
            let len = if let Does::Writes(len, _) = does {
                len
            } else {
                0
            };
            assert_eq!(self.threads[who].put, len, "it says that all are written")
        }
    }
}

/// If something is wrong, how it came to that is in the message.
fn every_order(case: &Case) -> BTreeMap<State, Option<State>> {
    let begin = case.begin();
    let (mut seen, mut left) = (BTreeMap::from([(begin.clone(), None)]), vec![begin]);
    while let Some(state) = left.pop() {
        let next = panic::catch_unwind(panic::AssertUnwindSafe(|| {
            let next = case.next(&state);
            if next.is_empty() {
                case.ends(&state)
            }
            next
        }));
        let next = next.unwrap_or_else(|why| {
            let mut way = vec![&state];
            while let Some(Some(before)) = seen.get(way[way.len() - 1]) {
                way.push(before)
            }
            for state in way.into_iter().rev() {
                let threads = state
                    .threads
                    .iter()
                    .map(|its| (its.at, its.alert, its.killed));
                std::println!("{:?} pipe {:?}", threads.collect::<Vec<_>>(), state.pipe)
            }
            std::println!("{state:#?}");
            panic::resume_unwind(why)
        });
        for then in next {
            if !seen.contains_key(&then) {
                seen.insert(then.clone(), Some(state.clone()));
                left.push(then)
            }
        }
    }
    seen
}

/// Every case, and how many of them have come to each end.
#[test]
fn every_order_of_a_few_calls() {
    use Does::*;
    let cases = [
        // The last reader's bytes against the cancel, and the call after it.
        Case {
            size: 1,
            scripts: &[
                &[Writes(3, 1), Writes(1, 1)],
                &[Reads(2, 9), Reads(2, 9)],
                &[CancelsWrite],
            ],
            kills: &[],
            suspends: &[0, 2],
        },
        // Two cancellers, and one of them is killed or suspended while it waits.
        Case {
            size: 1,
            scripts: &[
                &[Writes(3, 1)],
                &[Reads(2, 9)],
                &[CancelsWrite],
                &[CancelsWrite],
            ],
            kills: &[2],
            suspends: &[2],
        },
        // Two writers in line. Either is killed or suspended, also just as it's given the turn.
        Case {
            size: 1,
            scripts: &[
                &[Writes(2, 1)],
                &[Writes(1, 2)],
                &[Reads(1, 9), Reads(1, 9)],
                &[CancelsWrite],
            ],
            kills: &[0, 1],
            suspends: &[1],
        },
        // Nothing is written behind a write that waits.
        Case {
            size: 1,
            scripts: &[
                &[Writes(3, 1)],
                &[Writes(0, 2)],
                &[Reads(1, 9), Reads(1, 9)],
            ],
            kills: &[0],
            suspends: &[0, 1],
        },
        // The reader goes, and somebody cancels, or closes the handle.
        Case {
            size: 1,
            scripts: &[
                &[Writes(3, 1), Writes(1, 1)],
                &[Reads(2, 9), ReadersGo],
                &[CancelsWrite],
                &[Closes(1)],
            ],
            kills: &[0],
            suspends: &[0],
        },
        // The call ends, and the next one begins and ends too, before the canceller looks.
        Case {
            size: 2,
            scripts: &[
                &[Writes(3, 1)],
                &[Writes(1, 2), Writes(1, 2)],
                &[Reads(3, 9)],
                &[CancelsWrite],
            ],
            kills: &[],
            suspends: &[3],
        },
        // The same for reads.
        Case {
            size: 2,
            scripts: &[
                &[Reads(1, 9), Reads(1, 9)],
                &[Writes(1, 1), WritersGo],
                &[CancelsRead],
                &[CancelsRead],
            ],
            kills: &[0],
            suspends: &[0, 2],
        },
        Case {
            size: 2,
            scripts: &[
                &[Reads(1, 9)],
                &[Reads(1, 8)],
                &[Writes(1, 1)],
                &[CancelsRead],
            ],
            kills: &[0, 1],
            suspends: &[1],
        },
    ];
    let seen: Vec<_> = thread::scope(|s| {
        let searches = cases.map(|case| s.spawn(move || every_order(&case)));
        let seen = searches.into_iter().map(|search| search.join());
        seen.map(|its| its.expect("a search has failed")).collect()
    });
    for (nth, seen) in seen.iter().enumerate() {
        std::println!("case {nth}: {} states", seen.len())
    }
    let has_seen = |what: &dyn Fn(&Thread) -> bool| {
        (seen.iter().flat_map(|its| its.keys())).any(|state| state.threads.iter().any(what))
    };
    let says = |said: Said| has_seen(&|its| its.said.contains(&said));
    for said in [
        Said::TooLate,
        Said::Nothing,
        Said::Yes,
        Said::Closed,
        Said::Ended(How::Done, 3),
        Said::Ended(How::OthersGone, 2),
        // Some of it was in, and all of it.
        Said::Ended(How::Cancelled, 2),
        Said::Ended(How::Cancelled, 3),
        Said::Ended(How::Cancelled, 0),
    ] {
        assert!(says(said), "nobody ever says {said:?}")
    }
    assert!(
        has_seen(&|its| its.at == At::PutsAtOnce),
        "never does a cancelled write put the rest in"
    );
    assert!(
        has_seen(&|its| its.at == At::Asks(In::NoRoom)),
        "never is there no room for it"
    );
}
/// The same with a flush, and with somebody who cancels what a thread does.
#[test]
fn every_order_with_a_flush_or_a_signpost() {
    use Does::*;
    let cases = [
        // The last bytes against the cancel. Then the thread is in its next call, or in none.
        Case {
            size: 1,
            scripts: &[
                &[Writes(2, 1), Flushes(1)],
                &[Reads(1, 9), Reads(1, 9)],
                &[CancelsThread(0)],
            ],
            kills: &[0],
            suspends: &[0],
        },
        // Bytes of which nobody knows lie before those that count, or behind them.
        Case {
            size: 2,
            scripts: &[
                &[Writes(1, 1), Flushes(1)],
                &[Reads(1, 9), Reads(1, 9)],
                &[Loses(1)],
            ],
            kills: &[],
            suspends: &[0],
        },
        // The reader goes, with bytes left or without.
        Case {
            size: 2,
            scripts: &[
                &[Writes(2, 1), Flushes(1)],
                &[Reads(1, 9), Reads(1, 9), ReadersGo],
                &[CancelsWrite],
                &[Closes(1)],
            ],
            kills: &[0],
            suspends: &[0],
        },
        Case {
            size: 2,
            scripts: &[&[Writes(2, 1), Flushes(1)], &[Reads(1, 9), ReadersGo]],
            kills: &[],
            suspends: &[0],
        },
        // A flush waits behind a write, a write behind a flush, and whoever is in line isn't cancelled.
        Case {
            size: 1,
            scripts: &[
                &[Writes(2, 1)],
                &[Flushes(2), Writes(1, 2)],
                &[Reads(1, 9), Reads(1, 9), Reads(1, 9)],
                &[CancelsThread(1)],
            ],
            kills: &[1],
            suspends: &[1],
        },
        // Two readers, and either is cancelled.
        Case {
            size: 2,
            scripts: &[
                &[Reads(1, 9), Reads(1, 9)],
                &[Reads(1, 8)],
                &[Writes(1, 1)],
                &[CancelsThread(1)],
            ],
            kills: &[0],
            suspends: &[1],
        },
    ];
    let seen: Vec<_> = thread::scope(|s| {
        let searches = cases.map(|case| s.spawn(move || (every_order(&case), case)));
        let seen = searches.into_iter().map(|search| search.join());
        seen.map(|its| its.expect("a search has failed")).collect()
    });
    for (nth, (seen, _)) in seen.iter().enumerate() {
        std::println!("case {nth}: {} states", seen.len())
    }
    for how in [How::Done, How::Cancelled, How::OthersGone, How::CutOff] {
        let is_there = seen.iter().any(|(seen, case)| {
            seen.keys().any(|state| {
                let mut all = state.threads.iter().zip(case.scripts);
                all.any(|(its, script)| {
                    let does = script.get(its.said.len());
                    matches!(does, Some(Flushes(_))) && its.at == At::GivesOn(how)
                })
            })
        });
        assert!(is_there, "never does a flush end as {how:?}")
    }
}

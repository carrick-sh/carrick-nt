//! Waits that a program registers (`RegisterWaitForSingleObject`, `UnregisterWaitEx`; `child_ends.json`): a thread of ours waits, and calls the program's function.
//!
//! **One list, one lock, one thread.** The list owns each wait, and a copy of the handle of what it waits for. Only its thread waits, and only its thread calls. No function of the program's runs
//! with the lock held, so a function may register and take back what it likes.
//!
//! **Who wakes whom.** Whoever changes the list sets the thread's own event, which stays set until the thread has seen it. Whoever has to wait for the thread sleeps on the list's
//! condition, and the thread wakes it after each step.
//!
//! **A copy is closed only while the thread doesn't wait at it.** So whoever takes a wait back lets the thread come out first. If the object was there at that moment, the thread says so, and then the
//! function is called and the wait is taken back during that. So nobody loses a signal.
use crate::small::Patience;
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_wire::wrong;

/// How many waits one thread has. Our kernel waits for eight objects at once at most, and one of them is the thread's own event.
///
/// Bare: a count.
pub const WAITS_OF_A_THREAD: usize = 7;

/// A moment, in milliseconds since the machine's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(u64);
impl Moment {
    /// Bare: a count of milliseconds.
    pub const fn of(milliseconds: u64) -> Moment {
        Moment(milliseconds)
    }
    /// `None` if it never comes.
    fn after(self, patience: Patience) -> Option<Moment> {
        let time = u64::from(patience.as_u32());
        (patience != Patience::FOR_EVER).then(|| Moment(self.0.saturating_add(time)))
    }
    /// How long it is from `now` until then. No wait is longer than a program can say.
    fn from(self, now: Moment) -> Patience {
        let time = u32::try_from(self.0.saturating_sub(now.0));
        time.map_or(Patience::FOR_EVER, Patience::of)
    }
}
/// What a program registers.
#[derive(Clone, Copy, Debug)]
pub struct Wait<O> {
    /// The list's own copy.
    pub object: O,
    /// The program's function.
    pub function: GuestVa,
    /// Bare: only the function knows what it means.
    pub data: u64,
    /// After this time the function is called too, and hears that it's late.
    pub patience: Patience,
    /// The function is called once at most.
    pub once: bool,
}
/// What the program calls the wait by. **It's no address, and nobody gets the same one again.** So whoever takes a wait back twice hears that there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitId(u64);
impl WaitId {
    /// Bare: as a program has it, which can be anything.
    pub const fn of(number: u64) -> WaitId {
        WaitId(number)
    }
    /// Bare: the same.
    pub const fn as_u64(self) -> u64 {
        self.0
    }
    /// In which of so many lists it is.
    ///
    /// Bare: a place, and a count.
    pub fn list(self, lists: usize) -> Option<usize> {
        let lists = u64::try_from(lists).ok()?;
        usize::try_from(self.0.checked_rem(lists)?).ok()
    }
}
/// How a wait is taken back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back<E> {
    /// `UnregisterWait`, or `UnregisterWaitEx` with nothing.
    Alone,
    /// This event is set as soon as the wait is gone and its function over.
    Sets(E),
    /// Whoever takes it back waits for that.
    Waits,
}
/// Who takes it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// A function that the list's own thread has called.
    ItsThread,
    /// Anybody else.
    Another,
}
#[derive(Debug)]
enum State<E> {
    /// Whether the thread is waiting for it at this moment.
    Waits { in_round: bool },
    /// Its function runs. If it has been taken back meanwhile, this says how.
    IsCalled(Option<Back<E>>),
    /// Its function was called, and won't be again.
    IsOver,
}
#[derive(Debug)]
struct Entry<O, E> {
    id: WaitId,
    wait: Wait<O>,
    /// When it's late.
    until: Option<Moment>,
    state: State<E>,
    /// Somebody takes it back.
    goes: bool,
}
/// Whether the list has its thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Thread {
    Nobody,
    IsMade,
    IsThere,
}
/// The list. Whoever touches it has its lock.
#[derive(Debug)]
pub struct Waits<O, E, const N: usize = WAITS_OF_A_THREAD> {
    all: [Option<Entry<O, E>>; N],
    thread: Thread,
    /// How many there have been.
    count: u64,
    /// The thread looks first at the place behind the last one that it has called.
    begins: usize,
}
/// What the thread waits for this time, in this order.
#[derive(Debug)]
pub struct Round<O, const N: usize = WAITS_OF_A_THREAD> {
    these: [Option<(WaitId, O)>; N],
    /// For how long.
    pub patience: Patience,
    /// The time of the last one is over already.
    last_is_late: bool,
}
impl<O: Copy, const N: usize> Round<O, N> {
    /// The objects, one after the other.
    pub fn objects(&self) -> impl Iterator<Item = O> + '_ {
        self.these.iter().flatten().map(|&(_, object)| object)
    }
}
/// Why the thread has come out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameOut {
    /// Its own event was set.
    IsTold,
    /// This one of the round's objects was there.
    ///
    /// Bare: a place in the round.
    Object(usize),
    /// The time was over.
    IsLate,
}
/// A function that is to be called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Calls {
    id: WaitId,
    /// The function.
    pub function: GuestVa,
    /// Bare: what the program has given for it.
    pub data: u64,
    /// The object wasn't there in time.
    pub is_late: bool,
}
impl<O: Copy, E: Copy, const N: usize> Waits<O, E, N> {
    /// Nobody waits yet, and there is no thread.
    pub const fn new() -> Self {
        Waits {
            all: [const { None }; N],
            thread: Thread::Nobody,
            count: 0,
            begins: 0,
        }
    }
    fn entry(&mut self, id: WaitId) -> Option<&mut Entry<O, E>> {
        self.all.iter_mut().flatten().find(|its| its.id == id)
    }
    /// Whoever hears `true` makes the thread. `None` as long as somebody else does.
    fn wants_a_thread(&mut self) -> Option<bool> {
        let was = self.thread;
        if was == Thread::Nobody {
            self.thread = Thread::IsMade
        }
        match was {
            Thread::Nobody => Some(true),
            Thread::IsMade => wrong!(TwoMakeOneThread).then_some(true),
            Thread::IsThere => Some(false),
        }
    }
    /// `None` if the list is full.
    fn takes_in(&mut self, wait: Wait<O>, now: Moment, whose: OneOf) -> Option<WaitId> {
        let free = self.all.iter_mut().find(|its| its.is_none())?;
        self.count = self.count.checked_add(1)?;
        let id = WaitId(
            self.count
                .checked_mul(whose.lists)?
                .checked_add(whose.list)?,
        );
        *free = Some(Entry {
            id,
            wait,
            until: now.after(wait.patience),
            state: State::Waits { in_round: false },
            goes: false,
        });
        Some(id)
    }
    /// The thread is about to wait. **The list of a round ends with the first one whose time is over,** and the next round begins behind whoever was called. So everybody has a turn, also beside an
    /// object that is always there.
    fn begins_a_round(&mut self, now: Moment) -> Round<O, N> {
        let mut round = Round {
            these: [None; N],
            patience: Patience::FOR_EVER,
            last_is_late: false,
        };
        let (first, last) = self.all.split_at_mut(self.begins.min(N));
        let in_order = last.iter_mut().chain(first).flatten();
        let waiting = in_order.filter(|its| !its.goes && matches!(its.state, State::Waits { .. }));
        for (to, its) in round.these.iter_mut().zip(waiting) {
            *to = Some((its.id, its.wait.object));
            its.state = State::Waits { in_round: true };
            if wrong!(ATimeBeginsWithEachRound) {
                its.until = now.after(its.wait.patience)
            }
            let Some(until) = its.until else {
                continue;
            };
            let left = until.from(now);
            if left.as_u32() < round.patience.as_u32() {
                round.patience = left
            }
            if until <= now {
                round.last_is_late = true;
                if !wrong!(ALateOneWaitsForTheOthers) {
                    break;
                }
            }
        }
        round
    }
    /// The thread has come out. What was there is called, also if somebody takes it back at this moment: the object may have been used up.
    fn comes_out(&mut self, round: &Round<O, N>, how: CameOut) -> Option<Calls> {
        for its in self.all.iter_mut().flatten() {
            if let State::Waits { in_round } = &mut its.state {
                *in_round = false
            }
        }
        let (id, is_late) = match how {
            CameOut::IsTold => return None,
            CameOut::Object(which) => ((*round.these.get(which)?)?.0, false),
            CameOut::IsLate if round.last_is_late => (round.these.iter().flatten().last()?.0, true),
            CameOut::IsLate => return None,
        };
        let at = self
            .all
            .iter()
            .position(|its| its.as_ref().is_some_and(|its| its.id == id))?;
        let its = self.all.get_mut(at)?.as_mut()?;
        if its.goes && (is_late || wrong!(ASignalIsLost)) {
            return None;
        }
        its.state = State::IsCalled(None);
        let calls = Calls {
            id,
            function: its.wait.function,
            data: its.wait.data,
            is_late,
        };
        if !wrong!(TheFirstIsAlwaysFirst) {
            self.begins = at.saturating_add(1)
        }
        Some(calls)
    }
    /// The function has come back. If the wait was taken back meanwhile, it's gone now.
    fn has_come_back(&mut self, id: WaitId, now: Moment) -> Option<(O, Back<E>)> {
        let its = self.entry(id)?;
        let State::IsCalled(back) = its.state else {
            return None;
        };
        if let Some(back) = back {
            return Some((self.loses(id)?, back));
        }
        its.until = now.after(its.wait.patience);
        its.state = if its.wait.once {
            State::IsOver
        } else {
            State::Waits { in_round: false }
        };
        None
    }
    fn loses(&mut self, id: WaitId) -> Option<O> {
        let its = self
            .all
            .iter_mut()
            .find(|its| its.as_ref().is_some_and(|its| its.id == id))?;
        its.take().map(|its| its.wait.object)
    }
    /// Somebody takes it back, and nobody else can from now on. The answer is whether the thread waits for it at this moment. `None` if there is no such wait.
    fn is_to_go(&mut self, id: WaitId) -> Option<bool> {
        let its = self.entry(id).filter(|its| !its.goes)?;
        its.goes = true;
        Some(matches!(its.state, State::Waits { in_round: true }))
    }
    /// `None` as long as the thread waits for it.
    fn goes(&mut self, id: WaitId, how: Back<E>) -> Option<Goes<O>> {
        let its = self.entry(id)?;
        match &mut its.state {
            State::Waits { in_round: true } if !wrong!(ACopyIsClosedTooEarly) => None,
            State::IsCalled(back) => {
                *back = Some(how);
                Some(Goes::Later)
            }
            State::Waits { .. } | State::IsOver => self.loses(id).map(Goes::Now),
        }
    }
}
impl<O: Copy, E: Copy, const N: usize> Default for Waits<O, E, N> {
    fn default() -> Self {
        Self::new()
    }
}
enum Goes<O> {
    Now(O),
    /// Its function runs.
    Later,
}
/// Which list this is, and how many there are.
///
/// Bare: a place, and a count.
#[derive(Clone, Copy, Debug)]
pub struct OneOf {
    /// Its place.
    pub list: u64,
    /// How many there are.
    pub lists: u64,
}
/// What a list lives in: its lock, its condition, its thread's event, and the kernel.
pub trait Around<const N: usize> {
    /// A handle of what is waited for.
    type Object: Copy;
    /// A handle of the program's, for an event.
    type Event: Copy;
    /// With the lock held.
    fn with<R>(&self, does: impl FnOnce(&mut Waits<Self::Object, Self::Event, N>) -> R) -> R;
    /// The same, and it sleeps on the condition until there is an answer.
    fn until<R>(
        &self,
        does: impl FnMut(&mut Waits<Self::Object, Self::Event, N>) -> Option<R>,
    ) -> R;
    /// Wakes all that sleep there.
    fn has_changed(&self);
    /// Sets the thread's own event.
    fn tells_the_thread(&self);
    /// What time it is.
    fn now(&self) -> Moment;
    /// The thread waits for its own event first, and then for these.
    fn waits(&self, round: &Round<Self::Object, N>) -> CameOut;
    /// Closes the list's copy.
    fn closes(&self, object: Self::Object);
    /// Sets an event of the program's.
    fn sets(&self, event: Self::Event);
    /// Calls a function of the program's.
    fn calls(&self, what: &Calls);
}
/// `RegisterWaitForSingleObject`. The first one has the thread made, and whoever comes meanwhile waits for that. If it can't be made, nothing stays, and the next one tries again. `Ok(None)` if the
/// list is full. The copy stays the caller's unless there is an id.
pub fn registers<A: Around<N>, F, const N: usize>(
    around: &A,
    wait: Wait<A::Object>,
    whose: OneOf,
    makes: impl FnOnce() -> Result<(), F>,
) -> Result<Option<WaitId>, F> {
    let from = around.now();
    if around.until(Waits::wants_a_thread) {
        let made = makes();
        around.with(|all| {
            all.thread = if made.is_ok() {
                Thread::IsThere
            } else {
                Thread::Nobody
            }
        });
        around.has_changed();
        made?
    }
    let id = around.with(|all| all.takes_in(wait, from, whose));
    if id.is_some() && !wrong!(TheThreadHearsOfNoNewWait) {
        around.tells_the_thread()
    }
    Ok(id)
}
/// What the thread does, again and again.
pub fn goes_round<A: Around<N>, const N: usize>(around: &A) {
    let round = around.with(|all| all.begins_a_round(around.now()));
    let how = around.waits(&round);
    let calls = around.with(|all| all.comes_out(&round, how));
    around.has_changed();
    let Some(calls) = calls else {
        return;
    };
    around.calls(&calls);
    let back = around.with(|all| {
        let (object, back) = all.has_come_back(calls.id, around.now())?;
        around.closes(object);
        Some(back)
    });
    around.has_changed();
    if let Some(Back::Sets(event)) = back {
        around.sets(event)
    }
}
/// `UnregisterWait` and `UnregisterWaitEx`. If the function runs, the wait goes when that is over, and the error is 997, unless the caller waits for it.
///
/// **A function that takes its own wait back hears yes,** as on Windows. It can't wait for itself: if it wants that, or an event, it hears 997. Nobody has asked Windows about these two.
pub fn takes_back<A: Around<N>, const N: usize>(
    around: &A,
    id: WaitId,
    how: Back<A::Event>,
    by: By,
) -> Result<(), Win32Error> {
    let in_round = around.with(|all| all.is_to_go(id));
    if in_round.ok_or(Win32Error::INVALID_HANDLE)? {
        around.tells_the_thread()
    }
    let goes_now = around.until(|all| {
        Some(match all.goes(id, how)? {
            Goes::Now(object) => {
                around.closes(object);
                true
            }
            Goes::Later => false,
        })
    });
    match (how, by) {
        (Back::Sets(event), _) if goes_now => around.sets(event),
        _ if goes_now => (),
        (Back::Alone, By::ItsThread) => (),
        (Back::Waits, By::Another) if !wrong!(NobodyWaitsForTheFunction) => {
            around.until(|all| all.entry(id).is_none().then_some(()))
        }
        _ => return Err(Win32Error::IO_PENDING),
    }
    Ok(())
}

#[cfg(test)]
mod model;

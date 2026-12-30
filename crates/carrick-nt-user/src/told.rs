//! Slots whose values are told to a function of the program's (`FlsAlloc`; `runtime_calls.json`, `left_behind.json`).
//!
//! **Only one thread tells a value:** the one that has set it, as it ends, or whoever gives the slot back, whichever comes first. Whoever tells it takes it out of its place before, in one step. A
//! thread that ends is **in** the slot's function until that has come back, or until the thread is gone, and its row says so. Whoever gives that slot back waits for it. Nobody else ever waits here.
//! If the function ends its thread instead of coming back, it hears the value once more.
//!
//! **Each thread that has set a value has a row of its own,** and all rows of a program hang one behind the other. A row stays when its thread ends, and the next thread takes it.
//! A thread that is ended from outside never gives its row back. So its values are still there when a slot is given back, and they are told then, as on Windows.
use crate::{
    heap::Word,
    small::{Awake, Naps, Patience, Wakes, goes},
};
use carrick_nt_abi::GuestVa;
use carrick_wire::{low_half, wrong};

/// winnt.h names 4,080 (`FLS_MAXIMUM_AVAILABLE`). The first one, 0, is nobody's.
///
/// Bare: a count.
pub const FIBER_SLOTS: usize = 4_080;
/// One slot, as the whole program sees it.
#[repr(C)]
#[derive(Debug)]
pub struct FiberSlot<W> {
    /// Who is at it ([`State`]), [`SOMEBODY_WAITS`], and how often it has come back.
    state: W,
    /// Its function, or 0. It counts only while somebody has the slot.
    function: W,
}
impl<W> FiberSlot<W> {
    /// Both are 0: nobody has it.
    pub const fn new(state: W, function: W) -> Self {
        FiberSlot { state, function }
    }
}
/// What a slot's word says in its two lowest bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Free,
    /// Somebody takes it, and its function isn't there yet.
    Comes,
    Taken,
    GoesBack,
}
impl State {
    const MASK: u64 = 3;
    const fn bits(self) -> u64 {
        match self {
            State::Free => 0,
            State::Comes => 1,
            State::Taken => 2,
            State::GoesBack => 3,
        }
    }
    const fn of(word: u64) -> State {
        match word & Self::MASK {
            0 => State::Free,
            1 => State::Comes,
            2 => State::Taken,
            _ => State::GoesBack,
        }
    }
    /// The same slot in this state. Whoever sleeps for it goes on sleeping.
    const fn on(self, word: u64) -> u64 {
        word & !Self::MASK | self.bits()
    }
}
/// Somebody sleeps on a slot's word until the slot has come back, or on a row's word until its thread has left a function. The bit is in the lower half, on which threads sleep.
const SOMEBODY_WAITS: u64 = 1 << 2;
/// The slot has come back once more. **So each time that it goes back has a word of its own,** and whoever sleeps for one of them never waits for a later one. The lower half has it anew after 2^29 times.
const ONCE_MORE: u64 = 1 << 3;

/// All slots of a program.
#[derive(Debug)]
pub struct FiberSlots<W, const N: usize = FIBER_SLOTS>([FiberSlot<W>; N]);
impl<W, const N: usize> FiberSlots<W, N> {
    /// The first one that a program gets. There is no slot 0 (`left_behind.json`).
    ///
    /// Bare: a slot's number.
    pub const FIRST: usize = 1;
    /// The program has none yet.
    pub const fn new(all: [FiberSlot<W>; N]) -> Self {
        FiberSlots(all)
    }
}
impl<W: Word> FiberSlot<W> {
    fn state(&self) -> State {
        State::of(self.state.now())
    }
    /// From this state to that one, if it's in this one.
    fn turns(&self, from: State, to: State) -> bool {
        goes(&self.state, |was| {
            (State::of(was) == from).then_some(to.on(was))
        })
        .is_ok()
    }
    /// Whoever sees it as taken finds its function too.
    fn is_mine_now(&self, function: Option<GuestVa>) -> bool {
        let is_mine = self.turns(State::Free, State::Comes);
        if is_mine {
            self.function.is(function.map_or(0, GuestVa::as_u64));
            self.turns(State::Comes, State::Taken);
        }
        is_mine
    }
    /// It's free, and whoever has waited for that hears of it.
    fn has_come_back(&self, kernel: &impl Naps<W>) {
        let next = |was: u64| (was & !State::MASK & !SOMEBODY_WAITS).wrapping_add(ONCE_MORE);
        let (Ok((was, _)) | Err(was)) = goes(&self.state, |was| Some(next(was)));
        if was & SOMEBODY_WAITS != 0 && !wrong!(ASlotComesBackInSilence) {
            kernel.wakes(&self.state, Wakes::All)
        }
    }
    /// Somebody else gives it back at this moment. This waits until that is over, and not longer. `false` if nobody gives it back.
    fn waits_until_back(&self, kernel: &impl Naps<W>) -> bool {
        let this_time = self.state.now() & !SOMEBODY_WAITS;
        if State::of(this_time) != State::GoesBack {
            return false;
        }
        let is_the_same = |was: u64| was & !SOMEBODY_WAITS == this_time;
        let is_later =
            |was: u64| wrong!(ALaterReturnIsWaitedFor) && State::of(was) == State::GoesBack;
        waits_while(&self.state, |was| is_the_same(was) || is_later(was), kernel);
        true
    }
}
/// Sleeps on this word for as long as `is_so` says yes to it. The bit goes in only if the word is still the one that was seen.
fn waits_while<W: Word>(word: &W, is_so: impl Fn(u64) -> bool, kernel: &impl Naps<W>) {
    let mut was = word.now();
    while is_so(was) {
        let waits = was | SOMEBODY_WAITS;
        if wrong!(SomebodyWaitsWithoutALook) {
            word.is(waits)
        } else if let Err(now) = word.goes(was, waits) {
            was = now;
            continue;
        }
        // Its time is never over.
        let (Awake::LooksAgain | Awake::IsLate) =
            kernel.naps(word, low_half(waits), Patience::FOR_EVER);
        if wrong!(AnyWakeIsTheRightOne) {
            return;
        }
        was = word.now()
    }
}
impl<W: Word, const N: usize> FiberSlots<W, N> {
    /// Gives out the lowest one that is free. `None` if there is none.
    ///
    /// Bare: a slot's number, as here in all of them.
    pub fn takes(&self, function: Option<GuestVa>) -> Option<usize> {
        let from = self.0.get(Self::FIRST..)?;
        from.iter()
            .position(|its| its.is_mine_now(function))?
            .checked_add(Self::FIRST)
    }
    /// `None` if there is no slot with that number. One that nobody has is as good as any other here, as on Windows.
    ///
    /// Bare: as a program says it.
    pub fn number(&self, index: u32) -> Option<usize> {
        let index = usize::try_from(index).ok()?;
        self.0.get(index).filter(|_| index >= Self::FIRST)?;
        Some(index)
    }
    fn function(&self, index: usize) -> Option<GuestVa> {
        let slot = self.0.get(index)?;
        let has_one = match slot.state() {
            State::Free | State::Comes => false,
            State::Taken | State::GoesBack => true,
        };
        let function = GuestVa::new(slot.function.now());
        (has_one && !function.is_null()).then_some(function)
    }
    /// Whether nobody gives it back yet. **That is a step on the slot's word, and no mere look:** whoever begins to give it back after this step also sees all that this thread has said before.
    fn is_kept(&self, index: usize) -> bool {
        let slot = self.0.get(index);
        slot.is_some_and(|its| its.turns(State::Taken, State::Taken))
    }
    /// Gives one back: each value in it is told, in the rows' order, and then the slot is free. If a value is set anew while the function hears it, that one is told next. `false` if nobody has it.
    ///
    /// **It waits until no thread is in the slot's function any more** that hears the value of its own end, in any row, also this thread's own (`slot_frees.json`, `slot_leaves-itself.json`). It
    /// waits for no other slot's function (`slot_others.json`). If somebody gives the slot back already, it waits until that is done, and says yes too (`slot_leaves-twice.json`). So a function
    /// that gives back its own slot stands still for good, as on Windows.
    ///
    /// The rows and the slots stay for as long as the program, so nobody sleeps on memory that goes away.
    pub fn goes_back<'a>(
        &self,
        index: usize,
        rows: impl Iterator<Item = &'a FiberValues<W, N>>,
        kernel: &impl Naps<W>,
        mut tells: impl FnMut(GuestVa, u64),
    ) -> bool
    where
        W: 'a,
    {
        let Some(slot) = self.0.get(index) else {
            return false;
        };
        // From here on a thread that has left the function without coming back keeps what it has.
        while !slot.turns(State::Taken, State::GoesBack) {
            if slot.waits_until_back(kernel) {
                return true;
            }
            match slot.state() {
                State::Free | State::Comes => return false,
                State::Taken | State::GoesBack => (),
            }
        }
        let function = self.function(index);
        for row in rows {
            loop {
                row.waits_until_left(index, kernel);
                let value = row.loses(index);
                if let Some(function) = function
                    && value != 0
                {
                    tells(function, value);
                    // Somebody can have set another one meanwhile, and that is told too (`slot_sets.json`).
                    if !wrong!(WhatIsSetMeanwhileIsForgotten) {
                        continue;
                    }
                }
                // Its thread can have been faster, and tells the value itself.
                if !is_in(&row.shown_in, index) || wrong!(AValueThatIsGoneIsForgotten) {
                    break;
                }
            }
            if wrong!(OnlyOneThreadIsTold) {
                break;
            }
        }
        slot.has_come_back(kernel);
        true
    }
    /// Its thread ends: each of its values that has a function is told, in the order of the slots. Its slot says it until the function has come back (`slot_leaves-caught.json`). So if the function ends
    /// its thread, or is left with an exception, the value is still there, and it's told again when the thread's end begins anew (`slot_exits-five.json`). Afterwards nothing is left in the row, also not
    /// what a function has set meanwhile, in any slot.
    ///
    /// **For each value it takes three steps:** it says that it comes to this slot, takes the value, and calls the function. So whoever finds the value gone finds out where the thread is too.
    pub fn ends(
        &self,
        row: &FiberValues<W, N>,
        kernel: &impl Naps<W>,
        mut tells: impl FnMut(GuestVa, u64),
    ) {
        if let Some((index, value)) = row.unfinished() {
            match self.function(index) {
                // Somebody waits until it's out of that function. If it came out now and began anew, that one could miss it. So it tells the value right here.
                Some(function) if !self.is_kept(index) && !wrong!(AnEndBeginsAnewUnseen) => {
                    tells(function, value)
                }
                Some(_) | None => row.keeps(index, value),
            }
        }
        row.leaves(kernel);
        for index in row.used() {
            if let Some(function) = self.function(index) {
                if !wrong!(AFunctionBeginsInSecret) {
                    row.comes_to(index)
                }
                let value = row.loses(index);
                if value != 0 {
                    row.shows(value);
                    if wrong!(AFunctionBeginsInSecret) {
                        row.comes_to(index);
                        row.shows(value)
                    }
                    tells(function, value);
                    if wrong!(ARowKeepsWhatIsSetLate) {
                        row.keeps(index, row.shown.now())
                    }
                }
                row.leaves(kernel)
            } else {
                row.loses(index);
            }
        }
        if !wrong!(AnEarlierSlotKeepsWhatIsSet) {
            row.is_emptied()
        }
    }
    /// Whether anybody would be told anything of this row.
    pub fn has_somebody_for(&self, row: &FiberValues<W, N>) -> bool {
        let is_there = |index| row.value(index) != 0;
        row.used()
            .any(|index| is_there(index) && self.function(index).is_some())
    }
}

/// One thread's values.
#[repr(C)]
#[derive(Debug)]
pub struct FiberValues<W, const N: usize = FIBER_SLOTS> {
    /// Where the next row is, or 0.
    pub next: W,
    /// Whether a thread has this row.
    is_taken: W,
    /// The value that is being told, until the function has come back. Only the row's own thread touches it.
    shown: W,
    /// In which slot's function the thread is ([`is_in`]), or 0. Only the row's own thread changes that. Whoever waits for it adds [`SOMEBODY_WAITS`].
    shown_in: W,
    /// One more than the highest slot that has ever been set here. So nobody touches what lies behind that, and it needs no memory.
    reach: W,
    all: [W; N],
}
impl<W: Default, const N: usize> Default for FiberValues<W, N> {
    fn default() -> Self {
        FiberValues {
            next: W::default(),
            is_taken: W::default(),
            shown: W::default(),
            shown_in: W::default(),
            reach: W::default(),
            all: core::array::from_fn(|_| W::default()),
        }
    }
}
impl<W: Word, const N: usize> FiberValues<W, N> {
    /// A thread takes this row, if nobody has it.
    pub fn is_mine_now(&self) -> bool {
        self.is_taken.goes(0, 1).is_ok()
    }
    /// Its thread has ended, and has told what somebody hears of. It's in no function any more, also if one never came back. The next thread finds nothing of all this, however late it was set.
    pub fn is_free_again(&self, kernel: &impl Naps<W>) {
        self.is_emptied();
        if !wrong!(ADeadThreadIsInAFunction) {
            self.leaves(kernel)
        }
        self.is_taken.is(0)
    }
    /// Whoever gives a slot back can take a value out at the same time.
    fn is_emptied(&self) {
        // As far as it reaches by now: a function can have set a slot that this thread never had.
        for index in self.used() {
            self.loses(index);
        }
    }
    /// The slot of a function that never came back, and what the slot says. If that is 0, there is nothing more to tell (`slot_exits-zero.json`).
    fn unfinished(&self) -> Option<(usize, u64)> {
        let index = self.used().find(|&index| is_in(&self.shown_in, index))?;
        let value = self.shown.now();
        (value != 0 && !wrong!(AnUnfinishedValueIsLost)).then_some((index, value))
    }
    /// The value goes back to its place.
    fn keeps(&self, index: usize, value: u64) {
        if let Some(its) = self.place(index) {
            its.is(value)
        }
    }
    fn used(&self) -> core::ops::Range<usize> {
        0..usize::try_from(self.reach.now()).unwrap_or(N).min(N)
    }
    /// What the slot says to its thread.
    ///
    /// Bare: only the program knows what it means.
    pub fn value(&self, index: usize) -> u64 {
        if is_in(&self.shown_in, index) {
            return self.shown.now();
        }
        self.place(index).map_or(0, W::now)
    }
    /// `None` if nobody has ever set it in this row.
    fn place(&self, index: usize) -> Option<&W> {
        self.used().contains(&index).then(|| self.all.get(index))?
    }
    /// Bare: the same.
    pub fn is_set(&self, index: usize, value: u64) {
        if is_in(&self.shown_in, index) {
            // Nobody hears of it but the same function, if that never comes back.
            return self.shown.is(value);
        }
        if let Some(its) = self.all.get(index) {
            if nth(index) > self.reach.now() {
                self.reach.is(nth(index))
            }
            its.is(value)
        }
    }
    /// Takes the value out, in one step. Two that do this at once never both get it.
    fn loses(&self, index: usize) -> u64 {
        let Some(its) = self.place(index) else {
            return 0;
        };
        let mut was = its.now();
        while was != 0 && !wrong!(TwoAreToldOneValue) {
            match its.goes(was, 0) {
                Ok(()) => break,
                Err(now) => was = now,
            }
        }
        if wrong!(TwoAreToldOneValue) {
            its.is(0)
        }
        was
    }
    /// Its thread is in this slot's function from now on, or finds that there is nothing to tell.
    fn comes_to(&self, index: usize) {
        self.shown.is(0);
        // It was in none, so nobody waits.
        self.shown_in.is(in_slot(index))
    }
    fn shows(&self, value: u64) {
        if !wrong!(ASlotIsEmptyInItsFunction) {
            self.shown.is(value)
        }
    }
    /// Its thread isn't in any function any more. Whoever waits for that hears of it.
    fn leaves(&self, kernel: &impl Naps<W>) {
        let (Ok((was, _)) | Err(was)) = goes(&self.shown_in, |was| (was != 0).then_some(0));
        if was & SOMEBODY_WAITS != 0 && !wrong!(AFunctionIsLeftInSilence) {
            kernel.wakes(&self.shown_in, Wakes::All)
        }
    }
    /// Another thread waits until this row's thread is in this slot's function no more.
    fn waits_until_left(&self, index: usize, kernel: &impl Naps<W>) {
        waits_while(
            &self.shown_in,
            |was| was & !SOMEBODY_WAITS == in_slot(index),
            kernel,
        )
    }
}
fn nth(index: usize) -> u64 {
    u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1)
}
/// What a row's word says while its thread is in this slot's function. It leaves room for [`SOMEBODY_WAITS`].
fn in_slot(index: usize) -> u64 {
    nth(index).saturating_mul(ONCE_MORE)
}
fn is_in<W: Word>(shown_in: &W, index: usize) -> bool {
    shown_in.now() & !SOMEBODY_WAITS == in_slot(index)
}

#[cfg(test)]
mod model;

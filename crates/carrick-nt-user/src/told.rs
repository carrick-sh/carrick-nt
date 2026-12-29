//! Slots whose values are told to a function of the program's (`FlsAlloc`; `runtime_calls.json`, `left_behind.json`).
//!
//! **A value is told once,** as its thread ends or as its slot is given back, whichever comes first. Whoever tells it takes it out of its place before, in one step, and nobody holds a lock
//! while the program's function runs. So the function may do what it likes, and a thread that is ended in the middle keeps nobody out.
//!
//! **Each thread that has set a value has a row of its own,** and all rows of a program hang one behind the other. A row stays when its thread ends, and the next thread takes it.
//! A thread that is ended from outside never gives its row back. So its values are still there when a slot is given back, and they are told then, as on Windows.
use crate::heap::Word;
use carrick_nt_abi::GuestVa;
use carrick_wire::wrong;

/// winnt.h names 4,080 (`FLS_MAXIMUM_AVAILABLE`). The first one, 0, is nobody's.
///
/// Bare: a count.
pub const FIBER_SLOTS: usize = 4_080;
/// Nobody has the slot.
const FREE: u64 = 0;
/// Somebody has it, and it has no function. No function lies at this address.
const NO_FUNCTION: u64 = 1;
/// Somebody is giving it back. Its function stands beside this bit, and no address of a program's has it.
const GOES_BACK: u64 = 1 << 63;

/// All slots of a program: for each one its function.
#[derive(Debug)]
pub struct FiberSlots<W, const N: usize = FIBER_SLOTS>([W; N]);
impl<W, const N: usize> FiberSlots<W, N> {
    /// The first one that a program gets. There is no slot 0 (`left_behind.json`).
    ///
    /// Bare: a slot's number.
    pub const FIRST: usize = 1;
    /// The program has none yet.
    pub const fn new(all: [W; N]) -> Self {
        FiberSlots(all)
    }
}
impl<W: Word, const N: usize> FiberSlots<W, N> {
    fn slot(&self, index: usize) -> Option<&W> {
        self.0.get(index)
    }
    /// Gives out the lowest one that is free. `None` if there is none.
    ///
    /// Bare: a slot's number, as here in all of them.
    pub fn takes(&self, function: Option<GuestVa>) -> Option<usize> {
        let word = function.map_or(NO_FUNCTION, GuestVa::as_u64);
        let is_mine = |its: &W| its.goes(FREE, word).is_ok();
        let from = self.0.get(Self::FIRST..)?;
        from.iter().position(is_mine)?.checked_add(Self::FIRST)
    }
    /// `None` if there is no slot with that number. One that nobody has is as good as any other here, as on Windows.
    ///
    /// Bare: as a program says it.
    pub fn number(&self, index: u32) -> Option<usize> {
        let index = usize::try_from(index).ok()?;
        self.slot(index).filter(|_| index >= Self::FIRST)?;
        Some(index)
    }
    fn function(&self, index: usize) -> Option<GuestVa> {
        let word = self.slot(index)?.now() & !GOES_BACK;
        (word > NO_FUNCTION).then_some(GuestVa::new(word))
    }
    /// Gives one back: each value in it is told, in the rows' order, and then the slot is free. `false` if nobody has it, or if it's going back already.
    pub fn goes_back<'a>(
        &self,
        index: usize,
        rows: impl Iterator<Item = &'a FiberValues<W, N>>,
        mut tells: impl FnMut(GuestVa, u64),
    ) -> bool
    where
        W: 'a,
    {
        let Some(slot) = self.slot(index) else {
            return false;
        };
        let was = slot.now();
        if was == FREE || was & GOES_BACK != 0 || slot.goes(was, was | GOES_BACK).is_err() {
            return false;
        }
        let function = self.function(index);
        for row in rows {
            let value = row.loses(index);
            if let Some(function) = function
                && value != 0
            {
                tells(function, value)
            }
            if wrong!(OnlyOneThreadIsTold) {
                break;
            }
        }
        slot.is(FREE);
        true
    }
    /// Its thread ends: each of its values that has a function is told, in the order of the slots. While that happens its slot still says it. Afterwards nothing is left in the row, also
    /// not what a function has set meanwhile, in any slot.
    pub fn ends(&self, row: &FiberValues<W, N>, mut tells: impl FnMut(GuestVa, u64)) {
        // A function that never came back can have left something there.
        row.shows_nothing();
        for index in row.used() {
            if let Some(function) = self.function(index) {
                let value = row.loses(index);
                if value != 0 {
                    row.shows(index, value);
                    tells(function, value);
                    row.shows_nothing()
                }
            }
            if !wrong!(ARowKeepsWhatIsSetLate) {
                row.loses(index);
            }
        }
        if !wrong!(AnEarlierSlotKeepsWhatIsSet) {
            row.is_emptied()
        }
    }
    /// Whether anybody would be told anything of this row.
    pub fn has_somebody_for(&self, row: &FiberValues<W, N>) -> bool {
        let is_there = |index| row.place(index).is_some_and(|its| its.now() != 0);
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
    /// The value that is being told, and one more than its slot's number. Only the row's own thread touches these three.
    shown: W,
    shown_in: W,
    /// Where on the thread's stack the function was called.
    shown_from: W,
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
            shown_from: W::default(),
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
    /// Its thread has ended, and has told what somebody hears of. The next thread finds nothing of all this, however late it was set.
    pub fn is_free_again(&self) {
        self.is_emptied();
        self.is_taken.is(0)
    }
    /// Whoever gives a slot back can take a value out at the same time.
    fn is_emptied(&self) {
        self.shows_nothing();
        // As far as it reaches by now: a function can have set a slot that this thread never had.
        for index in self.used() {
            self.loses(index);
        }
    }
    /// The function that hears a value has been left, and never comes back to where it was called.
    pub fn is_left(&self) {
        self.shows_nothing()
    }
    /// Its thread is about to tell its values, and this lies in its stack above all that the functions use there.
    pub fn tells_from(&self, here: GuestVa) {
        self.shown_from.is(here.as_u64())
    }
    fn used(&self) -> core::ops::Range<usize> {
        0..usize::try_from(self.reach.now()).unwrap_or(N).min(N)
    }
    /// What the slot says to its thread, wherever that is on its stack.
    ///
    /// Bare: only the program knows what it means.
    pub fn value(&self, index: usize) -> u64 {
        self.value_from(index, GuestVa::NULL)
    }
    /// What the slot says to its thread when that asks from here on its stack. The value that is being told is there only below the place from where the function was called. If the thread asks
    /// from above, the function has been left with an exception or a jump, and the value is gone. For a thread that is on another stack, `here` is null.
    ///
    /// Bare: the same.
    pub fn value_from(&self, index: usize, here: GuestVa) -> u64 {
        let is_left = here.as_u64() > self.shown_from.now() && !wrong!(AValueStaysAfterAJump);
        if is_in(&self.shown_in, index) && !is_left {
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
            self.shows_nothing()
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
    fn shows(&self, index: usize, value: u64) {
        if wrong!(ASlotIsEmptyInItsFunction) {
            return;
        }
        self.shown.is(value);
        self.shown_in.is(nth(index))
    }
    fn shows_nothing(&self) {
        if !wrong!(ADeadThreadsValueIsShown) {
            self.shown_in.is(0)
        }
    }
}
fn nth(index: usize) -> u64 {
    u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1)
}
fn is_in<W: Word>(shown_in: &W, index: usize) -> bool {
    shown_in.now() == nth(index)
}

#[cfg(test)]
mod model;

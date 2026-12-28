//! Slots for thread-local data: which of them a program has, and whether a thread's value still counts.
//!
//! The same slot is given out again and again, and each time every thread has to find 0 in it. Nobody goes through all threads for that. Each
//! time that a slot is given out or taken back has a number, and a thread notes it beside its value ([`ThreadSlots`]).
use carrick_nt_abi::ThreadSlots;
use carrick_wire::wrong;
use core::sync::atomic::Ordering::{AcqRel, Acquire};

/// How often a slot was given out or taken back. A thread's value belongs to one of these times. An odd one is a slot that the program has.
///
/// After four thousand million times it begins again. A thread that has kept a value for all that time would find it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Change(u32);
impl Change {
    /// Bare: as a thread has noted it.
    pub const fn of(noted: u32) -> Change {
        Change(noted)
    }
    /// Bare: as a thread notes it.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
    const fn is_free(self) -> bool {
        self.0 & 1 == 0
    }
    const fn next(self) -> Change {
        Change(self.0.wrapping_add(1))
    }
    /// What a thread finds in a slot: its value, if the slot is still the same as when the value came there, and 0 otherwise.
    ///
    /// Bare: only the program knows what it means.
    pub fn value_of(self, noted: Change, value: u64) -> u64 {
        if noted == self || wrong!(AnOldValueCounts) {
            value
        } else {
            0
        }
    }
}

/// How often one slot has changed.
#[expect(
    clippy::disallowed_types,
    reason = "all threads of a program share it, and a lock would stay with a thread that is ended in the middle"
)]
type Changes = core::sync::atomic::AtomicU32;
/// All slots of one program.
pub struct Slots {
    changes: [Changes; ThreadSlots::ALL],
}
impl Slots {
    /// The program has none yet.
    #[expect(
        clippy::large_stack_frames,
        clippy::new_without_default,
        reason = "it's in the library's own memory from the beginning, and never on a stack"
    )]
    pub const fn new() -> Slots {
        Slots {
            changes: [const { Changes::new(0) }; ThreadSlots::ALL],
        }
    }
    /// `None` if there is no such slot. One that the program doesn't have now is as good as any other: "TlsGetValue was implemented with speed
    /// as the primary goal. The function performs minimal parameter validation and error checking."
    ///
    /// Bare: a slot's index, as here in all of them.
    pub fn change(&self, index: u32) -> Option<Change> {
        let its = self.changes.get(usize::try_from(index).ok()?)?;
        Some(Change(its.load(Acquire)))
    }
    fn goes_on(&self, index: u32, from: Change) -> bool {
        let its = usize::try_from(index).ok();
        let its = its.and_then(|index| self.changes.get(index));
        // If another thread is faster, the slot is that one's.
        its.is_some_and(|its| {
            let to = from.next();
            its.compare_exchange(from.0, to.0, AcqRel, Acquire).is_ok()
        })
    }
    /// Gives out the lowest one that is free, or `None` if there is none.
    pub fn take(&self) -> Option<u32> {
        (0..).zip(&self.changes).find_map(|(index, _)| {
            let now = self.change(index)?;
            (now.is_free() && self.goes_on(index, now)).then_some(index)
        })
    }
    /// Takes one back. `false` if the program doesn't have it.
    #[must_use]
    pub fn back(&self, index: u32) -> bool {
        self.change(index).is_some_and(|now| {
            (!now.is_free() || wrong!(ASlotIsTakenBackTwice)) && self.goes_on(index, now)
        })
    }
}

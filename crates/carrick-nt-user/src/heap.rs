//! The blocks of a process's heap: which class a length belongs to, who has a block, and the lists of those that nobody has.
//!
//! **Nobody ever waits here.** Each list is one word, and one compare-and-swap changes it. So a thread that is suspended or ended in the middle
//! stops nobody. One that is ended may take a block with it.
//!
//! **Before each block lie 16 bytes of ours** ([`Head`]). The first word says who has it and how long the program wanted it. Only whoever has
//! changed that word may do something with the block: so if two threads give back the same one, only the first of them does. The second word
//! says which class it is, and in a list which block is next. The program's own bytes are never read here.
//!
//! A long block isn't in any list. It has memory of its own, and the same head.
use carrick_nt_abi::GuestVa;
use carrick_wire::{low_half, wrong};
use core::num::NonZeroU32;

/// One word that all threads share. A thread that reads it sees all that whoever wrote it had done before.
///
/// Bare: each user knows what its words mean.
pub trait Word<T = u64> {
    /// What is there now.
    fn now(&self) -> T;
    /// It's `to` from now on. Only for a word that nobody else changes.
    fn is(&self, to: T);
    /// It becomes `to` if it's `was`. Otherwise nothing happens, and it says what is there.
    fn goes(&self, was: T, to: T) -> Result<(), T>;
}
/// The model has the same three lines with its own type.
macro_rules! word {
    ($of:ty, $holds:ty) => {
        impl Word<$holds> for $of {
            fn now(&self) -> $holds {
                self.load(core::sync::atomic::Ordering::Acquire)
            }
            fn is(&self, to: $holds) {
                self.store(to, core::sync::atomic::Ordering::Release)
            }
            fn goes(&self, was: $holds, to: $holds) -> Result<(), $holds> {
                use core::sync::atomic::Ordering::{AcqRel, Acquire};
                self.compare_exchange(was, to, AcqRel, Acquire).map(|_| ())
            }
        }
    };
}
#[expect(
    clippy::disallowed_types,
    reason = "all threads of a program share it, and a lock would stay with a thread that is ended in the middle"
)]
/// The word that a program's threads share.
pub type Shared64 = core::sync::atomic::AtomicU64;
word!(Shared64, u64);
#[expect(clippy::disallowed_types, reason = "as above")]
/// The same with half as many bits.
pub type Shared32 = core::sync::atomic::AtomicU32;
word!(Shared32, u32);
#[cfg(test)]
word!(loom::sync::atomic::AtomicU64, u64);
#[cfg(test)]
word!(loom::sync::atomic::AtomicU32, u32);

/// How long the region is that all short blocks share.
///
/// Bare: a count of bytes.
pub const REGION: u64 = 64 << 30;
const _: () = carrick_wire::laid_out(u32::MAX as u64 * STEP < REGION);
/// Every block begins at a multiple of this, and has so many bytes of ours before it.
pub const STEP: u64 = 16;
/// Where a head lies in the region that all short blocks share, in steps of 16 bytes. There is none at 0, so that means "no block", and a list of
/// zeros is an empty one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place(NonZeroU32);
impl Place {
    /// The region ends before this one: 16 bytes less than 64 GiB behind its beginning.
    pub const END: Place = Place(NonZeroU32::MAX);
    /// `None` if no head can be there.
    ///
    /// Bare: how many bytes behind the region's beginning.
    pub fn at(bytes: u64) -> Option<Place> {
        if !bytes.is_multiple_of(STEP) {
            return None;
        }
        let steps = u32::try_from(bytes.checked_div(STEP)?).ok()?;
        NonZeroU32::new(steps).map(Place)
    }
    /// Bare: as above.
    pub fn bytes(self) -> u64 {
        u64::from(self.0.get()).saturating_mul(STEP)
    }
}

/// How much room a block has. There are four classes for each power of two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Class(u8);
impl Class {
    /// How many there are.
    pub const ALL: usize = 48;
    /// Not one of them: the block has memory of its own.
    const LONG: Class = Class(0xff);
    /// The longest block that lies beside others.
    pub const MOST: u64 = 128 << 10;
    /// The smallest one that has room for so many bytes. `None`: it's a long one.
    ///
    /// Bare: a count of bytes.
    pub fn of(len: u64) -> Option<Class> {
        if len > Self::MOST {
            return None;
        }
        // The last byte says it: the first power of two at or below it, and in which quarter behind that it lies.
        let last = len.saturating_sub(1);
        let Some(group) = last.checked_ilog2().and_then(|log| log.checked_sub(6)) else {
            return u8::try_from(last.checked_div(STEP)?).ok().map(Class);
        };
        let quarter = last.checked_shr(group.checked_add(4)?)? & 3;
        let nth = u64::from(group.checked_add(1)?).checked_mul(4)?;
        let nth = nth.checked_add(quarter)?;
        u8::try_from(nth).ok().map(Class)
    }
    /// Bare: a count of bytes. `None`: only a long block's length says it.
    pub fn room(self) -> Option<u64> {
        if usize::from(self.0) >= Self::ALL {
            return None;
        }
        let (doubles, within) = (self.0 >> 2, u64::from(self.0 & 3).saturating_add(1));
        Some(match doubles.checked_sub(1) {
            None => within.saturating_mul(STEP),
            Some(more) => 64u64
                .checked_shl(more.into())?
                .checked_add(within.checked_mul(STEP.checked_shl(more.into())?)?)?,
        })
    }
}

/// So many bytes, for which there is a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Short {
    len: u64,
    class: Class,
}
impl Short {
    /// `None`: it's a long one.
    ///
    /// Bare: a count of bytes.
    pub fn of(len: u64) -> Option<Short> {
        Class::of(len).map(|class| Short { len, class })
    }
}

/// The program has given something back that it doesn't have, or has written over what is before a block. Nobody can go on with such a heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;

/// Who has a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    /// So many bytes are what it wanted.
    Programs(u64),
    Nobodys,
}
/// When a block that becomes shorter or longer goes to another place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    /// Only if it has no room for so many bytes.
    ItHasNoRoom,
    /// Also if a block of another class would leave less empty.
    ItFitsBetter,
}
/// Where a head is. No two have the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies {
    /// In the region.
    At(Place),
    /// At the beginning of memory of its own.
    Alone(GuestVa),
}
/// The 16 bytes before a block.
#[derive(Debug)]
pub struct Head<'a, W> {
    words: &'a [W; 2],
    lies: Lies,
}
impl Lies {
    /// Where the head of the block at this address is, if the heap's region begins there.
    pub fn before(region: GuestVa, block: GuestVa) -> Result<Lies, Broken> {
        /// Memory of its own begins at a multiple of this.
        const ALONE: u64 = 64 << 10;
        let head = block.as_u64().checked_sub(STEP).ok_or(Broken)?;
        match head.checked_sub(region.as_u64()) {
            Some(bytes) if bytes < REGION => Place::at(bytes).map(Lies::At).ok_or(Broken),
            _ if head != 0 && (head.is_multiple_of(ALONE) || wrong!(ALongBlockBeginsAnywhere)) => {
                Ok(Lies::Alone(GuestVa::new(head)))
            }
            _ => Err(Broken),
        }
    }
    /// The block's address.
    pub fn block(self, region: GuestVa) -> GuestVa {
        let head = match self {
            Lies::At(place) => region.as_u64().saturating_add(place.bytes()),
            Lies::Alone(at) => at.as_u64(),
        };
        GuestVa::new(head.saturating_add(STEP))
    }
}
impl<'a, W: Word> Head<'a, W> {
    /// The program has the block. Below it is how long it is.
    const HAS: u64 = 1 << 47;
    /// These words are what lies there.
    pub fn new(words: &'a [W; 2], lies: Lies) -> Head<'a, W> {
        Head { words, lies }
    }
    /// What the first word is then. Its last 16 bits come from all the others and from where it lies, so nothing else looks like one.
    fn word(&self, class: Class, whose: Whose) -> u64 {
        let says = match whose {
            Whose::Programs(len) => len | Self::HAS,
            Whose::Nobodys => 0,
        };
        // No long one is so low.
        let id = match self.lies {
            Lies::At(place) => place.0.get().into(),
            Lies::Alone(at) => at.as_u64(),
        };
        // Two odd numbers of 64 bits, from the golden ratio and from pi.
        let mixed = (says ^ u64::from(class.0).rotate_left(56))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .wrapping_add(id)
            .wrapping_mul(0x243f_6a88_85a3_08d3);
        says | mixed & 0xffff << 48
    }
    fn class(&self) -> Result<Class, Broken> {
        let [_, second] = self.words;
        u8::try_from(second.now() >> 32)
            .map(Class)
            .map_err(|_| Broken)
    }
    /// Which class, how long it is, and the word that says so.
    fn is_the_programs(&self) -> Result<(Class, u64, u64), Broken> {
        let [first, _] = self.words;
        let (word, class) = (first.now(), self.class()?);
        let len = word & (Self::HAS - 1);
        let is_right = word == self.word(class, Whose::Programs(len));
        is_right.then_some((class, len, word)).ok_or(Broken)
    }
    /// How long the program wanted it.
    ///
    /// Bare: a count of bytes.
    pub fn wanted(&self) -> Result<u64, Broken> {
        self.is_the_programs().map(|(_, len, _)| len)
    }
    /// The program gets a long block, which nobody has seen yet.
    ///
    /// Bare: a count of bytes. No address space has as many as would be too many here.
    pub fn is_a_long_one(&self, len: u64) {
        self.begins(Class::LONG, len)
    }
    fn begins(&self, class: Class, len: u64) {
        let [first, _] = self.words;
        self.follows(class, None);
        first.is(self.word(class, Whose::Programs(len)))
    }
    /// The same for one from a list. If a program has written over a head there, this may be anything: a block that somebody has, or a place in
    /// the middle of one.
    fn begins_again(&self, its: Short) -> Result<(), Broken> {
        let [first, _] = self.words;
        let nobodys = self.word(its.class, Whose::Nobodys);
        let programs = self.word(its.class, Whose::Programs(its.len));
        if wrong!(AListIsAlwaysRight) {
            first.is(programs)
        } else {
            first.goes(nobodys, programs).map_err(|_| Broken)?
        }
        self.follows(its.class, None);
        Ok(())
    }
    /// The second word: the class, and which block is next in a list.
    fn follows(&self, class: Class, next: Option<Place>) {
        let [_, second] = self.words;
        let next = next.map_or(0, |next| next.0.get());
        second.is(u64::from(class.0) << 32 | u64::from(next))
    }
    /// Another thread may have the block by now. Then this says something, and nobody uses it.
    fn next(&self) -> Option<Place> {
        let [_, second] = self.words;
        NonZeroU32::new(low_half(second.now())).map(Place)
    }
    /// The program gives it back. Of all who do that at the same time, one hears which class it is. It belongs to that one now.
    fn ends(&self) -> Result<Class, Broken> {
        let [first, _] = self.words;
        let (class, _, word) = self.is_the_programs()?;
        let nobodys = self.word(class, Whose::Nobodys);
        if wrong!(TwoGiveBackOneBlock) {
            first.is(nobodys);
            return Ok(class);
        }
        first.goes(word, nobodys).map_err(|_| Broken)?;
        Ok(class)
    }
    /// The program gives a long block back. Whoever hears that it's done has to give its memory back too.
    pub fn ends_as_a_long_one(&self) -> Result<(), Broken> {
        (self.ends()? == Class::LONG).then_some(()).ok_or(Broken)
    }
    /// It's a long one: it has memory of its own.
    pub fn is_long(&self) -> Result<bool, Broken> {
        Ok(self.is_the_programs()?.0 == Class::LONG)
    }
    /// The program wants another length, and the block stays where it is. `false`: it can't.
    ///
    /// Bare: a count of bytes.
    pub fn becomes(&self, len: u64, moves: Moves) -> Result<bool, Broken> {
        let [first, _] = self.words;
        let (class, was, word) = self.is_the_programs()?;
        let there = class.room().unwrap_or_else(|| room_of_a_long_one(was));
        let wants = match Class::of(len) {
            Some(wants) => wants.room().unwrap_or(len),
            None => room_of_a_long_one(len),
        };
        if len > there || wants != there && moves == Moves::ItFitsBetter {
            return Ok(false);
        }
        let to = self.word(class, Whose::Programs(len));
        first.goes(word, to).map_err(|_| Broken)?;
        Ok(true)
    }
}
/// How much memory a long block needs, with its head. `None`: nobody has so much.
///
/// Bare: counts of bytes.
pub fn with_its_head(len: u64) -> Option<u64> {
    len.checked_add(STEP)
}
/// A long block has whole pages. Its head is on the first of them.
fn room_of_a_long_one(len: u64) -> u64 {
    const PAGE: u64 = 4096;
    let all = len.saturating_add(STEP).checked_next_multiple_of(PAGE);
    all.map_or(len, |all| all.saturating_sub(STEP))
}

/// Where the heads of the short blocks are.
pub trait Region {
    /// What they are made of.
    type Word: Word;
    /// The place is below the end.
    fn head(&self, at: Place) -> &[Self::Word; 2];
    /// No block reaches so far.
    fn end(&self) -> Place;
}
/// The front of a list. The count goes up with each change, so whoever was too slow sees that it's another front, also if the same block is
/// there again. After four thousand million changes it begins again. A thread that stood still for exactly so many would take the wrong next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Front {
    first: Option<Place>,
    count: u32,
}
impl Front {
    fn of(word: u64) -> Front {
        Front {
            first: NonZeroU32::new(low_half(word)).map(Place),
            count: low_half(word >> 32),
        }
    }
    fn word(self) -> u64 {
        let first = self.first.map_or(0, |first| first.0.get());
        u64::from(self.count) << 32 | u64::from(first)
    }
    fn next(self, first: Option<Place>) -> u64 {
        let count = if wrong!(NobodyCountsTheChanges) {
            self.count
        } else {
            self.count.wrapping_add(1)
        };
        Front { first, count }.word()
    }
}
/// The short blocks of a process. They lie one behind the other in one region, and none ever changes its class.
///
/// If all of it is zeros, there is no block yet. So it can lie in a library's own memory, and nobody has to make it.
#[derive(Debug)]
pub struct Blocks<W> {
    /// Of each class those that nobody has.
    lists: [W; Class::ALL],
    /// How many steps blocks have had so far. The one at 0 isn't among them.
    used: W,
}
impl Blocks<Shared64> {
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    /// There is no block yet.
    pub const fn new() -> Blocks<Shared64> {
        Blocks {
            lists: [const { Shared64::new(0) }; Class::ALL],
            used: Shared64::new(0),
        }
    }
}
impl<W: Word> Blocks<W> {
    fn is_used(&self, at: Place) -> bool {
        u64::from(at.0.get()) <= self.used.now()
    }
    /// The program wants a block with room for so many bytes. It gets one that somebody had before, or else a new one. `None`: the region is
    /// full.
    pub fn take(
        &self,
        region: &impl Region<Word = W>,
        wants: Short,
    ) -> Result<Option<Place>, Broken> {
        if let Some(old) = self.an_old_one(region, wants.class)? {
            Head::new(region.head(old), Lies::At(old)).begins_again(wants)?;
            return Ok(Some(old));
        }
        let new = self.a_new_one(wants.class, region.end());
        if let Some(new) = new {
            Head::new(region.head(new), Lies::At(new)).begins(wants.class, wants.len)
        }
        Ok(new)
    }
    fn list(&self, class: Class) -> Result<&W, Broken> {
        self.lists.get(usize::from(class.0)).ok_or(Broken)
    }
    fn an_old_one(
        &self,
        region: &impl Region<Word = W>,
        class: Class,
    ) -> Result<Option<Place>, Broken> {
        let list = self.list(class)?;
        let mut now = list.now();
        loop {
            let front = Front::of(now);
            let Some(first) = front.first else {
                return Ok(None);
            };
            let next = Head::new(region.head(first), Lies::At(first)).next();
            // It may be nonsense by now, and then the front has changed too. If not, a program has written there.
            if next.is_some_and(|next| !self.is_used(next)) && list.now() == now {
                return Err(Broken);
            }
            match list.goes(now, front.next(next)) {
                Ok(()) => return Ok(Some(first)),
                Err(other) => now = other,
            }
        }
    }
    fn a_new_one(&self, class: Class, end: Place) -> Option<Place> {
        let len = class.room()?.checked_add(STEP)?.checked_div(STEP)?;
        let mut now = self.used.now();
        loop {
            let next = now.checked_add(len)?;
            if next >= end.0.get().into() && !wrong!(ARegionHasNoEnd) {
                return None;
            }
            match self.used.goes(now, next) {
                Ok(()) => {
                    let first = u32::try_from(now).ok()?.checked_add(1)?;
                    return NonZeroU32::new(first).map(Place);
                }
                Err(other) => now = other,
            }
        }
    }
    /// The program gives it back.
    pub fn back(&self, region: &impl Region<Word = W>, at: Place) -> Result<(), Broken> {
        let head = self.head(region, at)?;
        let class = head.ends()?;
        let list = self.list(class)?;
        let mut now = list.now();
        loop {
            let front = Front::of(now);
            head.follows(class, front.first);
            match list.goes(now, front.next(Some(at))) {
                Ok(()) => return Ok(()),
                Err(other) => now = other,
            }
        }
    }
    /// The head of a block, if there may be one.
    pub fn head<'a>(
        &self,
        region: &'a impl Region<Word = W>,
        at: Place,
    ) -> Result<Head<'a, W>, Broken> {
        if !self.is_used(at) {
            return Err(Broken);
        }
        Ok(Head::new(region.head(at), Lies::At(at)))
    }
}

#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;

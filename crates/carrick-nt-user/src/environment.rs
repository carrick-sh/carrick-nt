//! The words that a program finds in its environment: a list of `NAME=value`, each with a zero behind it, and one more zero at the end of all.
//! All answers are in `environment_rules.json`.
//!
//! **A list never changes.** Whoever sets a word makes a new list, and then that one counts ([`Newest`]). So a thread that reads a list needs no
//! lock: nobody can write there meanwhile. A lock would stay with a thread that is ended in the middle, and no other one could ask for a
//! word again.
use crate::{heap::Word, large_name};
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;
use core::{
    fmt,
    iter::{once, repeat_n},
};

const EQUALS: u16 = b'=' as u16;

/// All words that count at one time.
///
/// Bare: names and values in UTF-16. Each word has its zero, and the last zero of all is left out.
#[derive(Clone, Copy)]
pub struct Words<'a>(&'a [u16]);
/// Only the names. A value can be a secret.
impl fmt::Debug for Words<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if wrong!(AValueIsPrinted) {
            return Letters(self.0).fmt(f);
        }
        f.debug_list()
            .entries(self.each().map(|(_, word)| Letters(word.name)))
            .finish()
    }
}
struct Letters<'a>(&'a [u16]);
impl fmt::Debug for Letters<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = char::decode_utf16(self.0.iter().copied());
        all.map(|one| one.unwrap_or(char::REPLACEMENT_CHARACTER))
            .try_for_each(|one| fmt::Write::write_char(f, one))
    }
}
impl<'a> Words<'a> {
    /// What lies behind the first empty word doesn't belong to them.
    ///
    /// Bare: as a program has them in its memory.
    pub fn of(all: &'a [u16]) -> Words<'a> {
        let len = all.split_inclusive(|unit| *unit == 0);
        let len = len
            .take_while(|word| word.len() > 1 && word.ends_with(&[0]))
            .fold(0usize, |len, word| len.saturating_add(word.len()));
        Words(all.get(..len).unwrap_or_default())
    }
    /// Each word with the place where it begins.
    fn each(self) -> impl Iterator<Item = (usize, One<'a>)> {
        let mut at = 0usize;
        self.0.split_inclusive(|unit| *unit == 0).map(move |word| {
            let begins = at;
            at = at.saturating_add(word.len());
            (begins, One::of(word))
        })
    }
    /// The value of a name. Nobody looks at the size of its letters.
    ///
    /// Bare: UTF-16, without a zero.
    pub fn value(self, name: &[u16]) -> Option<&'a [u16]> {
        let mut all = self.each().map(|(_, word)| word);
        all.find(|word| !name.is_empty() && word.is_called(name))
            .map(|word| word.value)
    }
    /// The list after a program has given a name this value, or taken the name away. `None`: nothing changes.
    ///
    /// Bare: UTF-16, without a zero.
    pub fn with(
        self,
        name: &'a [u16],
        value: Option<&'a [u16]>,
    ) -> Result<Option<Changed<'a>>, Win32Error> {
        // One may begin with it: Windows has names such as `=C:`.
        let (first, rest) = name.split_first().ok_or(Win32Error::INVALID_PARAMETER)?;
        if rest.contains(&EQUALS) || *first == EQUALS && wrong!(NoNameBeginsWithEquals) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        let old = self.each().find(|(_, word)| word.is_called(name));
        let (from, to, name) = match (old, value) {
            (None, None) => return Ok(None),
            // It keeps the letters with which it was set first.
            (Some((at, word)), _) => {
                let kept = if wrong!(ANameIsWrittenAnew) {
                    name
                } else {
                    word.name
                };
                (at, at.saturating_add(word.len), kept)
            }
            (None, Some(_)) => {
                let behind = |word: &One<'_>| {
                    large_name(name.iter().copied()).lt(large_name(word.name.iter().copied()))
                };
                let next = self.each().find(|(_, word)| behind(word));
                let next = next.filter(|_| !wrong!(ANewWordIsTheLast));
                let at = next.map_or(self.0.len(), |(at, _)| at);
                (at, at, name)
            }
        };
        Ok(Some(Changed {
            before: self.0.get(..from).unwrap_or_default(),
            word: value.map(|value| (name, value)),
            behind: self.0.get(to..).unwrap_or_default(),
        }))
    }
    /// All of them with every zero, as a program gets them.
    pub fn units(self) -> impl Iterator<Item = u16> + Clone + 'a {
        Changed {
            before: self.0,
            word: None,
            behind: &[],
        }
        .units()
    }
}
/// One of them.
struct One<'a> {
    name: &'a [u16],
    value: &'a [u16],
    /// Bare: how many units it takes, with its zero.
    len: usize,
}
impl<'a> One<'a> {
    fn of(word: &'a [u16]) -> One<'a> {
        let its = word.strip_suffix(&[0]).unwrap_or(word);
        // The first letter belongs to the name also if it is a `=`.
        let ends = its.iter().skip(1).position(|unit| *unit == EQUALS);
        let ends = ends.map_or(its.len(), |at| at.saturating_add(1));
        let (name, rest) = its.split_at_checked(ends).unwrap_or((its, &[]));
        One {
            name,
            value: rest.get(1..).unwrap_or_default(),
            len: word.len(),
        }
    }
    fn is_called(&self, name: &[u16]) -> bool {
        crate::is_same_name(self.name.iter().copied(), name.iter().copied())
    }
}
/// A list that has one word more, one less or another one than the list before it.
#[derive(Clone, Copy)]
pub struct Changed<'a> {
    before: &'a [u16],
    word: Option<(&'a [u16], &'a [u16])>,
    behind: &'a [u16],
}
/// As with [`Words`].
impl fmt::Debug for Changed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Changed")
            .field("before", &Words(self.before))
            .field("word", &self.word.map(|(name, _)| Letters(name)))
            .field("behind", &Words(self.behind))
            .finish()
    }
}
impl<'a> Changed<'a> {
    /// All of its units, with every zero. An empty list has two.
    pub fn units(self) -> impl Iterator<Item = u16> + Clone + 'a {
        let word = self.word.into_iter().flat_map(|(name, value)| {
            let its = name.iter().copied().chain(once(EQUALS));
            its.chain(value.iter().copied()).chain(once(0))
        });
        let is_empty = self.before.is_empty() && self.word.is_none() && self.behind.is_empty();
        let ends = if is_empty { 2 } else { 1 };
        let before = self.before.iter().copied().chain(word);
        before
            .chain(self.behind.iter().copied())
            .chain(repeat_n(0, ends))
    }
}

/// Which list this is: where it lies, in steps of 16 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Which(u64);
impl Which {
    /// The one that the process begins with. Nobody ever gives its memory back.
    pub const FIRST: Which = Which(0);
    const BITS: u32 = 43;
    /// How far behind a block's beginning a list's units begin, so that they lie at a multiple of 16 too.
    ///
    /// Bare: a count of bytes.
    pub const HEAD: u64 = 16;
    /// `None` if no list of a program can lie there.
    ///
    /// Bare: an address.
    pub fn at(address: u64) -> Option<Which> {
        let steps = address.checked_div(16)?;
        let is_right = address.is_multiple_of(16) && steps > 0 && steps < 1 << Which::BITS;
        is_right.then_some(Which(steps))
    }
    /// Bare: as above. 0 is the first one.
    pub fn address(self) -> u64 {
        self.0.saturating_mul(16)
    }
}
/// The one word that says which list counts, and how many threads are reading that one now.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Now {
    which: Which,
    readers: u64,
}
impl Now {
    /// With so many, nobody counts any more, and the list stays for ever. A thread that is ended while it reads is one of them for ever, so a
    /// program can come here, though never with threads that live.
    const MANY: u64 = (1 << (u64::BITS - Which::BITS)) - 1;
    fn of(word: u64) -> Now {
        Now {
            which: Which(word >> (u64::BITS - Which::BITS)),
            readers: word & Now::MANY,
        }
    }
    fn word(self) -> u64 {
        self.which.0 << (u64::BITS - Which::BITS) | self.readers
    }
    /// With one reader more or less.
    fn with(self, readers: Option<u64>) -> Now {
        let readers = if self.readers == Now::MANY {
            self.readers
        } else {
            readers.unwrap_or(self.readers)
        };
        Now { readers, ..self }
    }
}
/// What a thread does with a list that it has given back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Then {
    /// Somebody still reads it, or it's the newest one.
    Stays,
    /// It was the last one that had it, and gives its memory back.
    Goes,
}
/// The list that counts. Every other one goes as soon as nobody reads it any more.
///
/// Each list has a word of its own for those that still read it when a new one comes. It begins with 0. A reader that is done takes one away
/// there, maybe before whoever has made the new list adds all of them. So it's 0 again exactly once: when both have happened.
pub struct Newest<W>(W);
impl<W: Word> Newest<W> {
    /// The word is 0 as long as the first list counts.
    pub const fn new(word: W) -> Newest<W> {
        Newest(word)
    }
    /// The list that counts now. It stays until this thread gives it [`back`](Self::back).
    pub fn take(&self) -> Which {
        let mut word = self.0.now();
        loop {
            let now = Now::of(word);
            let more = now.with(now.readers.checked_add(1));
            match self.0.goes(word, more.word()) {
                Ok(()) => return now.which,
                Err(other) => word = other,
            }
        }
    }
    /// This thread doesn't read it any more. `left` is that list's own word, and there is none for the first one.
    pub fn back(&self, its: Which, left: Option<&W>) -> Then {
        let mut word = self.0.now();
        loop {
            let now = Now::of(word);
            if now.which != its {
                return left.map_or(Then::Stays, |left| adds(left, 1u64.wrapping_neg()));
            }
            let less = now.with(now.readers.checked_sub(1));
            match self.0.goes(word, less.word()) {
                Ok(()) => return Then::Stays,
                Err(other) => word = other,
            }
        }
    }
    /// A new list counts from now on, if `was` still does. This thread has that one, and gives it back so. `None`: another thread was faster, and
    /// this one still has it.
    pub fn becomes(&self, was: Which, left: Option<&W>, new: Which) -> Option<Then> {
        let mut word = self.0.now();
        loop {
            let now = Now::of(word);
            if now.which != was && !wrong!(TheLastOneWins) {
                return None;
            }
            let next = Now {
                which: new,
                readers: 0,
            };
            match self.0.goes(word, next.word()) {
                Ok(()) if now.readers == Now::MANY && !wrong!(AFullCountIsTrue) => {
                    return Some(Then::Stays);
                }
                Ok(()) => {
                    let others = now.readers.wrapping_sub(1);
                    let then = left.map_or(Then::Stays, |left| adds(left, others));
                    if left.is_some() && wrong!(TheReadersAreForgotten) {
                        return Some(Then::Goes);
                    }
                    return Some(then);
                }
                Err(other) => word = other,
            }
        }
    }
}
/// How a list lies in a block of memory: its own word, 8 bytes that nobody uses, and then its units.
///
/// Bare: UTF-16.
pub struct InBlock<I>(pub I);
impl<I: Iterator<Item = u16> + Clone> InBlock<I> {
    /// How long the block has to be.
    ///
    /// Bare: a count of bytes.
    pub fn bytes(&self) -> u64 {
        let all = (0u64..).zip(self.0.clone()).map(|(nth, _)| nth);
        let all = all.last().map_or(0, |last| last.saturating_add(1));
        let all = if wrong!(TheLastZeroHasNoRoom) {
            all.saturating_sub(1)
        } else {
            all
        };
        all.saturating_mul(2).saturating_add(Which::HEAD)
    }
    /// Each unit, and how far behind the block's beginning it lies.
    ///
    /// Bare: a count of bytes, and UTF-16.
    pub fn each(self) -> impl Iterator<Item = (u64, u16)> {
        let places = (0u64..).map(|nth| nth.saturating_mul(2).saturating_add(Which::HEAD));
        places.zip(self.0)
    }
}
/// Where the lists lie. A program's are in its heap, and a test keeps its own.
pub trait Lists<W> {
    /// The words of a list that this thread has taken.
    fn words(&self, which: Which) -> Words<'_>;
    /// Its own word. `None` for the first one.
    fn left(&self, which: Which) -> Option<&W>;
    /// Makes a list. Nobody else knows it yet, and its own word is 0.
    fn makes(&self, units: impl Iterator<Item = u16> + Clone) -> Result<Which, Win32Error>;
    /// Gives its memory back. Nobody has it any more.
    fn gives_back(&self, which: Which);
}
impl<W: Word> Newest<W> {
    /// Does something with the words that count now. They stay as they are meanwhile, also if another thread sets one.
    pub fn reads<T>(&self, lists: &impl Lists<W>, does: impl FnOnce(Words<'_>) -> T) -> T {
        let which = self.take();
        if wrong!(AListGoesBeforeItsRead) {
            self.is_done(lists, which);
            return does(lists.words(which));
        }
        let its = does(lists.words(which));
        self.is_done(lists, which);
        its
    }
    fn is_done(&self, lists: &impl Lists<W>, which: Which) {
        if self.back(which, lists.left(which)) == Then::Goes && !wrong!(TheLastReaderKeepsIt) {
            lists.gives_back(which)
        }
    }
    /// Gives a name another value, or takes it away.
    ///
    /// Bare: UTF-16, without a zero.
    pub fn sets(
        &self,
        lists: &impl Lists<W>,
        name: &[u16],
        value: Option<&[u16]>,
    ) -> Result<(), Win32Error> {
        loop {
            let was = self.take();
            let changed = lists.words(was).with(name, value);
            let new = match changed {
                Ok(Some(changed)) => lists.makes(changed.units()),
                Ok(None) => {
                    self.is_done(lists, was);
                    return Ok(());
                }
                Err(why) => Err(why),
            };
            let new = match new {
                Ok(new) => new,
                Err(why) => {
                    self.is_done(lists, was);
                    return Err(why);
                }
            };
            if let Some(then) = self.becomes(was, lists.left(was), new) {
                if then == Then::Goes {
                    lists.gives_back(was)
                }
                return Ok(());
            }
            // Another thread has set a word meanwhile. This one is set in that thread's list.
            if !wrong!(ASlowListStays) {
                lists.gives_back(new)
            }
            self.is_done(lists, was)
        }
    }
}
fn adds<W: Word>(left: &W, readers: u64) -> Then {
    let mut was = left.now();
    loop {
        let now = was.wrapping_add(readers);
        match left.goes(was, now) {
            Ok(()) if now == 0 => return Then::Goes,
            Ok(()) => return Then::Stays,
            Err(other) => was = other,
        }
    }
}

#[cfg(test)]
mod model;

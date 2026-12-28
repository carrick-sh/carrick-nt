//! A program that is ready to lie in memory: a list of parts, each with a place, rights and bytes, and how its first thread
//! begins. The host writes one, and the kernel reads it. One definition for both sides.
//!
//! Nothing here knows the format of a program's file. Who reads that hands over this list, wherever they run.
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

#[cfg(carrick_planted)]
pub mod mistakes;

use carrick_arch::{PAGE, Pages, Rights, UserVa, VaRange};
use carrick_wire::{Cursor, Writer, index, must, record, wrong};
use core::iter;

record! {
    /// Then come the parts. Nothing follows those.
    ///
    /// Bare: `parts` is a count, and the others are addresses, as the host has written them.
    struct Head {
        pc: u64,
        sp: u64,
        entry: u64,
        thread: u64,
        exceptions: u64,
        parts: u64,
    }
    /// Then come its bytes.
    ///
    /// Bare: an address, a count of pages, and a count of bytes, as the host has written them.
    struct PartHead {
        start: u64,
        pages: u64,
        len: u64,
        rights: RightsWord,
        begins: BeginsWord,
    }
}
record! {
    /// Whether a region begins with a part.
    ///
    /// Bare: a word of our own, and [`BeginsWord::begins`] says what it means.
    struct BeginsWord(u64);
}
impl BeginsWord {
    const GOES_ON: u64 = 0;
    const FILE: u64 = 1;
    const OWN: u64 = 2;
    const THREAD: u64 = 3;
    fn begins(self) -> Option<Option<Region>> {
        match self.0 {
            Self::GOES_ON => Some(None),
            Self::FILE => Some(Some(Region::File)),
            Self::OWN => Some(Some(Region::Own)),
            Self::THREAD => Some(Some(Region::Thread)),
            _ => None,
        }
    }
}
impl From<Option<Region>> for BeginsWord {
    fn from(begins: Option<Region>) -> Self {
        BeginsWord(match begins {
            None => Self::GOES_ON,
            Some(Region::File) => Self::FILE,
            Some(Region::Own) => Self::OWN,
            Some(Region::Thread) => Self::THREAD,
        })
    }
}
record! {
    /// What a program may do with a part. Only the four constants below are any rights.
    ///
    /// Bare: a word of our own, and [`RightsWord::rights`] says what it means.
    struct RightsWord(u64);
}
impl RightsWord {
    /// Nobody may touch it.
    const NONE: u64 = 0;
    const READ: u64 = 1;
    const WRITE: u64 = 3;
    const EXECUTE: u64 = 5;
    const BOTH: u64 = 7;
    fn rights(self) -> Option<Option<Rights>> {
        let (write, execute) = match self.0 {
            Self::NONE => return Some(None),
            Self::READ => (false, false),
            Self::WRITE => (true, false),
            Self::EXECUTE => (false, true),
            Self::BOTH => (true, true),
            _ => return None,
        };
        Some(Some(Rights { write, execute }))
    }
}
impl From<Option<Rights>> for RightsWord {
    fn from(rights: Option<Rights>) -> Self {
        let word = rights.map(|its| match (its.write, its.execute) {
            (false, false) => Self::READ,
            (true, false) => Self::WRITE,
            (false, true) => Self::EXECUTE,
            (true, true) => Self::BOTH,
        });
        RightsWord(word.unwrap_or(Self::NONE))
    }
}

/// How the first thread begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// Its first instruction.
    pub pc: UserVa,
    /// Its stack pointer there.
    pub sp: UserVa,
    /// What `pc` gets as its one argument: the program's own entry point.
    pub entry: UserVa,
    /// The thread's block, to which its thread pointer points.
    pub thread: UserVa,
    /// Where it goes on when one of its instructions has failed. It finds what has happened at its stack pointer.
    pub exceptions: UserVa,
}
/// Parts that belong together, one right behind the other. A program can ask where the whole of it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// A program's file, or a library.
    File,
    /// Memory that a program has for itself, such as its environment.
    Own,
    /// The first thread's stack, or its block. The program can't give it back.
    Thread,
}
/// Some of a program's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    /// Where they are.
    pub pages: VaRange,
    /// `None`: nobody may touch them, and then there are no bytes either.
    pub rights: Option<Rights>,
    /// Which region begins here. `None`: it goes on, right behind the part before.
    pub begins: Option<Region>,
    /// They go to the front. The rest is zeros.
    ///
    /// Bare: the program's own.
    pub bytes: &'a [u8],
}
/// A whole program.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    start: Start,
    /// Bare: a count of parts.
    count: u64,
    /// At the first of them.
    parts: Cursor<'a>,
}
impl<'a> Image<'a> {
    /// `None` if anything is missing or left over, if a place is outside of a program's half, or if the parts aren't in rising
    /// order, each behind the one before, or if a region goes on somewhere else. Every number may be wrong, and that costs no more than to look through `from` once.
    ///
    /// Whether the program can run, only the program finds out.
    ///
    /// Bare: the host's bytes, and this makes the type of them.
    pub fn read(from: &'a [u8]) -> Option<Image<'a>> {
        let mut at = Cursor::new(from);
        let head: Head = at.take()?;
        let start = Start {
            pc: UserVa::new(head.pc)?,
            sp: UserVa::new(head.sp)?,
            entry: UserVa::new(head.entry)?,
            thread: UserVa::new(head.thread)?,
            exceptions: UserVa::new(head.exceptions)?,
        };
        let parts = at;
        let mut free = UserVa::LOWEST.get();
        let mut is_first = true;
        // Each takes some of `from`, so this ends with it, whatever the number says.
        for _ in 0..head.parts {
            let Part { pages, begins, .. } = part(&mut at)?;
            if pages.start.get() < free && !wrong!(PartsMayOverlap) {
                return None;
            }
            let goes_on = begins.is_none();
            if goes_on && (is_first || pages.start.get() != free) && !wrong!(ARegionHasHoles) {
                return None;
            }
            is_first = false;
            free = pages.end();
        }
        let all = at.is_empty() || wrong!(LeftOverPasses);
        all.then_some(Image {
            start,
            count: head.parts,
            parts,
        })
    }
    /// How its first thread begins.
    pub fn start(&self) -> Start {
        self.start
    }
    /// In rising order.
    pub fn parts(&self) -> impl Iterator<Item = Part<'a>> + use<'a> {
        let mut at = self.parts;
        let mut left = self.count;
        iter::from_fn(move || {
            left = left.checked_sub(1)?;
            Some(must(part(&mut at), "`read` has looked at each"))
        })
    }
    /// How many bytes [`write`](Image::write) needs. `None` if there is no such number.
    ///
    /// Bare: a count of bytes.
    pub fn len(parts: &[Part<'_>]) -> Option<usize> {
        let lens = parts.iter().map(|part| part.bytes.len());
        let lens = lens.map(|len| len.checked_add(size_of::<PartHead>()));
        iter::once(Some(size_of::<Head>()))
            .chain(lens)
            .try_fold(0usize, |sum, len| sum.checked_add(len?))
    }
    /// Returns how much it has written. `None` if there's no room for all of it, or if nobody could read it again.
    ///
    /// Bare: room for the image's bytes, and a count of them.
    pub fn write(start: Start, parts: &[Part<'_>], into: &mut [u8]) -> Option<usize> {
        let mut to = Writer::new(into);
        to.put(&Head {
            pc: start.pc.get(),
            sp: start.sp.get(),
            entry: start.entry.get(),
            thread: start.thread.get(),
            exceptions: start.exceptions.get(),
            parts: u64::try_from(parts.len()).ok()?,
        })?;
        for part in parts {
            to.put(&PartHead {
                start: part.pages.start.get(),
                pages: u64::try_from(part.pages.pages.0).ok()?,
                len: u64::try_from(part.bytes.len()).ok()?,
                rights: part.rights.into(),
                begins: part.begins.into(),
            })?;
            to.bytes(part.bytes)?;
        }
        let len = to.len();
        Image::read(into.get(..len)?).map(|_| len)
    }
}
fn part<'a>(at: &mut Cursor<'a>) -> Option<Part<'a>> {
    let head: PartHead = at.take()?;
    let start = UserVa::new(head.start).filter(|start| start.get().is_multiple_of(PAGE as u64))?;
    let len = head.pages.checked_mul(PAGE as u64)?;
    let end = start.get().checked_add(len)?;
    let rights = head.rights.rights()?;
    let most = if rights.is_some() { len } else { 0 };
    if len == 0 || end > UserVa::END || head.len > most {
        return None;
    }
    Some(Part {
        pages: VaRange {
            start,
            pages: Pages(index(head.pages)),
        },
        rights,
        begins: head.begins.begins()?,
        bytes: at.bytes(index(head.len))?,
    })
}

#[cfg(test)]
mod tests;

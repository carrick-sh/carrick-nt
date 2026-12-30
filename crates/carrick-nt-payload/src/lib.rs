//! A program that is ready to lie in memory: a list of parts, each with a place and rights, and how its first thread
//! begins. The host writes one, and the kernel reads it. One definition for both sides.
//!
//! The bytes of the parts are in one of two places. What every launch of a program has is in the file [`PROGRAM`] of the image that comes along,
//! because a payload may only be so long, and a program is as long as it is. What only this launch has, such as the environment, is right behind the
//! list.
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

/// What the program's own file is called in the image.
pub const PROGRAM: &str = "program";
/// The page in which every program reads the time (`KUSER_SHARED_DATA`). The kernel puts it there, so no part of a program can be there.
///
/// Bare: its address, which programs have in their code.
pub const CLOCK: u64 = 0x7ffe_0000;
/// Where a program finds the files that somebody has given it. It's a folder of the image, so nobody can get out of it to [`PROGRAM`].
pub const DRIVE: &str = "c";

record! {
    /// Then come the parts, and then the launch's own bytes. Nothing follows those.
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
    /// Bare: an address, a count of pages, a place among the bytes, and a count of them, as the host has written them.
    struct PartHead {
        start: u64,
        pages: u64,
        from: u64,
        len: u64,
        rights: RightsWord,
        begins: BeginsWord,
        lie: LieWord,
        nothing: u32,
    }
}
record! {
    /// Where a part's bytes are.
    ///
    /// Bare: a word of our own, and [`LieWord::lie`] says what it means.
    struct LieWord(u32);
}
impl LieWord {
    const FILE: u32 = 0;
    const LAUNCH: u32 = 1;
    fn lie(self) -> Option<Lie> {
        match self.0 {
            Self::FILE => Some(Lie::InTheFile),
            Self::LAUNCH => Some(Lie::InTheLaunch),
            _ => None,
        }
    }
}
impl From<Lie> for LieWord {
    fn from(lie: Lie) -> Self {
        LieWord(match lie {
            Lie::InTheFile => Self::FILE,
            Lie::InTheLaunch => Self::LAUNCH,
        })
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
    const NOBODY: u64 = 4;
    fn begins(self) -> Option<Option<Region>> {
        match self.0 {
            Self::GOES_ON => Some(None),
            Self::FILE => Some(Some(Region::File)),
            Self::OWN => Some(Some(Region::Own)),
            Self::THREAD => Some(Some(Region::Thread)),
            Self::NOBODY => Some(Some(Region::Nobody)),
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
            Some(Region::Nobody) => Self::NOBODY,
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
    /// Addresses that nobody may touch. They stay as they are until the program ends, whatever it asks for.
    Nobody,
}
/// Where a part's bytes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lie {
    /// In [`PROGRAM`], which all launches of a program share.
    InTheFile,
    /// Behind the list. No other launch has them.
    InTheLaunch,
}
/// How long the file [`PROGRAM`] is.
///
/// Bare: a count of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileLen(pub u64);
/// Some bytes of the file [`PROGRAM`] or of the launch, one behind the other. Its end is a number too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// Bare: a place in the file.
    from: u64,
    /// Bare: a count of bytes.
    len: u64,
}
impl Stretch {
    /// No bytes.
    pub const NOTHING: Stretch = Stretch { from: 0, len: 0 };
    /// `None` if it ends behind every number. Whether the file has so many bytes, [`is_in`](Stretch::is_in) says.
    ///
    /// Bare: a place in the file and a count of bytes, and this makes the type of them.
    pub fn new(from: u64, len: u64) -> Option<Stretch> {
        let ends = from.checked_add(len).is_some() || wrong!(AStretchHasNoEnd);
        ends.then_some(Stretch { from, len })
    }
    /// Where in the file it begins.
    ///
    /// Bare: a place in the file.
    pub fn from(self) -> u64 {
        self.from
    }
    /// Bare: a count of bytes.
    pub fn len(self) -> u64 {
        self.len
    }
    /// Whether it has no bytes.
    pub fn is_empty(self) -> bool {
        self.len == 0
    }
    /// Whether a file that is so long has all of it.
    pub fn is_in(self, file: FileLen) -> bool {
        let end = self.from.checked_add(self.len);
        end.is_some_and(|end| end <= file.0) || wrong!(AStretchGoesOnBehindTheFile)
    }
    /// As many of its first bytes as `most` says, and the rest.
    ///
    /// Bare: a count of bytes.
    pub fn split(self, most: u64) -> (Stretch, Stretch) {
        let len = self.len.min(most);
        let rest = Stretch {
            from: self.from.saturating_add(len),
            len: self.len.saturating_sub(len),
        };
        (Stretch { len, ..self }, rest)
    }
}
/// Some of a program's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Where they are.
    pub pages: VaRange,
    /// `None`: nobody may touch them, and then there are no bytes either.
    pub rights: Option<Rights>,
    /// Which region begins here. `None`: it goes on, right behind the part before.
    pub begins: Option<Region>,
    /// They go to the front. The rest is zeros.
    pub bytes: Stretch,
    /// Where they are.
    pub lie: Lie,
}
/// A whole program.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    start: Start,
    /// Bare: a count of parts.
    count: u64,
    /// At the first of them.
    parts: Cursor<'a>,
    /// The launch's own.
    own: Cursor<'a>,
}
impl<'a> Image<'a> {
    /// `None` if anything is missing or left over, if a place is outside of a program's half, if the parts aren't in rising
    /// order, each behind the one before, if one lies at [`CLOCK`], if a region goes on somewhere else, if a stretch ends
    /// behind every number, or if the launch's own bytes don't belong to the parts one after the other. Every number may be wrong, and that costs no more than to look through `from` once.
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
        let mut own = 0u64;
        // Each takes some of `from`, so this ends with it, whatever the number says.
        for _ in 0..head.parts {
            let Part {
                pages,
                begins,
                bytes,
                lie,
                ..
            } = part(&mut at)?;
            if pages.start.get() < free && !wrong!(PartsMayOverlap) {
                return None;
            }
            let has_the_clock = pages.start.get() <= CLOCK && CLOCK < pages.end();
            if has_the_clock && !wrong!(APartLiesOnTheClock) {
                return None;
            }
            let goes_on = begins.is_none();
            if goes_on && (is_first || pages.start.get() != free) && !wrong!(ARegionHasHoles) {
                return None;
            }
            is_first = false;
            free = pages.end();
            if lie == Lie::InTheLaunch {
                if bytes.from != own && !wrong!(PartsShareTheirBytes) {
                    return None;
                }
                own = own.checked_add(bytes.len)?
            }
        }
        let there = at.rest().len() as u64;
        let all = there == own || there > own && wrong!(LeftOverPasses);
        all.then_some(Image {
            start,
            count: head.parts,
            parts,
            own: at,
        })
    }
    /// The bytes of one of its parts, if the launch has brought them. `None`: they are in the file.
    ///
    /// Bare: what lies in the program's memory.
    pub fn brought(&self, part: &Part) -> Option<&'a [u8]> {
        match part.lie {
            Lie::InTheFile => None,
            Lie::InTheLaunch => {
                let mut from = Cursor::starting(self.own.rest(), index(part.bytes.from))?;
                from.bytes(index(part.bytes.len))
            }
        }
    }
    /// Whether a file that is so long has the bytes of all parts that lie there.
    pub fn is_in(&self, file: FileLen) -> bool {
        let mut theirs = self.parts().filter(|part| part.lie == Lie::InTheFile);
        theirs.all(|part| part.bytes.is_in(file))
    }
    /// How its first thread begins.
    pub fn start(&self) -> Start {
        self.start
    }
    /// In rising order.
    pub fn parts(&self) -> impl Iterator<Item = Part> + use<'a> {
        let mut at = self.parts;
        let mut left = self.count;
        iter::from_fn(move || {
            left = left.checked_sub(1)?;
            Some(must(part(&mut at), "`read` has looked at each"))
        })
    }
    /// How many bytes [`write`](Image::write) needs. `None` if there is no such number.
    ///
    /// Bare: the launch's own bytes, and a count of bytes.
    pub fn len(parts: &[Part], own: &[u8]) -> Option<usize> {
        let parts = parts.len().checked_mul(size_of::<PartHead>())?;
        parts.checked_add(size_of::<Head>())?.checked_add(own.len())
    }
    /// Returns how much it has written. `None` if there's no room for all of it, or if nobody could read it again.
    ///
    /// Bare: the launch's own bytes, room for all, and a count of bytes.
    pub fn write(start: Start, parts: &[Part], own: &[u8], into: &mut [u8]) -> Option<usize> {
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
                from: part.bytes.from,
                len: part.bytes.len,
                rights: part.rights.into(),
                begins: part.begins.into(),
                lie: part.lie.into(),
                nothing: 0,
            })?;
        }
        to.bytes(own)?;
        let len = to.len();
        Image::read(into.get(..len)?).map(|_| len)
    }
}
fn part(at: &mut Cursor<'_>) -> Option<Part> {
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
        bytes: Stretch::new(head.from, head.len)?,
        lie: head.lie.lie()?,
    })
}

#[cfg(test)]
mod tests;

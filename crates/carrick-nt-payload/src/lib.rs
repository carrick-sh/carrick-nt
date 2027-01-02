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
use carrick_wire::{Cursor, MOST_BYTES, Writer, image::OwnerBytes, index, must, record, wrong};
use core::{iter, num::NonZeroU32};

/// The one part that only one launch has: what the program is told, at this address and so long. `None` if no program can have it there.
///
/// Bare: an address and a count of bytes, and this makes the types of them.
pub fn told_at(at: u64, len: usize) -> Option<(VaRange, Rights, Region)> {
    let start = UserVa::new(at).filter(|at| at.get().is_multiple_of(PAGE as u64))?;
    let pages = Pages(len.div_ceil(PAGE));
    let write = Rights {
        write: true,
        execute: false,
    };
    Some((VaRange { start, pages }, write, Region::Own))
}
/// What the file with the bytes of those parts is called in the image that all launches of a program share.
pub const PROGRAM: &str = "program";
/// What the program's own file is called there. Its first thread reads it, and by this name nobody else can. If there is none, all of the program is in its list of parts.
pub const FIRST: &str = "first";
/// The page in which every program reads the time (`KUSER_SHARED_DATA`). The kernel puts it there, so no part of a program can be there.
///
/// Bare: its address, which programs have in their code.
pub const CLOCK: u64 = 0x7ffe_0000;
/// Where a program finds the files that somebody has given it. It's a folder of the image, so nobody can get out of it to [`PROGRAM`].
pub const DRIVE: &str = "c";
/// The folder of the drive in which a program can make files and folders: `C:\t`. In the image it's an empty folder whose [`Kept::room`] is there, and the kernel puts one in memory in its
/// place.
pub const IN_MEMORY: &str = "t";

record! {
    /// [`Kept`], as the core has it. It only carries these bytes.
    ///
    /// Bare: as there, and 0 for nothing.
    struct Words {
        marks: u32,
        files: u32,
        bytes: u64,
        may_lack: u32,
        /// Always 0, so that it can mean something one day.
        nothing: u32,
    }
}
/// So many functions may the files of a program name that nobody has. Without any it doesn't start if one is missing.
///
/// **Whoever makes the image says it, and it holds for each program that comes from there,** whoever starts it. A program can't say it for another one.
///
/// Bare: a count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MayLack(pub u32);
/// How much there can be in the folder in memory. Whoever starts a program says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// Bare: a count of files and folders.
    pub files: NonZeroU32,
    /// The bytes of all files together, in whole pages of 4,096. Each file that has a byte takes at least one, and a long one takes some more for the list of its pages.
    ///
    /// Bare: a count of bytes.
    pub bytes: u64,
}
/// What we keep at a file or a folder, beside all that the core knows of it. A file of a drive in an image has nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// Its marks. 0 for something in an image, where nobody says any.
    ///
    /// Bare: bits, as a program reads them.
    pub marks: u32,
    /// How much there can be in the folder that comes in the place of this one. `None` if none comes.
    pub room: Option<Room>,
    /// At [`PROGRAM`], and nowhere else.
    pub may_lack: MayLack,
}
impl Kept {
    /// Somebody else may have written them, and any bytes mean something here.
    pub fn of(bytes: &OwnerBytes) -> Kept {
        let Words {
            marks,
            files,
            bytes,
            may_lack,
            nothing: _,
        } = bytes.read();
        let room = NonZeroU32::new(files).map(|files| Room { files, bytes });
        Kept {
            marks,
            room,
            may_lack: MayLack(may_lack),
        }
    }
}
impl From<Kept> for OwnerBytes {
    fn from(its: Kept) -> OwnerBytes {
        OwnerBytes::of(&Words {
            marks: its.marks,
            files: its.room.map_or(0, |room| room.files.get()),
            bytes: its.room.map_or(0, |room| room.bytes),
            may_lack: its.may_lack.0,
            nothing: 0,
        })
    }
}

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
        /// Always 0, so that it can mean something one day.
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
            _ => wrong!(AnUnknownWordIsKnown).then_some(Lie::InTheFile),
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
            _ => wrong!(AnUnknownWordIsKnown).then_some(Some(Region::Own)),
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
            _ if wrong!(AnUnknownWordIsKnown) => (false, false),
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
impl Start {
    /// What the head of a list says, and nobody has looked at its parts yet. `None`: [`Reading::new`] refuses it too.
    ///
    /// Bare: what lies in the program's memory.
    pub fn of(list: &[u8]) -> Option<Start> {
        Reading::new(list).map(|its| its.start)
    }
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
/// Looks through bytes that anybody may have written, some parts at a time, so that others get a turn in between. A host has written them, or a
/// program that starts another one. Nobody may change them meanwhile.
///
/// Refused is whatever is missing or left over, a place outside of a program's half, parts that aren't in rising order, each behind the one
/// before, one that lies at [`CLOCK`], a region that goes on somewhere else, a stretch that ends behind every number, a word that means nothing, and bytes of the launch that
/// don't belong to its parts one after the other. Also a list of more than [`Image::MOST_PARTS`] parts or [`Image::MOST_LEN`] bytes, and nobody
/// looks at a part of one of those.
///
/// **Whoever has been refused has no reader any more,** and only one that has seen all parts gives an image.
#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    start: Start,
    /// Bare: a count of parts.
    count: u64,
    /// Bare: a count of parts that nobody has looked at yet.
    left: u64,
    /// At the first part.
    parts: Cursor<'a>,
    /// At the next one.
    at: Cursor<'a>,
    /// Bare: the lowest address that the next part may have.
    free: u64,
    /// Bare: so many of the launch's own bytes belong to a part already.
    own: u64,
}
impl<'a> Reading<'a> {
    /// Bare: the bytes, and this makes the type of them.
    pub fn new(from: &'a [u8]) -> Option<Reading<'a>> {
        if from.len() > Image::MOST_LEN && !wrong!(AListIsAsLongAsItLikes) {
            return None;
        }
        let mut at = Cursor::new(from);
        let head: Head = at.take()?;
        if head.parts > Image::MOST_PARTS && !wrong!(AListIsAsLongAsItSays) {
            return None;
        }
        let place = |at| UserVa::new(at).or(wrong!(ItBeginsAnywhere).then_some(UserVa::LOWEST));
        let start = Start {
            pc: place(head.pc)?,
            sp: place(head.sp)?,
            entry: place(head.entry)?,
            thread: place(head.thread)?,
            exceptions: place(head.exceptions)?,
        };
        Some(Reading {
            start,
            count: head.parts,
            left: head.parts,
            parts: at,
            at,
            free: UserVa::LOWEST.get(),
            own: 0,
        })
    }
    /// Looks at so many more, or at all that are left.
    ///
    /// Bare: a count of parts.
    pub fn goes_on(mut self, most: u64) -> Option<Read<'a>> {
        for _ in 0..self.left.min(most) {
            self.next_one()?
        }
        self.left = self.left.saturating_sub(most);
        if self.left > 0 {
            return Some(Read::More(self));
        }
        self.ends().map(Read::All)
    }
    fn next_one(&mut self) -> Option<()> {
        let is_first = self.at.rest().len() == self.parts.rest().len();
        let Part {
            pages,
            begins,
            bytes,
            lie,
            ..
        } = part(&mut self.at)?;
        if pages.start.get() < self.free && !wrong!(PartsMayOverlap) {
            return None;
        }
        let has_the_clock = pages.start.get() <= CLOCK && CLOCK < pages.end();
        if has_the_clock && !wrong!(APartLiesOnTheClock) {
            return None;
        }
        let goes_on = begins.is_none();
        let has_begun = !is_first || wrong!(TheFirstPartGoesOn);
        if goes_on && (!has_begun || pages.start.get() != self.free) && !wrong!(ARegionHasHoles) {
            return None;
        }
        self.free = pages.end();
        if lie == Lie::InTheLaunch {
            if bytes.from != self.own && !wrong!(PartsShareTheirBytes) {
                return None;
            }
            self.own = self.own.checked_add(bytes.len)?
        }
        Some(())
    }
    /// It has seen all parts, and behind them there are the launch's own bytes, and no others.
    fn ends(self) -> Option<Image<'a>> {
        let there = self.at.rest().len() as u64;
        let all = there == self.own || there > self.own && wrong!(LeftOverPasses);
        all.then_some(Image {
            start: self.start,
            count: self.count,
            parts: self.parts,
            own: self.at,
        })
    }
}
/// What [`Reading::goes_on`] has come to.
#[derive(Clone, Copy, Debug)]
pub enum Read<'a> {
    /// There are more parts.
    More(Reading<'a>),
    /// That was all, and it's a program.
    All(Image<'a>),
}
impl<'a> Image<'a> {
    /// The longest list, with all that a launch brings along: as much as a host may send.
    ///
    /// Bare: a count of bytes.
    pub const MOST_LEN: usize = MOST_BYTES as usize;
    /// A program can bring 256 libraries along. An ordinary one has fewer than ten parts, so all of them fit. A file can have 96 sections with a hole behind
    /// each, and 256 of that kind don't.
    ///
    /// Bare: a count of parts.
    pub const MOST_PARTS: u64 = 4096;
    /// All of it at once, for whoever has nobody waiting. [`Reading`] says what is refused.
    ///
    /// Whether the program can run, only the program finds out.
    ///
    /// Bare: as there.
    pub fn read(from: &'a [u8]) -> Option<Image<'a>> {
        match Reading::new(from)?.goes_on(u64::MAX)? {
            Read::All(image) => Some(image),
            // Nobody has so many parts.
            Read::More(_) => None,
        }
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
    /// Whether a file that is so long has the bytes of all parts that lie there. All of them together have no more than the file: each byte of a
    /// program is in one place, and a list that names some again and again would be work without a limit.
    pub fn is_in(&self, file: FileLen) -> bool {
        let mut left = file.0;
        for part in self.parts().filter(|part| part.lie == Lie::InTheFile) {
            if !part.bytes.is_in(file) {
                return false;
            }
            match left.checked_sub(part.bytes.len()) {
                Some(less) => left = less,
                None if wrong!(AFilesBytesComeAgain) => {}
                None => return false,
            }
        }
        true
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
        let count = u64::try_from(parts.len()).ok()?;
        write_all(start, count, parts.iter().copied(), own, into)
    }
    /// How many bytes [`write_with`](Image::write_with) needs.
    ///
    /// Bare: the bytes of the new part, and a count of bytes.
    pub fn len_with(&self, own: &[u8]) -> Option<usize> {
        let parts = index(self.count).checked_add(1)?;
        let parts = parts.checked_mul(size_of::<PartHead>())?;
        parts.checked_add(size_of::<Head>())?.checked_add(own.len())
    }
    /// The same program for one more launch, which has this part for itself. As [`write`](Image::write), and `None` too if this image has bytes of a
    /// launch already.
    ///
    /// Bare: as there.
    pub fn write_with(
        &self,
        (pages, rights, region): (VaRange, Rights, Region),
        own: &[u8],
        into: &mut [u8],
    ) -> Option<usize> {
        let more = Part {
            pages,
            rights: Some(rights),
            begins: Some(region),
            bytes: Stretch::new(0, u64::try_from(own.len()).ok()?)?,
            lie: Lie::InTheLaunch,
        };
        let is_before = |part: &Part| part.pages.start < pages.start;
        let before = self.parts().take_while(is_before);
        let behind = self.parts().skip_while(is_before);
        let all = before.chain(iter::once(more)).chain(behind);
        let count = self.count.checked_add(1)?;
        self.own
            .rest()
            .is_empty()
            .then(|| write_all(self.start, count, all, own, into))?
    }
}
/// Bare: as for [`Image::write`], and a count of parts.
fn write_all(
    start: Start,
    count: u64,
    parts: impl Iterator<Item = Part>,
    own: &[u8],
    into: &mut [u8],
) -> Option<usize> {
    let mut to = Writer::new(into);
    to.put(&Head {
        pc: start.pc.get(),
        sp: start.sp.get(),
        entry: start.entry.get(),
        thread: start.thread.get(),
        exceptions: start.exceptions.get(),
        parts: count,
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
fn part(at: &mut Cursor<'_>) -> Option<Part> {
    let head: PartHead = at.take()?;
    if head.nothing != 0 && !wrong!(NobodysWordPasses) {
        return None;
    }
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

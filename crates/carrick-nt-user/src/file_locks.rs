//! Who has a part of a file locked, and who may use it then (`file_locks.json`).
//!
//! | Somebody wants to | and is in the way of |
//! |---|---|
//! | share a part | whoever else has some of it alone |
//! | have it alone | whoever has some of it, also by the very same handle |
//! | read there | whoever else has some of it alone |
//! | write there | whoever else has some of it alone, and everybody who shares some of it, also by the very same handle |
//!
//! **A lock belongs to an open of the file and to a program.** So a copy of the handle in the same program is as good as the handle, and a child that has got it from its parent is somebody else.
//!
//! **Locks say nothing about memory, nor about the file's length or its name.** Whoever has the file in memory writes there, and anybody may cut it, empty it, call it something else or delete it.
//!
//! **Nobody waits here.** What is taken is a no, and whoever asks decides what to do with that.
//!
//! # How long a hold takes
//!
//! The locks of a file lie in blocks of [16](IN_A_BLOCK), and a new block comes only if all others are full. So a file has as many blocks as its locks fill when they are at their most, and a look goes
//! past all of them. That's why there is a [limit](MOST_OF_A_FILE) for each file. Windows has none that anybody has found with 5,000 (`docs/windows.md`).
use crate::open_names::{OpenNr, Records, TheFile};
use carrick_nt_abi::NtStatus;
use carrick_wire::{must, wrong};

#[cfg(test)]
mod tests;

/// So many locks can a file have. One look goes past all of them.
///
/// Bare: a count.
pub const MOST_OF_A_FILE: u32 = 1_024;
/// So many can all files of a container have together.
///
/// Bare: a count.
pub const MOST_OF_A_CONTAINER: u32 = 4_096;
/// Bare: a count of locks.
pub const IN_A_BLOCK: usize = 16;

/// A part of a file, also behind its end.
///
/// Bare: its first byte, and a count of bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    first: u64,
    len: u64,
}
impl Part {
    /// As a program says it. Its last byte has to have a number.
    ///
    /// Bare: as above.
    pub fn new(first: u64, len: u64) -> Result<Part, NtStatus> {
        let last = first.checked_add(len.saturating_sub(1));
        last.map(|_| Part { first, len })
            .ok_or(NtStatus::STATUS_INVALID_LOCK_RANGE)
    }
    /// Where a read or a write goes. `None` if it moves no byte: then nobody is in its way.
    ///
    /// Bare: as above.
    pub fn moved(first: u64, len: usize) -> Option<Part> {
        let last = u64::MAX.saturating_sub(first);
        let len = u64::try_from(len).unwrap_or(u64::MAX).min(last);
        (len > 0).then_some(Part { first, len })
    }
    /// A part without a byte is in the way of one that goes on around it, and of no other.
    fn meets(self, other: Part) -> bool {
        // The last end is one further than any number of 64 bits.
        let end = |its: Part| u128::from(its.first).saturating_add(its.len.into());
        u128::from(self.first) < end(other) && u128::from(other.first) < end(self)
    }
}
/// Whether somebody has a part for himself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// Others may share it.
    Shared,
    /// Nobody else may have any of it.
    Alone,
}
/// What is done with the bytes of a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uses {
    /// They are read.
    Reads,
    /// They are written.
    Writes,
}
/// A program, as the kernel knows it. No two that run have the same one.
///
/// Bare: the kernel's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TheProgram(pub u32);
/// Whose a lock is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Whose {
    /// All handles that are copies of each other have the same one.
    pub open: OpenNr,
    /// The program that has asked.
    pub program: TheProgram,
}
impl Whose {
    fn is(self, other: Whose) -> bool {
        self.open == other.open
            && (self.program == other.program || wrong!(AChildHasItsParentsLocks))
    }
}
/// Who lets go of all that it has in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaves {
    /// The last handle of an open has gone, whichever program had it.
    TheOpen(OpenNr),
    /// A program ends, and another one may have the open too.
    TheProgram(Whose),
}
impl Leaves {
    fn has(self, whose: Whose) -> bool {
        match self {
            Leaves::TheOpen(open) => whose.open == open,
            Leaves::TheProgram(its) => whose.is(its),
        }
    }
}
/// One lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lock {
    /// What is locked.
    pub part: Part,
    /// For whom it's locked.
    pub holds: Holds,
    /// Who may unlock it.
    pub whose: Whose,
}
impl Lock {
    /// Whether another one can't come beside this one.
    fn keeps_out(&self, new: &Lock) -> bool {
        let same = self.whose.is(new.whose);
        let bears = match (self.holds, new.holds) {
            (Holds::Shared, Holds::Shared) => true,
            (Holds::Alone, Holds::Shared) => same,
            (Holds::Shared | Holds::Alone, Holds::Alone) => !same && wrong!(ASecondHandleGetsIn),
        };
        self.part.meets(new.part) && !bears
    }
    /// Whether somebody can't read or write there. `whose` is `None` for somebody whose last handle has gone meanwhile.
    fn stops(&self, whose: Option<Whose>, uses: Uses) -> bool {
        match (self.holds, uses) {
            (Holds::Shared, Uses::Reads) => false,
            (Holds::Shared, Uses::Writes) => !wrong!(ASharedPartIsWritten),
            (Holds::Alone, Uses::Reads | Uses::Writes) => {
                !whose.is_some_and(|its| its.is(self.whose))
            }
        }
    }
}

/// Some locks of a file.
#[derive(Debug)]
pub struct Block([Option<Lock>; IN_A_BLOCK]);
impl Block {
    const EMPTY: Block = Block([None; IN_A_BLOCK]);
    fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }
}
/// Where a block lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockKey {
    file: TheFile,
    /// A file's newest block has the highest one.
    nr: u64,
}
impl BlockKey {
    fn first(file: TheFile) -> BlockKey {
        BlockKey { file, nr: 0 }
    }
    fn next(self) -> BlockKey {
        BlockKey {
            // Nobody asks so often.
            nr: self.nr.saturating_add(1),
            ..self
        }
    }
}
/// A block that nobody needs any more. It's dropped after the hold.
pub type Left<R> = <R as Records<BlockKey, Block>>::Left;

/// The locks of all files of a container.
pub struct FileLocks<R> {
    blocks: R,
    /// Bare: a count of locks.
    there: u32,
}
impl<R: Records<BlockKey, Block>> FileLocks<R> {
    /// Nobody has a lock. `blocks` has nothing in it.
    pub fn none(blocks: R) -> FileLocks<R> {
        FileLocks { blocks, there: 0 }
    }
    /// Nobody has one.
    pub fn is_empty(&self) -> bool {
        self.there == 0
    }
    /// The next block of this file, from that one on.
    fn block(&self, from: BlockKey) -> Option<(BlockKey, &Block)> {
        let (key, block) = self.blocks.starting_at(&from)?;
        (key.file == from.file).then_some((*key, block))
    }
    /// The first lock for which `is` is true, and where it is.
    fn finds(&self, file: TheFile, mut is: impl FnMut(&Lock) -> bool) -> Option<(BlockKey, usize)> {
        let mut from = BlockKey::first(file);
        while let Some((key, block)) = self.block(from) {
            let there = |its: &Option<Lock>| its.as_ref().is_some_and(&mut is);
            if let Some(nth) = block.0.iter().position(there) {
                return Some((key, nth));
            }
            from = key.next()
        }
        None
    }
    /// One more lock, or why not. What is left of the `room` isn't needed.
    pub fn comes(
        &mut self,
        file: TheFile,
        new: Lock,
        room: &mut Option<R::Room>,
    ) -> Result<(), NtStatus> {
        let (mut from, mut count, mut free) = (BlockKey::first(file), 0u32, None);
        while let Some((key, block)) = self.block(from) {
            for (nth, its) in block.0.iter().enumerate() {
                match its {
                    Some(its) if its.keeps_out(&new) => {
                        return Err(NtStatus::STATUS_LOCK_NOT_GRANTED);
                    }
                    Some(_) => count = count.saturating_add(1),
                    None => free = free.or(Some((key, nth))),
                }
            }
            from = key.next()
        }
        let is_full = count >= MOST_OF_A_FILE || self.there >= MOST_OF_A_CONTAINER;
        if is_full && !wrong!(ALockCountsForNobody) {
            return Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        }
        let (key, nth) = free.unwrap_or_else(|| {
            let room = must(room.take(), "each lock brings its room");
            self.blocks.put(room, from, Block::EMPTY);
            (from, 0)
        });
        let block = self.blocks.find(&key);
        let place = block.and_then(|block| block.0.get_mut(nth));
        *must(place, "a free place was there just now") = Some(new);
        self.there = self.there.saturating_add(1);
        Ok(())
    }
    /// An unlock. It has to name the very part. If it's locked twice, the one that is [alone](Holds::Alone) goes first. `gone` is for a block that nobody needs then.
    pub fn goes(
        &mut self,
        file: TheFile,
        part: Part,
        whose: Whose,
        gone: &mut Option<Left<R>>,
    ) -> Result<(), NtStatus> {
        let is = |its: &Lock| {
            let same_part =
                its.part == part || wrong!(HalfAnUnlockIsEnough) && its.part.meets(part);
            same_part && its.whose.is(whose)
        };
        let alone = self.finds(file, |its| is(its) && its.holds == Holds::Alone);
        let alone = alone.filter(|_| !wrong!(TheSharedOneGoesFirst));
        let found = alone.or_else(|| self.finds(file, is));
        let (key, nth) = found.ok_or(NtStatus::STATUS_RANGE_NOT_LOCKED)?;
        *gone = self.clears(key, |at, _| at == nth);
        Ok(())
    }
    /// These locks of a block go, and the block with the last one.
    fn clears(&mut self, key: BlockKey, is: impl Fn(usize, &Lock) -> bool) -> Option<Left<R>> {
        let block = self.blocks.find(&key)?;
        for (nth, place) in block.0.iter_mut().enumerate() {
            if place.as_ref().is_some_and(|its| is(nth, its)) {
                *place = None;
                self.there = self.there.saturating_sub(1)
            }
        }
        let is_empty = block.is_empty();
        is_empty.then(|| self.blocks.take(&key)).flatten()
    }
    /// Whether these bytes may be read or written now.
    pub fn may(
        &self,
        file: TheFile,
        part: Option<Part>,
        (whose, uses): (Option<Whose>, Uses),
    ) -> Result<(), NtStatus> {
        let Some(part) = part else { return Ok(()) };
        if uses == Uses::Writes && wrong!(AWriteAsksForNoLock) {
            return Ok(());
        }
        match self.finds(file, |its| its.stops(whose, uses) && its.part.meets(part)) {
            None => Ok(()),
            Some(_) => Err(NtStatus::STATUS_FILE_LOCK_CONFLICT),
        }
    }
    /// One block further on the way through all locks of a file, for somebody who lets go of his. One hold for each, so that a file with many locks holds nobody up. It's over if this is `None`.
    pub fn leaves(&mut self, who: Leaves, from: NextBlock) -> Option<(NextBlock, Option<Left<R>>)> {
        let (key, _) = self.block(from.0)?;
        let gone = self.clears(key, |_, its| who.has(its.whose));
        Some((NextBlock(key.next()), gone))
    }
}
/// How far somebody has come who [leaves](FileLocks::leaves).
#[derive(Clone, Copy, Debug)]
pub struct NextBlock(BlockKey);
impl NextBlock {
    /// At the beginning.
    pub fn of(file: TheFile) -> NextBlock {
        NextBlock(BlockKey::first(file))
    }
}

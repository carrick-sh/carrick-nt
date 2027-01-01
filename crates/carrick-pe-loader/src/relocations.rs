//! Clean-room PE Base Relocation (.reloc) Engine.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.6:
//! "The .reloc Section (Image Only)".

use crate::error::RelocationError;
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_BASERELOC};
use carrick_nt_abi::{Part, Rva};
use carrick_wire::{laid_out, record, wrong, Cursor};

record! {
    /// On-disk `IMAGE_BASE_RELOCATION` block header (8 bytes).
    struct RawRelocationBlockHeader {
        page_rva: Rva,
        size_of_block: u32,
    }
}
const _: () = laid_out(size_of::<RawRelocationBlockHeader>() == 8);

/// All places of a program that have to be changed if it lies somewhere else. It's the table in the file and not a list: a program can
/// have any number of them, and they are needed once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocations<'f> {
    at: Rva,
    table: &'f [u8],
    /// So many zeros follow in memory that the file doesn't have. They can only fill up a block.
    zeros: usize,
}
/// Where a table of [`Relocations`] lies, for a file whose bytes are in their places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TableLies {
    at: Rva,
    len: usize,
    zeros: usize,
}
impl TableLies {
    /// Bare: a count of bytes, from where the file begins to behind the table.
    pub(crate) fn end(self) -> usize {
        (self.at.0 as usize).saturating_add(self.len)
    }
    /// What lies before the table, the table, and what lies behind it.
    ///
    /// Bare: all of the file, as it lies in memory.
    pub(crate) fn divides(
        self,
        memory: &mut [u8],
    ) -> Option<(&mut [u8], Relocations<'_>, &mut [u8])> {
        let (before, rest) = memory.split_at_mut_checked(self.at.0 as usize)?;
        let (table, behind) = rest.split_at_mut_checked(self.len)?;
        let list = Relocations {
            at: self.at,
            table,
            zeros: self.zeros,
        };
        Some((before, list, behind))
    }
}
impl<'f> Relocations<'f> {
    pub(crate) fn lies(&self) -> TableLies {
        let Relocations { at, table, zeros } = *self;
        let len = table.len();
        TableLies { at, len, zeros }
    }
    /// For a program that lies where it wants to. Nobody looks into the table then, not even whether it's a good one (`image_rules.json`).
    pub(crate) const NONE: Relocations<'static> = Relocations {
        at: Rva(0),
        table: &[],
        zeros: 0,
    };
    /// Finds the table and goes through it once, so that nobody maps a program and finds only then that its table is wrong.
    pub(crate) fn of(headers: &PeHeaders, file: &'f [u8]) -> Result<Self, RelocationError> {
        let nothing = Relocations::NONE;
        let Some(its) = headers.data_directory(IMAGE_DIRECTORY_ENTRY_BASERELOC) else {
            return Ok(nothing);
        };
        if !its.is_present() {
            return Ok(nothing);
        }
        let at = its.virtual_address;
        let parts = headers.parts(file);
        let (table, zeros) = Part::find(&parts, at)
            .and_then(|bytes| bytes.with_zeros(its.size as usize))
            .ok_or(RelocationError::DirectoryOutOfBounds {
                rva: at,
                size: its.size,
            })?;
        let all = Relocations { at, table, zeros };
        // The heads are the first part. Windows changes nothing there.
        let sections = if wrong!(ThePlaceIsInTheHeads) {
            &parts[..]
        } else {
            parts.get(1..).unwrap_or_default()
        };
        for place in all.iter() {
            let target_rva = place?;
            // All 8 bytes lie in one part of the program.
            let word: Option<u64> = Part::find(sections, target_rva).and_then(|mut its| its.take());
            // It may not change the table that says so: whoever reads that as it lies in memory would read something else from then on.
            let end = (target_rva.0 as usize).saturating_add(size_of::<u64>());
            let is_before = end <= at.0 as usize;
            let is_apart = is_before || target_rva.0 as usize >= all.lies().end();
            word.filter(|_| is_apart || wrong!(ATableChangesItself))
                .ok_or(RelocationError::RelocationTargetOutOfBounds { target_rva })?;
        }
        Ok(all)
    }
    /// The place of each address of 64 bits that has to be changed, in the order of the table. Nothing follows what is wrong.
    pub fn iter(&self) -> Places<'f> {
        Places {
            at: self.at,
            table: Cursor::new(self.table),
            zeros: self.zeros,
            page: Rva(0),
            entries: Cursor::new(&[]),
        }
    }
}

/// Goes through a table of [`Relocations`].
#[derive(Debug)]
pub struct Places<'f> {
    at: Rva,
    table: Cursor<'f>,
    zeros: usize,
    page: Rva,
    entries: Cursor<'f>,
}
impl Places<'_> {
    /// Goes on to the next page. There is none behind the last one. A block without a size is an error, also if only zeros follow
    /// (`image_rules.json`, "an empty block behind the relocations").
    fn next_page(&mut self) -> Result<bool, RelocationError> {
        let in_file = self.table.rest().len();
        let remaining = in_file.saturating_add(self.zeros);
        if remaining == 0
            || (wrong!(ZerosEndTheTable) && self.table.rest().iter().all(|it| *it == 0))
        {
            return Ok(false);
        }
        let head: RawRelocationBlockHeader = self
            .table
            .take()
            .ok_or(RelocationError::InvalidBlockHeader { rva: self.at })?;
        let block_size = head.size_of_block;
        let its = (block_size as usize)
            .checked_sub(size_of::<RawRelocationBlockHeader>())
            .filter(|its| its.is_multiple_of(size_of::<u16>()))
            .ok_or(RelocationError::BlockSizeTooSmall(block_size))?;
        let left = self.table.rest().len();
        // An entry of zeros is there to fill a block, so those that only memory has say nothing.
        let zeros = its.saturating_sub(left);
        let its = self
            .table
            .bytes(its.min(left))
            .zip(self.zeros.checked_sub(zeros));
        let (its, zeros) = its.ok_or(RelocationError::BlockExceedsDirectory {
            block_size,
            remaining,
        })?;
        self.zeros = zeros;
        self.page = head.page_rva;
        self.entries = Cursor::new(its);
        Ok(true)
    }
    fn next_place(&mut self) -> Result<Option<Rva>, RelocationError> {
        loop {
            let Some(entry) = self.entries.take::<u16>() else {
                if self.next_page()? {
                    continue;
                }
                return Ok(None);
            };
            let page_rva = self.page;
            let offset = entry & 0xfff;
            // PE specification, "Base Relocation Types".
            match (entry >> 12) as u8 {
                // IMAGE_REL_BASED_ABSOLUTE only fills up.
                0 => {}
                // IMAGE_REL_BASED_DIR64, an address of 64 bits.
                10 => {
                    let target = page_rva.behind(offset.into());
                    let target_rva = page_rva;
                    let none = RelocationError::RelocationTargetOutOfBounds { target_rva };
                    // An address may lie on two pages (`late_ends.json`). A block has only the page where it begins.
                    if wrong!(AnAddressEndsWithItsPage) && offset > 4096 - 8 {
                        return Err(none);
                    }
                    return target.map(Some).ok_or(none);
                }
                other => return Err(RelocationError::UnsupportedRelocationType(other)),
            }
        }
    }
}
impl Iterator for Places<'_> {
    type Item = Result<Rva, RelocationError>;
    fn next(&mut self) -> Option<Self::Item> {
        let next = self.next_place().transpose();
        if matches!(next, Some(Err(_))) {
            (self.table, self.zeros, self.entries) = (Cursor::new(&[]), 0, Cursor::new(&[]))
        }
        next
    }
}

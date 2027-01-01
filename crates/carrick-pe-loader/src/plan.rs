//! Typed memory mapping plan representation.
//!
//! Replaces raw u64s with typed VirtualAddress, VirtualRange, FileRange,
//! PageProtection, and structured regions, import bindings, and relocations.
//!
//! Conforms to Microsoft PE and COFF Specification (Rev 11.0) Section 4 (Section Table)
//! and Section 3.4 (Optional Header).

use crate::error::MappingError;
use crate::headers::{IMAGE_SCN_MEM_EXECUTE, IMAGE_SCN_MEM_READ, IMAGE_SCN_MEM_WRITE};
use crate::relocations::{Relocations, TableLies};
use crate::tls::TlsDirectoryInfo;
use alloc::string::String;
use alloc::vec::Vec;
use carrick_nt_abi::Rva;
use carrick_wire::{wrong, Cursor, Writer};
use core::fmt;

/// Strongly typed guest virtual address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct VirtualAddress(pub u64);

impl VirtualAddress {
    /// Zero virtual address.
    pub const NULL: Self = Self(0);

    /// Creates a new VirtualAddress.
    #[inline]
    pub const fn new(val: u64) -> Self {
        Self(val)
    }

    /// Returns the underlying u64 value.
    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Checked addition with a u64 offset.
    #[inline]
    pub fn checked_add(self, offset: u64) -> Option<Self> {
        self.0.checked_add(offset).map(Self)
    }

    /// Where a place in an image is, if the image begins at this address.
    #[inline]
    pub fn place(self, Rva(at): Rva) -> Option<Self> {
        self.checked_add(at.into())
    }

    /// Adds a signed delta to this address.
    #[inline]
    pub fn offset(self, delta: i64) -> Option<Self> {
        self.0.checked_add_signed(delta).map(Self)
    }

    /// Aligns this address up to the specified power-of-two alignment.
    #[inline]
    pub fn align_up(self, alignment: u64) -> Self {
        let Some(mask) = alignment.checked_sub(1) else {
            return self;
        };
        Self((self.0.saturating_add(mask)) & !mask)
    }

    /// Checks if this address is aligned to the specified power-of-two alignment.
    #[inline]
    pub fn is_aligned(self, alignment: u64) -> bool {
        alignment
            .checked_sub(1)
            .is_none_or(|mask| (self.0 & mask) == 0)
    }
}

impl fmt::Debug for VirtualAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VA({:#018x})", self.0)
    }
}

impl fmt::Display for VirtualAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#018x}", self.0)
    }
}

/// A contiguous half-open virtual address range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualRange {
    /// Beginning of the virtual range.
    pub start: VirtualAddress,
    /// Non-inclusive end of the virtual range.
    pub end: VirtualAddress,
}

impl VirtualRange {
    /// Constructs a virtual range from start and end.
    pub fn new(start: VirtualAddress, end: VirtualAddress) -> Result<Self, MappingError> {
        if start > end {
            return Err(MappingError::RegionOutOfBounds {
                name: String::from("<invalid>"),
                va: start.as_u64(),
                size: 0,
            });
        }
        Ok(Self { start, end })
    }

    /// Constructs a virtual range from start and size.
    pub fn from_start_size(start: VirtualAddress, size: u64) -> Result<Self, MappingError> {
        let end = start
            .checked_add(size)
            .ok_or(MappingError::RegionOutOfBounds {
                name: String::from("<overflow>"),
                va: start.as_u64(),
                size,
            })?;
        Ok(Self { start, end })
    }

    /// Returns the length in bytes of the virtual range.
    #[inline]
    pub fn len(&self) -> u64 {
        self.end.as_u64().saturating_sub(self.start.as_u64())
    }

    /// Returns true if the range length is 0.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Returns true if the address is within `[start, end)`.
    #[inline]
    pub fn contains(&self, va: VirtualAddress) -> bool {
        va >= self.start && va < self.end
    }

    /// Returns true if this range overlaps with another.
    #[inline]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

/// A byte span in the source image file `[offset, offset + size)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRange {
    /// File offset from start of image file.
    pub offset: u64,
    /// Size of the raw data in bytes.
    pub size: u64,
}

impl FileRange {
    /// Creates a new FileRange.
    #[inline]
    pub fn new(offset: u64, size: u64) -> Self {
        Self { offset, size }
    }

    /// Reads this file range as a byte slice from file data.
    pub fn as_slice<'a>(&self, bytes: &'a [u8]) -> Option<&'a [u8]> {
        let start = usize::try_from(self.offset).ok()?;
        let end = start.checked_add(usize::try_from(self.size).ok()?)?;
        bytes.get(start..end)
    }
}

/// Typed page protection attributes.
///
/// Derived from Section Characteristics per Microsoft PE Specification Section 4.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageProtection {
    /// Read-only pages (e.g. PE headers, .rdata, .pdata, .reloc).
    ReadOnly,
    /// Read-write pages (e.g. .data, .bss).
    ReadWrite,
    /// Read-execute pages (e.g. .text code section).
    ReadExecute,
    /// Execute-read-write pages.
    ExecuteReadWrite,
    /// No access / guard page.
    NoAccess,
}

impl PageProtection {
    /// Derives PageProtection from PE section characteristics flags.
    ///
    /// Microsoft PE and COFF Specification (Rev 11.0) Section 4.1:
    /// - IMAGE_SCN_MEM_EXECUTE (0x20000000)
    /// - IMAGE_SCN_MEM_READ (0x40000000)
    /// - IMAGE_SCN_MEM_WRITE (0x80000000)
    pub fn from_characteristics(chars: u32) -> Self {
        let r = (chars & IMAGE_SCN_MEM_READ) != 0;
        let w = (chars & IMAGE_SCN_MEM_WRITE) != 0;
        let x = (chars & IMAGE_SCN_MEM_EXECUTE) != 0;

        match (r, w, x) {
            (true, true, true) => PageProtection::ExecuteReadWrite,
            (true, false, true) => PageProtection::ReadExecute,
            (true, true, false) => PageProtection::ReadWrite,
            (true, false, false) => PageProtection::ReadOnly,
            (false, true, false) => PageProtection::ReadWrite,
            (false, false, true) => PageProtection::ReadExecute,
            _ => PageProtection::NoAccess,
        }
    }

    /// Returns true if the page is readable.
    #[inline]
    pub fn is_readable(&self) -> bool {
        matches!(
            self,
            Self::ReadOnly | Self::ReadWrite | Self::ReadExecute | Self::ExecuteReadWrite
        )
    }

    /// Returns true if the page is writable.
    #[inline]
    pub fn is_writable(&self) -> bool {
        matches!(self, Self::ReadWrite | Self::ExecuteReadWrite)
    }

    /// Returns true if the page is executable.
    #[inline]
    pub fn is_executable(&self) -> bool {
        matches!(self, Self::ReadExecute | Self::ExecuteReadWrite)
    }
}

/// A planned memory region to be mapped into the address space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedRegion {
    /// Section name (e.g. "headers", ".text", ".rdata", ".data").
    pub name: String,
    /// Virtual address range reserved/committed for this region.
    pub virtual_range: VirtualRange,
    /// Source file range to copy into the beginning of the virtual range.
    pub file_range: Option<FileRange>,
    /// Number of bytes following the raw file data that must be zero-filled (.bss).
    pub zero_fill_len: u64,
    /// Memory protection required for these pages.
    pub protection: PageProtection,
}

/// A resolved import entry to be written to the Import Address Table (IAT).
///
/// Microsoft PE and COFF Specification (Rev 11.0) Section 6.4: The .idata Section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportBinding {
    /// RVA within the image of the IAT slot.
    pub iat_rva: Rva,
    /// Virtual address within the mapped image of the IAT slot.
    pub iat_va: VirtualAddress,
    /// Resolved target virtual address of the exported function.
    pub resolved_va: VirtualAddress,
}

/// Complete typed mapping plan for an executable PE image.
///
/// Can be verifiedVM-free, and later executed by Carrick CPL0 kernel seams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingPlan<'f> {
    /// Actual base virtual address where the image is planned to be mapped.
    pub image_base: VirtualAddress,
    /// Preferred ImageBase declared in the PE optional header.
    pub preferred_image_base: VirtualAddress,
    /// Absolute virtual address of the entry point.
    pub entry_point: VirtualAddress,
    /// Total virtual memory span in bytes (`OptionalHeader.SizeOfImage`).
    pub total_virtual_size: u64,
    /// Ordered list of mapped memory regions (headers + sections).
    pub regions: Vec<MappedRegion>,
    /// List of resolved import bindings to be written into the IAT.
    pub import_bindings: Vec<ImportBinding>,
    /// The places to change if the program doesn't lie where it wants to be. They are read from the file.
    pub relocations: Relocations<'f>,
    /// Thread Local Storage configuration if present.
    pub tls: Option<TlsDirectoryInfo>,
}

impl MappingPlan<'_> {
    /// Applies the mapping plan into a contiguous target memory buffer.
    ///
    /// This simulates Carrick guest memory initialization in host unit tests:
    /// 1. Verifies buffer size >= total_virtual_size.
    /// 2. Copies headers and each section's raw data.
    /// 3. Zeroes any uninitialized BSS spans.
    /// 4. Applies all base relocation fixups.
    /// 5. Writes resolved import addresses into their IAT slots.
    pub fn apply_to_buffer(
        &self,
        file_bytes: &[u8],
        target: &mut [u8],
    ) -> Result<(), MappingError> {
        let target_len = target.len();
        let too_small = |required| MappingError::BufferTooSmall {
            required,
            actual: target_len,
        };
        let req_len = usize::try_from(self.total_virtual_size).unwrap_or(usize::MAX);

        // Initialize target with zeros
        target.get_mut(..req_len).ok_or(too_small(req_len))?.fill(0);

        // Copy regions
        for region in &self.regions {
            let out_of_bounds = || MappingError::RegionOutOfBounds {
                name: region.name.clone(),
                va: region.virtual_range.start.as_u64(),
                size: region.virtual_range.len(),
            };
            if let Some(file_range) = region.file_range {
                if file_range.size > 0 {
                    let src = file_range.as_slice(file_bytes).ok_or_else(|| {
                        MappingError::RawDataExceedsFile {
                            name: region.name.clone(),
                            offset: file_range.offset,
                            size: file_range.size,
                            file_len: file_bytes.len(),
                        }
                    })?;
                    // What a section has in the file beyond its own pages belongs to nobody.
                    let len = usize::try_from(region.virtual_range.len()).unwrap_or(usize::MAX);
                    let src = src.get(..len).unwrap_or(src);
                    let start = region.virtual_range.start.as_u64();
                    let to = start
                        .checked_sub(self.image_base.as_u64())
                        .and_then(|at| usize::try_from(at).ok())
                        .and_then(|at| target.get_mut(at..)?.get_mut(..src.len()))
                        .ok_or_else(out_of_bounds)?;
                    to.copy_from_slice(src);
                }
            }
        }

        // Each place gets the distance added, as the table is read.
        let distance = self.distance();
        for place in self.relocations.iter() {
            let offset = place.map_err(MappingError::Relocation)?.0 as usize;
            let too_small = || too_small(offset.saturating_add(size_of::<u64>()));
            let its = target.get_mut(offset..);
            its.and_then(|its| moves(its, distance))
                .ok_or_else(too_small)?
        }
        self.writes_addresses(target)
    }
    /// Writes each function's address where the program looks for it.
    fn writes_addresses(&self, target: &mut [u8]) -> Result<(), MappingError> {
        let actual = target.len();
        for import in &self.import_bindings {
            let offset = import.iat_rva.0 as usize;
            let resolved = import.resolved_va.as_u64();
            let dst = target.get_mut(offset..);
            dst.and_then(|dst| Writer::new(dst).put(&resolved)).ok_or(
                MappingError::BufferTooSmall {
                    required: offset.saturating_add(size_of::<u64>()),
                    actual,
                },
            )?
        }
        Ok(())
    }
    /// For a file whose bytes lie in their places already: all that had to be read has been read, and only the list of relocations is read once more, as its places are changed. This lets go
    /// of the bytes, so that somebody can change them.
    pub fn lets_go(self) -> InPlace {
        let table = self.relocations.lies();
        let MappingPlan {
            image_base,
            preferred_image_base,
            entry_point,
            total_virtual_size,
            regions,
            import_bindings,
            tls,
            relocations: _,
        } = self;
        let plan = MappingPlan {
            image_base,
            preferred_image_base,
            entry_point,
            total_virtual_size,
            regions,
            import_bindings,
            tls,
            relocations: Relocations::NONE,
        };
        InPlace { plan, table }
    }

    /// How far the program is from where it wants to be. That can be more than a signed number says, and less than nothing. Only the sum
    /// counts, and it comes out right all the same.
    fn distance(&self) -> u64 {
        let [is, wanted] = [self.image_base, self.preferred_image_base].map(|at| at.as_u64());
        if wrong!(TheDistanceFits) {
            #[expect(clippy::arithmetic_side_effects, reason = "it's the mistake")]
            let distance = is.cast_signed() - wanted.cast_signed();
            distance.cast_unsigned()
        } else {
            is.wrapping_sub(wanted)
        }
    }

    /// Finds a mapped region by section name.
    pub fn find_region_by_name(&self, name: &str) -> Option<&MappedRegion> {
        self.regions.iter().find(|r| r.name == name)
    }

    /// Whether each byte of a range lies in some part of the file that satisfies `is_right`. Between two parts there may be a gap.
    pub fn is_all_in(&self, range: VirtualRange, is_right: impl Fn(&MappedRegion) -> bool) -> bool {
        let mut at = range.start;
        while at < range.end {
            let there = self.find_region_for_va(at).filter(|its| is_right(its));
            let Some(there) = there else { return false };
            at = there.virtual_range.end
        }
        true
    }

    /// Finds the mapped region enclosing the specified virtual address.
    pub fn find_region_for_va(&self, va: VirtualAddress) -> Option<&MappedRegion> {
        self.regions.iter().find(|r| r.virtual_range.contains(va))
    }
}

/// The address at this place gets so much added. `None` if it isn't all there.
fn moves(place: &mut [u8], distance: u64) -> Option<()> {
    let was: u64 = Cursor::new(place).take()?;
    Writer::new(place).put(&was.wrapping_add(distance))
}

/// A file that lies in its place, and nobody has changed anything in it yet. See [`MappingPlan::lets_go`].
#[derive(Debug)]
pub struct InPlace {
    plan: MappingPlan<'static>,
    table: TableLies,
}
impl InPlace {
    /// Each place that has to be another one is changed, and then each function's address is written. If that fails, some of it may have happened.
    ///
    /// The list of relocations is read as it lies there. It can't change meanwhile: what lies before it and behind it can be written to, and the list itself can't.
    ///
    /// Bare: all of the file, as it lies in memory.
    pub fn changes(self, memory: &mut [u8]) -> Result<MappingPlan<'static>, MappingError> {
        let InPlace { plan, table } = self;
        if wrong!(TheAddressesComeFirst) {
            plan.writes_addresses(memory)?
        }
        let actual = memory.len();
        let too_small = |required| MappingError::BufferTooSmall { required, actual };
        let distance = plan.distance();
        let (before, list, behind) = table.divides(memory).ok_or(too_small(table.end()))?;
        for place in list.iter() {
            let at = place.map_err(MappingError::Relocation)?.0 as usize;
            let end = at.saturating_add(size_of::<u64>());
            let its = match at.checked_sub(table.end()) {
                Some(at) => behind.get_mut(at..),
                None => before.get_mut(at..end),
            };
            its.and_then(|its| moves(its, distance))
                .ok_or(too_small(end))?
        }
        if !wrong!(TheAddressesComeFirst) {
            plan.writes_addresses(memory)?
        }
        Ok(plan)
    }
}

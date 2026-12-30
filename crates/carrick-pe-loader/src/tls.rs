//! Clean-room Thread Local Storage (.tls) Directory parser.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.7:
//! "The .tls Section (Image Only)".

use crate::error::TlsError;
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_TLS};
use crate::plan::{MappedRegion, MappingPlan, VirtualAddress, VirtualRange};
use alloc::vec::Vec;
use carrick_nt_abi::{Image, Rva};
use carrick_wire::{bytes_of, laid_out, record, wrong};

record! {
    /// On-disk `IMAGE_TLS_DIRECTORY64` (40 bytes).
    struct RawTlsDirectory64 {
        start_raw_data: u64,
        end_raw_data: u64,
        address_of_index: u64,
        address_of_callbacks: u64,
        size_of_zero_fill: u32,
        characteristics: u32,
    }
}
const _: () = laid_out(size_of::<RawTlsDirectory64>() == 40);

/// Parsed information from `IMAGE_TLS_DIRECTORY64`.
/// Microsoft PE and COFF Specification (Rev 11.0) Section 6.7.1: The TLS Directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TlsDirectoryInfo {
    /// Range of template raw data `[start_address, end_address)`.
    pub raw_data_range: VirtualRange,
    /// Location where the loader writes the TLS index assigned to this image.
    pub index_va: VirtualAddress,
    /// Address of null-terminated array of TLS callback function pointers.
    pub callbacks_va: VirtualAddress,
    /// How many functions the list has before its closing 0. It's only checked, not kept: our library reads it in the program's memory.
    ///
    /// Bare: a count.
    pub callbacks_count: usize,
    /// Size in bytes of zero-fill beyond the raw data.
    pub size_of_zero_fill: u32,
    /// Reserved characteristics flags.
    pub characteristics: u32,
}

impl TlsDirectoryInfo {
    /// The file has the addresses for the place where it wants to be. These are the ones for where it lies. An address outside of the image stays as it is:
    /// whoever needs it to be inside finds that it isn't.
    pub(crate) fn lies_at(mut self, base: VirtualAddress, headers: &PeHeaders) -> Self {
        if wrong!(TheDataStaysBehind) {
            return self;
        }
        let wants = headers.optional.image_base;
        let len = u64::from(headers.optional.size_of_image);
        let moves = |at: &mut VirtualAddress| {
            let inside = at.as_u64().checked_sub(wants).filter(|its| *its <= len);
            if let Some(to) = inside.and_then(|its| base.checked_add(its)) {
                *at = to
            }
        };
        let all = [
            &mut self.raw_data_range.start,
            &mut self.raw_data_range.end,
            &mut self.index_va,
            &mut self.callbacks_va,
        ];
        all.into_iter().for_each(moves);
        self
    }
}

/// Parses the TLS directory table if present in the image.
pub fn parse_tls_directory(
    headers: &PeHeaders,
    file_bytes: &[u8],
) -> Result<Option<TlsDirectoryInfo>, TlsError> {
    let tls_dir = match headers.data_directory(IMAGE_DIRECTORY_ENTRY_TLS) {
        Some(d) if d.is_present() => d,
        _ => return Ok(None),
    };

    let dir_rva = tls_dir.virtual_address;
    let dir_size = tls_dir.size as usize;

    if dir_size < 40 {
        return Err(TlsError::DirectoryTooSmall {
            expected: 40,
            actual: dir_size,
        });
    }

    let parts = headers.parts(file_bytes);
    let image = Image::in_file(&parts);
    let raw: RawTlsDirectory64 =
        image
            .at(dir_rva)
            .and_then(|mut its| its.take())
            .ok_or(TlsError::DirectoryOutOfBounds {
                rva: dir_rva,
                size: tls_dir.size,
            })?;
    let start_raw_data = raw.start_raw_data;
    let end_raw_data = raw.end_raw_data;
    let address_of_index = raw.address_of_index;
    let address_of_callbacks = raw.address_of_callbacks;
    let size_of_zero_fill = raw.size_of_zero_fill;
    let characteristics = raw.characteristics;

    if start_raw_data > end_raw_data {
        return Err(TlsError::InvalidRawDataRange {
            start: start_raw_data,
            end: end_raw_data,
        });
    }

    let raw_data_range = VirtualRange {
        start: VirtualAddress::new(start_raw_data),
        end: VirtualAddress::new(end_raw_data),
    };

    let mut callbacks_count = 0_usize;
    let mut kept = Vec::new();

    if address_of_callbacks != 0 {
        let lost = TlsError::UnmappedCallbackAddress(address_of_callbacks);
        let rva = address_of_callbacks.checked_sub(headers.optional.image_base);
        let rva = rva.and_then(|rva| u32::try_from(rva).ok()).map(Rva);
        let rva = rva.ok_or(lost.clone())?;
        let mut list = image.at(rva).ok_or(lost)?;
        loop {
            match list.take::<u64>() {
                Some(0) => break,
                Some(callback) => {
                    if wrong!(CallbacksAreCollected) {
                        kept.push(callback)
                    }
                    callbacks_count = callbacks_count.saturating_add(1)
                }
                None if wrong!(CallbacksWithoutAnEnd) => break,
                None => return Err(TlsError::NoEnd { rva }),
            }
        }
    }

    Ok(Some(TlsDirectoryInfo {
        raw_data_range,
        index_va: VirtualAddress::new(address_of_index),
        callbacks_va: VirtualAddress::new(address_of_callbacks),
        callbacks_count,
        size_of_zero_fill,
        characteristics,
    }))
}

/// What a file says of its threads' data, once it's known that all of it is there.
impl MappingPlan<'_> {
    /// What each thread's data begins with. It stays in the file: a thread finds there whatever the program has made of it by then.
    pub fn first_bytes(&self, its: &TlsDirectoryInfo) -> Result<VirtualRange, TlsError> {
        let copied = its.raw_data_range;
        // Whoever has no first bytes can say anything of where they are.
        let mut is_there = self.is_all_in(copied, |its| its.protection.is_readable());
        if wrong!(AGapHasItsData) {
            let end = self.image_place(copied.end);
            is_there = end.is_some_and(|end| end <= self.total_virtual_size)
                && self.image_place(copied.start).is_some()
        }
        if !is_there && !wrong!(ItsDataMayLieAnywhere) {
            return Err(TlsError::OutsideOfTheFile(copied.start));
        }
        Ok(copied)
    }
    /// How far it is from where the file begins. `None` if it's before that.
    ///
    /// Bare: a count of bytes.
    fn image_place(&self, at: VirtualAddress) -> Option<u64> {
        at.as_u64().checked_sub(self.image_base.as_u64())
    }
    /// Writes the number of its data into a file. Whatever it has there itself doesn't count.
    ///
    /// Bare: a number of ours, and all of the file, as it lies in memory.
    pub fn numbers_its_data(&self, own: u32, whole: &mut [u8]) -> Result<(), TlsError> {
        let Some(its) = &self.tls else { return Ok(()) };
        let nowhere = TlsError::OutsideOfTheFile(its.index_va);
        let at = self.image_place(its.index_va);
        let at = at.and_then(|at| usize::try_from(at).ok());
        let place = at.and_then(|at| whole.get_mut(at..at.checked_add(size_of::<u32>())?));
        let place = place.ok_or(nowhere.clone())?;
        let number = VirtualRange::from_start_size(its.index_va, size_of::<u32>() as u64);
        // The heads are none of its sections. They lie where the file begins, and a section can have any name. In a gap nobody could read it.
        let is_a_section = |part: &MappedRegion| match wrong!(ANameSaysWhatAPartIs) {
            true => part.name != "headers",
            false => part.virtual_range.start != self.image_base,
        };
        let is_there = number.is_ok_and(|its| self.is_all_in(its, is_a_section));
        if !is_there && !wrong!(TheHeadsHaveRoom) {
            return Err(nowhere);
        }
        if !wrong!(TheFileSaysItsNumber) {
            place.copy_from_slice(bytes_of(&own))
        }
        Ok(())
    }
}

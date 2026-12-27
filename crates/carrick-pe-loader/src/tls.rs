//! Clean-room Thread Local Storage (.tls) Directory parser.
//!
//! Conforms strictly to Microsoft PE and COFF Specification (Rev 11.0) Section 6.7:
//! "The .tls Section (Image Only)".

use crate::error::TlsError;
use crate::headers::{PeHeaders, IMAGE_DIRECTORY_ENTRY_TLS};
use crate::plan::{VirtualAddress, VirtualRange};
use alloc::vec::Vec;
use carrick_wire::{laid_out, record, wrong, Cursor};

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
    /// Parsed array of TLS callback virtual addresses.
    pub callbacks: Vec<VirtualAddress>,
    /// Size in bytes of zero-fill beyond the raw data.
    pub size_of_zero_fill: u32,
    /// Reserved characteristics flags.
    pub characteristics: u32,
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

    let dir_offset = headers
        .rva_to_file_offset(dir_rva, file_bytes.len())
        .map_err(|_| TlsError::DirectoryOutOfBounds {
            rva: dir_rva,
            size: tls_dir.size,
        })?;

    let raw: RawTlsDirectory64 = Cursor::starting(file_bytes, dir_offset)
        .and_then(|mut c| c.take())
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

    let mut callbacks = Vec::new();

    if address_of_callbacks != 0 {
        let mut list = address_of_callbacks
            .checked_sub(headers.optional.image_base)
            .and_then(|rva| u32::try_from(rva).ok())
            .and_then(|rva| headers.rva_to_file_offset(rva, file_bytes.len()).ok())
            .and_then(|at| Cursor::starting(file_bytes, at))
            .ok_or(TlsError::UnmappedCallbackAddress(address_of_callbacks))?;
        loop {
            match list.take::<u64>() {
                Some(0) => break,
                Some(callback) => callbacks.push(VirtualAddress::new(callback)),
                None if wrong!(CallbacksWithoutAnEnd) => break,
                None => {
                    return Err(TlsError::NoEnd {
                        callbacks: address_of_callbacks,
                    })
                }
            }
        }
    }

    Ok(Some(TlsDirectoryInfo {
        raw_data_range,
        index_va: VirtualAddress::new(address_of_index),
        callbacks_va: VirtualAddress::new(address_of_callbacks),
        callbacks,
        size_of_zero_fill,
        characteristics,
    }))
}

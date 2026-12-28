//! What a library says of itself: its name, and its functions.
//!
//! Citations:
//! - Microsoft PE and COFF Specification, "The .edata Section (Image Only)"
use crate::Rva;
use carrick_wire::{laid_out, record};

/// What begins like this is for our kernel and between our libraries. Windows has nothing with that name, and no program finds it.
pub const OURS: &str = "carrick_";

record! {
    /// "Export Directory Table".
    ///
    /// Bare: a time and two versions, which nobody reads, and counts.
    pub struct ExportDirectory {
        pub characteristics: u32,
        pub time_date_stamp: u32,
        pub major_version: u16,
        pub minor_version: u16,
        /// The library's own name.
        pub name: Rva,
        /// The number of the first function.
        pub ordinal_base: u32,
        pub num_functions: u32,
        pub num_names: u32,
        /// Where each function is.
        pub functions: Rva,
        /// Where each name is.
        pub names: Rva,
        /// Which function each name belongs to.
        pub ordinals: Rva,
    }
}
const _: () = laid_out(size_of::<ExportDirectory>() == 40);

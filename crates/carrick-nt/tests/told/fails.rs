//! The instructions of `fails_inside.exe`'s small files: a function that hears of a thread or of the program fails once.
use super::Places;
#[path = "../../../carrick-conformance-nt/fixtures/made_code.rs"]
mod made_code;
use made_code::*;

pub fn places() -> Places {
    let begins = &raw const made_all_begins;
    let within = |at: *const u8| at.addr() - begins.addr();
    Places {
        begins,
        len: within(&raw const made_all_ends),
        letter: within(&raw const made_its_letter),
        plan: within(&raw const made_its_plan),
        library: within(&raw const made_library_entry),
        tls: within(&raw const made_tls_function),
        program: within(&raw const made_program_entry),
        offers: within(&raw const made_offers),
    }
}

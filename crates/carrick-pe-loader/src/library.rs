//! What a library's file must be, and which file a name in a list of imports means. The host asks for the libraries from the start, and our `ntdll` for those that come later.
use crate::{PeError, PeHeaders, Wanted};
use alloc::borrow::Cow;
use carrick_wire::wrong;

/// Why nobody loads this library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadLibrary {
    /// The file is damaged, or it's no library.
    File(PeError),
    /// It can only lie at one address, or it doesn't say whether it can lie at another one.
    Fixed,
    /// It has data that all programs share.
    SharedData,
}
/// The heads of a library, if there is nothing in it that would have to be done and isn't.
///
/// Bare: the first bytes of somebody's file, and how long all of it is.
pub fn library_heads(first: &[u8], file_len: usize) -> Result<PeHeaders, BadLibrary> {
    /// "IMAGE_FILE_RELOCS_STRIPPED": it "must therefore be loaded at its preferred base address".
    const STAYS: u16 = 1;
    /// "IMAGE_SCN_MEM_SHARED": "The section can be shared in memory."
    const SHARED: u32 = 0x1000_0000;
    /// "Base Relocation Table". A file without one may just have no such places, and nobody can tell.
    const RELOCATIONS: usize = 5;
    let heads =
        PeHeaders::parse_first(first, file_len, Wanted::Library).map_err(BadLibrary::File)?;
    let says_so = heads.coff.characteristics & STAYS != 0 && !wrong!(EveryLibraryCanMove);
    let has_list = heads.data_directory(RELOCATIONS);
    let has_list = has_list.is_some_and(|its| its.is_present()) || wrong!(NoListSaysNothing);
    if says_so || !has_list {
        return Err(BadLibrary::Fixed);
    }
    let mut sections = heads.sections.iter();
    if sections.any(|its| its.characteristics & SHARED != 0) && !wrong!(ASharedPartIsAnyPart) {
        return Err(BadLibrary::SharedData);
    }
    Ok(heads)
}
/// The heads of a file that should become a program, without any other part of it. What Windows says no to as it starts is in here (`other_files.json`). What is wrong behind the heads is found later.
///
/// Bare: as for [`library_heads`].
pub fn program_heads(first: &[u8], file_len: usize) -> Result<PeHeaders, PeError> {
    /// "must be a multiple of 64 K".
    const STEP: u64 = 64 << 10;
    let heads = PeHeaders::parse_first(first, file_len, Wanted::Program)?;
    let at = heads.optional.image_base;
    if !at.is_multiple_of(STEP) && !wrong!(AProgramLiesAnywhere) {
        return Err(PeError::OddPlace(at));
    }
    Ok(heads)
}
/// Whether the file may lie somewhere else than it says: it has a list of what changes then, and doesn't say that it stays.
pub fn can_move(heads: &PeHeaders) -> bool {
    /// As in [`library_heads`].
    const STAYS: u16 = 1;
    const RELOCATIONS: usize = 5;
    let has_list = heads.data_directory(RELOCATIONS);
    heads.coff.characteristics & STAYS == 0 && has_list.is_some_and(|its| its.is_present())
}
const ENDING: &str = ".dll";
/// Microsoft's library for C. Whoever builds an image puts it into Windows' folder. One beside the program doesn't count (`entry_points.json`).
pub const RUNTIME: &str = "ucrtbase.dll";
/// Every set of functions that begins so is a part of [`RUNTIME`].
const RUNTIME_SETS: &str = "api-ms-win-crt-";
/// The name of the file that is meant. One without an ending gets `.dll` (`entry_points.json`).
///
/// Bare: names of libraries.
pub fn file_name(name: &str) -> Cow<'_, str> {
    let begins = name.get(..RUNTIME_SETS.len());
    if begins.is_some_and(|its| its.eq_ignore_ascii_case(RUNTIME_SETS))
        && !wrong!(TheRuntimeHasNoSets)
    {
        return RUNTIME.into();
    }
    if name.contains('.') || name.is_empty() || wrong!(ANameNeedsItsEnding) {
        return name.into();
    }
    [name, ENDING].concat().into()
}

//! Which files a program consists of: its own, our libraries, and those that a file names in its list of imports.
//!
//! **Somebody else has made all of them.** So a library is read with the same rules as a program, and all files of one program together have one limit
//! ([`Left`]). Nobody lays out a part of any of them before all are found.
use crate::{BadProgram, Folder};
use carrick_nt_abi::Rva;
use carrick_nt_payload::Image;
use carrick_nt_user::{BEHIND_THE_SETS, is_a_set};
use carrick_pe_loader::{
    ExportProvider, ImportError, ImportSymbolRef, NamedLibrary, PeError, PeExportProvider,
    PeHeaders, VirtualAddress, Wanted, parse_export_directory, parse_named_libraries,
};
use carrick_wire::{index, wrong};
use std::fmt;

/// One of ours, which `cargo xtask programs` makes from its source.
pub(crate) struct Ours {
    pub name: &'static str,
    /// Bare: its file.
    pub file: &'static [u8],
    pub at: u64,
}
/// Each has 256 MiB for itself. One that names another comes after it.
pub(crate) const OURS: [Ours; 5] = [
    Ours {
        name: "ntdll.dll",
        file: include_bytes!("../../../programs/ntdll.dll"),
        at: 0x7ffd_1000_0000,
    },
    Ours {
        name: "kernel32.dll",
        file: include_bytes!("../../../programs/kernel32.dll"),
        at: 0x7ffd_0000_0000,
    },
    Ours {
        name: BEHIND_THE_SETS,
        file: include_bytes!("../../../programs/kernelbase.dll"),
        at: 0x7ffd_3000_0000,
    },
    Ours {
        name: "bcryptprimitives.dll",
        file: include_bytes!("../../../programs/bcryptprimitives.dll"),
        at: 0x7ffd_2000_0000,
    },
    Ours {
        name: "ws2_32.dll",
        file: include_bytes!("../../../programs/ws2_32.dll"),
        at: 0x7ffd_4000_0000,
    },
];
/// The libraries of others lie here, one behind the other. There is room for more than [`Left`] lets them have.
const MORE_AT: u64 = 0x7ffd_5000_0000;
/// "Allocation granularity": every place on Windows is a multiple of it.
const STEP: u64 = 64 << 10;
/// Where Windows has its libraries, below its drive. Nothing is said about large and small letters here.
const SYSTEM: [&str; 2] = ["Windows", "System32"];

/// All that a program's files may have together. Whoever has made them chooses how much work they are, and all of that is done before the program starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// So many libraries, without ours.
    Libraries,
    /// So many bytes. A file counts with its length on the drive or in memory, whichever is longer.
    Bytes,
    /// So many libraries and functions in all lists of imports. One that is named twice counts twice.
    Imports,
    /// So many parts in memory, with ours and those of the program itself.
    Parts,
}
impl Limit {
    /// Bare: a count of whatever it is.
    pub(crate) const fn most(self) -> usize {
        match self {
            Limit::Libraries => 256,
            Limit::Bytes => 64 << 20,
            Limit::Imports => carrick_pe_loader::MAX_IMPORTS,
            Limit::Parts => index(Image::MOST_PARTS),
        }
    }
}
impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Limit::Libraries => write!(f, "{} libraries", self.most()),
            Limit::Bytes => write!(f, "{} MiB", self.most() >> 20),
            Limit::Imports => write!(f, "{} imports", self.most()),
            Limit::Parts => write!(f, "{} parts in memory", self.most()),
        }
    }
}
/// What is left of each limit.
pub(crate) struct Left {
    libraries: usize,
    bytes: usize,
    imports: usize,
    parts: usize,
}
impl Left {
    pub(crate) const ALL: Left = Left {
        libraries: Limit::Libraries.most(),
        bytes: Limit::Bytes.most(),
        imports: Limit::Imports.most(),
        parts: Limit::Parts.most(),
    };
    /// Bare: a count of whatever it is.
    pub(crate) fn takes(&mut self, of: Limit, count: usize) -> Result<(), BadProgram> {
        let left = match of {
            Limit::Libraries => &mut self.libraries,
            Limit::Bytes => &mut self.bytes,
            Limit::Imports => &mut self.imports,
            Limit::Parts => &mut self.parts,
        };
        let now = left.checked_sub(count);
        if now.is_none() && !wrong!(EachFileHasItsOwnLimit) {
            return Err(BadProgram::TooMuch(of));
        }
        *left = now.unwrap_or(*left);
        Ok(())
    }
}

/// A library of somebody else's, and where it will lie.
#[derive(Clone, Debug)]
pub(crate) struct Found<'f> {
    /// The whole path of its file.
    pub path: String,
    /// As the first file that names it writes it.
    pub name: String,
    /// Bare: somebody's file.
    pub file: &'f [u8],
    pub at: VirtualAddress,
}
/// A program's file, and the folders in which its libraries can be.
pub(crate) struct Installed<'f> {
    /// Bare: the program's file.
    pub file: &'f [u8],
    folder: Vec<&'f str>,
    files: &'f Folder,
}
impl<'f> Installed<'f> {
    /// `path` is a whole one on the drive `C:`.
    pub(crate) fn of(path: &'f str, files: &'f Folder) -> Result<Self, BadProgram> {
        let none = || BadProgram::NoFile { path: path.into() };
        let (drive, rest) = path.split_at_checked(3).ok_or_else(none)?;
        let mut folder: Vec<_> = rest.split('\\').collect();
        let name = folder.pop().filter(|_| drive.eq_ignore_ascii_case(r"C:\"));
        let file = name.and_then(|name| files.get(&folder, name));
        let (_, file) = file.ok_or_else(none)?;
        Ok(Installed {
            file,
            folder,
            files,
        })
    }
    /// The program's own folder comes first, and then Windows'. `None` if neither has it, and for every name that says where to look.
    fn finds(&self, name: &str) -> Option<(String, &'f [u8])> {
        // Whether a name in other letters is written in some code page nobody has asked. A set of functions is no file ("Windows API sets").
        let is_a_set = ["api-ms-win-", "ext-ms-"].iter().any(|set| {
            let begins = name.get(..set.len());
            begins.is_some_and(|its| its.eq_ignore_ascii_case(set))
        });
        let is_a_name = name.is_ascii() && name.contains('.') && !name.contains(['\\', '/', ':']);
        if is_a_set || !is_a_name {
            return None;
        }
        let mut folders = [&self.folder[..], &SYSTEM];
        if wrong!(TheSystemComesFirst) {
            folders.reverse()
        }
        folders.iter().find_map(|folder| {
            let (its, file) = self.files.get(folder, name)?;
            let whole = folder.iter().chain([&its]);
            let whole = whole.fold("C:".to_owned(), |all, name| all + "\\" + name);
            Some((whole, file))
        })
    }
    /// Each library that the program needs, once, in the order in which they are named. Those that a library names come after all that the file before it names.
    pub(crate) fn needs(&self) -> Result<Vec<Found<'f>>, BadProgram> {
        let mut all: Vec<Found<'f>> = Vec::new();
        let mut left = Left::ALL;
        let mut next_at = MORE_AT;
        let mut heads = PeHeaders::parse(self.file)?;
        let mut file = self.file;
        let mut done = 0usize;
        loop {
            // The one whose list is read now. The program is no library.
            let whose = done.checked_sub(1).and_then(|nth| all.get(nth));
            let whose = whose.map(|its| its.name.clone());
            let its = |why: BadProgram| match &whose {
                Some(name) => why.of_library(name),
                None => why,
            };
            let takes = usize::try_from(heads.optional.size_of_image).unwrap_or(usize::MAX);
            let takes = if wrong!(OnlyMemoryCounts) {
                takes
            } else {
                takes.max(file.len())
            };
            left.takes(Limit::Bytes, takes).map_err(its)?;
            let named = parse_named_libraries(&heads, file).map_err(PeError::Import);
            let (named, count) = named.map_err(|why| its(why.into()))?;
            left.takes(Limit::Imports, count).map_err(its)?;
            for NamedLibrary { name, first } in named {
                let is = |found: &Found<'_>| found.name.eq_ignore_ascii_case(&name);
                let is_there = is_ours(&name).is_some() || all.iter().any(is);
                if is_there && !wrong!(ACircleHasNoEnd) {
                    continue;
                }
                let (path, file) = self.finds(&name).ok_or_else(|| {
                    let function = first.map_or("anything".into(), |its| its.to_string());
                    its(BadProgram::Missing {
                        library: name.clone(),
                        function,
                    })
                })?;
                if core::ptr::eq(file, self.file) {
                    return Err(its(BadProgram::NamesTheProgram));
                }
                left.takes(Limit::Libraries, 1).map_err(its)?;
                all.push(Found {
                    path,
                    name,
                    file,
                    at: VirtualAddress::new(0),
                })
            }
            let Some(next) = all.get_mut(done) else {
                return Ok(all);
            };
            (heads, file) = (library(next.file, &next.name)?, next.file);
            // Nobody reaches an end here: all of them together have a limit.
            next.at = VirtualAddress::new(next_at);
            let len = u64::from(heads.optional.size_of_image);
            let end = next_at.checked_add(len);
            let end = end.and_then(|end| end.checked_next_multiple_of(STEP));
            next_at = end.ok_or(BadProgram::Place)?;
            done = done.saturating_add(1);
        }
    }
}
/// The heads of a library, if there is nothing in it that would have to be done and isn't.
///
/// Bare: somebody's file.
fn library(file: &[u8], name: &str) -> Result<PeHeaders, BadProgram> {
    /// "IMAGE_FILE_RELOCS_STRIPPED": it "must therefore be loaded at its preferred base address".
    const STAYS: u16 = 1;
    /// "IMAGE_SCN_MEM_SHARED": "The section can be shared in memory."
    const SHARED: u32 = 0x1000_0000;
    const THREAD_LOCAL: usize = 9;
    /// "Base Relocation Table". A file without one may just have no such places, and nobody can tell.
    const RELOCATIONS: usize = 5;
    let its = |why: BadProgram| why.of_library(name);
    let heads = PeHeaders::parse_as(file, Wanted::Library).map_err(|why| its(why.into()))?;
    let has_its_own_data = heads.data_directory(THREAD_LOCAL);
    let has_its_own_data = has_its_own_data.is_some_and(|its| its.virtual_address != Rva(0));
    let hears = heads.optional.address_of_entry_point != Rva(0) || has_its_own_data;
    if hears && !wrong!(NobodyMissesAnEntryPoint) {
        return Err(its(BadProgram::EntryPoint));
    }
    let says_so = heads.coff.characteristics & STAYS != 0 && !wrong!(EveryLibraryCanMove);
    let has_list = heads.data_directory(RELOCATIONS);
    let has_list = has_list.is_some_and(|its| its.is_present()) || wrong!(NoListSaysNothing);
    if says_so || !has_list {
        return Err(its(BadProgram::Fixed));
    }
    let mut sections = heads.sections.iter();
    if sections.any(|its| its.characteristics & SHARED != 0) && !wrong!(ASharedPartIsAnyPart) {
        return Err(its(BadProgram::SharedData));
    }
    Ok(heads)
}
/// The name of the file that we have for it.
fn is_ours(name: &str) -> Option<&'static str> {
    if wrong!(AFileTakesThePlaceOfOurs) {
        return None;
    }
    let units: Vec<_> = name.encode_utf16().collect();
    if is_a_set(&units) && !wrong!(NobodyKnowsTheSets) {
        return Some(BEHIND_THE_SETS);
    }
    let its = OURS.iter().find(|its| its.name.eq_ignore_ascii_case(name));
    its.map(|its| its.name)
}

/// What a file can find by its name when it's laid out.
pub(crate) struct Libraries(PeExportProvider);
impl Default for Libraries {
    fn default() -> Libraries {
        Libraries(PeExportProvider::with_other_names(is_ours))
    }
}
impl Libraries {
    /// One of ours. Their numbers aren't Windows' (`winsock_start.exe` has `WSAStartup`: 1 here, 115 there).
    pub(crate) fn ours(&mut self, its: &Ours) -> Result<(), BadProgram> {
        let headers = PeHeaders::parse(its.file)?;
        self.0.gives_only_by_name(its.name);
        self.offers(its.name, VirtualAddress::new(its.at), &headers, its.file)
    }
    /// Somebody else's.
    pub(crate) fn found(&mut self, its: &Found<'_>) -> Result<(), BadProgram> {
        let headers = PeHeaders::parse_as(its.file, Wanted::Library)?;
        self.offers(&its.name, its.at, &headers, its.file)
    }
    fn offers(
        &mut self,
        name: &str,
        at: VirtualAddress,
        headers: &PeHeaders,
        file: &[u8],
    ) -> Result<(), BadProgram> {
        let its = parse_export_directory(headers, file).map_err(PeError::Export)?;
        // A library can offer nothing. Whoever wants something of it hears that it isn't there.
        let its = its.unwrap_or_default();
        self.0.register_module(name, at, its);
        Ok(())
    }
}
impl ExportProvider for &Libraries {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let its = is_ours(dll).unwrap_or(dll);
        // A program that misses something hears the name that it has in its file. If that library has sent it on to another one, it hears of that.
        let mut found = self.0.resolve(its, symbol);
        if let Err(
            ImportError::SymbolNotFound { dll: named, .. }
            | ImportError::OrdinalNotFound { dll: named, .. }
            | ImportError::OnlyByName { dll: named, .. },
        ) = &mut found
            && named.eq_ignore_ascii_case(its)
        {
            *named = dll.into()
        }
        if wrong!(AMissingImportPasses) {
            return found.or(Ok(VirtualAddress::new(OURS[0].at)));
        }
        found
    }
}
#[cfg(test)]
mod tests;

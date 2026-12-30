//! Which files a program consists of: its own, our libraries, and those that a file names in its list of imports.
//!
//! **Somebody else has made all of them.** So a library is read with the same rules as a program, and all files of one program together have one limit
//! ([`Left`]). Nobody lays out a part of any of them before all are found.
use crate::{BadProgram, Folder};
use carrick_arch::PAGE;
use carrick_nt_payload::Image;
use carrick_nt_user::{BEHIND_THE_SETS, is_a_set, socket_function};
use carrick_pe_loader::{
    ExportDirectoryInfo, ExportProvider, ImportError, ImportSymbolRef, NamedLibrary, PeError,
    PeExportProvider, PeHeaders, VirtualAddress, Wanted, count_exports, parse_export_directory,
    parse_named_libraries,
};
use carrick_wire::{index, wrong};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt,
};

/// One of ours, which `cargo xtask programs` makes from its source.
pub(crate) struct Ours {
    pub name: &'static str,
    /// Bare: its file.
    pub file: &'static [u8],
    pub at: u64,
}
/// Each has 256 MiB for itself. One that names another comes after it.
pub(crate) const OURS: [Ours; 8] = [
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
    Ours {
        name: "user32.dll",
        file: include_bytes!("../../../programs/user32.dll"),
        at: 0x7ffd_5000_0000,
    },
    Ours {
        name: "advapi32.dll",
        file: include_bytes!("../../../programs/advapi32.dll"),
        at: 0x7ffd_6000_0000,
    },
    Ours {
        name: "winmm.dll",
        file: include_bytes!("../../../programs/winmm.dll"),
        at: 0x7ffd_7000_0000,
    },
];
/// The libraries of others lie here, one behind the other. There is room for more than [`Left`] lets them have.
const MORE_AT: u64 = 0x7ffd_8000_0000;
/// "Allocation granularity": every place on Windows is a multiple of it.
const STEP: u64 = 64 << 10;
/// The pages of the functions that nobody has. Behind them is room for as many as there can be imports.
pub(crate) const MISSING_AT: u64 = 0x7ffc_5000_0000;
/// Where Windows has its libraries, below its drive. Nothing is said about large and small letters here.
const SYSTEM: [&str; 2] = ["Windows", "System32"];

/// All that a program's files may have together. Whoever has made them chooses how much work they are, and all of that is done before the program starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// So many libraries, without ours. One that isn't there counts too.
    Libraries,
    /// So many bytes. A file counts with its length on the drive or in memory, whichever is longer.
    Bytes,
    /// So many libraries and functions in all lists of imports. One that is named twice counts twice.
    Imports,
    /// So many functions and names of functions that all its libraries offer. The program's own don't count: nobody looks for functions in its file.
    Exports,
    /// So many parts in memory, with ours and those of the program itself.
    Parts,
}
impl Limit {
    /// Bare: a count of whatever it is.
    pub(crate) const fn most(self) -> usize {
        match self {
            Limit::Libraries => 256,
            Limit::Bytes => 128 << 20,
            Limit::Imports => carrick_pe_loader::MAX_IMPORTS,
            Limit::Exports => 128 << 10,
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
            Limit::Exports => write!(
                f,
                "{} functions and names that its libraries export (its own don't count)",
                self.most()
            ),
            Limit::Parts => write!(f, "{} parts in memory", self.most()),
        }
    }
}
/// What is left of each limit.
pub(crate) struct Left {
    libraries: usize,
    bytes: usize,
    imports: usize,
    exports: usize,
    parts: usize,
}
impl Left {
    pub(crate) const ALL: Left = Left {
        libraries: Limit::Libraries.most(),
        bytes: Limit::Bytes.most(),
        imports: Limit::Imports.most(),
        exports: Limit::Exports.most(),
        parts: Limit::Parts.most(),
    };
    /// Bare: a count of whatever it is.
    pub(crate) fn takes(&mut self, of: Limit, count: usize) -> Result<(), BadProgram> {
        let left = match of {
            Limit::Libraries => &mut self.libraries,
            Limit::Bytes => &mut self.bytes,
            Limit::Imports => &mut self.imports,
            Limit::Exports => &mut self.exports,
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
    /// Which others its list of imports names, in the order in which it does.
    ///
    /// Bare: places in the list of all of them.
    pub names: Vec<usize>,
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
        let is_a_name = name.is_ascii() && !name.contains(['\\', '/', ':']);
        if is_a_set || !is_a_name {
            return None;
        }
        let both = [&self.folder[..], &SYSTEM];
        let is_windows = name.eq_ignore_ascii_case(RUNTIME) && !wrong!(ARuntimeBesideItCounts);
        let folders = if is_windows || wrong!(TheSystemComesFirst) {
            &both[1..]
        } else {
            &both[..]
        };
        folders.iter().find_map(|folder| {
            let (its, file) = self.files.get(folder, name)?;
            let whole = folder.iter().chain([&its]);
            let whole = whole.fold("C:".to_owned(), |all, name| all + "\\" + name);
            Some((whole, file))
        })
    }
    /// Each library that the program needs, once, in the order in which they hear that the program begins ([`start_order`]).
    ///
    /// One that nobody has goes to `gaps`, if the program may start without it.
    pub(crate) fn needs(&self, gaps: &mut Gaps) -> Result<Vec<Found<'f>>, BadProgram> {
        let mut all: Vec<Found<'f>> = Vec::new();
        let mut left = Left::ALL;
        let mut next_at = MORE_AT;
        let mut heads = PeHeaders::parse(self.file)?;
        let mut file = self.file;
        let mut done = 0usize;
        // Which ones the program itself names.
        let mut first = Vec::new();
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
            let mut names = Vec::new();
            for NamedLibrary { name, first } in named {
                let name = file_name(&name).into_owned();
                let is = |found: &Found<'_>| found.name.eq_ignore_ascii_case(&name);
                if is_ours(&name).is_some() || gaps.has_library(&name) {
                    continue;
                }
                let is_there = all.iter().position(is).filter(|_| !wrong!(ACircleHasNoEnd));
                if let Some(nth) = is_there {
                    names.push(nth);
                    continue;
                }
                let found = self.finds(&name);
                if found.is_none() && gaps.if_missing == IfMissing::EndsWhenCalled {
                    left.takes(Limit::Libraries, 1).map_err(its)?;
                    gaps.libraries.insert(name.to_ascii_lowercase());
                    continue;
                }
                names.push(all.len());
                let (path, file) = found.ok_or_else(|| {
                    let function = first.map_or("anything".into(), |its| its.to_string());
                    let library = name.clone();
                    its(if library.eq_ignore_ascii_case(RUNTIME) {
                        BadProgram::NotInTheSystem { library }
                    } else {
                        BadProgram::Missing { library, function }
                    })
                })?;
                if core::ptr::eq(file, self.file) && !wrong!(TheProgramIsALibraryOfItsOwn) {
                    return Err(its(BadProgram::NamesTheProgram));
                }
                left.takes(Limit::Libraries, 1).map_err(its)?;
                all.push(Found {
                    path,
                    name,
                    file,
                    at: VirtualAddress::new(0),
                    names: Vec::new(),
                })
            }
            match done.checked_sub(1).and_then(|nth| all.get_mut(nth)) {
                Some(its) => its.names = names,
                None => first = names,
            }
            let Some(next) = all.get_mut(done) else {
                return Ok(start_order(&first, all));
            };
            (heads, file) = (library(next.file, &next.name)?, next.file);
            let of_next = |why: BadProgram| why.of_library(&next.name);
            let count = count_exports(&heads, file).map_err(PeError::Export);
            let count = count.map_err(|why| of_next(why.into()))?;
            left.takes(Limit::Exports, count).map_err(of_next)?;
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
/// A library begins after those that it names (`entry_points.json`): from the program on, each goes to the ones that its file names, from the first to the last,
/// and has its turn when it comes back from them. If two name each other, whoever is reached first comes last.
///
/// Bare: places in the list.
fn start_order<'f>(first: &[usize], all: Vec<Found<'f>>) -> Vec<Found<'f>> {
    let mut left: Vec<_> = all.into_iter().map(Some).collect();
    let mut order = Vec::with_capacity(left.len());
    // Those whose own names are being looked at, and which of them comes next. Each is there once at most.
    let mut open: Vec<(Found<'f>, usize)> = Vec::new();
    for &from in first {
        let mut next = Some(from);
        loop {
            // Whoever isn't there any more has been reached already.
            if let Some(its) = next
                .and_then(|nth| left.get_mut(nth))
                .and_then(Option::take)
            {
                if wrong!(WhoeverIsNamedFirstBegins) {
                    order.push(its.clone())
                }
                open.push((its, 0))
            }
            let Some((its, nth)) = open.last_mut() else {
                break;
            };
            next = its.names.get(*nth).copied();
            *nth = nth.saturating_add(1);
            if next.is_none()
                && let Some((its, _)) = open.pop()
                && !wrong!(WhoeverIsNamedFirstBegins)
            {
                order.push(its)
            }
        }
    }
    order
}
/// The heads of a library, if there is nothing in it that would have to be done and isn't.
///
/// Bare: somebody's file.
fn library(file: &[u8], name: &str) -> Result<PeHeaders, BadProgram> {
    /// "IMAGE_FILE_RELOCS_STRIPPED": it "must therefore be loaded at its preferred base address".
    const STAYS: u16 = 1;
    /// "IMAGE_SCN_MEM_SHARED": "The section can be shared in memory."
    const SHARED: u32 = 0x1000_0000;
    /// "Base Relocation Table". A file without one may just have no such places, and nobody can tell.
    const RELOCATIONS: usize = 5;
    let its = |why: BadProgram| why.of_library(name);
    let heads = PeHeaders::parse_as(file, Wanted::Library).map_err(|why| its(why.into()))?;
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
const ENDING: &str = ".dll";
/// Microsoft's library for C. Whoever builds an image puts it into [`SYSTEM`]. One beside the program doesn't count (`entry_points.json`).
const RUNTIME: &str = "ucrtbase.dll";
/// Every set of functions that begins so is a part of [`RUNTIME`].
const RUNTIME_SETS: &str = "api-ms-win-crt-";
/// The name of the file that is meant. One without an ending gets [`ENDING`] (`entry_points.json`).
///
/// Bare: names of libraries.
fn file_name(name: &str) -> Cow<'_, str> {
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

/// The same for a library that another one sends a function on to. Its name has an ending there already.
fn sent_to(name: &str) -> Option<&'static str> {
    is_ours(name).or_else(|| (file_name(name) == RUNTIME).then_some(RUNTIME))
}

/// What happens if a program or a library of its own names a function that nobody has, or a library.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IfMissing {
    /// It doesn't start, and the error says what is missing. Windows does the same.
    #[default]
    StopsTheStart,
    /// It starts, and [`Program::missing`](crate::Program::missing) has the list. **When the program calls one of those functions, it ends** with the code
    /// `0xc0000139`, and says on its standard error which one it was. None of its handlers hears of it. No function ever gives an answer that nobody has thought about.
    ///
    /// Reading or writing at the function's address ends the program too. A program that only asks whether a function is there (`GetProcAddress`) hears that it isn't.
    EndsWhenCalled,
}
/// A function that a program names and nobody has.
///
/// **Both names are what somebody's file says, letter by letter.** Whoever prints one of them has to escape it first. As text (`to_string`) it's `library: function`, without anything that a terminal would do something about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingFunction {
    /// As the file calls it that names it.
    pub library: String,
    /// Its name, or `#` and its number.
    pub function: String,
}
impl fmt::Display for MissingFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let MissingFunction { library, function } = self;
        write!(f, "{}: {}", shown(library), shown(function))
    }
}
/// Without anything that a terminal would do something about.
///
/// Bare: a name in somebody's file.
fn shown(name: &str) -> String {
    if wrong!(ANameTalksToTheTerminal) {
        return name.into();
    }
    name.escape_default().to_string()
}
/// The same with an end, for what the program says itself.
///
/// Bare: as for [`shown`].
pub(crate) fn cut(name: &str) -> String {
    /// Bare: a count of letters.
    const MOST: usize = 200;
    let its = shown(name);
    match its.char_indices().nth(MOST) {
        Some((end, _)) if !wrong!(ALongNameIsSaidWhole) => its[..end].to_owned() + "...",
        _ => its,
    }
}
/// Every way to write the name of one library becomes this one.
///
/// Bare: names of libraries.
fn really_meant(library: &str) -> String {
    if wrong!(AnotherSpellingIsAnotherLibrary) {
        return library.into();
    }
    let whole = file_name(library);
    is_ours(&whole).unwrap_or(&whole).to_ascii_lowercase()
}
/// Everything that one program's files name and nobody has.
#[derive(Default)]
pub(crate) struct Gaps {
    if_missing: IfMissing,
    /// In small letters.
    libraries: BTreeSet<String>,
    functions: RefCell<Functions>,
}
/// Each is there once, in the order in which the files name them.
#[derive(Default)]
struct Functions {
    all: Vec<MissingFunction>,
    /// Which one it is, by the library that is really meant and its name.
    ///
    /// Bare: places in the list.
    places: BTreeMap<(String, String), usize>,
}
impl Gaps {
    pub(crate) fn new(if_missing: IfMissing) -> Gaps {
        Gaps {
            if_missing,
            ..Gaps::default()
        }
    }
    fn has_library(&self, name: &str) -> bool {
        self.libraries.contains(&name.to_ascii_lowercase())
    }
    pub(crate) fn functions(self) -> Vec<MissingFunction> {
        self.functions.into_inner().all
    }
    /// The page of this one.
    fn page(&self, its: MissingFunction) -> Result<VirtualAddress, ImportError> {
        let mut functions = self.functions.borrow_mut();
        let Functions { all, places } = &mut *functions;
        let function = if wrong!(TheListHidesOne) {
            String::new()
        } else {
            its.function.clone()
        };
        let next = all.len();
        let nth = places.entry((really_meant(&its.library), function));
        let nth = *nth.or_insert(next);
        if nth == next {
            all.push(its)
        }
        // There are at most as many as imports.
        let place = (nth as u64).checked_mul(PAGE as u64);
        let place = place.and_then(|place| MISSING_AT.checked_add(place));
        let place = place.ok_or(ImportError::TooManyImports {
            limit: Limit::Imports.most(),
        })?;
        Ok(VirtualAddress::new(place))
    }
}
/// What the files of a program find: a function, or the page of one that nobody has.
pub(crate) struct OrMissing<'a>(pub &'a Libraries, pub &'a Gaps);
impl ExportProvider for &OrMissing<'_> {
    fn resolve(
        &self,
        dll: &str,
        symbol: ImportSymbolRef<'_>,
    ) -> Result<VirtualAddress, ImportError> {
        let OrMissing(libraries, gaps) = self;
        let found = libraries.resolve(dll, symbol);
        if gaps.if_missing == IfMissing::StopsTheStart {
            return found;
        }
        let (library, function) = match found {
            Err(ImportError::SymbolNotFound { dll, symbol }) => (dll, symbol),
            Err(ImportError::OrdinalNotFound { dll, ordinal }) => (dll, format!("#{ordinal}")),
            other => return other,
        };
        gaps.page(MissingFunction { library, function })
    }
}

/// What a file can find by its name when it's laid out.
pub(crate) struct Libraries(PeExportProvider);
impl Default for Libraries {
    fn default() -> Libraries {
        Libraries(PeExportProvider::with_other_names(sent_to))
    }
}
impl Libraries {
    /// One of ours. Their numbers aren't Windows' (`winsock_start.exe` has `WSAStartup`: 1 here, 115 there).
    pub(crate) fn ours(&mut self, its: &Ours) -> Result<(), BadProgram> {
        let headers = PeHeaders::parse(its.file)?;
        let known = if its.name == "ws2_32.dll" {
            socket_function
        } else {
            |_| None
        };
        self.0.gives_only_by_name(its.name, known);
        self.offers(its.name, VirtualAddress::new(its.at), &headers, its.file)
    }
    /// Somebody else's.
    pub(crate) fn found(&mut self, its: &Found<'_>) -> Result<(), BadProgram> {
        let headers = PeHeaders::parse_as(its.file, Wanted::Library)?;
        self.offers(&its.name, its.at, &headers, its.file)
    }
    /// Nobody has it, so it offers nothing.
    pub(crate) fn lacks(&mut self, gaps: &Gaps) {
        for name in &gaps.libraries {
            let (nowhere, nothing) = (VirtualAddress::new(0), ExportDirectoryInfo::default());
            self.0.register_module(name, nowhere, nothing)
        }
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
        let whole = file_name(dll);
        let its = is_ours(&whole).unwrap_or(&whole);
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

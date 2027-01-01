//! Which files a program consists of: its own, our libraries, and those that a file names in its list of imports.
//!
//! **Somebody else has made all of them.** So a library is read with the same rules as a program, and all files of one program together have one limit
//! ([`Left`]). Nobody lays out a part of any of them before all are found.
//!
//! The host asks this for the program that it starts. Nothing here needs a host, so that a program can ask it for itself one day.
use crate::{
    count_exports, file_name, gaps::Gaps, library_heads, names_of_ours::is_ours,
    parse_named_libraries, BadLibrary, Left, Limit, NamedLibrary, PeError, PeHeaders,
    VirtualAddress, RUNTIME,
};
use alloc::{
    boxed::Box,
    string::{String, ToString},
    vec::Vec,
};
use carrick_wire::wrong;

/// "Allocation granularity": every place on Windows is a multiple of it.
const STEP: u64 = 64 << 10;
/// Where Windows has its libraries, below its drive. Nothing is said about large and small letters here.
const SYSTEM: [&str; 2] = ["Windows", "System32"];

/// Whoever has the files of a drive.
pub trait Files {
    /// The file with this name in the folder that these names lead to from the drive's own, and how its name is written. Large and small letters are the same.
    ///
    /// Bare: names of folders and files, and what is in the file.
    fn find(&self, folders: &[&str], name: &str) -> Option<(&str, &[u8])>;
}
/// Why a program's files don't go together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadFiles {
    /// A file is no program or library for this machine, or it's damaged.
    File(PeError),
    /// Nobody has this library, or it hasn't got this function.
    Missing {
        /// The file, as whoever wants it calls it.
        library: String,
        /// Its name, or `#` and its number.
        function: String,
    },
    /// Windows takes this library only from its own folder, and there is none.
    NotInTheSystem {
        /// The name of its file.
        library: String,
    },
    /// A library can lie only at its own place.
    Fixed,
    /// A library has a part that all processes should share.
    SharedData,
    /// A library wants functions of the program itself.
    NamesTheProgram,
    /// There is no room behind the last one.
    Place,
    /// The program's own file isn't there.
    NoFile {
        /// Where it should be.
        path: String,
    },
    /// All files of the program together have too much of something.
    TooMuch(Limit),
    /// Something is wrong with a library, and not with the program itself.
    Library {
        /// The file, as whoever wants it calls it.
        name: String,
        /// What is wrong with it.
        why: Box<BadFiles>,
    },
}
impl BadFiles {
    fn of_library(self, name: &str) -> BadFiles {
        BadFiles::Library {
            name: name.into(),
            why: self.into(),
        }
    }
}
impl From<PeError> for BadFiles {
    fn from(why: PeError) -> Self {
        BadFiles::File(why)
    }
}
impl From<Limit> for BadFiles {
    fn from(of: Limit) -> Self {
        BadFiles::TooMuch(of)
    }
}

/// A library of somebody else's, and where it will lie.
#[derive(Clone, Debug)]
pub struct Found<'f> {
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
/// All libraries that a program needs, and what they leave for those that come later.
pub struct Needs<'f> {
    pub all: Vec<Found<'f>>,
    pub left: Left,
}
/// A program's file, and the folders in which its libraries can be.
pub struct Installed<'f, F: Files> {
    /// Bare: the program's file.
    pub file: &'f [u8],
    folder: Vec<&'f str>,
    files: &'f F,
}
impl<'f, F: Files> Installed<'f, F> {
    /// `path` is a whole one on the drive `C:`.
    pub fn of(path: &'f str, files: &'f F) -> Result<Self, BadFiles> {
        let none = || BadFiles::NoFile { path: path.into() };
        let (drive, rest) = path.split_at_checked(3).ok_or_else(none)?;
        let mut folder: Vec<_> = rest.split('\\').collect();
        let name = folder.pop().filter(|_| drive.eq_ignore_ascii_case(r"C:\"));
        let file = name.and_then(|name| files.find(&folder, name));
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
            let (its, file) = self.files.find(folder, name)?;
            let whole = folder.iter().copied().chain([its]);
            let whole = whole.fold(String::from("C:"), |all, name| all + "\\" + name);
            Some((whole, file))
        })
    }
    /// Each library that the program needs, once, in the order in which they hear that the program begins: one that others name comes before them (`entry_points.json`).
    ///
    /// They will lie one behind the other, and the first one at `from`.
    ///
    /// One that nobody has goes to `gaps`, if the program may start without it.
    pub fn needs(&self, gaps: &mut Gaps, from: VirtualAddress) -> Result<Needs<'f>, BadFiles> {
        let mut all: Vec<Found<'f>> = Vec::new();
        let mut left = Left::ALL;
        let mut next_at = from;
        let mut heads = PeHeaders::parse(self.file)?;
        let mut file = self.file;
        let mut done = 0usize;
        // Which ones the program itself names.
        let mut first = Vec::new();
        loop {
            // The one whose list is read now. The program is no library.
            let whose = done.checked_sub(1).and_then(|nth| all.get(nth));
            let whose = whose.map(|its| its.name.clone());
            let its = |why: BadFiles| match &whose {
                Some(name) => why.of_library(name),
                None => why,
            };
            let takes = usize::try_from(heads.optional.size_of_image).unwrap_or(usize::MAX);
            let takes = if wrong!(OnlyMemoryCounts) {
                takes
            } else {
                takes.max(file.len())
            };
            left.takes(Limit::Bytes, takes)
                .map_err(|of| its(of.into()))?;
            let named = parse_named_libraries(&heads, file).map_err(PeError::Import);
            let (named, count) = named.map_err(|why| its(why.into()))?;
            left.takes(Limit::Imports, count)
                .map_err(|of| its(of.into()))?;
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
                if found.is_none() && gaps.may_start_without() {
                    left.takes(Limit::Libraries, 1)
                        .map_err(|of| its(of.into()))?;
                    gaps.adds_library(&name);
                    continue;
                }
                names.push(all.len());
                let (path, file) = found.ok_or_else(|| {
                    let function = first.map_or("anything".into(), |its| its.to_string());
                    let library = name.clone();
                    its(if library.eq_ignore_ascii_case(RUNTIME) {
                        BadFiles::NotInTheSystem { library }
                    } else {
                        BadFiles::Missing { library, function }
                    })
                })?;
                if core::ptr::eq(file, self.file) && !wrong!(TheProgramIsALibraryOfItsOwn) {
                    return Err(its(BadFiles::NamesTheProgram));
                }
                left.takes(Limit::Libraries, 1)
                    .map_err(|of| its(of.into()))?;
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
                return Ok(Needs {
                    all: in_order(&first, all),
                    left,
                });
            };
            (heads, file) = (library(next.file, &next.name)?, next.file);
            let of_next = |why: BadFiles| why.of_library(&next.name);
            let count = count_exports(&heads, file).map_err(PeError::Export);
            let count = count.map_err(|why| of_next(why.into()))?;
            left.takes(Limit::Exports, count)
                .map_err(|of| of_next(of.into()))?;
            // Nobody reaches an end here: all of them together have a limit.
            next.at = next_at;
            let len = u64::from(heads.optional.size_of_image);
            let end = next_at.as_u64().checked_add(len);
            let end = end.and_then(|end| end.checked_next_multiple_of(STEP));
            next_at = VirtualAddress::new(end.ok_or(BadFiles::Place)?);
            done = done.saturating_add(1);
        }
    }
}
/// A library begins after those that it names (`entry_points.json`): from the program on, each goes to the ones that its file names, from the first to the last,
/// and has its turn when it comes back from them. If two name each other, whoever is reached first comes last. Whoever isn't reached isn't in the order.
///
/// Bare: places in the list, those that the program names, and for each library those that it names.
pub fn start_order(first: &[usize], names: &[Vec<usize>]) -> Vec<usize> {
    let mut left: Vec<_> = names.iter().map(Some).collect();
    let mut order = Vec::with_capacity(left.len());
    // Those whose own names are being looked at, and which of them comes next. Each is there once at most.
    let mut open: Vec<(usize, &Vec<usize>, usize)> = Vec::new();
    for &from in first {
        let mut next = Some(from);
        loop {
            // Whoever isn't there any more has been reached already.
            let its = next.and_then(|nth| {
                left.get_mut(nth)
                    .and_then(Option::take)
                    .map(|its| (nth, its))
            });
            if let Some((at, its)) = its {
                if wrong!(WhoeverIsNamedFirstBegins) {
                    order.push(at)
                }
                open.push((at, its, 0))
            }
            let Some((_, names, nth)) = open.last_mut() else {
                break;
            };
            next = names.get(*nth).copied();
            *nth = nth.saturating_add(1);
            if next.is_none() {
                if let Some((its, ..)) = open.pop().filter(|_| !wrong!(WhoeverIsNamedFirstBegins)) {
                    order.push(its)
                }
            }
        }
    }
    order
}
/// The libraries in their order.
fn in_order<'f>(first: &[usize], all: Vec<Found<'f>>) -> Vec<Found<'f>> {
    let names: Vec<_> = all.iter().map(|its| its.names.clone()).collect();
    let mut left: Vec<_> = all.into_iter().map(Some).collect();
    let order = start_order(first, &names);
    let all = order
        .into_iter()
        .filter_map(|nth| left.get_mut(nth)?.take());
    all.collect()
}
/// The heads of a library, if there is nothing in it that would have to be done and isn't.
///
/// Bare: somebody's file.
fn library(file: &[u8], name: &str) -> Result<PeHeaders, BadFiles> {
    library_heads(file, file.len()).map_err(|why| {
        let its = match why {
            BadLibrary::File(why) => why.into(),
            BadLibrary::Fixed => BadFiles::Fixed,
            BadLibrary::SharedData => BadFiles::SharedData,
        };
        its.of_library(name)
    })
}

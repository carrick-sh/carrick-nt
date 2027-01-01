//! In which folders a library is looked for that another file names in its list of imports ("Dynamic-link library search order"). Windows' answers are in `late_libraries.json` and `other_files.json`.
//!
//! Whoever asks has the files. A library that is in memory already is taken by its name, and nobody looks for a file then.
use crate::{library::may_lie_beside, program_line::next_listed};
use carrick_wire::wrong;

/// A folder, as somebody knows it who has the program and the file that is loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryIn<'a> {
    /// The one in which the file lies that somebody loads.
    Loaded,
    /// The one of the program's own file.
    Programs,
    /// Windows' two. Nobody has asked Windows about these, and Microsoft's page has them here.
    System,
    /// As above.
    Windows,
    /// The one in which the program is.
    Current,
    /// One of those in the program's `PATH`, as it's written there.
    ///
    /// Bare: a path in UTF-16.
    Listed(&'a [u16]),
}
/// Whether a library's name has a folder or a drive in it. Then nobody looks for it anywhere else.
///
/// Bare: what somebody has written, in UTF-16.
pub fn says_where(name: &[u16]) -> bool {
    let mut units = [b'\\', b'/', b':'].into_iter().map(u16::from);
    units.any(|unit| name.contains(&unit))
}
/// How a program has named the library that it loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaidAs {
    /// With a folder or a drive, as [`says_where`] has it.
    Path,
    /// By its name alone.
    Name,
}
/// Which folders count for what a library needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LooksFor {
    /// The program's own folder, Windows' two, the current one and `PATH`. So it's for what a program's file names too. **The folder of the loaded library isn't among them.**
    AsForAProgram,
    /// `LOAD_WITH_ALTERED_SEARCH_PATH` with a whole path: the library's own folder stands for the program's.
    BesideTheLoaded,
    /// One of the flags that begin with `LOAD_LIBRARY_SEARCH_`. Only the folders that they say count.
    Only(OnlyIn),
}
/// Those folders. Nobody here has `AddDllDirectory`, so there are none of a user's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlyIn {
    loaded: bool,
    programs: bool,
    system: bool,
}
impl LooksFor {
    /// Bare: the flags of `LoadLibraryExW`.
    pub fn of(flags: u32, said: SaidAs) -> LooksFor {
        const ALTERED: u32 = 8;
        const LOADED: u32 = 0x100;
        const PROGRAMS: u32 = 0x200;
        const SYSTEM: u32 = 0x800;
        /// "a combination of LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, and LOAD_LIBRARY_SEARCH_USER_DIRS".
        const DEFAULTS: u32 = 0x1000;
        /// Each that says something, and the one for a user's own folders.
        const ANY: u32 = 0x1f00;
        let has = |flag| flags & flag != 0;
        if has(ANY) && !wrong!(AFlagForOneFolderMeansAll) {
            return LooksFor::Only(OnlyIn {
                loaded: has(LOADED),
                programs: has(PROGRAMS | DEFAULTS),
                system: has(SYSTEM | DEFAULTS),
            });
        }
        if has(ALTERED) && said == SaidAs::Path || wrong!(ItsOwnFolderAlwaysCounts) {
            LooksFor::BesideTheLoaded
        } else {
            LooksFor::AsForAProgram
        }
    }
    /// One folder after the other. Microsoft's own library for C counts only from Windows' folder, and a name with a folder in it means no file at all: no linker writes one.
    ///
    /// Bare: the library's name in UTF-16, and the program's `PATH`.
    pub fn folders<'a>(self, name: &[u16], path: &'a [u16]) -> Folders<'a> {
        let (loaded, programs, system, all) = match self {
            LooksFor::AsForAProgram => (false, true, true, true),
            LooksFor::BesideTheLoaded => (true, false, true, true),
            LooksFor::Only(its) => (its.loaded, its.programs, its.system, false),
        };
        let counts = !says_where(name);
        let beside = counts && may_lie_beside(name);
        let all = all && beside;
        let current = all.then_some(LibraryIn::Current);
        let (early, last) = if wrong!(ThePathComesBeforeTheCurrentFolder) {
            (None, current)
        } else {
            (current, None)
        };
        Folders {
            first: [
                (loaded && beside).then_some(LibraryIn::Loaded),
                (programs && beside).then_some(LibraryIn::Programs),
                (system && counts).then_some(LibraryIn::System),
                all.then_some(LibraryIn::Windows),
                early,
            ]
            .into_iter(),
            listed: if all { path } else { &[] },
            last,
        }
    }
}
/// The folders that are left to look in.
pub struct Folders<'a> {
    first: core::array::IntoIter<Option<LibraryIn<'a>>, 5>,
    /// What is left of `PATH`.
    listed: &'a [u16],
    last: Option<LibraryIn<'a>>,
}
impl<'a> Iterator for Folders<'a> {
    type Item = LibraryIn<'a>;
    fn next(&mut self) -> Option<LibraryIn<'a>> {
        if let Some(its) = self.first.by_ref().flatten().next() {
            return Some(its);
        }
        next_listed(&mut self.listed)
            .map(LibraryIn::Listed)
            .or_else(|| self.last.take())
    }
}

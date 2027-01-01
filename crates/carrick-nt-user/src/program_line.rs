//! Which file a line means, if `CreateProcessW` gets a line and no name. Windows' answers are in `other_files.json`. Whoever asks has the files, and is told where to look.
//!
//! A program that says the file's name means that file, and nobody searches for it. So only lines are in here.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

const QUOTE: u16 = b'"' as u16;
const BETWEEN_FOLDERS: u16 = b';' as u16;
/// "If the file name does not contain an extension, .exe is appended."
const END: &[u8] = b".exe";

/// In which folder somebody has to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LooksIn<'a> {
    /// The name says so itself, seen from the folder in which the caller is.
    AsSaid,
    /// The one in which the caller's own file lies.
    Callers,
    /// The one in which the caller is. Never the one in which the new program begins.
    Current,
    /// Windows' two, as Microsoft's page about `CreateProcessW` has them. Nobody has asked Windows about these, and its folder for programs of 16 bits is left out.
    System,
    /// As above.
    Windows,
    /// One of those in the caller's `PATH`, as it's written there.
    ///
    /// Bare: a path in UTF-16.
    Listed(&'a [u16]),
}
/// One place to look at.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    /// The folder.
    pub folder: LooksIn<'a>,
    name: &'a [u16],
    gets_its_end: bool,
}
impl<'a> Look<'a> {
    /// The file's name there, or the whole path if the line says one. A point at its end is still there, as in every path that a program says.
    ///
    /// Bare: UTF-16.
    pub fn name(self) -> impl Iterator<Item = u16> + Clone + use<'a> {
        let end = if self.gets_its_end && !wrong!(NobodyAddsAnEnd) {
            END
        } else {
            &[]
        };
        let end = end.iter().copied().map(u16::from);
        self.name.iter().copied().chain(end)
    }
}
/// What is in such a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiesThere {
    /// Nothing, or one of the folders on the way isn't there.
    Nothing,
    /// A file, and nobody cares yet whether it's a program.
    File,
    /// A folder.
    Folder,
}
/// What a line says of its program.
#[derive(Clone, Copy, Debug)]
pub struct ProgramLine<'a> {
    /// Up to the second quote, or all of it.
    said: &'a [u16],
    is_quoted: bool,
}
impl<'a> ProgramLine<'a> {
    /// A line that begins with a blank names nobody, and neither does one that begins with two quotes: both are error 87.
    ///
    /// Bare: a line in UTF-16, without its zero.
    pub fn of(line: &'a [u16]) -> Result<ProgramLine<'a>, Win32Error> {
        let quoted = line.strip_prefix(&[QUOTE]);
        let quoted = quoted.filter(|_| !wrong!(AQuoteIsALetter));
        let its = match quoted {
            Some(rest) => ProgramLine {
                said: rest.split(|unit| *unit == QUOTE).next().unwrap_or(rest),
                is_quoted: true,
            },
            None => ProgramLine {
                said: line,
                is_quoted: false,
            },
        };
        let begins = its.said.first();
        let is_nobody = begins.is_none_or(|unit| !its.is_quoted && is_blank(*unit));
        if is_nobody && !wrong!(ABlankIsPassedOver) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        Ok(its)
    }
    /// Where the next name that it may mean ends. Without quotes that could be at any blank, and the shortest one comes first. Several blanks are one end, and nobody has asked Windows about
    /// that.
    ///
    /// Bare: counts of units. 0 is before the first name.
    fn next_end(self, last: usize) -> Option<usize> {
        let blank_at = |at: usize| self.said.get(at).is_none_or(|unit| is_blank(*unit));
        let all = self.said.len();
        let is_end = |at: &usize| {
            let may_end = *at == all || !self.is_quoted && blank_at(*at);
            may_end && at.checked_sub(1).is_some_and(|before| !blank_at(before))
        };
        if wrong!(TheLongestNameComesFirst) {
            let last = if last == 0 {
                all.saturating_add(1)
            } else {
                last
            };
            return (1..last).rev().find(is_end);
        }
        (last.saturating_add(1)..=all).find(is_end)
    }
    /// The first file that is there. Error 2 if none is. A folder with the name that is looked for ends it with error 5, also if there is a file in a later place.
    ///
    /// Whoever looks may fail, and that is the answer then.
    ///
    /// Bare: the caller's `PATH` in UTF-16. What a quote or a name without a folder means there nobody has asked.
    pub fn finds(
        self,
        path: &'a [u16],
        mut looks: impl FnMut(Look<'a>) -> Result<LiesThere, Win32Error>,
    ) -> Result<Look<'a>, Win32Error> {
        let mut end = 0;
        while let Some(next) = self.next_end(end) {
            end = next;
            let name = self.said.get(..end).unwrap_or(self.said);
            for look in (Places { name, path, nth: 0 }) {
                if is_a_file(looks(look)?)? {
                    return Ok(look);
                }
            }
        }
        Err(Win32Error::FILE_NOT_FOUND)
    }
}
fn is_blank(unit: u16) -> bool {
    [b' ', b'\t'].map(u16::from).contains(&unit)
}
/// Where one name is looked for, one place after the other. One with a folder in it is taken as it is, and then once more with `.exe`, whatever it ends with. Any other is looked for in each
/// folder, and only in one form: with `.exe` if it has no point.
struct Places<'a> {
    name: &'a [u16],
    /// What is left of the caller's `PATH`.
    path: &'a [u16],
    /// So many were there already, without those of the `PATH`.
    nth: u8,
}
impl<'a> Iterator for Places<'a> {
    type Item = Look<'a>;
    fn next(&mut self) -> Option<Look<'a>> {
        let has_a_point = has_one_of(self.name, b".");
        let says_where = has_one_of(self.name, br"\/:") && !wrong!(ANameWithAFolderIsSearched);
        let nth = self.nth;
        self.nth = nth.saturating_add(1);
        let (folder, gets_its_end) = if says_where {
            let is_last = has_a_point && wrong!(APointInAPathCounts);
            let gets_its_end = match nth {
                0 => false,
                1 if !is_last => true,
                _ => return None,
            };
            (LooksIn::AsSaid, gets_its_end)
        } else {
            let nth = match nth {
                0 | 1 if wrong!(TheCurrentFolderComesFirst) => nth ^ 1,
                _ => nth,
            };
            let folder = match nth {
                0 => LooksIn::Callers,
                1 => LooksIn::Current,
                2 => LooksIn::System,
                3 => LooksIn::Windows,
                _ => LooksIn::Listed(next_listed(&mut self.path)?),
            };
            (folder, !has_a_point || wrong!(EveryNameGetsAnEnd))
        };
        Some(Look {
            folder,
            name: self.name,
            gets_its_end,
        })
    }
}
/// The next folder in a `PATH`, which is cut off there. An empty one is none.
pub(crate) fn next_listed<'a>(path: &mut &'a [u16]) -> Option<&'a [u16]> {
    while !path.is_empty() {
        let end = path.iter().position(|unit| *unit == BETWEEN_FOLDERS);
        let (folder, rest) = path.split_at_checked(end.unwrap_or(path.len()))?;
        *path = rest.get(1..).unwrap_or_default();
        if !folder.is_empty() {
            return Some(folder);
        }
    }
    None
}
fn has_one_of(name: &[u16], units: &[u8]) -> bool {
    let mut units = units.iter().copied().map(u16::from);
    units.any(|unit| name.contains(&unit))
}
fn is_a_file(there: LiesThere) -> Result<bool, Win32Error> {
    match there {
        LiesThere::File => Ok(true),
        LiesThere::Folder if !wrong!(AFolderIsPassedOver) => Err(Win32Error::ACCESS_DENIED),
        LiesThere::Folder | LiesThere::Nothing => Ok(false),
    }
}

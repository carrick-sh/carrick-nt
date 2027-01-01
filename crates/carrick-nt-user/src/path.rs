//! From what a program calls a file to its whole path.
//!
//! "Naming Files, Paths, and Namespaces" and "File path formats on Windows systems" have the rules, and `file_opens.json` what Windows says to them.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;
use core::{iter, mem, ops::Range};

const BACKSLASH: u16 = b'\\' as u16;
const COLON: u16 = b':' as u16;
const POINT: u16 = b'.' as u16;
const SPACE: u16 = b' ' as u16;
const STARS: [u16; 2] = [b'*' as u16, b'?' as u16];

fn is_slash(unit: u16) -> bool {
    unit == BACKSLASH || unit == u16::from(b'/')
}

/// All files of a program are on this drive, and a program begins in the drive's own folder.
///
/// Bare: a unit of UTF-16.
pub const DRIVE_LETTER: u16 = b'C' as u16;
/// "MAX_PATH, which is defined as 260 characters", and a zero is one of them.
pub const LONGEST_PATH: usize = 259;

/// What a path begins with, and where no `..` leads out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root<'p> {
    /// `C:`
    Drive(u16),
    /// `\\server\share`, without the first two.
    Share(&'p [u16]),
    /// `\\.`
    Device,
    /// `\\.\nul`, the device that has nothing and takes everything.
    Nothing,
    /// `\\?`
    AsItIs,
}
impl<'p> Root<'p> {
    /// Without a backslash at its end.
    fn units_backwards(self) -> impl Iterator<Item = u16> + Clone + use<'p> {
        let (before, share, letter): (&[u8], &[u16], _) = match self {
            Root::Drive(letter) => (b"", &[], Some(letter)),
            Root::Share(its) => (br"\\", its, None),
            Root::Device | Root::Nothing => (br"\\.", &[], None),
            Root::AsItIs => (br"\\?", &[], None),
        };
        let share = share.iter().rev().copied();
        let share = share.map(|unit| if is_slash(unit) { BACKSLASH } else { unit });
        let letter = letter.into_iter().flat_map(|its| [COLON, its]);
        let before = before.iter().rev().copied().map(u16::from);
        share.chain(letter).chain(before)
    }
}
/// What begins with `\\`, and what is behind that. `None` for any other path.
fn behind_two_slashes(said: &[u16]) -> Option<(Root<'_>, &[u16])> {
    let [a, b, rest @ ..] = said else {
        return None;
    };
    if !is_slash(*a) || !is_slash(*b) {
        return None;
    }
    if let [kind, slash, rest @ ..] = rest
        && is_slash(*slash)
    {
        if *kind == u16::from(b'?') {
            return Some((Root::AsItIs, rest));
        }
        if *kind == POINT {
            return Some((Root::Device, rest));
        }
    }
    // Both names belong to the root.
    let mut slashes = (0..).zip(rest).filter(|(_, its)| is_slash(**its));
    let end = slashes.nth(1).map_or(rest.len(), |(at, _)| at);
    let (share, rest) = rest.split_at_checked(end)?;
    Some((Root::Share(share), rest))
}
/// A whole path. It isn't written down anywhere: it's what a program has said, and the folder that it's in.
#[derive(Clone, Copy, Debug)]
pub struct WholePath<'p> {
    root: Root<'p>,
    /// The current folder if the path begins there, or nothing.
    folder: &'p [u16],
    said: &'p [u16],
}
impl<'p> WholePath<'p> {
    /// `folder` is the current one: what is behind `C:\`, without a backslash at its end. `None` if the program has said nothing, and blanks are nothing (`memory_limits.json`).
    ///
    /// Bare: paths in UTF-16.
    pub fn of(said: &'p [u16], folder: &'p [u16]) -> Option<WholePath<'p>> {
        let is_nothing = |its: &[u16]| its.iter().all(|unit| *unit == SPACE);
        if said.is_empty() || (is_nothing(said) && !wrong!(ABlankIsAName)) {
            return None;
        }
        let none: &[u16] = &[];
        let its = |(root, folder, said)| WholePath { root, folder, said };
        if let Some((root, rest)) = behind_two_slashes(said) {
            return Some(its((root, none, rest)));
        }
        let last = said.rsplit(|unit| is_slash(*unit)).next();
        if let Some(name) = last.filter(|name| is_the_empty_device(name)) {
            return Some(its((Root::Nothing, none, name)));
        }
        let (letter, rest) = match said {
            [letter, COLON, rest @ ..] => (*letter, rest),
            _ => (DRIVE_LETTER, said),
        };
        let begins_there = rest.first().is_some_and(|its| is_slash(*its));
        let is_here = is_the_drive(letter) && !begins_there;
        let folder = if is_here { folder } else { none };
        Some(its((Root::Drive(letter), folder, rest)))
    }
    /// Its names, the last one first, because a `..` takes back the one before it.
    fn names_backwards(self) -> impl Iterator<Item = &'p [u16]> + Clone {
        let mut is_last = true;
        let said = self.said.rsplit(|unit| is_slash(*unit)).map(move |name| {
            if mem::take(&mut is_last) {
                without_points_and_spaces(name)
            } else {
                without_one_point(name)
            }
        });
        let folder = self.folder.rsplit(|unit| *unit == BACKSLASH);
        let mut too_many = 0usize;
        said.chain(folder).filter(move |name| match name {
            [] | [POINT] => false,
            [POINT, POINT] if wrong!(TwoPointsAreSkipped) => false,
            [POINT, POINT] => {
                too_many = too_many.saturating_add(1);
                false
            }
            _ => match too_many.checked_sub(1) {
                Some(left) => {
                    too_many = left;
                    false
                }
                None => true,
            },
        })
    }
    /// What is behind `\\?\`, letter for letter. `None` if the path begins otherwise.
    pub(crate) fn as_it_is(self) -> Option<&'p [u16]> {
        (self.root == Root::AsItIs).then_some(self.said)
    }
    /// The first name behind `\\.\`. `None` if the path begins otherwise, or if there is none.
    pub(crate) fn device(self) -> Option<&'p [u16]> {
        let is_one = self.root == Root::Device;
        is_one.then(|| self.names_backwards().last()).flatten()
    }
    /// It begins neither with `\\.\` nor with `\\?\`, and it isn't the empty device.
    pub(crate) fn is_on_a_drive_or_share(self) -> bool {
        matches!(self.root, Root::Drive(_) | Root::Share(_))
    }
    /// Whether nothing but a folder can be there.
    fn ends_with_a_slash(self) -> bool {
        self.said.last().is_some_and(|its| is_slash(*its))
    }
    /// All of it, the last unit first, without a zero.
    ///
    /// Bare: UTF-16.
    pub fn units_backwards(self) -> impl Iterator<Item = u16> + Clone + use<'p> {
        let is_bare = self.names_backwards().next().is_none();
        let is_drive = matches!(self.root, Root::Drive(_));
        let end = self.ends_with_a_slash() || (is_bare && is_drive);
        let names = self.names_backwards().flat_map(|name| {
            let its = name.iter().rev().copied();
            its.chain(iter::once(BACKSLASH))
        });
        let end = end.then_some(BACKSLASH).into_iter();
        end.chain(names).chain(self.root.units_backwards())
    }
    /// Bare: a count of units, without a zero.
    pub fn count(self) -> usize {
        self.units_backwards().count()
    }
    /// Where the last name begins. `None` if a backslash is at the end.
    ///
    /// Bare: a count of units.
    pub fn last_name_at(self) -> Option<usize> {
        let last = self.names_backwards().next()?;
        let is_name = !self.ends_with_a_slash() && self.root != Root::Nothing;
        is_name.then(|| self.count().saturating_sub(last.len()))
    }
    /// Where a file with this path would be. An error if no file can have it, or if it's in a place that a program doesn't have here.
    pub fn place(self) -> Result<Spot<'p>, Win32Error> {
        self.place_of(is_a_name)
    }
    /// The same for a list, where the last name can have `*` and `?` in it.
    pub fn place_of_pattern(self) -> Result<Spot<'p>, Win32Error> {
        self.place_of(|name| {
            name.iter()
                .all(|unit| STARS.contains(unit) || is_a_name(&[*unit]))
        })
    }
    /// What Windows says of the empty device if a program asks for its attributes by name. `None` if the name means something else.
    ///
    /// A short name such as `NUL` or `C:\NUL` has some, and one that begins with `\\.\` has none (`null_device.json`). Nobody gets all that there is
    /// to know: Go's `os.Stat` opens the device then.
    ///
    /// Bare: the attributes are bits of Microsoft's.
    pub fn is_the_device(self, wants: Wants) -> Option<Result<u32, Win32Error>> {
        if self.place() != Ok(Spot::Nothing) {
            return None;
        }
        Some(match (wants, self.root) {
            (Wants::All, _) if wrong!(NobodyFindsNul) => Err(Win32Error::FILE_NOT_FOUND),
            (Wants::Attributes, Root::Nothing) => Ok(OF_THE_DEVICE),
            (Wants::Attributes | Wants::All, _) => Err(Win32Error::INVALID_PARAMETER),
        })
    }
    fn place_of(self, last_is_right: impl Fn(&[u16]) -> bool) -> Result<Spot<'p>, Win32Error> {
        match self.root {
            Root::Drive(letter) if is_the_drive(letter) => {
                let mut names = self.names_backwards();
                let is_right = names.next().is_none_or(last_is_right) && names.all(is_a_name);
                if !is_right && !wrong!(AnyNameIsAName) {
                    return Err(Win32Error::INVALID_NAME);
                }
                let is_too_long = self.count() > LONGEST_PATH;
                if is_too_long {
                    return Err(Win32Error::PATH_NOT_FOUND);
                }
                Ok(Spot::Made)
            }
            Root::Drive(_) => Err(Win32Error::PATH_NOT_FOUND),
            Root::Share(_) => Err(Win32Error::BAD_NETPATH),
            Root::Nothing => Ok(Spot::Nothing),
            Root::Device => {
                let is_it = is_the_empty_device(self.said) && !wrong!(OnlyTheShortNameIsNul);
                is_it
                    .then_some(Spot::Nothing)
                    .ok_or(Win32Error::FILE_NOT_FOUND)
            }
            Root::AsItIs => match self.said {
                [letter, COLON, BACKSLASH, rest @ ..] if is_the_drive(*letter) => {
                    // One backslash at the end only says that it's a folder.
                    let names = rest.strip_suffix(&[BACKSLASH]).unwrap_or(rest);
                    let mut all = names.rsplit(|unit| *unit == BACKSLASH);
                    let last = all.next().unwrap_or_default();
                    let is_right = !last.is_empty() && last_is_right(last) && all.all(is_a_name);
                    let is_right = is_right || rest.is_empty();
                    let its = Spot::Said(rest);
                    is_right.then_some(its).ok_or(Win32Error::INVALID_NAME)
                }
                _ => Err(Win32Error::PATH_NOT_FOUND),
            },
        }
    }
}
/// `FILE_ATTRIBUTE_ARCHIVE`, of all things.
const OF_THE_DEVICE: u32 = 0x20;
/// What a program wants to know of a file that it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    /// `GetFileAttributesW`
    Attributes,
    /// Its times and its length too: `GetFileAttributesExW`.
    All,
}
/// Where the kernel finds the path below the drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot<'p> {
    /// In what [`WholePath::units_backwards`] says, behind `C:\`. It isn't longer than [`LONGEST_PATH`].
    Made,
    /// A program that writes `\\?\` has written the whole path itself.
    ///
    /// Bare: what is behind `C:\`, in UTF-16.
    Said(&'p [u16]),
    /// It isn't on the drive. It's the device that has nothing and takes everything.
    Nothing,
}

fn is_the_drive(letter: u16) -> bool {
    let its = u8::try_from(letter).map(|its| its.to_ascii_uppercase().into());
    its == Ok(DRIVE_LETTER)
}
/// "NUL", also behind the path of a folder (`file_opens.json`).
fn is_the_empty_device(said: &[u16]) -> bool {
    let large = |unit: &u16| u8::try_from(*unit).map_or(0, |its| its.to_ascii_uppercase());
    said.iter().map(large).eq(*b"NUL")
}
fn stays_as_it_is(name: &[u16]) -> bool {
    matches!(name, [POINT] | [POINT, POINT]) || wrong!(APointAtTheEndStays)
}
/// At the end of a path "all trailing periods and spaces" go.
fn without_points_and_spaces(name: &[u16]) -> &[u16] {
    if stays_as_it_is(name) {
        return name;
    }
    let end = name.iter().rposition(|its| ![POINT, SPACE].contains(its));
    let len = end.map_or(0, |last| last.saturating_add(1));
    name.get(..len).unwrap_or(name)
}
/// Before that, "If a segment ends in a single period, that period is removed".
fn without_one_point(name: &[u16]) -> &[u16] {
    match name {
        _ if stays_as_it_is(name) => name,
        [.., POINT, POINT] => name,
        [rest @ .., POINT] => rest,
        _ => name,
    }
}
/// Where the names are in a path, as a program has said it, for somebody who wants to write each as it is in its folder (`GetLongPathNameW`). Each is as long there as here.
///
/// Neither a drive nor `.` and `..` are names. One with a point or a space at its end isn't among them either: Windows leaves that off, and then it's shorter. Nobody has asked what comes of it there.
///
/// Bare: a path in UTF-16, and places in it.
pub fn names_in(said: &[u16]) -> impl Iterator<Item = Range<usize>> {
    let mut next = 0usize;
    let parts = said.split(|unit| is_slash(*unit)).map(move |part| {
        let (from, to) = (next, next.saturating_add(part.len()));
        next = to.saturating_add(1);
        let colon = part.iter().position(|unit| *unit == COLON);
        from.saturating_add(colon.map_or(0, |at| at.saturating_add(1)))..to
    });
    parts.filter(|its| {
        let name = said.get(its.clone()).unwrap_or_default();
        let is_whole = name.last().is_some_and(|its| ![POINT, SPACE].contains(its));
        is_a_name(name) && (is_whole || wrong!(APointIsAName))
    })
}
/// Whether somebody who should name a folder has named none: one space is as good as no letter (`node_small.json`).
///
/// Bare: a path in UTF-16, as a program has said it.
pub fn names_no_folder(said: &[u16]) -> bool {
    let blank = |unit: &u16| *unit == SPACE && !wrong!(ASpaceIsAFolder);
    said.iter().all(blank)
}
/// Whether a file could have this name. "Naming Files, Paths, and Namespaces" has the letters that none can have.
///
/// Bare: a name in UTF-16.
pub fn is_a_name(name: &[u16]) -> bool {
    let forbidden = |unit: &u16| {
        let letter = u8::try_from(*unit).unwrap_or(b'x');
        letter < b' ' || br#"<>|"?*:/"#.contains(&letter)
    };
    !name.is_empty() && !name.iter().any(forbidden)
}

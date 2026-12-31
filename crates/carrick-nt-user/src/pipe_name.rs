//! What a program calls a pipe: `\\.\pipe\NAME` or `\\?\pipe\NAME`. "Pipe Names" and "Naming Files, Paths, and Namespaces" have the rules, and
//! `named_pipes.json` what Windows says to them.
use crate::WholePath;
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;
use core::iter;

const BACKSLASH: u16 = b'\\' as u16;
const SLASH: u16 = b'/' as u16;
/// The device in which all pipes are.
const PIPE: &str = "pipe";

/// How a name begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begins {
    /// `\\.\`. What is behind it is an ordinary path: `/` is `\`, and a point at the end goes.
    AsAPath,
    /// `\\?\`. What is behind it is the name, letter for letter.
    AsItIs,
}
/// The name of a pipe, without `\\.\pipe\`. It isn't written down anywhere: it's a part of what the program has said.
///
/// Which size its letters have doesn't matter, as in the name of a file: [`large_name`](crate::large_name).
#[derive(Clone, Copy, Debug)]
pub struct PipeName<'p> {
    begins: Begins,
    path: WholePath<'p>,
    /// What is behind [`PIPE`] and its backslash.
    ///
    /// Bare: a count of units.
    count: usize,
}
/// What a path in the device of all pipes leads to.
enum Leads<'p> {
    To(PipeName<'p>),
    /// `\\.\pipe`
    ToTheDevice,
    /// `\\.\pipe\`, the list of all pipes.
    ToTheList,
    /// A name with a backslash at its end. Windows says that of it when somebody opens it. Nobody has asked what it says when somebody makes one.
    ToAFolder,
    TooLong,
}
impl<'p> PipeName<'p> {
    /// No name behind `pipe\` is longer. In all, a path can have 512 letters behind `\\?\`, a number of our own, and 259 behind
    /// `\\.\`, as any path.
    ///
    /// Bare: a count of units.
    pub const LONGEST: usize = LONGEST_AS_IT_IS - (r"\\?\".len() + PIPE.len() + 1);

    /// For whoever makes a pipe (`CreateNamedPipeW`).
    pub fn to_make(path: WholePath<'p>) -> Result<PipeName<'p>, Win32Error> {
        if path.is_on_a_drive_or_share() {
            return Err(Win32Error::INVALID_NAME);
        }
        match Leads::of(path) {
            Some(Leads::To(name)) => Ok(name),
            Some(Leads::ToTheDevice) => Err(Win32Error::ACCESS_DENIED),
            Some(Leads::ToTheList | Leads::ToAFolder) => Err(Win32Error::INVALID_NAME),
            Some(Leads::TooLong) => Err(Win32Error::PATH_NOT_FOUND),
            // Another device, or none.
            None => Err(Win32Error::FILE_NOT_FOUND),
        }
    }
    /// For whoever opens one (`CreateFileW`). `None` if the path has nothing to do with pipes. Then it may be a file's.
    pub fn to_open(path: WholePath<'p>) -> Option<Result<PipeName<'p>, Win32Error>> {
        if let Some(said) = path.as_it_is()
            && is_a_slash_behind_it(said)
        {
            return Some(Err(Win32Error::FILE_NOT_FOUND));
        }
        Some(match Leads::of(path)? {
            Leads::To(name) => Ok(name),
            // Windows opens both, and lists all pipes. Nobody has written that here.
            Leads::ToTheDevice | Leads::ToTheList => Err(Win32Error::INVALID_FUNCTION),
            Leads::ToAFolder => Err(Win32Error::INVALID_NAME),
            Leads::TooLong => Err(Win32Error::PATH_NOT_FOUND),
        })
    }
    /// Whether somebody can wait for a pipe that is called so (`WaitNamedPipeW`). That knows only one of the two beginnings.
    pub fn may_be_waited_for(self) -> Result<(), Win32Error> {
        match self.begins {
            Begins::AsItIs if !wrong!(EveryPipeCanBeWaitedFor) => Err(Win32Error::BAD_PATHNAME),
            Begins::AsAPath | Begins::AsItIs => Ok(()),
        }
    }
    /// Writes it, without a zero, and gives it back.
    ///
    /// Bare: UTF-16.
    pub fn written(self, room: &mut [u16; PipeName::LONGEST]) -> &[u16] {
        fn puts(to: &mut [u16], units: impl Iterator<Item = u16>) {
            // The last one first, as a path has them.
            for (to, unit) in to.iter_mut().rev().zip(units) {
                *to = unit
            }
        }
        let to = room.get_mut(..self.count).unwrap_or_default();
        match self.path.as_it_is() {
            Some(said) => puts(to, said.iter().rev().copied()),
            None => puts(to, self.path.units_backwards()),
        }
        to
    }
    /// Bare: a count of units, without a zero.
    pub fn count(self) -> usize {
        self.count
    }
}
/// Bare: a count of units.
const LONGEST_AS_IT_IS: usize = 512;
impl<'p> Leads<'p> {
    /// `None` if it's another device, or a file.
    fn of(path: WholePath<'p>) -> Option<Leads<'p>> {
        let (begins, count, ends) = match path.as_it_is() {
            Some(said) => {
                let (device, name) = match said.iter().position(|unit| *unit == BACKSLASH) {
                    Some(at) => (said.get(..at)?, said.get(at..)?),
                    None => (said, [].as_slice()),
                };
                if !is_pipe(device) {
                    return None;
                }
                (Begins::AsItIs, name.len(), said.last() == Some(&BACKSLASH))
            }
            None => {
                let device = path.device()?;
                if !is_pipe(device) {
                    return None;
                }
                let before = r"\\.\".len().saturating_add(device.len());
                let behind = path.count().saturating_sub(before);
                let ends = path.units_backwards().next() == Some(BACKSLASH);
                (Begins::AsAPath, behind, ends)
            }
        };
        // The first unit is the backslash behind the device.
        let Some(count) = count.checked_sub(1) else {
            return Some(Leads::ToTheDevice);
        };
        let is_too_long = match begins {
            Begins::AsAPath => path.count() > crate::LONGEST_PATH,
            Begins::AsItIs => count > PipeName::LONGEST,
        };
        Some(if count == 0 {
            Leads::ToTheList
        } else if is_too_long && !wrong!(APipesNameHasNoEnd) {
            Leads::TooLong
        } else if ends && !wrong!(APipeMayBeAFolder) {
            Leads::ToAFolder
        } else {
            let name = PipeName {
                begins,
                path,
                count,
            };
            Leads::To(name)
        })
    }
}
fn is_pipe(device: &[u16]) -> bool {
    if wrong!(APipesDeviceHasSmallLetters) {
        return device.iter().copied().eq(PIPE.encode_utf16());
    }
    crate::is_same_name(device.iter().copied(), PIPE.encode_utf16())
}
/// `pipe/`: behind `\\?\` that is no beginning of anything.
fn is_a_slash_behind_it(said: &[u16]) -> bool {
    let beginning = PIPE.encode_utf16().chain(iter::once(SLASH));
    let len = beginning.clone().count();
    let is_so = said
        .get(..len)
        .is_some_and(|its| crate::is_same_name(its.iter().copied(), beginning));
    is_so && !wrong!(ASlashEndsAnyWord)
}

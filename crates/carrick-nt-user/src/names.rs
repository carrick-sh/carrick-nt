//! Whether two names of files are the same. The host asks as it takes a folder, the kernel as it looks for a file, and `kernel32` as it
//! looks for a pattern. With two answers to that question a program could find only one of two files.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;
use core::{char, str};

/// Whether these are one name for Windows, which doesn't look at the size of letters.
///
/// Bare: names in UTF-16, as programs write them.
pub fn is_same_name(
    one: impl IntoIterator<Item = u16>,
    other: impl IntoIterator<Item = u16>,
) -> bool {
    large_name(one).eq(large_name(other))
}
/// The name in large letters. Two names are the same if these are, so somebody who has many can sort them.
///
/// Bare: as above.
pub fn large_name(name: impl IntoIterator<Item = u16>) -> impl Iterator<Item = u16> {
    name.into_iter().map(large)
}
/// The large form of a letter, if that is one unit too and leads back to this letter. Everything else is only itself.
///
/// So `ä` and `Ä` are the same, and these aren't: `ı` and `I`, `ς` and `Σ`, the sign for Kelvin and `k`, and all letters of two units. All of that is
/// in `file_rules.json`. Windows has another table for rare letters (`node_small.json`), and `docs/windows.md` says why ours stays.
///
/// Bare: a unit of UTF-16.
fn large(unit: u16) -> u16 {
    if unit < 0x80 && !wrong!(TheSizeOfALetterCounts) {
        return u8::try_from(unit).map_or(unit, |its| its.to_ascii_uppercase().into());
    }
    let only = |mut all: char::ToUppercase| all.next().filter(|_| all.next().is_none());
    let back = |its: char| {
        let mut all = its.to_lowercase();
        all.next().filter(|_| all.next().is_none())
    };
    let letter = char::from_u32(unit.into());
    let large = letter.and_then(|its| only(its.to_uppercase()));
    let leads_back = |its: &char| back(*its) == letter || wrong!(AnyLargeLetterWillDo);
    let large = large.filter(leads_back);
    let large = large.and_then(|its| u16::try_from(u32::from(its)).ok());
    large
        .filter(|_| !wrong!(TheSizeOfALetterCounts))
        .unwrap_or(unit)
}
/// The first letter of a name as a folder has it, for whoever keeps names by their letters: what it is, and how many bytes it takes. Two names have the
/// same letters if [`is_same_name`] says so, and only then.
///
/// Linux programs give files names that are no text. A byte of such a name is only itself, and no letter is the same. So `0xe4` isn't `ä`.
///
/// Bare: what is left of a name, in UTF-8. Then a number that says nothing but which letters are one, and a count of bytes.
pub fn first_letter(rest: &[u8]) -> (u32, usize) {
    /// Behind the last one that there is.
    const NO_LETTER: u32 = 0x11_0000;
    let first = rest.first().copied().unwrap_or_default();
    // So many bytes it says that it has.
    let long = match first {
        0..0x80 => 1,
        0x80..0xe0 => 2,
        0xe0..0xf0 => 3,
        0xf0.. => 4,
    };
    let text = rest.get(..long).and_then(|its| str::from_utf8(its).ok());
    let Some(letter) = text.and_then(|its| its.chars().next()) else {
        let its = u32::from(first);
        if wrong!(ABadByteIsALetter) {
            return (its, 1);
        }
        return (NO_LETTER | its, 1);
    };
    let is = u16::try_from(u32::from(letter));
    (is.map_or(letter.into(), |its| large(its).into()), long)
}
/// Whether `FindFirstFileExW` takes what it gets besides the name (`copy_rules.json`). This comes before the look at the name.
///
/// Each of these numbers has a sign, and whatever is below 0 counts as the first one. Nobody has asked for more of those than -1.
///
/// Bare: how much is told of each name, which of the names are wanted, and the flags.
pub const fn may_search(level: i32, op: i32, flags: u32) -> Result<(), Win32Error> {
    /// `FindExInfoBasic`: without the short name.
    const LEVELS: i32 = 1;
    /// `FindExSearchLimitToDirectories`. "This is an advisory flag", and no folder is left out without it or with it.
    const FOLDERS: i32 = 1;
    /// `FindExSearchLimitToDevices`.
    const DEVICES: i32 = 2;
    /// Large letters count, many names come at once, and only those that are here.
    const FLAGS: u32 = 1 | 2 | 4;
    if level > LEVELS || op > DEVICES || flags & !FLAGS != 0 {
        return Err(Win32Error::INVALID_PARAMETER);
    }
    if op > FOLDERS {
        return Err(Win32Error::NOT_SUPPORTED);
    }
    Ok(())
}
/// Whether a name fits a pattern (`FindFirstFileW`): `*` is any letters or none, and `?` is one. `*.*` is every name, with or without a point.
///
/// Bare: as above.
pub fn fits_pattern(name: &[u16], pattern: &[u16]) -> bool {
    const ANY: u16 = b'*' as u16;
    const ONE: u16 = b'?' as u16;
    if pattern == [ANY, b'.' as u16, ANY] {
        return true;
    }
    let (mut at, mut by) = (0usize, 0usize);
    // Behind the last star, and how much of the name it has.
    let mut star = None;
    while let Some(unit) = name.get(at) {
        match pattern.get(by) {
            Some(&ANY) => {
                by = by.saturating_add(1);
                star = Some((by, at));
                continue;
            }
            Some(want) if *want == ONE || large(*want) == large(*unit) => {
                at = at.saturating_add(1);
                by = by.saturating_add(1);
                continue;
            }
            Some(_) | None => {}
        }
        // The star takes one letter more. Without a star it doesn't fit.
        let Some((behind, has)) = star else {
            return false;
        };
        at = has.saturating_add(1);
        by = behind;
        star = Some((behind, at));
    }
    let rest = pattern.get(by..).unwrap_or_default();
    rest.iter().all(|unit| *unit == ANY) || wrong!(APatternMayGoOn)
}

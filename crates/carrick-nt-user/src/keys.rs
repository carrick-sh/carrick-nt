//! The registry, which isn't there: what a program hears that looks for a key.
//!
//! The seven keys that every Windows begins with are parents that a program can name, and nothing is below them. All of it is as in `node_registry.json`.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// How the program has written the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    /// In bytes: `RegOpenKeyExA`.
    Narrow,
    /// In UTF-16: `RegOpenKeyExW`.
    Wide,
}
/// What is known of a key's name. Whatever else is in it makes no difference where no key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyName {
    /// It's empty, or there is none. That means the parent.
    Nothing,
    /// It begins with a backslash.
    BeginsWithABackslash,
    /// It has more letters than any key's.
    TooLong,
    /// Any other.
    Some,
}
impl KeyName {
    /// Windows takes 256 letters and refuses 300. Nobody has asked where between them the edge is.
    const MOST: usize = 256;
    /// From all of its letters, without the zero. Nobody reads more of them than one too many.
    ///
    /// Bare: a letter in either form. Only a backslash means something.
    pub fn of(mut letters: impl Iterator<Item = u16>) -> KeyName {
        let Some(first) = letters.next() else {
            return KeyName::Nothing;
        };
        let rest = if wrong!(ANameIsReadToItsEnd) {
            letters.count()
        } else {
            letters.take(Self::MOST).count()
        };
        if rest >= Self::MOST {
            KeyName::TooLong
        } else if first == u16::from(b'\\') {
            KeyName::BeginsWithABackslash
        } else {
            KeyName::Some
        }
    }
}
/// What a program hears, and what becomes of the place for the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opens {
    /// What the call says.
    pub error: Win32Error,
    /// `None` leaves it as it was.
    ///
    /// Bare: a handle, as the program reads it.
    pub place: Option<u64>,
}
/// `RegOpenKeyExA` and `RegOpenKeyExW`, once there is a place for the key. A wrong parent is named before a wrong name.
///
/// Bare: a handle, as the program says it.
pub fn opens_key(parent: u64, name: KeyName, letters: Letters) -> Opens {
    /// `HKEY_CLASSES_ROOT` and those behind it. winreg.h makes each out of a number of 32 bits with a sign, so a program may have ones in the upper half.
    const FIRST: u32 = 0x8000_0000;
    /// `HKEY_CURRENT_CONFIG`.
    const HARDWARE_NOW: u32 = 5;
    let is_one = |nth: u32| {
        let its = FIRST.saturating_add(nth);
        [u64::from(its), u64::from(its) | u64::from(u32::MAX) << 32].contains(&parent)
    };
    let is_parent = (0..7).any(is_one) || wrong!(EverythingIsAParent);
    let error = match name {
        _ if !is_parent => Win32Error::INVALID_HANDLE,
        KeyName::Nothing if !wrong!(TheParentIsntThere) => {
            return Opens {
                error: Win32Error::NONE,
                place: Some(parent),
            };
        }
        KeyName::BeginsWithABackslash => Win32Error::BAD_PATHNAME,
        KeyName::TooLong => Win32Error::INVALID_PARAMETER,
        KeyName::Nothing | KeyName::Some => Win32Error::FILE_NOT_FOUND,
    };
    // Windows does so with a name in bytes, and nobody knows why.
    let is_left = letters == Letters::Narrow
        && (parent == 0 || parent == u64::MAX || is_one(HARDWARE_NOW))
        && !wrong!(NoPlaceIsLeftAlone);
    Opens {
        error,
        place: (!is_left).then_some(0),
    }
}

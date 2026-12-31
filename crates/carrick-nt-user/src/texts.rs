//! Texts in UTF-8 and in UTF-16 (`MultiByteToWideChar` and `WideCharToMultiByte`). Every code page here is UTF-8, as on the Windows of our
//! recordings (`rust_asks.json`).
use carrick_nt_abi::Win32Error;
use carrick_wire::{low_half, wrong};
use core::iter::Peekable;

/// The code page that every program here has, and the only one.
///
/// Bare: `CP_UTF8`, as a program sees it.
pub const CODE_PAGE: u32 = 65001;
/// What a letter becomes that can't be one.
const DAMAGED: char = char::REPLACEMENT_CHARACTER;

/// In which way a program wants a text changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Into {
    /// UTF-8 becomes UTF-16.
    Wide,
    /// UTF-16 becomes UTF-8.
    Narrow,
}
impl Into {
    /// `MB_ERR_INVALID_CHARS`, and `WC_ERR_INVALID_CHARS`.
    fn strict(self) -> u32 {
        match self {
            Into::Wide => 8,
            Into::Narrow => 0x80,
        }
    }
    /// All others that winnls.h names. Microsoft's page says that UTF-8 takes none of them. Windows takes each one that `text_flags.exe` asked about, and they change nothing.
    fn others(self) -> u32 {
        match self {
            // `MB_PRECOMPOSED`, `MB_COMPOSITE` and `MB_USEGLYPHCHARS`.
            Into::Wide => 1 | 2 | 4,
            // `WC_DISCARDNS`, `WC_SEPCHARS`, `WC_DEFAULTCHAR`, `WC_COMPOSITECHECK` and `WC_NO_BEST_FIT_CHARS`.
            Into::Narrow => 0x10 | 0x20 | 0x40 | 0x200 | 0x400,
        }
    }
}
/// How long the text is that a program gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    /// So many bytes or units.
    Units(usize),
    /// Up to its zero, and that one too.
    ToItsZero,
}
/// What a program wants, once nothing is wrong with the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rewrite {
    /// How long the text is.
    pub length: Length,
    /// A damaged letter is an error.
    strict: bool,
    /// `None` if the program only asks how much room it needs.
    room: Option<usize>,
}
impl Rewrite {
    /// Bare: the code page, the flags, the length and the room, as a program passes them.
    pub fn of(into: Into, page: u32, how: u32, len: i32, room: i32) -> Result<Rewrite, Win32Error> {
        // `CP_ACP`, `CP_OEMCP` and `CP_THREAD_ACP`.
        if ![0, 1, 3, CODE_PAGE].contains(&page) {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        // Without a text the flags don't matter (`text_rules.json`).
        if len == 0 {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        if how & !(into.strict() | into.others()) != 0 {
            return Err(Win32Error::INVALID_FLAGS);
        }
        let room = usize::try_from(room).map_err(|_| Win32Error::INVALID_PARAMETER)?;
        let length = match usize::try_from(len) {
            Ok(len) => Length::Units(len),
            Err(_) => Length::ToItsZero,
        };
        Ok(Rewrite {
            length,
            strict: if wrong!(EveryFlagIsStrict) {
                how != 0
            } else {
                how & into.strict() != 0
            },
            room: (room > 0).then_some(room),
        })
    }
    /// `to` gets each unit with its place. Gives back how many there are, or how many there would be.
    ///
    /// Bare: a text, and a count of units, as a program wants them.
    pub fn widens(
        self,
        text: impl Iterator<Item = u8>,
        mut to: impl FnMut(usize, u16),
    ) -> Result<i32, Win32Error> {
        // Half of a pair may still fit, and then it comes. That is no slip: a letter in UTF-8 comes whole or not at all, and Windows does both.
        self.each(text.letters(), |letter, at| {
            let mut units = [0; 2];
            let room = self.room.unwrap_or(usize::MAX);
            for (nth, unit) in letter.encode_utf16(&mut units).iter().enumerate() {
                let place = at.saturating_add(nth);
                let is_whole = at.saturating_add(letter.len_utf16()) <= room;
                if place >= room || wrong!(APairComesWhole) && !is_whole {
                    return Err(nth);
                }
                if self.room.is_some() || wrong!(AQuestionForRoomWrites) {
                    to(place, *unit)
                }
            }
            Ok(letter.len_utf16())
        })
        .0
    }
    /// The same in the other direction. `says` hears whether a letter was replaced, but only once the whole text has been through, also if a damaged letter is an error then (`node_again.json`).
    ///
    /// Bare: as above.
    pub fn narrows(
        self,
        text: impl Iterator<Item = u16>,
        mut to: impl FnMut(usize, u8),
        says: impl FnOnce(bool),
    ) -> Result<i32, Win32Error> {
        let letters = char::decode_utf16(text).map(Result::ok);
        // A letter comes whole or not at all.
        let (count, was_replaced) = self.each(letters, |letter, at| {
            let mut bytes = [0; 4];
            let its = letter.encode_utf8(&mut bytes);
            let end = at.saturating_add(its.len());
            let fits = self.room.is_none_or(|room| end <= room);
            if !fits && !wrong!(HalfALetterFits) {
                return Err(0);
            }
            if self.room.is_some() {
                for (nth, byte) in its.bytes().enumerate() {
                    to(at.saturating_add(nth), byte)
                }
            }
            if fits { Ok(its.len()) } else { Err(0) }
        });
        if let Some(was_replaced) = was_replaced {
            says(was_replaced && !wrong!(NoLetterIsReplaced))
        }
        count
    }
    /// `puts` says how many units a letter has, or that there is no room. Gives back also whether a letter was damaged, unless the room has ended before.
    fn each(
        self,
        letters: impl Iterator<Item = Option<char>>,
        mut puts: impl FnMut(char, usize) -> Result<usize, usize>,
    ) -> (Result<i32, Win32Error>, Option<bool>) {
        let (mut count, mut is_damaged) = (0usize, false);
        for letter in letters {
            is_damaged |= letter.is_none();
            let Ok(len) = puts(letter.unwrap_or(DAMAGED), count) else {
                return (Err(Win32Error::INSUFFICIENT_BUFFER), None);
            };
            count = count.saturating_add(len);
        }
        // All of it has been written by then.
        let count = if is_damaged && self.strict && !wrong!(ADamagedTextIsFine) {
            Err(Win32Error::NO_UNICODE_TRANSLATION)
        } else if wrong!(ACountMayBeNegative) {
            Ok(low_half(count as u64).cast_signed())
        } else {
            // A program gets an `int`, and three bytes for each unit of a long text are more than that can say.
            i32::try_from(count).map_err(|_| Win32Error::INVALID_PARAMETER)
        };
        (count, Some(is_damaged))
    }
}

trait Letters: Iterator<Item = u8> + Sized {
    fn letters(self) -> FromUtf8<Self> {
        FromUtf8(self.peekable())
    }
}
impl<I: Iterator<Item = u8>> Letters for I {}
/// `None` is one that is damaged. What belongs to it is as on Windows: also a second byte that goes on, but not behind this first one.
struct FromUtf8<I: Iterator<Item = u8>>(Peekable<I>);
impl<I: Iterator<Item = u8>> FromUtf8<I> {
    /// The lower six bits of a byte that goes on.
    fn goes_on(&mut self) -> Option<u32> {
        let byte = self.0.next_if(|byte| matches!(byte, 0x80..=0xbf))?;
        Some((byte & 0x3f).into())
    }
}
impl<I: Iterator<Item = u8>> Iterator for FromUtf8<I> {
    type Item = Option<char>;
    fn next(&mut self) -> Option<Option<char>> {
        let first = self.0.next()?;
        let (more, mut letter) = match first {
            0..=0x7f => return Some(Some(first.into())),
            0xc2..=0xdf => (1, u32::from(first & 0x1f)),
            0xe0..=0xef => (2, (first & 0xf).into()),
            0xf0..=0xf4 => (3, (first & 7).into()),
            _ => return Some(None),
        };
        for nth in 0..more {
            let Some(bits) = self.goes_on() else {
                return Some(None);
            };
            letter = letter << 6 | bits;
            // The second byte already says that it's too short a letter for so many bytes, half of a pair, or behind the last letter.
            let is_none = nth == 0
                && match first {
                    0xe0 => bits < 0x20,
                    0xed => bits >= 0x20,
                    0xf0 => bits < 0x10,
                    0xf4 => bits >= 0x10,
                    _ => false,
                };
            if is_none && !wrong!(ADamagedLetterGoesOn) {
                return Some(None);
            }
        }
        Some(char::from_u32(letter))
    }
}

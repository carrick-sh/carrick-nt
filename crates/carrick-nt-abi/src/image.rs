//! A program or a library, and a place in it.
use carrick_wire::{index, record, Cursor, Record};
use core::fmt;

record! {
    /// How far something is from the beginning of its image: a "relative virtual address".
    pub struct Rva(pub u32);
}
impl Rva {
    /// The place so many bytes further on. `None` if no image is that long.
    ///
    /// Bare: a count of bytes.
    pub fn behind(self, bytes: u32) -> Option<Rva> {
        self.0.checked_add(bytes).map(Rva)
    }
    /// How far it is behind `from`. `None` if it's before that.
    ///
    /// Bare: a count of bytes.
    pub fn after(self, from: Rva) -> Option<u32> {
        self.0.checked_sub(from.0)
    }
}
impl fmt::Display for Rva {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

/// A piece of an image that lies in one piece in the file too: a section, or the heads.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    /// Where it begins in memory.
    pub at: Rva,
    /// Bare: how many bytes it has in memory.
    pub len: u32,
    /// What the file has of it. In memory zeros follow. More than `len` bytes don't count.
    pub file: &'a [u8],
}
impl<'a> Part<'a> {
    /// What begins at this place, up to the end of its part. It doesn't need the list of parts any longer than this.
    pub fn find(parts: &[Part<'a>], at: Rva) -> Option<Bytes<'a>> {
        parts.iter().find_map(|part| {
            let into = at.after(part.at).filter(|into| *into < part.len)?;
            let len = index(part.len.into());
            let (file, into) = (
                part.file.get(..len).unwrap_or(part.file),
                index(into.into()),
            );
            let left = len.checked_sub(into)?;
            let file = file.get(into..).unwrap_or_default();
            let zeros = left.checked_sub(file.len())?;
            Some(Bytes {
                file,
                zeros,
                parts: &[],
                next: part.at.behind(part.len),
            })
        })
    }
}

/// A program or a library, in either form: in memory, where each byte lies as far from the beginning as its [`Rva`] says, or in a file,
/// where the parts lie closer together. Whoever reads it doesn't have to know which.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a>(Form<'a>);
#[derive(Clone, Copy, Debug)]
enum Form<'a> {
    Memory(&'a [u8]),
    File(&'a [Part<'a>]),
    Two([Part<'a>; 2]),
}
impl<'a> Image<'a> {
    /// Bare: `bytes` is all that lies there, from the image's first byte on.
    pub fn in_memory(bytes: &'a [u8]) -> Image<'a> {
        Image(Form::Memory(bytes))
    }
    /// If two parts have the same place, the first one counts.
    pub fn in_file(parts: &'a [Part<'a>]) -> Image<'a> {
        Image(Form::File(parts))
    }
    /// Somebody has copied two pieces of it, and nothing else is there.
    pub fn of_two(parts: [Part<'a>; 2]) -> Image<'a> {
        Image(Form::Two(parts))
    }
    /// Whether there is a byte at this place.
    pub fn has(&self, at: Rva) -> bool {
        self.at(at).is_some()
    }
    /// What begins at this place, up to the first one where nothing is. If another part lies right behind this one, a list goes on there, as on
    /// real Windows (`image_rules.json`). `None` if nothing is there.
    pub fn at(&self, at: Rva) -> Option<Bytes<'a>> {
        match self.0 {
            Form::Memory(bytes) => {
                let file = bytes.get(index(at.0.into())..)?;
                (!file.is_empty()).then_some(Bytes {
                    file,
                    zeros: 0,
                    parts: &[],
                    next: None,
                })
            }
            Form::File(parts) => Some(Bytes {
                parts,
                ..Part::find(parts, at)?
            }),
            Form::Two(parts) => Part::find(&parts, at),
        }
    }
}

/// Some bytes of an image, one behind the other, as they are in memory. It takes typed pieces from the front, like a [`Cursor`].
#[derive(Clone, Copy, Debug)]
pub struct Bytes<'a> {
    file: &'a [u8],
    /// So many zeros follow that the file doesn't have.
    zeros: usize,
    /// Where to look for what lies behind them.
    parts: &'a [Part<'a>],
    next: Option<Rva>,
}
/// Longer than each record that a program file has.
const LONGEST_RECORD: usize = 64;
impl<'a> Bytes<'a> {
    /// `None` if the bytes end before it does, and then it hasn't moved.
    #[must_use]
    pub fn take<T: Record>(&mut self) -> Option<T> {
        const {
            assert!(
                size_of::<T>() <= LONGEST_RECORD,
                "too long to be put together"
            )
        };
        if let Some(whole) = self.bytes(size_of::<T>()) {
            return Cursor::new(whole).take();
        }
        // The file ends in the middle of it, or before.
        let (mut rest, mut whole) = (*self, [0; LONGEST_RECORD]);
        for to in whole.iter_mut().take(size_of::<T>()) {
            *to = rest.byte()?
        }
        *self = rest;
        Cursor::new(&whole).take()
    }
    fn byte(&mut self) -> Option<u8> {
        if let Some((first, rest)) = self.file.split_first() {
            self.file = rest;
            return Some(*first);
        }
        if let Some(less) = self.zeros.checked_sub(1) {
            self.zeros = less;
            return Some(0);
        }
        let parts = self.parts;
        // No part is empty, so this ends.
        *self = Bytes {
            parts,
            ..Part::find(parts, self.next?)?
        };
        self.byte()
    }
    /// So many bytes, if the file has all of them. `None` too if some are only zeros in memory: nobody has those in one piece.
    ///
    /// Bare: plain data, which means nothing here.
    #[must_use]
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let (piece, rest) = self.file.split_at_checked(n)?;
        self.file = rest;
        Some(piece)
    }
    /// So many bytes, or as many as there are in one piece.
    ///
    /// Bare: as above.
    pub fn at_most(self, n: usize) -> &'a [u8] {
        self.file.get(..n).unwrap_or(self.file)
    }
    /// So many bytes, and how many zeros of them only memory has. `None` if its part ends before.
    ///
    /// Bare: as above.
    pub fn with_zeros(self, n: usize) -> Option<(&'a [u8], usize)> {
        let file = self.file.get(..n).unwrap_or(self.file);
        let zeros = n.checked_sub(file.len())?;
        (zeros <= self.zeros).then_some((file, zeros))
    }
    /// The text up to the next zero, without that. It looks at no more than `most` bytes and the zero. It has to end in its part: nobody has a
    /// text in one piece that goes on in another part.
    ///
    /// Bare: nobody has looked yet whether it's a text.
    pub fn text(&self, most: usize) -> Result<&'a [u8], NoText> {
        let end = self.file.iter().take(most).position(|byte| *byte == 0);
        let end = end.unwrap_or(self.file.len().min(most));
        let zero = match self.file.get(end) {
            Some(byte) => *byte == 0,
            None if self.zeros == 0 => return Err(NoText::HasNoEnd),
            None => true,
        };
        let text = self.file.get(..end).filter(|_| zero);
        text.ok_or(NoText::IsTooLong)
    }
}
/// Why there is no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoText {
    /// Its part ends before it does.
    HasNoEnd,
    /// It's longer than whoever reads it takes.
    IsTooLong,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 bytes of the file and 6 zeros at 0x1000, and right behind them another part.
    const PARTS: [Part<'_>; 2] = [
        Part {
            at: Rva(0x1000),
            len: 16,
            file: b"0123456789",
        },
        Part {
            at: Rva(0x1010),
            len: 4,
            file: b"next, and what nobody maps",
        },
    ];

    #[test]
    fn a_list_goes_on_behind_the_zeros() {
        let image = Image::in_file(&PARTS);
        let mut its = image.at(Rva(0x1002)).expect("it's in the first part");
        assert_eq!(its.take(), Some(*b"234567"));
        assert_eq!(its.text(2), Ok(&b"89"[..]));
        assert_eq!(its.text(1), Err(NoText::IsTooLong));
        // Half of this one is in the file.
        assert_eq!(its.take(), Some(*b"89\0\0"), "zeros follow in memory");
        assert_eq!(its.take::<u16>(), Some(0));
        // Half of this one is in the next part, and that has four bytes.
        assert_eq!(its.take(), Some(*b"\0\0ne"), "it ended with its part");
        assert_eq!(its.text(9), Err(NoText::HasNoEnd));
        assert_eq!(its.take::<u32>(), None, "there are only two bytes left");
        assert_eq!(its.take(), Some(*b"xt"));
        assert_eq!(its.take::<u8>(), None, "nothing lies there");
        // What was found without the list of parts ends here.
        let mut its = Part::find(&PARTS, Rva(0x100e)).expect("it's in the first part");
        assert_eq!(its.take::<u16>(), Some(0));
        assert_eq!(its.take::<u8>(), None, "it went on in the next part");
    }
    #[test]
    fn a_place_has_a_byte_or_nothing() {
        let image = Image::in_file(&PARTS);
        let there = [0xfff, 0x1000, 0x100f, 0x1013, 0x1014].map(|at| image.has(Rva(at)));
        assert_eq!(there, [false, true, true, true, false]);
        // Only zeros are left, and then only as much of the file as its part has room for.
        assert_eq!(
            image.at(Rva(0x100e)).and_then(|mut it| it.take()),
            Some([0u8; 2])
        );
        assert_eq!(
            image.at(Rva(0x1010)).map(|it| it.text(9)),
            Some(Err(NoText::HasNoEnd))
        );
        let memory = Image::in_memory(b"01");
        assert_eq!([0, 1, 2].map(|at| memory.has(Rva(at))), [true, true, false]);
        assert_eq!(
            memory.at(Rva(1)).map(|it| it.text(9)),
            Some(Err(NoText::HasNoEnd))
        );
    }
}

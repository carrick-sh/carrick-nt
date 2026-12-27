//! A program or a library, and a place in it.
use carrick_wire::{index, record, Cursor};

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
}

/// All bytes of an image, where each lies as far from the beginning as its [`Rva`] says. So it is in memory. In a file the parts lie
/// closer together.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    bytes: &'a [u8],
}
impl<'a> Image<'a> {
    /// Bare: `bytes` is all that lies there, from the image's first byte on.
    pub fn in_memory(bytes: &'a [u8]) -> Image<'a> {
        Image { bytes }
    }
    /// Whether there is a byte at this place.
    pub fn has(&self, at: Rva) -> bool {
        self.at(at).is_some_and(|its| !its.is_empty())
    }
    /// What begins at this place. `None` if that is behind the image's end.
    pub fn at(&self, Rva(at): Rva) -> Option<Cursor<'a>> {
        Cursor::starting(self.bytes, index(u64::from(at)))
    }
}

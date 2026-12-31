//! What a program says and hears of pipes with a name.
//!
//! Citations:
//! - Microsoft Learn: Named Pipe Security and Access Rights
//! - Microsoft Learn: File Access Rights Constants

/// What a handle of such a pipe is good for: an "Access Mask".
///
/// Bare: bits, as Windows' pages have them.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipeRights(u32);
impl PipeRights {
    /// `FILE_GENERIC_READ`.
    pub const TO_READ: PipeRights = PipeRights(0x12_0089);
    /// `FILE_GENERIC_WRITE`.
    pub const TO_WRITE: PipeRights = PipeRights(0x12_0116);
    /// `SYNCHRONIZE` and `FILE_READ_ATTRIBUTES`, which every handle of a file has.
    pub const TO_ASK: PipeRights = PipeRights(0x10_0080);
    /// Both.
    #[must_use]
    pub const fn with(self, other: PipeRights) -> PipeRights {
        PipeRights(self.0 | other.0)
    }
    /// `FILE_READ_DATA`.
    pub const fn reads(self) -> bool {
        self.0 & 1 != 0
    }
    /// `FILE_WRITE_DATA`.
    pub const fn writes(self) -> bool {
        self.0 & 2 != 0
    }
    /// Bare: as a program or our `kernel32` has written it.
    pub const fn from_u32(bits: u32) -> PipeRights {
        PipeRights(bits)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

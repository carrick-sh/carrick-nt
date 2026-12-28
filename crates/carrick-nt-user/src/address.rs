//! How much of a value a thread watches while it sleeps on its address (`address_waits.json`).
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// How many bytes count (`WaitOnAddress`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// One byte.
    One,
    /// Two.
    Two,
    /// Four.
    Four,
}
impl Width {
    /// "This parameter can be 1, 2, 4, or 8." Nobody has written 8 here yet, and that has an error of its own.
    ///
    /// Bare: a count of bytes, from a program.
    pub fn of(len: usize) -> Result<Width, Win32Error> {
        match len {
            1 => Ok(Width::One),
            2 => Ok(Width::Two),
            4 => Ok(Width::Four),
            8 if wrong!(HalfOfItIsWatched) => Ok(Width::Four),
            8 => Err(Win32Error::INVALID_FUNCTION),
            _ => Err(Win32Error::INVALID_PARAMETER),
        }
    }
    /// Bare: a count of bytes.
    pub const fn bytes(self) -> u8 {
        match self {
            Width::One => 1,
            Width::Two => 2,
            Width::Four => 4,
        }
    }
}

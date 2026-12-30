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
    /// Eight.
    Eight,
}
impl Width {
    /// "This parameter can be 1, 2, 4, or 8."
    ///
    /// Bare: a count of bytes, from a program.
    pub fn of(len: usize) -> Result<Width, Win32Error> {
        match len {
            1 => Ok(Width::One),
            2 => Ok(Width::Two),
            4 => Ok(Width::Four),
            8 if wrong!(HalfOfItIsWatched) => Ok(Width::Four),
            8 => Ok(Width::Eight),
            _ => Err(Win32Error::INVALID_PARAMETER),
        }
    }
    /// Bare: a count of bytes.
    pub const fn bytes(self) -> u8 {
        match self {
            Width::One => 1,
            Width::Two => 2,
            Width::Four => 4,
            Width::Eight => 8,
        }
    }
    /// Whether the value at this address is still that one. `part` reads 4 bytes in one step, at a multiple of 4. If it can't, nobody knows.
    ///
    /// Bare: an address, and bytes of a program's. The first one is the lowest.
    pub fn is_still(
        self,
        at: u64,
        was: u64,
        mut part: impl FnMut(u64) -> Option<u32>,
    ) -> Option<bool> {
        const PART: u64 = 4;
        // The parts lie around the value. So whatever is beside it goes out again.
        let before = at % PART;
        let mut next = at.checked_sub(before)?;
        let end = at.checked_add(self.bytes().into())?;
        let (mut all, mut place) = (0u128, 0u32);
        while next < end {
            all |= u128::from(part(next)?).checked_shl(place)?;
            next = next.checked_add(PART)?;
            place = place.checked_add(u32::BITS)?
        }
        let before = u32::try_from(before).ok()?.checked_mul(u8::BITS)?;
        let differs = all.checked_shr(before)? ^ u128::from(was);
        let bits = u32::from(self.bytes()).checked_mul(u8::BITS)?;
        let counts = 1u128.checked_shl(bits)?.checked_sub(1)?;
        let counts = if wrong!(OnlyTheFirstPartCounts) {
            counts & u128::from(u32::MAX)
        } else {
            counts
        };
        Some(differs & counts == 0)
    }
}

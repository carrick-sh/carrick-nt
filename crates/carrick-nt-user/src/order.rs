//! Which of two texts comes first, by the numbers of their units (`CompareStringOrdinal`). No language has a say in that.
use crate::{Length, large_name};
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;
use core::cmp::Ordering;

/// What a program wants compared, once nothing is wrong with the numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compare {
    /// How long the first text is.
    pub one: Length,
    /// And the second one.
    pub other: Length,
    /// Large and small letters are the same.
    any_size: bool,
}
/// What the first text is, beside the second one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// `CSTR_LESS_THAN`
    Before,
    /// `CSTR_EQUAL`
    Beside,
    /// `CSTR_GREATER_THAN`
    Behind,
}
impl Stands {
    /// Bare: as a program sees it. 0 would be an error.
    pub fn as_i32(self) -> i32 {
        match self {
            Stands::Before => 1,
            Stands::Beside => 2,
            Stands::Behind => 3,
        }
    }
}
/// "The application supplies -1 if the string is null-terminated." For any other number below 0 the page has nothing, so that is a wrong one.
///
/// Bare: a length, as a program passes it.
fn length(said: i32) -> Result<Length, Win32Error> {
    if said == -1 || said < 0 && wrong!(AnyLowNumberMeansUpToTheZero) {
        return Ok(Length::ToItsZero);
    }
    let units = usize::try_from(said).map_err(|_| Win32Error::INVALID_PARAMETER)?;
    Ok(Length::Units(units))
}
/// The units that count: a zero at the end of a text isn't a part of it, but one inside of a text with a length is.
///
/// Bare: UTF-16.
fn counting(all: impl Iterator<Item = u16>, length: Length) -> impl Iterator<Item = u16> {
    let ends_there = match length {
        Length::ToItsZero => !wrong!(TheLastZeroIsALetter),
        Length::Units(_) => wrong!(AZeroEndsEveryText),
    };
    all.take_while(move |unit| *unit != 0 || !ends_there)
}
impl Compare {
    /// "1 is the only numeric value that can be used to specify a true value for this boolean parameter that does not result an invalid parameter error."
    ///
    /// Bare: two lengths and a yes or no, as a program passes them.
    pub fn of(one: i32, other: i32, any_size: i32) -> Result<Compare, Win32Error> {
        let any_size = match any_size {
            0 => false,
            1 => true,
            _ if wrong!(EveryNumberIsAYes) => true,
            _ => return Err(Win32Error::INVALID_PARAMETER),
        };
        Ok(Compare {
            one: length(one)?,
            other: length(other)?,
            any_size,
        })
    }
    /// Both are read only as far as they are the same. If the size of letters makes no difference, their large forms are compared: so `_` comes
    /// behind `a`.
    ///
    /// Bare: UTF-16, as far as the two lengths say.
    pub fn texts(self, one: impl Iterator<Item = u16>, other: impl Iterator<Item = u16>) -> Stands {
        let (one, other) = (counting(one, self.one), counting(other, self.other));
        let order = if self.any_size {
            large_name(one).cmp(large_name(other))
        } else {
            one.cmp(other)
        };
        match order {
            Ordering::Less => Stands::Before,
            Ordering::Equal => Stands::Beside,
            Ordering::Greater => Stands::Behind,
        }
    }
}

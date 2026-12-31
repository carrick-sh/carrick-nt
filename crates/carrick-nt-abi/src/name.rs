//! What programs hear that ask for the name of their machine.
//!
//! Citations:
//! - RFC 952 and RFC 1123, section 2.1: letters, digits and "-" in between
//! - RFC 1035, section 2.3.4: "labels 63 octets or less"
use carrick_wire::record;
use core::{fmt, str};

record! {
    /// A name of a machine: 1 to 63 letters, digits and `-`, and no `-` at either end. It's `carrick` if nobody says another one.
    ///
    /// **It belongs to the programs that were started together,** and not to the machine: whoever starts the first one gives it, and each program that this one
    /// starts has the same. It is never the name of the host, and nobody asks for that one.
    pub struct MachineName {
        /// Zeros behind the name, at least one.
        letters: [u8; 64],
    }
}
/// Why a machine can't be called so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadName {
    /// There is no letter in it.
    Empty,
    /// It has more than 63.
    TooLong,
    /// This can't be in a name.
    Letter(char),
    /// It begins or ends with a `-`.
    Dash,
}
impl fmt::Display for BadName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BadName::Empty => f.write_str("a machine's name has at least one letter"),
            BadName::TooLong => write!(
                f,
                "a machine's name has {} letters at most",
                MachineName::MOST
            ),
            BadName::Letter(its) => write!(
                f,
                "a machine's name has only letters from a to z, digits and \"-\", and not {its:?}"
            ),
            BadName::Dash => f.write_str("a machine's name doesn't begin or end with \"-\""),
        }
    }
}
impl core::error::Error for BadName {}
impl MachineName {
    /// Bare: a count of letters.
    const MOST: usize = 63;
    /// Takes a name, or says what is wrong with it.
    pub fn new(name: &str) -> Result<MachineName, BadName> {
        let is_good = |its: &char| its.is_ascii_alphanumeric() || *its == '-';
        if let Some(bad) = name.chars().find(|its| !is_good(its)) {
            return Err(BadName::Letter(bad));
        }
        if name.is_empty() {
            return Err(BadName::Empty);
        }
        if name.starts_with('-') || name.ends_with('-') {
            return Err(BadName::Dash);
        }
        if name.len() > Self::MOST {
            return Err(BadName::TooLong);
        }
        let mut letters = [0; 64];
        for (to, from) in letters.iter_mut().zip(name.bytes()) {
            *to = from
        }
        Ok(MachineName { letters })
    }
    /// The name without a zero. A program can write whatever it likes where it has its own, and then it reads that: never more than 63 bytes.
    ///
    /// Bare: ASCII, for a program.
    pub fn letters(&self) -> impl ExactSizeIterator<Item = u8> + '_ {
        let len = self.letters.iter().position(|its| *its == 0);
        let len = len.unwrap_or(Self::MOST);
        self.letters.iter().copied().take(len)
    }
}
impl Default for MachineName {
    /// `carrick`.
    fn default() -> MachineName {
        const NAME: [u8; 7] = *b"carrick";
        let mut letters = [0; 64];
        for (to, from) in letters.iter_mut().zip(NAME) {
            *to = from
        }
        MachineName { letters }
    }
}
impl str::FromStr for MachineName {
    type Err = BadName;
    fn from_str(name: &str) -> Result<MachineName, BadName> {
        MachineName::new(name)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{format, string::String, vec::Vec};

    fn said(its: MachineName) -> String {
        String::from_utf8(its.letters().collect::<Vec<_>>()).expect("ASCII")
    }
    #[test]
    fn a_machine_has_a_name_for_networks() {
        assert_eq!(said(MachineName::default()), "carrick");
        let long = "n".repeat(63);
        for good in ["a", "7", "A-b--9", &long] {
            assert_eq!(MachineName::new(good).map(said), Ok(good.into()))
        }
        for (bad, why) in [
            ("", BadName::Empty),
            ("-a", BadName::Dash),
            ("a-", BadName::Dash),
            ("-", BadName::Dash),
            ("a.b", BadName::Letter('.')),
            ("a b", BadName::Letter(' ')),
            ("a\0", BadName::Letter('\0')),
            ("b\u{fc}cher", BadName::Letter('\u{fc}')),
            (&format!("{long}n"), BadName::TooLong),
        ] {
            assert_eq!(MachineName::new(bad), Err(why), "{bad:?}")
        }
    }
    /// A program has written over it.
    #[test]
    fn a_name_without_an_end_has_one() {
        let its = MachineName { letters: [7; 64] };
        assert_eq!(its.letters().len(), 63);
        assert_eq!(MachineName { letters: [0; 64] }.letters().len(), 0)
    }
}

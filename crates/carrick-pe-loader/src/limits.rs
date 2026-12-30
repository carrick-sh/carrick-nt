//! All that a program's files may have together, whether they are there from the start or come later. The host counts those from the start, and our `ntdll` goes on with
//! what they have left.
use crate::MAX_IMPORTS;
use carrick_nt_abi::LeftForLibraries;
use carrick_wire::wrong;
use core::fmt;

/// All that a program's files may have together. Whoever has made them chooses how much work they are, and all of that is done before one of them runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// So many libraries, without ours. One that isn't there counts too.
    Libraries,
    /// So many bytes. A file counts with its length on the drive or in memory, whichever is longer.
    Bytes,
    /// So many libraries and functions in all lists of imports. One that is named twice counts twice.
    Imports,
    /// So many functions and names of functions that all its libraries offer. The program's own don't count: nobody looks for functions in its file.
    Exports,
}
impl Limit {
    /// Bare: a count of whatever it is.
    pub const fn most(self) -> usize {
        match self {
            Limit::Libraries => 256,
            Limit::Bytes => 128 << 20,
            Limit::Imports => MAX_IMPORTS,
            Limit::Exports => 128 << 10,
        }
    }
}
impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Limit::Libraries => write!(f, "{} libraries", self.most()),
            Limit::Bytes => write!(f, "{} MiB", self.most() >> 20),
            Limit::Imports => write!(f, "{} imports", self.most()),
            Limit::Exports => write!(
                f,
                "{} functions and names that its libraries export (its own don't count)",
                self.most()
            ),
        }
    }
}
/// What is left of each limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left(LeftForLibraries);
impl Left {
    /// Nobody has taken anything.
    pub const ALL: Left = Left(LeftForLibraries {
        libraries: Limit::Libraries.most() as u64,
        bytes: Limit::Bytes.most() as u64,
        imports: Limit::Imports.most() as u64,
        exports: Limit::Exports.most() as u64,
    });
    /// As somebody else has written it down.
    pub const fn of(its: LeftForLibraries) -> Left {
        Left(its)
    }
    /// For somebody else.
    pub const fn words(self) -> LeftForLibraries {
        self.0
    }
    fn its(&mut self, of: Limit) -> &mut u64 {
        match of {
            Limit::Libraries => &mut self.0.libraries,
            Limit::Bytes => &mut self.0.bytes,
            Limit::Imports => &mut self.0.imports,
            Limit::Exports => &mut self.0.exports,
        }
    }
    /// The limit is the error if there isn't so much left. Then nothing is taken.
    ///
    /// Bare: a count of whatever it is.
    pub fn takes(&mut self, of: Limit, count: usize) -> Result<(), Limit> {
        let left = self.its(of);
        let now = left.checked_sub(count as u64);
        if now.is_none() && !wrong!(EachFileHasItsOwnLimit) {
            return Err(of);
        }
        *left = now.unwrap_or(*left);
        Ok(())
    }
}

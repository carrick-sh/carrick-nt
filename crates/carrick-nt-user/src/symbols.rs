//! Names of addresses (`dbghelp.dll`). **Nobody knows one here:** this only keeps who has begun to ask, so that everybody hears the same errors as on Windows (`node_more.json`).
use crate::heap::{Shared32, Shared64, Word};
use carrick_nt_abi::{NtHandle, Win32Error};
use carrick_wire::wrong;

/// What a program has said to `dbghelp.dll`. Microsoft wants it to call from one thread at a time, and Node's workers may do otherwise. So each place changes in one step.
pub struct Symbols {
    /// Bare: bits, as the program knows them.
    options: Shared32,
    /// Everybody who has begun, as often as it has. Bare: handles, changed so that a free place is 0.
    begun: [Shared64; Symbols::MOST],
}
impl Symbols {
    /// So many beginnings may be without an end. The number is our own.
    pub const MOST: usize = 64;
    /// `SYMOPT_UNDNAME`, as on Windows.
    const AT_FIRST: u32 = 2;
    /// A handle can be null, and `GetCurrentProcess` is -1. This number is neither, and no handle of ours: those can be divided by 4.
    const NOBODY: u64 = 0x5359_4d53;
    /// Nobody has begun.
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    pub const fn new() -> Symbols {
        Symbols {
            options: Shared32::new(Self::AT_FIRST),
            begun: [const { Shared64::new(0) }; Symbols::MOST],
        }
    }
    /// `SymGetOptions`.
    ///
    /// Bare: as above.
    pub fn options(&self) -> u32 {
        self.options.now()
    }
    /// `SymSetOptions`. It gives back the new ones.
    ///
    /// Bare: as above.
    pub fn sets_options(&self, to: u32) -> u32 {
        self.options.is(to);
        to
    }
    fn word(of: NtHandle) -> u64 {
        of.as_u64() ^ Self::NOBODY
    }
    fn first(&self, is: u64, becomes: u64) -> bool {
        self.begun.iter().any(|its| its.goes(is, becomes).is_ok())
    }
    fn has_begun(&self, who: NtHandle) -> bool {
        let who = Self::word(who);
        who != 0 && self.begun.iter().any(|its| its.now() == who)
    }
    /// `SymInitialize`. It says what the last error is after that. That isn't 0, although all is well.
    pub fn begins(&self, who: NtHandle) -> Result<Win32Error, Win32Error> {
        let word = Self::word(who);
        if word == 0 {
            return Err(Win32Error::INVALID_HANDLE);
        }
        let is_there = self.has_begun(who);
        if !self.first(0, word) {
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        }
        Ok(if is_there {
            Win32Error::INVALID_HANDLE
        } else {
            Win32Error::ENVVAR_NOT_FOUND
        })
    }
    /// `SymCleanup`. Each beginning has its own end.
    pub fn ends(&self, who: NtHandle) -> Result<(), Win32Error> {
        let word = Self::word(who);
        let was_there = word != 0 && self.first(word, 0);
        if was_there && wrong!(OneEndIsForAll) {
            while self.first(word, 0) {}
        }
        was_there.then_some(()).ok_or(Win32Error::INVALID_HANDLE)
    }
    /// `SymFromAddr` and `SymGetLineFromAddr64`: why there is no name.
    pub fn no_name(&self, who: NtHandle) -> Win32Error {
        if self.has_begun(who) || wrong!(NobodyNeedsToBegin) {
            Win32Error::MOD_NOT_FOUND
        } else {
            Win32Error::INVALID_HANDLE
        }
    }
}

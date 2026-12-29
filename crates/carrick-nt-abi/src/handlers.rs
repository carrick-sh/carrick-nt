//! What our `ntdll` and our kernel say to each other about a program's lists of handlers.
//!
//! Citations:
//! - Microsoft Learn: "Vectored Exception Handling"

/// Which list of handlers a program has made.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// `AddVectoredExceptionHandler`: they are asked before anybody else.
    First = 0,
    /// `AddVectoredContinueHandler`: they hear that the program goes on.
    Continue = 1,
}
impl List {
    /// Bare: whatever the program has said.
    pub const fn of(said: u32) -> Option<List> {
        match said {
            0 => Some(List::First),
            1 => Some(List::Continue),
            _ => None,
        }
    }
    /// Bare: a word of a call.
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}
/// Where a program wants to have a new handler in a list.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Behind all others.
    Back = 0,
    /// In front of them.
    Front = 1,
}
impl End {
    /// Bare: whatever the program has said.
    pub const fn of(said: u32) -> Option<End> {
        match said {
            0 => Some(End::Back),
            1 => Some(End::Front),
            _ => None,
        }
    }
    /// Bare: a word of a call.
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

/// Where a handler has its turn in its list. The next one has a higher number, so a list may change while somebody goes through it. A turn
/// means one handler for ever.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Turn(i64);
impl Turn {
    /// No handler has it. The first one that comes to the back has the turn behind it, and the first one that comes to the front has the
    /// one before.
    pub const NOBODY: Turn = Turn(0);
    /// `None` if there is none.
    pub const fn after(self) -> Option<Turn> {
        match self.0.checked_add(1) {
            Some(next) => Some(Turn(next)),
            None => None,
        }
    }
    /// `None` if there is none.
    pub const fn before(self) -> Option<Turn> {
        match self.0.checked_sub(1) {
            Some(next) => Some(Turn(next)),
            None => None,
        }
    }
    /// The lowest one that there can be.
    pub const LOWEST: Turn = Turn(i64::MIN);
    /// What a program gets for its handler. It's never 0.
    ///
    /// Bare: the program only gives it back.
    pub const fn handle(self) -> u64 {
        self.0.cast_unsigned()
    }
    /// Bare: whatever the program gives back.
    pub const fn of(handle: u64) -> Turn {
        Turn(handle.cast_signed())
    }
}
/// Why a program ends with the code of an exception.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fails {
    /// An exception came, and nobody took it. If the program is ending already, it has its code from `ExitProcess`, and that one counts
    /// (`end_edges-crashes.json`).
    NobodyTookIt = 0,
    /// It's broken, and somebody has said so and asked nobody: `__fastfail`, `RaiseFailFastException`, or our own heap. That code always
    /// counts.
    ItIsBroken = 1,
}
impl Fails {
    /// Bare: whatever the program has said. Anything but 0 says that it's broken, so no such end is lost.
    pub const fn of(said: u32) -> Fails {
        match said {
            0 => Fails::NobodyTookIt,
            _ => Fails::ItIsBroken,
        }
    }
    /// Bare: a word of a call.
    pub const fn as_u32(self) -> u32 {
        self as u32
    }
}

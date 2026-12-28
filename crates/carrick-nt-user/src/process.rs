//! Small things that a program can set for all of itself.
use carrick_wire::wrong;
use core::sync::atomic::Ordering::{AcqRel, Acquire};

#[expect(
    clippy::disallowed_types,
    reason = "all threads of a program share it, and a lock would stay with a thread that is ended in the middle"
)]
type Shared32 = core::sync::atomic::AtomicU32;
#[expect(clippy::disallowed_types, reason = "as above")]
type Shared64 = core::sync::atomic::AtomicU64;

/// `SetErrorMode`: which errors Windows shows a person in a window, and which it only tells the program. We have no windows, so a program
/// only finds here what it has set.
///
/// Bare: bits, as the program knows them.
pub struct ErrorMode(Shared32);
impl ErrorMode {
    /// `SEM_NOALIGNMENTFAULTEXCEPT`: "After this value is set for a process, subsequent attempts to clear the value are ignored."
    const STAYS: u32 = 4;
    /// Nothing is set.
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    pub const fn new() -> ErrorMode {
        ErrorMode(Shared32::new(0))
    }
    /// Bare: as above.
    pub fn now(&self) -> u32 {
        self.0.load(Acquire)
    }
    /// What it was before.
    ///
    /// Bare: as above.
    pub fn sets(&self, to: u32) -> u32 {
        let next = |was: u32| {
            Some(if wrong!(EveryErrorBitGoes) {
                to
            } else {
                to | was & Self::STAYS
            })
        };
        let (Ok(was) | Err(was)) = self.0.fetch_update(AcqRel, Acquire, next);
        was
    }
}

/// `SetConsoleCtrlHandler`: who wants to hear of Ctrl+C. Nobody can press it here yet, so nobody is ever called.
///
/// A program may add a handler twice, and then has to take it out twice.
pub struct ControlHandlers {
    /// 0 is a free place.
    all: [Shared64; ControlHandlers::MOST],
}
impl ControlHandlers {
    /// The number is our own. Go adds one.
    pub const MOST: usize = 64;
    /// There is none.
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    pub const fn new() -> ControlHandlers {
        ControlHandlers {
            all: [const { Shared64::new(0) }; ControlHandlers::MOST],
        }
    }
    fn first(&self, is: u64, becomes: u64) -> bool {
        let mut all = self.all.iter();
        all.any(|its| its.compare_exchange(is, becomes, AcqRel, Acquire).is_ok())
    }
    /// `false` if there is no room for one more.
    ///
    /// Bare: the address of a function. It isn't 0.
    #[must_use]
    pub fn add(&self, handler: u64) -> bool {
        self.first(0, handler)
    }
    /// `false` if it isn't there.
    ///
    /// Bare: as above.
    #[must_use]
    pub fn remove(&self, handler: u64) -> bool {
        handler != 0 && (self.first(handler, 0) || wrong!(AnyHandlerCanBeTakenOut))
    }
}

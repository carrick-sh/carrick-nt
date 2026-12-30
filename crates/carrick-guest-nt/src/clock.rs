//! The page in which a program reads the time by itself: [`KUSER_SHARED_DATA`]. The core writes it, and here is where each time stands.
//!
//! `GetSystemTimeAsFileTime` and its like ask the kernel. Programs in Go read this page with their own instructions, and there is no function that
//! we could give them instead.
//!
//! Only the two times stand there. Everything else in the page is 0.
//!
//! [`KUSER_SHARED_DATA`]: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddk/ns-ntddk-kuser_shared_data
#![expect(
    clippy::disallowed_types,
    reason = "the page's partner is a program, which reads it at any time"
)]
use crate::{
    memory::{self, Kept},
    timers::First,
};
use carrick_arch::{Arch, UserVa};
use carrick_kernel::{ClockFace, ClockMemory, Cx, Halves, Now};
use carrick_mem::{MapError, Sys};
use carrick_nt_payload::CLOCK;
use carrick_wire::{laid_out, must, wrong};
use core::{mem::offset_of, sync::atomic::AtomicU32};

/// A moment on both of our clocks, in units of 100 ns, as Windows counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Times {
    /// How long the machine's counter has run.
    ///
    /// Bare: a number for a program.
    pub(crate) run: u64,
    /// What is on the wall, since 1601.
    ///
    /// Bare: a number for a program.
    pub(crate) wall: u64,
}
impl From<Now> for Times {
    fn from(now: Now) -> Times {
        let Now { since_zero, wall } = now;
        Times {
            // More than that is 58,000 years.
            run: u64::try_from(since_zero.as_nanos() / 100).unwrap_or(u64::MAX),
            wall: wall
                .0
                .div_euclid(100)
                .saturating_add(First::TO_1970)
                .cast_unsigned(),
        }
    }
}

carrick_wire::atomics! {
    /// The first bytes of the page.
    pub(crate) struct Face {
        /// `TickCountLowDeprecated`.
        nothing: AtomicU32,
        /// `TickCountMultiplier`.
        nothing_more: AtomicU32,
        /// `InterruptTime`.
        run: Halves,
        /// `SystemTime`.
        wall: Halves,
    }
}
const _: () = {
    laid_out(offset_of!(Face, run) == 8);
    laid_out(offset_of!(Face, wall) == 0x14);
    laid_out(size_of::<Face>() == 0x20);
};
impl ClockFace for Face {
    fn show<A: Arch>(&self, now: Now) {
        let Times { run, mut wall } = now.into();
        if wrong!(ThePageBeginsIn1970) {
            wall = wall.wrapping_sub(First::TO_1970.cast_unsigned())
        }
        self.run.show::<A>(run);
        self.wall.show::<A>(wall)
    }
}

/// A new program gets it, before anything else is there.
pub(crate) fn load<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    clock: &ClockMemory<S, Face>,
) -> Result<(), MapError> {
    let page = must(UserVa::new(CLOCK), "it's in a program's half");
    memory::shows(cx, regions, page, |mark| clock.mapping(mark))
}

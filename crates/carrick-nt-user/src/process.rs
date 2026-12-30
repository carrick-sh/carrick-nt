//! Small things that a program can set for all of itself.
use crate::CODE_PAGE;
use carrick_nt_abi::GuestVa;
use carrick_wire::{low_half, wrong};
use core::sync::atomic::Ordering::{AcqRel, Acquire, Release};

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

/// `WerSetFlags`: what a program wants to be in a report about its errors. We make none, so a program only finds here what it has set.
///
/// Bare: bits, as the program knows them.
pub struct Reports(Shared64);
impl Reports {
    /// Behind the program's 32 bits: it has set them.
    const ARE_SET: u64 = 1 << 32;
    /// Nobody has set any.
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    pub const fn new() -> Reports {
        Reports(Shared64::new(0))
    }
    /// `None` until a program has set some, and that is something else than none at all.
    ///
    /// Bare: as above.
    pub fn now(&self) -> Option<u32> {
        let now = self.0.load(Acquire);
        let are_set = now & Self::ARE_SET != 0 || wrong!(NoFlagsAreFlags);
        are_set.then_some(low_half(now))
    }
    /// Bare: as above.
    pub fn sets(&self, to: u32) {
        self.0.store(Self::ARE_SET | u64::from(to), Release)
    }
}

/// What the instruction CPUID says ("Intel 64 and IA-32 Architectures Software Developer's Manual", and AMD's for the extended leaves), and which
/// registers the kernel keeps for a program. Our machine shows a CPU of its own there, with fewer features than the host's.
///
/// Bare: bits, as the CPU has them.
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuSays {
    /// ECX and EDX of leaf 1.
    pub one: [u32; 2],
    /// EBX and ECX of leaf 7.
    pub seven: [u32; 2],
    /// EDX of the second part of leaf 7.
    pub seven_more: u32,
    /// ECX and EDX of leaf 0x8000_0001.
    pub extended: [u32; 2],
    /// Which bits a program may set in `MXCSR`, as FXSAVE says it.
    pub mxcsr: u32,
    /// The lower half of XCR0, or 0 if there is none.
    pub kept: u32,
}
impl CpuSays {
    /// OSXSAVE, in ECX of leaf 1: a program can ask which registers the kernel keeps.
    pub const KEEPS: u32 = 1 << 27;
}
/// `IsProcessorFeaturePresent`, for the numbers that Microsoft's page has for x86-64. A longer register counts only if the kernel keeps it.
///
/// Bare: the number of a feature, as a program says it.
pub fn can(feature: u32, says: CpuSays) -> bool {
    let CpuSays {
        one: [ecx, edx],
        seven: [ebx, ecx_7],
        seven_more,
        extended: [ecx_ext, edx_ext],
        mxcsr,
        kept,
    } = says;
    let has = |bits: u32, nth: u32| bits & (1 << nth) != 0;
    let keeps = |all: u32| kept & all == all || wrong!(NobodyKeepsThem);
    match feature {
        2 => has(edx, 8),
        3 => has(edx, 23),
        6 => has(edx, 25),
        7 => has(edx_ext, 31),
        8 => has(edx, 4),
        // "All x64 processors always return a nonzero value for this feature."
        9 => !wrong!(OnlyOldFeaturesCount),
        10 => has(edx, 26),
        // Denormals are zeros: bit 6 of `MXCSR`.
        11 => has(mxcsr, 6),
        12 => has(edx_ext, 20),
        13 => has(ecx, 0),
        14 => has(ecx, 13),
        17 => has(ecx, 27),
        // The kernel lets programs use them wherever the CPU has them.
        22 => has(ebx, 0),
        // `int 0x29` is there on every Windows since 8.
        23 => true,
        28 => has(ecx, 30),
        32 => has(edx_ext, 27),
        33 => has(ecx_7, 22),
        35 => has(ecx_ext, 29),
        36 => has(ecx, 9),
        37 => has(ecx, 19),
        38 => has(ecx, 20),
        39 => has(ecx, 28) && keeps(0b110),
        40 => has(ebx, 5) && keeps(0b110),
        41 => has(ebx, 16) && keeps(0b1110_0110),
        42 => has(ebx, 9),
        60 => has(ebx, 8),
        61 => has(ecx_7, 28),
        89 => has(ecx_7, 5),
        90 => has(seven_more, 21) && keeps(1 << 19),
        _ => false,
    }
}

/// `SetThreadStackGuarantee`: how much of its stack a thread has free if it runs over the end. Nobody uses that yet, because our stacks don't grow,
/// so a thread only finds here what it was promised. It never gets less. `None` if the stack isn't so long.
///
/// Bare: counts of bytes, as a program has them.
pub fn guarantee(before: u32, wants: u32, stack: u64) -> Option<u32> {
    const PAGE: u32 = 0x1000;
    let wants = wants.checked_next_multiple_of(PAGE)?;
    let fits = u64::from(wants) < stack;
    fits.then_some(if wrong!(AGuaranteeShrinks) {
        wants
    } else {
        wants.max(before)
    })
}

/// Whether Windows knows this code page (`runtime_calls.json`). The recording has these seven, and nobody has asked for any other. It says no to 0, although that names the system's own one.
///
/// Bare: a number that Microsoft gave.
pub fn is_a_code_page(page: u32) -> bool {
    [437, 850, 932, 1252, 20127, 65000, CODE_PAGE].contains(&page)
}
/// How far a hidden pointer is turned, so that its lowest bits aren't those of the pointer.
const TURN: u32 = 17;
/// `EncodePointer`.
///
/// Bare: a random word that isn't 0.
pub fn hides(its: GuestVa, secret: u64) -> GuestVa {
    if wrong!(APointerIsntHidden) {
        return its;
    }
    GuestVa::new((its.as_u64() ^ secret).rotate_left(TURN))
}
/// `DecodePointer`.
///
/// Bare: the same word.
pub fn shows(its: GuestVa, secret: u64) -> GuestVa {
    GuestVa::new(its.as_u64().rotate_right(TURN) ^ secret)
}

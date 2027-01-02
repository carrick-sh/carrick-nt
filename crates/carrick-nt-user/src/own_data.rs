//! The data that each thread has of its own because files say so: "The .tls Section" in "PE Format". And which functions of a file hear of what.
//!
//! **For files from the start it lies right above the thread's stack.** So nobody has to find memory for it, it's gone with the stack, and a program that asks for a stack
//! of a certain length gets that. For a library that comes later it lies on the heap ([`LateData`], and [`data`](crate::late::data) for who has it).
use carrick_nt_abi::GuestVa;
use carrick_wire::wrong;

/// Why a function of a file is called: `DLL_PROCESS_DETACH` and the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Reason {
    /// The program ends.
    ProcessEnds = 0,
    /// The program's entry point comes next.
    ProcessBegins = 1,
    /// What the thread should run comes next.
    ThreadBegins = 2,
    /// It's called by the thread that ends.
    ThreadEnds = 3,
}

/// What a file has that hears of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    /// The functions in its `.tls` list, from the first to the last.
    Functions,
    /// Its entry point, if it's a library.
    EntryPoint,
}
/// Who hears of it, one after the other: which file, and what of it. The libraries are counted in the order in which they hear that the program begins, and whatever
/// ends is told in the other direction. The program's own file is behind them, and always the last to hear (`entry_points.json`).
///
/// Bare: a count of libraries, one of all files, and one of those before it.
pub fn turns(why: Reason, libraries: usize, files: usize) -> impl Iterator<Item = (usize, Hears)> {
    let ends = match why {
        Reason::ProcessBegins | Reason::ThreadBegins => false,
        Reason::ThreadEnds | Reason::ProcessEnds => true,
    };
    let backwards = ends && !wrong!(EveryEndGoesForward);
    let libraries = if wrong!(TheProgramIsALibrary) {
        files
    } else {
        libraries
    };
    (0..files).flat_map(move |nth| {
        let last = libraries.saturating_sub(nth).saturating_sub(1);
        let is_turned = backwards && nth < libraries;
        let file = if is_turned { last } else { nth };
        [(file, Hears::Functions), (file, Hears::EntryPoint)]
    })
}

/// How a program ends that tells its files of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// Somebody calls `ExitProcess`.
    IsAsked,
    /// Its last thread has ended. Every list has heard of that already.
    HasNobodyLeft,
}
/// Who hears that the program ends, as [`turns`] has it for everything else.
///
/// Only a library that has come to the end of its own beginning hears of it, and the program's own list always does, even if it has never heard of the beginning (`ends_inside.json`). If the last
/// thread has just ended, no list hears of it, only the entry points (`tls_rules-returns.json`, and `docs/windows.md`).
///
/// Bare: a count of libraries that have begun, one of all libraries, and one of all files.
pub fn turns_at_the_end(
    ends: Ends,
    begun: usize,
    libraries: usize,
    files: usize,
) -> impl Iterator<Item = (usize, Hears)> {
    turns(Reason::ProcessEnds, libraries, files).filter(move |&(nth, hears)| {
        let is_there = nth < begun || nth >= libraries || wrong!(WhoHasNotBegunHearsOfTheEnd);
        is_there
            && match (ends, hears) {
                (Ends::IsAsked, Hears::Functions | Hears::EntryPoint)
                | (Ends::HasNobodyLeft, Hears::EntryPoint) => true,
                (Ends::HasNobodyLeft, Hears::Functions) => {
                    wrong!(AListHearsOfTheLastThreadTwice)
                }
            }
    })
}

/// Whose beginning or end a function hears of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// The program begins or ends, and each file hears of that.
    ThePrograms,
    /// This library alone comes while the program runs, or goes.
    ItsOwn,
}
/// The third argument of `DllMain`: "if `fdwReason` is `DLL_PROCESS_ATTACH`, `lpvReserved` is NULL for dynamic loads and non-NULL for static loads. If `fdwReason` is `DLL_PROCESS_DETACH`,
/// `lpvReserved` is NULL if `FreeLibrary` has been called or the DLL load failed and non-NULL if the process is terminating." For a thread it's 0, and for a function in a list "the parameter
/// `Reserved` should be set to zero." On Windows it's 1 (`late_libraries.json`).
///
/// Bare: whatever isn't 0 says yes.
///
/// Citations:
/// - Microsoft Learn: DllMain entry point
/// - Microsoft Learn: PE Format, "TLS Callback Functions"
pub fn third(why: Reason, hears: Hears, whose: Whose) -> u64 {
    let is_it = match (why, hears, whose) {
        (Reason::ProcessEnds, Hears::EntryPoint, Whose::ThePrograms) => {
            !wrong!(TheProgramsEndLooksLikeAFree)
        }
        (Reason::ProcessBegins, Hears::EntryPoint, Whose::ThePrograms) => true,
        (Reason::ThreadBegins | Reason::ThreadEnds, _, _)
        | (_, Hears::Functions, _)
        | (_, _, Whose::ItsOwn) => false,
    };
    is_it.into()
}

/// What follows if a function that hears of something has an exception that none of its own frames takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfItFails {
    /// It's an exception like any other of the program's: the frames further up are asked, and then its filter.
    GoesUp,
    /// The program ends with `STATUS_DLL_INIT_FAILED`.
    CantBegin,
    /// The rest of its own list hears nothing. The entry point of its file does, and so do all other files, and nothing else follows.
    SkipsItsList,
    /// The program ends with the exception's code.
    Counts,
}
/// All of that is on Windows. In the last three no frame further up is asked. For a list: `end_asks-crashes.json`, `caught_ends-filter.json`, `ends_below.json`, `list_fails.json` and
/// `fails_inside.json`. For an entry point: `entry_points.json`, and `fails_inside.json` for a thread's end.
pub fn if_it_fails(why: Reason, hears: Hears) -> IfItFails {
    match (why, hears) {
        (Reason::ProcessEnds, Hears::Functions) if wrong!(AnExceptionLeavesTheEnd) => {
            IfItFails::GoesUp
        }
        (Reason::ThreadEnds, _) if wrong!(AnExceptionLeavesAThreadsEnd) => IfItFails::GoesUp,
        (Reason::ProcessBegins | Reason::ThreadBegins, Hears::Functions)
            if wrong!(ABadBeginningEndsTheProgram) =>
        {
            IfItFails::GoesUp
        }
        (
            Reason::ProcessBegins | Reason::ThreadBegins | Reason::ThreadEnds | Reason::ProcessEnds,
            Hears::Functions,
        ) => IfItFails::SkipsItsList,
        (Reason::ProcessBegins, Hears::EntryPoint) => IfItFails::CantBegin,
        (Reason::ThreadBegins, Hears::EntryPoint) => IfItFails::GoesUp,
        (Reason::ThreadEnds | Reason::ProcessEnds, Hears::EntryPoint)
            if wrong!(NoExceptionAtTheEndCounts) =>
        {
            IfItFails::SkipsItsList
        }
        (Reason::ThreadEnds | Reason::ProcessEnds, Hears::EntryPoint) => IfItFails::Counts,
    }
}

/// A stack is a multiple of this, and so is all that a thread gets above it.
const STEP: u64 = 64 << 10;
/// Data that asks for nothing begins at a multiple of this, as a block of the heap does.
const WORDS: u64 = 16;
/// `characteristics` is what the file says of its data: bits 20 to 23 are "the alignment", as for a section, where 1 means 1 byte and 14 means 8,192. 0 means nothing.
///
/// Bare: a count of bytes.
fn step(characteristics: u32) -> Option<u64> {
    let asked = characteristics.checked_shr(20).unwrap_or(0) & 0xf;
    let step = match asked.checked_sub(1) {
        None => WORDS,
        // There is no 15, and a file that says it gets the most that there is.
        Some(power) => 1u64.checked_shl(power.min(13))?.max(WORDS),
    };
    Some(if wrong!(DataLiesAnywhere) {
        WORDS
    } else {
        step
    })
}

/// What a thread gets above its stack while the files are laid out: the data of one behind that of the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AboveStack {
    len: u64,
    files: u64,
}
/// The room that a thread needs above its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// Bare: a count of files.
    pub files: u64,
    /// Bare: a count of bytes, a multiple of 64 KiB.
    pub takes: u64,
}
impl AboveStack {
    /// The data of one more file, and what that file says of it. It gives back where the data begins. `None` if no thread can have so much.
    ///
    /// Bare: a count of bytes, and one from the stack's end.
    pub fn takes(&mut self, len: u64, characteristics: u32) -> Option<u64> {
        let at = self.len.checked_next_multiple_of(step(characteristics)?)?;
        let end = at.checked_add(len)?;
        self.len = if wrong!(TwoFilesShareTheirData) && self.files != 0 {
            self.len
        } else {
            end
        };
        self.files = self.files.checked_add(1)?;
        Some(at)
    }
    /// All files have said what they need. `None` if no thread can have so much.
    pub fn room(self) -> Option<Room> {
        Some(Room {
            files: self.files,
            takes: self.len.checked_next_multiple_of(STEP)?,
        })
    }
}
/// A program's first stack, and the room above it. Whoever makes a later thread takes the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItsStack {
    /// As the program sees it. It's a multiple of 64 KiB ("Thread Stack Size").
    ///
    /// Bare: a count of bytes.
    pub len: u64,
    /// With all that lies above it.
    ///
    /// Bare: a count of bytes.
    pub with_data: u64,
}
impl ItsStack {
    /// `None` if it's too long with what lies above it. The pages come with the first touch, so all of it is there from the beginning, and `SizeOfStackCommit` says nothing here.
    ///
    /// Bare: `SizeOfStackReserve` of the program's file, [`Room::takes`], and how long both may be together.
    pub fn new(wants: u64, above: u64, longest: u64) -> Option<ItsStack> {
        let wants = if wrong!(EveryStackIsTheSame) {
            1 << 20
        } else {
            wants
        };
        let len = wants.max(1).checked_next_multiple_of(STEP)?;
        let mut with_data = len.checked_add(above)?;
        if wrong!(TheStackPaysForTheData) {
            with_data = len
        }
        (with_data <= longest).then_some(ItsStack { len, with_data })
    }
}

/// One thread's data for a library that has come late. It lies in a block of the heap, and right before it stands where that block begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LateData {
    len: u64,
    step: u64,
}
impl LateData {
    /// As much as a thread can have above its stack.
    const LONGEST: u64 = 128 << 20;
    /// `None` if it's too long.
    ///
    /// Bare: a count of bytes, and what the file says of its place.
    pub fn new(len: u64, characteristics: u32) -> Option<LateData> {
        let step = step(characteristics)?;
        (len <= LateData::LONGEST).then_some(LateData { len, step })
    }
    /// The two that made it.
    ///
    /// Bare: as in [`new`](LateData::new). The place is what a file would say.
    pub fn words(self) -> (u64, u32) {
        let power = self.step.trailing_zeros();
        (
            self.len,
            power.saturating_add(1).checked_shl(20).unwrap_or(0),
        )
    }
    /// How long the block has to be.
    ///
    /// Bare: a count of bytes.
    pub fn room(self) -> u64 {
        self.len.saturating_add(self.step)
    }
    /// Where the data begins in a block that begins there. The eight bytes before it are for the block's own address.
    pub fn begins(self, block: GuestVa) -> Option<GuestVa> {
        let behind = block
            .as_u64()
            .checked_add(u64::from(!wrong!(NoRoomForTheBlocksAddress)))?;
        behind.checked_next_multiple_of(self.step).map(GuestVa::new)
    }
}

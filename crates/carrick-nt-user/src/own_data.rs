//! The data that each thread has of its own because files say so: "The .tls Section" in "PE Format". And which functions of a file hear of what.
//!
//! **It lies right above the thread's stack.** So nobody has to find memory for it, it's gone with the stack, and a program that asks for a stack
//! of a certain length gets that.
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

/// What follows if a function that hears of something has an exception that none of its own frames takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfItFails {
    /// It's an exception like any other of the program's: the frames further up are asked, and then its filter.
    GoesUp,
    /// The program ends with `STATUS_DLL_INIT_FAILED`.
    CantBegin,
    /// The program ends with the code that it wanted to end with.
    Stays,
    /// The program ends with the exception's code.
    Counts,
}
/// All of that is on Windows. In the last three nobody further up is asked, and those behind the function hear nothing (`entry_points.json`, `end_asks-crashes.json`,
/// `caught_ends-filter.json`). A thread's end is `ends_inside-frame.json`.
pub fn if_it_fails(why: Reason, hears: Hears) -> IfItFails {
    match (why, hears) {
        (Reason::ProcessBegins, Hears::EntryPoint) => IfItFails::CantBegin,
        (Reason::ProcessEnds, Hears::EntryPoint) if !wrong!(NoExceptionAtTheEndCounts) => {
            IfItFails::Counts
        }
        (Reason::ProcessEnds, Hears::Functions) if wrong!(AnExceptionLeavesTheEnd) => {
            IfItFails::GoesUp
        }
        (Reason::ThreadEnds, _) if wrong!(AnExceptionLeavesAThreadsEnd) => IfItFails::GoesUp,
        (Reason::ThreadEnds | Reason::ProcessEnds, Hears::EntryPoint | Hears::Functions) => {
            IfItFails::Stays
        }
        (Reason::ProcessBegins, Hears::Functions)
        | (Reason::ThreadBegins, Hears::EntryPoint | Hears::Functions) => IfItFails::GoesUp,
    }
}

/// A stack is a multiple of this, and so is all that a thread gets above it.
const STEP: u64 = 64 << 10;
/// Our own words begin at a multiple of this, and so does data that asks for nothing.
const WORDS: u64 = 16;
/// A place in our list, and our own word behind it.
const WORD: u64 = 8;

/// What a thread gets above its stack while the files are laid out: the data of one behind that of the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AboveStack {
    len: u64,
    files: u64,
}
/// The room that a thread needs above its stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// Where our list is: for each file with data the place of this thread's, and then a word that says whether the thread is ending.
    ///
    /// Bare: a count of bytes from the stack's end.
    pub list: u64,
    /// Bare: a count of files.
    pub files: u64,
    /// Bare: a count of bytes, a multiple of 64 KiB.
    pub takes: u64,
}
impl AboveStack {
    /// The data of one more file. It gives back where that begins. `None` if no thread can have so much.
    ///
    /// `characteristics` is what the file says of it: bits 20 to 23 are "the alignment", as for a section, where 1 means 1 byte and 14 means 8,192. 0 means nothing.
    ///
    /// Bare: a count of bytes, and one from the stack's end.
    pub fn takes(&mut self, len: u64, characteristics: u32) -> Option<u64> {
        let asked = characteristics.checked_shr(20).unwrap_or(0) & 0xf;
        let step = match asked.checked_sub(1) {
            None => WORDS,
            // There is no 15, and a file that says it gets the most that there is.
            Some(power) => 1u64.checked_shl(power.min(13))?.max(WORDS),
        };
        let step = if wrong!(DataLiesAnywhere) {
            WORDS
        } else {
            step
        };
        let at = self.len.checked_next_multiple_of(step)?;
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
        let list = if wrong!(TheWordsLieInTheData) {
            self.len & !(WORDS - 1)
        } else {
            self.len.checked_next_multiple_of(WORDS)?
        };
        let words = self.files.checked_add(1)?.checked_mul(WORD)?;
        let takes = list.checked_add(words)?.checked_next_multiple_of(STEP)?;
        Some(Room {
            list,
            files: self.files,
            takes,
        })
    }
}

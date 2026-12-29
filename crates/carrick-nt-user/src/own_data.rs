//! The data that each thread has of its own because the program's file says so: "The .tls Section" in "PE Format".
//!
//! **It lies right above the thread's stack.** So nobody has to find memory for it, it's gone with the stack, and a program that asks for a stack
//! of a certain length gets that.
use carrick_wire::wrong;

/// Why a function of the file is called: `DLL_PROCESS_DETACH` and the others.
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

/// A stack is a multiple of this, and so is all that a thread gets above it. So the data can begin at any multiple that a file can ask for.
const STEP: u64 = 64 << 10;
/// Behind the data are two words of ours: where the data is, and whether the thread is ending.
const WORDS: u64 = 16;
/// How far behind the data's beginning our two words are.
///
/// Bare: counts of bytes.
pub fn words_behind(len: u64) -> Option<u64> {
    if wrong!(TheWordsLieInTheData) {
        return Some(len & !(WORDS - 1));
    }
    len.checked_next_multiple_of(WORDS)
}
/// How much room a thread needs above its stack. `None` if no thread can have so much.
///
/// Bare: counts of bytes.
pub fn room(len: u64) -> Option<u64> {
    words_behind(len)?
        .checked_add(WORDS)?
        .checked_next_multiple_of(STEP)
}

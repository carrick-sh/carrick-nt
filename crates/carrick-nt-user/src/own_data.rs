//! The data that each thread has of its own because the program's file says so: "The .tls Section" in "PE Format".
//!
//! **It lies right above the thread's stack.** So nobody has to find memory for it, it's gone with the stack, and a program that asks for a stack
//! of a certain length gets that.
use carrick_wire::{low_half, wrong};
use core::sync::atomic::Ordering::{AcqRel, Acquire, Release};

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

#[expect(
    clippy::disallowed_types,
    reason = "all threads of a program share it, and a lock would stay with a thread that is ended in the middle"
)]
type Shared64 = core::sync::atomic::AtomicU64;
/// Which thread ends the program, and with which code. The functions of the file hear of that once.
pub struct Ending {
    thread: Shared64,
    code: Shared64,
}
/// What a thread does that wants to end the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// It calls the file's functions, and then the program ends.
    Calls,
    /// One of those functions has said it. The program ends now.
    AtOnce,
    /// Another thread is calling them. This one has nothing to do any more, and is gone with the program.
    Never,
}
impl Ending {
    /// Nobody does.
    #[expect(clippy::new_without_default, reason = "it's a library's own memory")]
    pub const fn new() -> Ending {
        Ending {
            thread: Shared64::new(0),
            code: Shared64::new(0),
        }
    }
    /// Bare: the number of the thread that asks. It isn't 0. And a code, of which only the program knows what it means.
    pub fn begins(&self, thread: u64, code: u32) -> Ends {
        match self.thread.compare_exchange(0, thread, AcqRel, Acquire) {
            Ok(_) => {
                self.code.store(code.into(), Release);
                Ends::Calls
            }
            Err(first) if first == thread => Ends::AtOnce,
            Err(_) if wrong!(TwoEndTheProgram) => Ends::Calls,
            Err(_) => Ends::Never,
        }
    }
    /// This thread wants to end itself alone. If it is the one that ends the program, others may be waiting for that already, and it must not
    /// leave: the program ends with this code.
    ///
    /// Bare: as above.
    pub fn instead(&self, thread: u64) -> Option<u32> {
        let is_it = self.thread.load(Acquire) == thread && !wrong!(TheLastOneLeaves);
        is_it.then(|| low_half(self.code.load(Acquire)))
    }
}

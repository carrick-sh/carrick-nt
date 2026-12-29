//! What our own `ntdll` and `kernel32` know that needs no kernel. So all of it can be tested on Linux.
//!
//! Everything here comes from Microsoft's public pages and from what real Windows has answered.
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

mod address;
mod dispatch;
mod environment;
mod exact;
mod heap;
mod land;
mod library;
#[cfg(carrick_planted)]
pub mod mistakes;
mod names;
mod object_name;
mod opening;
mod own_data;
mod path;
mod process;
mod registers;
mod slots;
mod sockets;
mod start;
mod texts;
mod told;
mod unwind;
mod words;

// An image, and a place in it, as the reader of program files has them. The lists of handlers are in our kernel.
pub use address::Width;
pub use carrick_nt_abi::{End, Image, List, Rva, Turn};
pub use dispatch::{
    Another, Asked, Came, Exception, HowFar, Lost, Program, Rest, Says, StackRange, Steps, Verdict,
    WHOLE_STACK, ask_the_list, dispatch,
};
pub use environment::{Changed, InBlock, Lists, Newest, Then, Which, Words};
pub use exact::be_exact;
pub use heap::{
    Blocks, Broken, Head, Lies, Moves, Place, REGION, Region, STEP, Shared64, Short, Word,
    with_its_head,
};
pub use land::{Landing, LandingFrame, Left, Way, called_first, land, leave_all};
pub use library::{BEHIND_THE_SETS, Library, fits, in_folder, is_a_set, means};
pub use names::{fits_pattern, is_same_name, large_name};
pub use object_name::ObjectName;
pub use opening::Opening;
pub use own_data::{
    AboveStack, Ends, Hears, IfItFails, Reason, Room, if_it_fails, turns, turns_at_the_end,
};
pub use path::{DRIVE_LETTER, LONGEST_PATH, Spot, Wants, WholePath, is_a_name};
pub use process::{ControlHandlers, CpuSays, ErrorMode, Reports, can, guarantee};
pub use registers::{Before, Register, Registers, Vector, VectorRegister, only_what_counts};
pub use slots::{Change, Slots};
pub use sockets::{limits, speaks};
pub use start::{
    Attribute, AttributesHead, HandlesAt, Inherits, LONGEST_ENVIRONMENT, LONGEST_LINE, Line,
    Standard, StartFlags, StartupInfo, environment_len,
};
pub use texts::{CODE_PAGE, Into, Length, Rewrite};
pub use told::Told;
pub use unwind::{
    BadUnwind, CodeVa, Frame, Function, Functions, Handles, LeftBy, Module, Modules, StackVa,
};
pub use words::Message;

//! What our own `ntdll` and `kernel32` know that needs no kernel. So all of it can be tested on Linux.
//!
//! Everything here comes from Microsoft's public pages and from what real Windows has answered.
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

mod adapters;
mod address;
mod beginning;
mod calendar;
pub mod changes;
mod dispatch;
mod environment;
mod exact;
mod file_asked;
pub mod file_locks;
mod heap;
mod host_names;
mod keys;
mod land;
pub mod late;
mod library;
mod library_places;
mod machine;
mod missing;
#[cfg(carrick_planted)]
pub mod mistakes;
mod names;
mod object_name;
pub mod open_names;
mod opening;
mod order;
mod over;
mod own_data;
mod path;
mod pipe_calls;
mod pipe_name;
mod priority;
mod process;
mod program_line;
mod providers;
mod registered;
mod registers;
mod section;
mod sharing;
mod slots;
mod small;
pub mod socket_rules;
mod sockets;
mod start;
mod stores;
mod symbols;
mod texts;
mod told;
mod trace;
mod unwind;
mod version;
mod words;
mod zones;

// An image, and a place in it, as the reader of program files has them. The lists of handlers are in our kernel.
pub use adapters::{adapters, last_error_after};
pub use address::Width;
pub use beginning::{Block, Told};
pub use calendar::{file_time, milliseconds, system_time};
pub use carrick_nt_abi::{End, Image, List, Rva, Turn};
pub use dispatch::{
    Another, Asked, Came, Exception, HowFar, Lost, Program, Rest, Says, StackRange, Steps, Verdict,
    WHOLE_STACK, ask_the_list, dispatch,
};
pub use environment::{Changed, InBlock, Lists, Newest, Then, Which, Words};
pub use exact::be_exact;
pub use file_asked::{Comes, FileAsked, FileDone, NewNames, There, may_name};
pub use heap::{
    Blocks, Broken, Head, Lies, Moves, Place, REGION, Region, STEP, Shared32, Shared64, Short,
    Word, with_its_head,
};
pub use host_names::{
    Address, Answer, CalledAs, InMemory, Plain, Rooms, Said, Shape, Which as WhichText, looks_up,
    shape, tells_names,
};
pub use keys::{
    KeyName, Letters, Opens, ProcessorKey, ProcessorValue, ValueSays, Wants as WantsValue,
    finds_key, is_a_parent, name_of, opens_key, speed_of, tells_value,
};
pub use land::{Landing, LandingFrame, Left, Way, called_first, land, leave_all};
pub use library::{
    BEHIND_THE_SETS, Called, Finds, Found, LIBRARIES_LIE_IN, Library, Nowhere, SYSTEM_FOLDER, fits,
    in_folder, is_a_set, its_ending, may_lie_beside, means,
};
pub use library_places::{Folders, LibraryIn, LooksFor, OnlyIn, SaidAs, says_where};
pub use machine::{
    Speaks, has_room, language, letters_of_place, memory_counters, memory_status, pipe_becomes,
    place_of_user, processors,
};
pub use missing::touches;
pub use names::{first_letter, fits_pattern, is_same_name, large_name, may_search};
pub use object_name::ObjectName;
pub use opening::{Opening, opens_again};
pub use order::{Compare, Stands};
pub use over::{StatusBlock, is_over};
pub use own_data::{
    AboveStack, Ends, Hears, IfItFails, ItsStack, LateData, Reason, Room, Whose, if_it_fails,
    third, turns, turns_at_the_end,
};
pub use path::{
    DRIVE_LETTER, LONGEST_PATH, Spot, Wants, WholePath, is_a_name, names_in, names_no_folder,
};
pub use pipe_calls::{Coming, Making};
pub use pipe_name::PipeName;
pub use priority::{PriorityClass, ThreadPriority};
pub use process::{
    ControlHandlers, CpuSays, ErrorMode, Reports, can, guarantee, hides, is_a_code_page, shows,
};
pub use program_line::{LiesThere, Look, LooksIn, ProgramLine};
pub use providers::{
    IsNamed, Provides, is_a_provider, is_given_back, key_behind, takes_information,
};
pub use registered::{
    Around, Back, By, Calls, CameOut, Moment, OneOf, Round, WAITS_OF_A_THREAD, Wait, WaitId, Waits,
    goes_round, registers, takes_back,
};
pub use registers::{Before, Register, Registers, Vector, VectorRegister, only_what_counts};
pub use section::{Section, Sleeps, Spins};
pub use sharing::{Claim, Openers};
pub use slots::{Change, Slots};
pub use small::{
    After, Alone, Awake, Begins, Chain, Condition, Flags, Holds, Naps, Once, Patience, Shares,
    SmallLock, Wakes,
};
pub use sockets::{
    HasBegun, OptionId, Sockets, WantsSocket, gives_name, limits, lists_streams, protocol_record,
    socket_function, speaks, takes_flags, why_no_socket,
};
pub use start::{
    Attribute, AttributesHead, HandlesAt, Inherits, LONGEST_ENVIRONMENT, LONGEST_LINE, Line,
    SecurityAttributes, Standard, StartFlags, StartupInfo, environment_len,
};
pub use stores::{StoreProvider, opens_store};
pub use symbols::Symbols;
pub use texts::{CODE_PAGE, Into, Length, Rewrite};
pub use told::{FIBER_SLOTS, FiberSlot, FiberSlots, FiberValues};
pub use trace::{Trace, Wanted, traces};
pub use unwind::{
    BadUnwind, CodeVa, Frame, Function, Functions, Handles, LeftBy, Module, Modules, Reads, StackVa,
};
pub use version::{adds_condition, is_wanted};
pub use words::Message;
pub use zones::time_there;

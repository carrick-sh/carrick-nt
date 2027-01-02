//! Our own programs and libraries, and how each is made from its source. `cargo xtask programs` makes them all, in `programs/`.
//!
//! Git has only the hashes of the programs. A build gives the same bytes everywhere, and whoever reads a file compares it with its hash. So whoever has
//! only Linux and no Windows can run every test, and everybody runs the very same programs. Our libraries change too often for that: they are what the
//! sources make, and beside each is from which sources it was built.
#![forbid(unsafe_code)]

#[cfg(carrick_planted)]
pub mod mistakes;

use carrick_built_files::{Folder, Hash, MadeOf, Package, Said, has_target};
use carrick_wire::wrong;
use std::{
    env,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::Command,
};

/// What the linker makes of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// For a console.
    Program,
    Library,
    /// A program that Go makes, and not Rust.
    Go,
}

/// A folder with the sources of this repository, and where what is made of them goes.
#[derive(Debug)]
pub struct Sources {
    folder: PathBuf,
    into: PathBuf,
    /// Nobody else makes a copy with this name while it's locked. `None` for the sources that are here anyway.
    _held: Option<File>,
}
impl Sources {
    pub fn here() -> Sources {
        Sources {
            folder: root(),
            into: root().join("target/programs"),
            _held: None,
        }
    }
    pub fn folder(&self) -> &Path {
        &self.folder
    }
    fn toolchain(&self) -> PathBuf {
        self.folder.join("rust-toolchain.toml")
    }
    /// Whether the compiler can make programs for Windows. If not, the error says what to run.
    pub fn can_be_built(&self) -> Result<(), String> {
        has_target(TARGET, &self.toolchain())
    }
    /// The same sources once more, in a folder with this name. Whatever was there from the last time goes, but not what was made of it.
    ///
    /// Two test runs in one folder need the same copy. The second one waits until the first has let go of it.
    pub fn copied_to(name: &str) -> io::Result<Sources> {
        let elsewhere = root().join("target/elsewhere");
        fs::create_dir_all(&elsewhere)?;
        let held = Sources::lock_of(name)?;
        if !wrong!(TwoMakeTheSameCopy) {
            held.lock()?
        }
        let its = Sources {
            folder: elsewhere.join(name),
            into: elsewhere.join(name).with_extension("made"),
            _held: Some(held),
        };
        if its.folder.exists() {
            fs::remove_dir_all(&its.folder)?
        }
        fs::create_dir_all(&its.folder)?;
        for one in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
            fs::copy(root().join(one), its.folder.join(one))?;
        }
        for one in ["crates", "xtask", "programs", "scripts"] {
            copy_folder(&root().join(one), &its.folder.join(one))?
        }
        Ok(its)
    }
    /// The file that whoever makes or uses the copy with this name has locked.
    pub fn lock_of(name: &str) -> io::Result<File> {
        let path = root()
            .join("target/elsewhere")
            .join(name)
            .with_extension("lock");
        let mut how = File::options();
        how.create(true).truncate(false).write(true).open(path)
    }
}
/// Without what cargo has made there.
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir(to)?;
    for one in fs::read_dir(from)? {
        let one = one?;
        let to = to.join(one.file_name());
        if !one.file_type()?.is_dir() {
            fs::copy(one.path(), to)?;
        } else if one.file_name() != "target" {
            copy_folder(&one.path(), &to)?
        }
    }
    Ok(())
}

/// One file in `programs/`, and the package that it is made from.
#[derive(Clone, Copy, Debug)]
pub struct Kept {
    pub file: &'static str,
    pub package: &'static str,
    pub kind: Kind,
}

pub const HELLO_CONSOLE: Kept = Kept {
    file: "hello_console.exe",
    package: "crates/carrick-conformance-nt/fixtures/hello_console",
    kind: Kind::Program,
};
pub const ECHO_CMDLINE_ENV: Kept = Kept {
    file: "echo_cmdline_env.exe",
    package: "crates/carrick-conformance-nt/fixtures/echo_cmdline_env",
    kind: Kind::Program,
};
/// What a program finds in its registers.
pub const START_STATE: Kept = Kept {
    file: "start_state.exe",
    package: "crates/carrick-conformance-nt/fixtures/start_state",
    kind: Kind::Program,
};
pub const WIDE_EXIT: Kept = Kept {
    file: "wide_exit.exe",
    package: "crates/carrick-conformance-nt/fixtures/wide_exit",
    kind: Kind::Program,
};
pub const RETURNS: Kept = Kept {
    file: "returns.exe",
    package: "crates/carrick-conformance-nt/fixtures/returns",
    kind: Kind::Program,
};
pub const FAULTS: Kept = Kept {
    file: "faults.exe",
    package: "crates/carrick-conformance-nt/fixtures/faults",
    kind: Kind::Program,
};
/// What `NtWriteFile` answers if something is wrong.
pub const WRITE_EDGES: Kept = Kept {
    file: "write_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/write_edges",
    kind: Kind::Program,
};
/// A write to a pipe whose reading end is closed.
pub const WRITE_TO_PIPES: Kept = Kept {
    file: "write_to_pipes.exe",
    package: "crates/carrick-conformance-nt/fixtures/write_to_pipes",
    kind: Kind::Program,
};
/// A write of a buffer whose end isn't there. Our `kernel32` has no `PeekNamedPipe`, so only its first half runs here.
pub const WRITE_PARTIAL: Kept = Kept {
    file: "write_partial.exe",
    package: "crates/carrick-conformance-nt/fixtures/write_partial",
    kind: Kind::Program,
};
/// What a program hears of its own faults. Without an argument it asks everything that it can survive. With a word, as
/// `RECORDINGS` has them, it ends in one way, and its exit code is the answer.
pub const EXCEPTIONS: Kept = Kept {
    file: "exceptions.exe",
    package: "crates/carrick-conformance-nt/fixtures/exceptions",
    kind: Kind::Program,
};
/// What happens far down a stack, and at its end. With `RECORDINGS`' word the program ends there.
pub const EXCEPTIONS_STACK: Kept = Kept {
    file: "exceptions_stack.exe",
    package: "crates/carrick-conformance-nt/fixtures/exceptions_stack",
    kind: Kind::Program,
};
/// The edges of handling an exception: a list that changes, answers that aren't allowed, and which registers count at "go on". Without
/// an argument it asks what it can survive. Each word of `RECORDINGS` asks for one thing that it may not.
pub const HANDLER_RULES: Kept = Kept {
    file: "handler_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/handler_rules",
    kind: Kind::Program,
};
/// What Windows takes for a good program file. It makes the files itself.
pub const IMAGE_RULES: Kept = Kept {
    file: "image_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/image_rules",
    kind: Kind::Program,
};
/// A closer look at two of these files. It tells of times and of a race, so it's no recording.
pub const IMAGE_ENDS: Kept = Kept {
    file: "image_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/image_ends",
    kind: Kind::Program,
};
/// How often the clock moves in the page that every program can read. It's a measurement.
pub const CLOCK_STEPS: Kept = Kept {
    file: "clock_steps.exe",
    package: "crates/carrick-conformance-nt/fixtures/clock_steps",
    kind: Kind::Program,
};
/// Reserving, committing, guard pages, views of a section, and the page with the clock.
pub const MEMORY_RULES: Kept = Kept {
    file: "memory_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/memory_rules",
    kind: Kind::Program,
};
/// Waiting for any or all of several objects.
pub const WAITS_MANY: Kept = Kept {
    file: "waits_many.exe",
    package: "crates/carrick-conformance-nt/fixtures/waits_many",
    kind: Kind::Program,
};
/// How one thread stops, changes, interrupts and ends another.
pub const THREAD_CONTROL: Kept = Kept {
    file: "thread_control.exe",
    package: "crates/carrick-conformance-nt/fixtures/thread_control",
    kind: Kind::Program,
};
/// Names without case, sharing, deleting and renaming what is open.
pub const FILE_RULES: Kept = Kept {
    file: "file_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/file_rules",
    kind: Kind::Program,
};
/// What a frame's handler finds in its own word when its frame is left a second time.
pub const LEFT_TWICE: Kept = Kept {
    file: "left_twice.exe",
    package: "crates/carrick-conformance-nt/fixtures/left_twice",
    kind: Kind::Program,
};
/// An unwind that calls a function before the frames go.
pub const CALLS_FIRST: Kept = Kept {
    file: "calls_first.exe",
    package: "crates/carrick-conformance-nt/fixtures/calls_first",
    kind: Kind::Program,
};
/// How an exception goes through the frames of a program, and what one step up does to the registers.
pub const UNWINDING: Kept = Kept {
    file: "unwinding.exe",
    package: "crates/carrick-conformance-nt/fixtures/unwinding",
    kind: Kind::Program,
};
/// What a thread begins with, how it ends, and its slots for thread-local data.
pub const THREAD_RULES: Kept = Kept {
    file: "thread_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/thread_rules",
    kind: Kind::Program,
};
/// When timers end.
pub const TIMER_RULES: Kept = Kept {
    file: "timer_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/timer_rules",
    kind: Kind::Program,
};
/// How libraries and functions are found by name.
pub const LIBRARY_NAMES: Kept = Kept {
    file: "library_names.exe",
    package: "crates/carrick-conformance-nt/fixtures/library_names",
    kind: Kind::Program,
};
/// Small things that a Go program asks before its first line.
pub const SMALL_ANSWERS: Kept = Kept {
    file: "small_answers.exe",
    package: "crates/carrick-conformance-nt/fixtures/small_answers",
    kind: Kind::Program,
};
/// What else a Go program asks, and how it ends if nobody can go on.
pub const MORE_ANSWERS: Kept = Kept {
    file: "more_answers.exe",
    package: "crates/carrick-conformance-nt/fixtures/more_answers",
    kind: Kind::Program,
};
/// Reading from a pipe, how a file was opened, the current folder, and whether an error has words.
pub const PIPES_AND_WORDS: Kept = Kept {
    file: "pipes_and_words.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipes_and_words",
    kind: Kind::Program,
};
/// How much goes into a pipe, and what a read or a write hears that has to wait.
pub const PIPE_RULES: Kept = Kept {
    file: "pipe_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_rules",
    kind: Kind::Program,
};
/// The data that each thread has of its own, and the functions that a program's file names for it.
pub const TLS_RULES: Kept = Kept {
    file: "tls_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/tls_rules",
    kind: Kind::Program,
};
/// Blocks of memory from the heap of the process.
pub const HEAP_RULES: Kept = Kept {
    file: "heap_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/heap_rules",
    kind: Kind::Program,
};
/// Waiting until somebody says that a value has changed.
pub const ADDRESS_WAITS: Kept = Kept {
    file: "address_waits.exe",
    package: "crates/carrick-conformance-nt/fixtures/address_waits",
    kind: Kind::Program,
};
/// The same with the lengths that locks use, while a thread is suspended, and where nothing is.
pub const ADDRESS_RULES: Kept = Kept {
    file: "address_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/address_rules",
    kind: Kind::Program,
};
/// What else a program with Rust's standard library asks.
pub const RUST_ASKS: Kept = Kept {
    file: "rust_asks.exe",
    package: "crates/carrick-conformance-nt/fixtures/rust_asks",
    kind: Kind::Program,
};
/// Damaged texts in UTF-8 that don't fit, and places that aren't there.
pub const TEXT_RULES: Kept = Kept {
    file: "text_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/text_rules",
    kind: Kind::Program,
};
/// How a program ends when nobody takes its exception.
pub const HANDLER_ENDS: Kept = Kept {
    file: "handler_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/handler_ends",
    kind: Kind::Program,
};
/// Which numbers the functions of `ws2_32.dll` have.
pub const LIBRARY_NUMBERS: Kept = Kept {
    file: "library_numbers.exe",
    package: "crates/carrick-conformance-nt/fixtures/library_numbers",
    kind: Kind::Program,
};
/// Which version of Windows a program hears of that has no manifest.
pub const VERSION_PLAIN: Kept = Kept {
    file: "version_plain.exe",
    package: "crates/carrick-conformance-nt/fixtures/version_plain",
    kind: Kind::Program,
};
/// The same questions, from a program whose manifest names Windows 10.
pub const VERSION_MANIFEST: Kept = Kept {
    file: "version_manifest.exe",
    package: "crates/carrick-conformance-nt/fixtures/version_manifest",
    kind: Kind::Program,
};
/// What libuv calls as it starts.
pub const FIRST_CALLS: Kept = Kept {
    file: "first_calls.exe",
    package: "crates/carrick-conformance-nt/fixtures/first_calls",
    kind: Kind::Program,
};
/// A critical section that several threads want.
pub const SECTION_WAITS: Kept = Kept {
    file: "section_waits.exe",
    package: "crates/carrick-conformance-nt/fixtures/section_waits",
    kind: Kind::Program,
};
/// What the start of a C library calls, and Node's own after it.
pub const RUNTIME_CALLS: Kept = Kept {
    file: "runtime_calls.exe",
    package: "crates/carrick-conformance-nt/fixtures/runtime_calls",
    kind: Kind::Program,
};
/// What a thread leaves behind: values in slots, a small lock, work that is done once, and a place in a queue.
pub const LEFT_BEHIND: Kept = Kept {
    file: "left_behind.exe",
    package: "crates/carrick-conformance-nt/fixtures/left_behind",
    kind: Kind::Program,
};
/// Who goes on after a suspended thread has missed its turn, and after the only thread has ended itself.
pub const LEFT_TO_RUN: Kept = Kept {
    file: "left_to_run.exe",
    package: "crates/carrick-conformance-nt/fixtures/left_to_run",
    kind: Kind::Program,
};
/// A condition, with a critical section and with a small lock that is shared.
pub const CONDITION_WAITS: Kept = Kept {
    file: "condition_waits.exe",
    package: "crates/carrick-conformance-nt/fixtures/condition_waits",
    kind: Kind::Program,
};
/// Who waits for a slot's function, and who hears of a value that is set late.
pub const SLOT_FREES: Kept = Kept {
    file: "slot_frees.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_frees",
    kind: Kind::Program,
};
/// How a slot's function can be left, and what giving the slot back does then.
pub const SLOT_LEAVES: Kept = Kept {
    file: "slot_leaves.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_leaves",
    kind: Kind::Program,
};
/// What Node's program calls until it has printed an answer: random bytes, events, its own stack, a clock, memory, the language, and what its output may do.
pub const NODE_PRINTS: Kept = Kept {
    file: "node_prints.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_prints",
    kind: Kind::Program,
};
/// What Node's program asks once its script comes from a file: what a handle says of its file and its volume, what is in a folder, the time zone, and the program's memory.
pub const NODE_READS: Kept = Kept {
    file: "node_reads.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_reads",
    kind: Kind::Program,
};
/// The edges of a step up a stack, and of putting a thread elsewhere.
pub const STEP_EDGES: Kept = Kept {
    file: "step_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/step_edges",
    kind: Kind::Program,
};
/// What Node's program asks for a date, for what it has used, and for names.
pub const NODE_SPENDS: Kept = Kept {
    file: "node_spends.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_spends",
    kind: Kind::Program,
};
/// Code that a program has written itself, and the table with which it tells Windows about its functions.
pub const OWN_CODE: Kept = Kept {
    file: "own_code.exe",
    package: "crates/carrick-conformance-nt/fixtures/own_code",
    kind: Kind::Program,
};
/// What is left of a wait, and of work that is done once, at odd moments.
pub const LATE_WAKES: Kept = Kept {
    file: "late_wakes.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_wakes",
    kind: Kind::Program,
};
/// Which flags the two functions take that rewrite a text, for each way to name a code page.
pub const TEXT_FLAGS: Kept = Kept {
    file: "text_flags.exe",
    package: "crates/carrick-conformance-nt/fixtures/text_flags",
    kind: Kind::Program,
};
/// What happens if a slot's function ends its thread.
pub const SLOT_EXITS: Kept = Kept {
    file: "slot_exits.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_exits",
    kind: Kind::Program,
};
/// A thread sets a slot while another one gives it back. Who hears of that?
pub const SLOT_SETS: Kept = Kept {
    file: "slot_sets.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_sets",
    kind: Kind::Program,
};
/// Whether giving a slot back waits for a thread that stands in another slot's function.
pub const SLOT_OTHERS: Kept = Kept {
    file: "slot_others.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_others",
    kind: Kind::Program,
};
/// What happens if a slot's function ends the whole program.
pub const SLOT_ENDS: Kept = Kept {
    file: "slot_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/slot_ends",
    kind: Kind::Program,
};
/// How a program begins its use of sockets.
pub const WINSOCK_START: Kept = Kept {
    file: "winsock_start.exe",
    package: "crates/carrick-conformance-nt/fixtures/winsock_start",
    kind: Kind::Program,
};
/// `NUL`: which names mean it, how it's opened, and what each call says of it.
pub const NULL_DEVICE: Kept = Kept {
    file: "null_device.exe",
    package: "crates/carrick-conformance-nt/fixtures/null_device",
    kind: Kind::Program,
};
/// Opening and reading a file, and what a handle and a name say of it.
pub const FILE_OPENS: Kept = Kept {
    file: "file_opens.exe",
    package: "crates/carrick-conformance-nt/fixtures/file_opens",
    kind: Kind::Program,
};
/// What follows after something has gone wrong: with a read's place, in the middle of the program's end, and in its heap.
pub const WHAT_FOLLOWS: Kept = Kept {
    file: "what_follows.exe",
    package: "crates/carrick-conformance-nt/fixtures/what_follows",
    kind: Kind::Program,
};
/// The names of a folder through its handle, and what a handle says of its volume.
pub const FOLDER_LISTS: Kept = Kept {
    file: "folder_lists.exe",
    package: "crates/carrick-conformance-nt/fixtures/folder_lists",
    kind: Kind::Program,
};
/// With which code a program ends whose last thread returns another one.
pub const LAST_THREAD: Kept = Kept {
    file: "last_thread.exe",
    package: "crates/carrick-conformance-nt/fixtures/last_thread",
    kind: Kind::Program,
};
/// What the function of a program's file finds when the program ends.
pub const LAST_WORDS: Kept = Kept {
    file: "last_words.exe",
    package: "crates/carrick-conformance-nt/fixtures/last_words",
    kind: Kind::Program,
};
/// Whose bytes a write has that waits at a pipe, which sizes a pipe can have, and who inherits its handles.
pub const PIPE_EDGES: Kept = Kept {
    file: "pipe_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_edges",
    kind: Kind::Program,
};
/// Who inherits a pipe's handles, and what one handle does for two readers.
pub const PIPE_HANDLES: Kept = Kept {
    file: "pipe_handles.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_handles",
    kind: Kind::Program,
};
/// What a program hears of another one that it has started: its code, its handles, its pipe's end, and whether it outlives the first.
pub const CHILD_RULES: Kept = Kept {
    file: "child_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/child_rules",
    kind: Kind::Program,
};
/// `LocalAlloc` and `LocalFree`, as Go calls them before it starts a program.
pub const LOCAL_BLOCKS: Kept = Kept {
    file: "local_blocks.exe",
    package: "crates/carrick-conformance-nt/fixtures/local_blocks",
    kind: Kind::Program,
};
/// How a program starts another one: which files start, which line, environment and folder the new one finds, and which times it has.
pub const START_RULES: Kept = Kept {
    file: "start_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/start_rules",
    kind: Kind::Program,
};
/// `CancelIoEx` for a pipe's handle alone, as Go's `Close` calls it.
pub const PIPE_CANCELS: Kept = Kept {
    file: "pipe_cancels.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_cancels",
    kind: Kind::Program,
};
/// What a read or a write of a pipe says if its thread is suspended and somebody cancels it.
pub const PIPE_STOPS: Kept = Kept {
    file: "pipe_stops.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_stops",
    kind: Kind::Program,
};
/// What becomes of a write that waits when its program ends.
pub const PIPE_AND_END: Kept = Kept {
    file: "pipe_and_end.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_and_end",
    kind: Kind::Program,
};
/// With which code a program ends that breaks on its way out of `ExitProcess`.
pub const END_BREAKS: Kept = Kept {
    file: "end_breaks.exe",
    package: "crates/carrick-conformance-nt/fixtures/end_breaks",
    kind: Kind::Program,
};
/// What `CreateProcessW` says of a file that is no program.
pub const START_FILES: Kept = Kept {
    file: "start_files.exe",
    package: "crates/carrick-conformance-nt/fixtures/start_files",
    kind: Kind::Program,
};
/// Odd turns of an unwind: a call of address 0, and a function that is called first and gives back something else.
pub const ODD_UNWINDS: Kept = Kept {
    file: "odd_unwinds.exe",
    package: "crates/carrick-conformance-nt/fixtures/odd_unwinds",
    kind: Kind::Program,
};
/// Whether the functions that hear of threads run one at a time, and who waits for them.
pub const ONE_AT_A_TIME: Kept = Kept {
    file: "one_at_a_time.exe",
    package: "crates/carrick-conformance-nt/fixtures/one_at_a_time",
    kind: Kind::Program,
};
/// What the heap and the handlers say while a program ends.
pub const END_ASKS: Kept = Kept {
    file: "end_asks.exe",
    package: "crates/carrick-conformance-nt/fixtures/end_asks",
    kind: Kind::Program,
};
/// Whether a program can catch an exception on its own way out.
pub const CAUGHT_ENDS: Kept = Kept {
    file: "caught_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/caught_ends",
    kind: Kind::Program,
};
/// Odd lists of handles for a new program, and its three standard handles.
pub const CHILD_LISTS: Kept = Kept {
    file: "child_lists.exe",
    package: "crates/carrick-conformance-nt/fixtures/child_lists",
    kind: Kind::Program,
};
/// When a program's libraries hear of its start, its threads and its end, and which file is taken for a name.
pub const ENTRY_POINTS: Kept = Kept {
    file: "entry_points.exe",
    package: "crates/carrick-conformance-nt/fixtures/entry_points",
    kind: Kind::Program,
};
/// Who still hears of anything if somebody ends a thread or the program from inside such a function, or if the program only returns.
pub const ENDS_INSIDE: Kept = Kept {
    file: "ends_inside.exe",
    package: "crates/carrick-conformance-nt/fixtures/ends_inside",
    kind: Kind::Program,
};
/// A thread ends below a frame that takes exceptions, and the function that hears of it fails.
pub const ENDS_BELOW: Kept = Kept {
    file: "ends_below.exe",
    package: "crates/carrick-conformance-nt/fixtures/ends_below",
    kind: Kind::Program,
};
/// The first of two functions in the program's own `.tls` list fails.
pub const LIST_FAILS: Kept = Kept {
    file: "list_fails.exe",
    package: "crates/carrick-conformance-nt/fixtures/list_fails",
    kind: Kind::Program,
};
pub const FAILS_INSIDE: Kept = Kept {
    file: "fails_inside.exe",
    package: "crates/carrick-conformance-nt/fixtures/fails_inside",
    kind: Kind::Program,
};
/// What other threads can still hear of a program's end, and what happens if that function fails.
pub const END_EDGES: Kept = Kept {
    file: "end_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/end_edges",
    kind: Kind::Program,
};
/// Which names an environment can have, how a program sets them, and what it hears of one that isn't there.
pub const ENVIRONMENT_RULES: Kept = Kept {
    file: "environment_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/environment_rules",
    kind: Kind::Program,
};
/// A word of the environment is set in the middle of another call that reads it.
pub const WORDS_MEET: Kept = Kept {
    file: "words_meet.exe",
    package: "crates/carrick-conformance-nt/fixtures/words_meet",
    kind: Kind::Program,
};
/// What a machine says of its time zone, its names, its processes and a program's libraries.
pub const MACHINE_SAYS: Kept = Kept {
    file: "machine_says.exe",
    package: "crates/carrick-conformance-nt/fixtures/machine_says",
    kind: Kind::Program,
};
/// What a frame's handler sees of what the first handlers changed, and where each of them begins on the stack.
pub const HANDLER_LOOKS: Kept = Kept {
    file: "handler_looks.exe",
    package: "crates/carrick-conformance-nt/fixtures/handler_looks",
    kind: Kind::Program,
};
/// The names of a mutex, one that its owner left behind, and who gets it when several wait.
pub const MUTEX_EDGES: Kept = Kept {
    file: "mutex_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/mutex_edges",
    kind: Kind::Program,
};
/// With which code a program ends if its threads return, one after the other.
pub const LAST_ONE: Kept = Kept {
    file: "last_one.exe",
    package: "crates/carrick-conformance-nt/fixtures/last_one",
    kind: Kind::Program,
};
/// What the heap says of a block that it doesn't have.
pub const HEAP_WRONG: Kept = Kept {
    file: "heap_wrong.exe",
    package: "crates/carrick-conformance-nt/fixtures/heap_wrong",
    kind: Kind::Program,
};
/// What every program with Rust's standard library names, whether it uses it or not.
pub const RUST_NAMES: Kept = Kept {
    file: "rust_names.exe",
    package: "crates/carrick-conformance-nt/fixtures/rust_names",
    kind: Kind::Program,
};
/// What a program can do with its own memory, but for views of a section.
pub const MEMORY_PAGES: Kept = Kept {
    file: "memory_pages.exe",
    package: "crates/carrick-conformance-nt/fixtures/memory_pages",
    kind: Kind::Program,
};
/// What a program can do to the registers of a thread that it has suspended.
pub const THREAD_STOPS: Kept = Kept {
    file: "thread_stops.exe",
    package: "crates/carrick-conformance-nt/fixtures/thread_stops",
    kind: Kind::Program,
};
/// Handlers that fail themselves, and a program that goes on where it can't.
pub const HANDLER_EDGES: Kept = Kept {
    file: "handler_edges.exe",
    package: "crates/carrick-conformance-nt/fixtures/handler_edges",
    kind: Kind::Program,
};
/// A completion port without a file, and one thread.
pub const COMPLETION_PORT: Kept = Kept {
    file: "completion_port.exe",
    package: "crates/carrick-conformance-nt/fixtures/completion_port",
    kind: Kind::Program,
};
/// Several threads at a completion port.
pub const COMPLETION_PORT_THREADS: Kept = Kept {
    file: "completion_port_threads.exe",
    package: "crates/carrick-conformance-nt/fixtures/completion_port_threads",
    kind: Kind::Program,
};
pub const NTDLL: Kept = Kept {
    file: "ntdll.dll",
    package: "crates/carrick-ntdll",
    kind: Kind::Library,
};
pub const KERNEL32: Kept = Kept {
    file: "kernel32.dll",
    package: "crates/carrick-kernel32",
    kind: Kind::Library,
};
pub const KERNELBASE: Kept = Kept {
    file: "kernelbase.dll",
    package: "crates/carrick-kernelbase",
    kind: Kind::Library,
};
pub const BCRYPTPRIMITIVES: Kept = Kept {
    file: "bcryptprimitives.dll",
    package: "crates/carrick-bcryptprimitives",
    kind: Kind::Library,
};
pub const WS2_32: Kept = Kept {
    file: "ws2_32.dll",
    package: "crates/carrick-ws2-32",
    kind: Kind::Library,
};
/// Our own `user32`, with one function.
pub const USER32: Kept = Kept {
    file: "user32.dll",
    package: "crates/carrick-user32",
    kind: Kind::Library,
};
/// Our own `advapi32`: random bytes the old way, and events that nobody listens to.
pub const ADVAPI32: Kept = Kept {
    file: "advapi32.dll",
    package: "crates/carrick-advapi32",
    kind: Kind::Library,
};
/// Our own `winmm`, with one clock.
pub const WINMM: Kept = Kept {
    file: "winmm.dll",
    package: "crates/carrick-winmm",
    kind: Kind::Library,
};
/// What Windows does with the `.tls` list of a library that a program loads while it runs.
pub const LATE_DATA: Kept = Kept {
    file: "late_data.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_data",
    kind: Kind::Program,
};
/// What a library's file needs so that Windows takes care of its `.tls` list, if a program loads it while it runs.
pub const LATE_LINKED: Kept = Kept {
    file: "late_linked.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_linked",
    kind: Kind::Program,
};
/// What Windows says of libraries that a program loads while it runs.
pub const LATE_LIBRARIES: Kept = Kept {
    file: "late_libraries.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_libraries",
    kind: Kind::Program,
};
/// In which order libraries begin and go if one loads another one as it begins, and somebody says no.
pub const LATE_ORDERS: Kept = Kept {
    file: "late_orders.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_orders",
    kind: Kind::Program,
};
/// What a library can still do at the program's end, who waits while one begins, an address on two pages, and a function that another library has.
pub const LATE_ENDS: Kept = Kept {
    file: "late_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_ends",
    kind: Kind::Program,
};
/// What Windows does with a list of delayed imports, and with an import that names the program itself.
pub const LATE_DELAYED: Kept = Kept {
    file: "late_delayed.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_delayed",
    kind: Kind::Program,
};
/// What is known of a library while it goes, and what the program is as a library.
pub const LATE_GOES: Kept = Kept {
    file: "late_goes.exe",
    package: "crates/carrick-conformance-nt/fixtures/late_goes",
    kind: Kind::Program,
};
/// Which text comes first, how long the machine has run, what time it is, and where a new program begins.
pub const NODE_SMALL: Kept = Kept {
    file: "node_small.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_small",
    kind: Kind::Program,
};
/// Which network adapters there are, and what is wrong with a question about them.
pub const ADAPTERS: Kept = Kept {
    file: "adapters.exe",
    package: "crates/carrick-conformance-nt/fixtures/adapters",
    kind: Kind::Program,
};
/// Our own `iphlpapi`, without a network.
pub const IPHLPAPI: Kept = Kept {
    file: "iphlpapi.dll",
    package: "crates/carrick-iphlpapi",
    kind: Kind::Library,
};
/// Our own `crypt32`, without certificates.
pub const CRYPT32: Kept = Kept {
    file: "crypt32.dll",
    package: "crates/carrick-crypt32",
    kind: Kind::Library,
};
/// Our own `dbghelp`, which knows no names.
pub const DBGHELP: Kept = Kept {
    file: "dbghelp.dll",
    package: "crates/carrick-dbghelp",
    kind: Kind::Library,
};
/// Random bytes, how urgent a thread is, short names, how large a volume is, no certificates, names of addresses, and which libraries a program has.
pub const NODE_MORE: Kept = Kept {
    file: "node_more.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_more",
    kind: Kind::Program,
};
/// A key of the registry that isn't there, dates as counts of time, how long a thread has had a CPU, and how urgent a program is.
pub const NODE_REGISTRY: Kept = Kept {
    file: "node_registry.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_registry",
    kind: Kind::Program,
};
/// How long each processor has worked, what the registry says of one, and where Windows' own libraries lie.
pub const NODE_CPUS: Kept = Kept {
    file: "node_cpus.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_cpus",
    kind: Kind::Program,
};
/// What the machine is called, what calls for sockets say to somebody without one, and which addresses belong to `localhost`.
pub const NODE_NAMES: Kept = Kept {
    file: "node_names.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_names",
    kind: Kind::Program,
};
/// How two TCP sockets come together on 127.0.0.1 and ::1: who waits, who hears of an end, and what others hear if nobody listens, the queue is full or the
/// listener goes.
pub const SOCKET_MEETS: Kept = Kept {
    file: "socket_meets.exe",
    package: "crates/carrick-conformance-nt/fixtures/socket_meets",
    kind: Kind::Program,
};
/// How bytes go between two TCP sockets on 127.0.0.1: what waits, how much fits in, what the other side hears of an end, and what a cancel does.
pub const SOCKET_BYTES: Kept = Kept {
    file: "socket_bytes.exe",
    package: "crates/carrick-conformance-nt/fixtures/socket_bytes",
    kind: Kind::Program,
};
/// How TCP sockets on 127.0.0.1 end: a connect that is cancelled or closed while it waits, a program's end, a close with something that waits, and who gets the port afterwards.
pub const SOCKET_ENDS: Kept = Kept {
    file: "socket_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/socket_ends",
    kind: Kind::Program,
};
/// Removing files and folders: by a handle in two ways, by a name and with the last handle, and what others can do meanwhile.
pub const DELETE_RULES: Kept = Kept {
    file: "delete_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/delete_rules",
    kind: Kind::Program,
};
/// Pipes with a name: who may make and open them, how the two sides meet, what the calls say about each, and what a child has of them.
pub const NAMED_PIPES: Kept = Kept {
    file: "named_pipes.exe",
    package: "crates/carrick-conformance-nt/fixtures/named_pipes",
    kind: Kind::Program,
};
/// How a program ends its children with itself, and hears of their end: job objects, registered waits, two small questions about names, and what a wrong handle does.
pub const CHILD_ENDS: Kept = Kept {
    file: "child_ends.exe",
    package: "crates/carrick-conformance-nt/fixtures/child_ends",
    kind: Kind::Program,
};
/// The rest of what libuv needs for a child's pipes: functions in a thread of the pool, a read of 0 bytes that is cancelled, a flush, and what an end says of itself.
pub const NODE_PIPES: Kept = Kept {
    file: "node_pipes.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_pipes",
    kind: Kind::Program,
};
/// What Node still needs of texts, of the words for an error in bytes, of programs by their numbers, and of shared memory that nobody has made.
pub const NODE_AGAIN: Kept = Kept {
    file: "node_again.exe",
    package: "crates/carrick-conformance-nt/fixtures/node_again",
    kind: Kind::Program,
};
/// Our own, for registered waits: what [`CHILD_ENDS`] asks behind the point where it stops here.
pub const WAITS_CALLED: Kept = Kept {
    file: "waits_called.exe",
    package: "crates/carrick-conformance-nt/fixtures/waits_called",
    kind: Kind::Program,
};
/// What a new program finds of the `STARTUPINFOW` that it was started with, and above all of the block for its C library.
pub const START_INFO: Kept = Kept {
    file: "start_info.exe",
    package: "crates/carrick-conformance-nt/fixtures/start_info",
    kind: Kind::Program,
};
/// What [`NAMED_PIPES`] has left open: a server before anybody has come, somebody who has written and gone, how long a wait for a name is, a wrong direction at a
/// pipe that is taken, and a name that goes and comes again.
pub const NAMED_PIPES_MORE: Kept = Kept {
    file: "named_pipes_more.exe",
    package: "crates/carrick-conformance-nt/fixtures/named_pipes_more",
    kind: Kind::Program,
};
/// Operations at a pipe with a name that go on after their call: who hears of their end and how, and what becomes of them if somebody goes.
pub const PIPE_OPERATIONS: Kept = Kept {
    file: "pipe_operations.exe",
    package: "crates/carrick-conformance-nt/fixtures/pipe_operations",
    kind: Kind::Program,
};
/// A thousand reads in line at a pipe with a name, and one write that has a byte for each. It waits for their end before it counts them, and [`PIPE_OPERATIONS`] doesn't.
pub const READS_IN_LINE: Kept = Kept {
    file: "reads_in_line.exe",
    package: "crates/carrick-conformance-nt/fixtures/reads_in_line",
    kind: Kind::Program,
};
/// Writing to a file: at a place, at the end and behind it, new lengths, missing rights, bytes that aren't there, and two threads that append.
pub const WRITE_RULES: Kept = Kept {
    file: "write_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/write_rules",
    kind: Kind::Program,
};
/// What a program hears that wants more memory than any machine has, and what a name of blanks and points means.
pub const MEMORY_LIMITS: Kept = Kept {
    file: "memory_limits.exe",
    package: "crates/carrick-conformance-nt/fixtures/memory_limits",
    kind: Kind::Program,
};
/// How files and folders are opened and made: each disposition, names below a folder's handle, a file where a folder is wanted, rights and shares, and which of
/// two mistakes is named.
pub const OPEN_RULES: Kept = Kept {
    file: "open_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/open_rules",
    kind: Kind::Program,
};
/// How files and folders get another name: what may be replaced, what an open one stops, names below a folder's handle, which name a handle has afterwards, and which
/// of two names goes with a file.
pub const RENAME_RULES: Kept = Kept {
    file: "rename_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/rename_rules",
    kind: Kind::Program,
};
/// Which call changes which time of a file and of its folder, what a handle can say about times, what a new file has, and what becomes of a file that is mapped when somebody
/// cuts, deletes or replaces it.
pub const TIME_RULES: Kept = Kept {
    file: "time_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/time_rules",
    kind: Kind::Program,
};
/// Opening a file again by its handle, searches with a level and flags, and copies of files; and what the programs about opens, names and deletes have left open, such as which of two mistakes
/// comes first.
pub const COPY_RULES: Kept = Kept {
    file: "copy_rules.exe",
    package: "crates/carrick-conformance-nt/fixtures/copy_rules",
    kind: Kind::Program,
};
/// Who hears of what in a folder (`ReadDirectoryChangesW`): each change of a file, a folder and what is below, how the news lie in the buffer, buffers that are too small, and how a read ends if it's
/// taken back, its handle is closed or the folder itself goes.
pub const FOLDER_CHANGES: Kept = Kept {
    file: "folder_changes.exe",
    package: "crates/carrick-conformance-nt/fixtures/folder_changes",
    kind: Kind::Program,
};
/// The rest of what a program can want of names and addresses where nothing goes over a network: how an address may be written, which service has which port,
/// and which name and service belong to an address.
pub const HOST_NAMES: Kept = Kept {
    file: "host_names.exe",
    package: "crates/carrick-conformance-nt/fixtures/host_names",
    kind: Kind::Program,
};
/// A program that starts another file: who may have it open, what may be done with it while it runs, when the call comes back, where libraries and programs are looked for, and which files start at all.
pub const OTHER_FILES: Kept = Kept {
    file: "other_files.exe",
    package: "crates/carrick-conformance-nt/fixtures/other_files",
    kind: Kind::Program,
};
/// Starts one other file with the name, the line and the folder that its own line says, and ends as that one does.
pub const STARTS_ONE: Kept = Kept {
    file: "starts_one.exe",
    package: "crates/carrick-conformance-nt/fixtures/starts_one",
    kind: Kind::Program,
};
/// What a program hears if its job has no room for another program, and if there is no memory for another thread.
pub const FULL_JOB: Kept = Kept {
    file: "full_job.exe",
    package: "crates/carrick-conformance-nt/fixtures/full_job",
    kind: Kind::Program,
};
/// A TCP socket before anybody connects: kinds, options, lengths, addresses, and the list of protocols.
pub const SOCKET_OPTIONS: Kept = Kept {
    file: "socket_options.exe",
    package: "crates/carrick-conformance-nt/fixtures/socket_options",
    kind: Kind::Program,
};
/// What a lock on a part of a file does (`LockFileEx`): which ones get in each other's way, who may still read and write there, who waits for one and hears of it, and how long it lasts.
pub const FILE_LOCKS: Kept = Kept {
    file: "file_locks.exe",
    package: "crates/carrick-conformance-nt/fixtures/file_locks",
    kind: Kind::Program,
};
/// What a link by name is (`CreateSymbolicLinkW`), and a junction: where it leads, what each look says of it, what happens to it, and who hears of it.
pub const FILE_LINKS: Kept = Kept {
    file: "file_links.exe",
    package: "crates/carrick-conformance-nt/fixtures/file_links",
    kind: Kind::Program,
};
/// What time it is in another zone (`SystemTimeToTzSpecificLocalTime`), and the name of a group of users (`AllocateAndInitializeSid`, `FreeSid`).
pub const ZONES_AND_SIDS: Kept = Kept {
    file: "zones_and_sids.exe",
    package: "crates/carrick-conformance-nt/fixtures/zones_and_sids",
    kind: Kind::Program,
};
pub const ALL: &[Kept] = &[
    ZONES_AND_SIDS,
    FILE_LINKS,
    FILE_LOCKS,
    STARTS_ONE,
    FULL_JOB,
    SOCKET_OPTIONS,
    READS_IN_LINE,
    OTHER_FILES,
    FOLDER_CHANGES,
    COPY_RULES,
    HOST_NAMES,
    TIME_RULES,
    RENAME_RULES,
    OPEN_RULES,
    MEMORY_LIMITS,
    NODE_AGAIN,
    CHILD_ENDS,
    NODE_PIPES,
    START_INFO,
    SOCKET_MEETS,
    SOCKET_BYTES,
    SOCKET_ENDS,
    NAMED_PIPES_MORE,
    DELETE_RULES,
    PIPE_OPERATIONS,
    NAMED_PIPES,
    WRITE_RULES,
    NODE_CPUS,
    NODE_NAMES,
    NODE_MORE,
    NODE_REGISTRY,
    ADAPTERS,
    NODE_SMALL,
    LATE_GOES,
    LATE_DELAYED,
    LATE_ENDS,
    LATE_ORDERS,
    LATE_LINKED,
    LATE_DATA,
    LATE_LIBRARIES,
    HELLO_CONSOLE,
    ECHO_CMDLINE_ENV,
    START_STATE,
    WIDE_EXIT,
    RETURNS,
    FAULTS,
    WRITE_EDGES,
    WRITE_TO_PIPES,
    WRITE_PARTIAL,
    EXCEPTIONS,
    EXCEPTIONS_STACK,
    HANDLER_RULES,
    IMAGE_RULES,
    IMAGE_ENDS,
    CLOCK_STEPS,
    MEMORY_RULES,
    WAITS_MANY,
    THREAD_CONTROL,
    FILE_RULES,
    UNWINDING,
    LEFT_TWICE,
    CALLS_FIRST,
    THREAD_RULES,
    TIMER_RULES,
    LIBRARY_NAMES,
    SMALL_ANSWERS,
    MORE_ANSWERS,
    PIPES_AND_WORDS,
    PIPE_RULES,
    TLS_RULES,
    HEAP_RULES,
    ADDRESS_WAITS,
    ADDRESS_RULES,
    RUST_ASKS,
    TEXT_RULES,
    HANDLER_ENDS,
    FILE_OPENS,
    WINSOCK_START,
    LIBRARY_NUMBERS,
    VERSION_PLAIN,
    VERSION_MANIFEST,
    FIRST_CALLS,
    SECTION_WAITS,
    RUNTIME_CALLS,
    LEFT_BEHIND,
    LEFT_TO_RUN,
    CONDITION_WAITS,
    SLOT_FREES,
    SLOT_LEAVES,
    SLOT_EXITS,
    SLOT_OTHERS,
    SLOT_SETS,
    SLOT_ENDS,
    TEXT_FLAGS,
    NODE_PRINTS,
    NODE_READS,
    NODE_SPENDS,
    OWN_CODE,
    STEP_EDGES,
    LATE_WAKES,
    NULL_DEVICE,
    WHAT_FOLLOWS,
    FOLDER_LISTS,
    LAST_THREAD,
    LAST_WORDS,
    END_EDGES,
    END_BREAKS,
    END_ASKS,
    CAUGHT_ENDS,
    CHILD_LISTS,
    LOCAL_BLOCKS,
    ENTRY_POINTS,
    ONE_AT_A_TIME,
    ENDS_INSIDE,
    ENDS_BELOW,
    LIST_FAILS,
    FAILS_INSIDE,
    ODD_UNWINDS,
    PIPE_EDGES,
    PIPE_HANDLES,
    PIPE_CANCELS,
    PIPE_STOPS,
    PIPE_AND_END,
    CHILD_RULES,
    START_RULES,
    START_FILES,
    ENVIRONMENT_RULES,
    WORDS_MEET,
    WAITS_CALLED,
    MACHINE_SAYS,
    HANDLER_LOOKS,
    MUTEX_EDGES,
    LAST_ONE,
    HEAP_WRONG,
    RUST_NAMES,
    THREAD_STOPS,
    MEMORY_PAGES,
    HANDLER_EDGES,
    COMPLETION_PORT,
    COMPLETION_PORT_THREADS,
    NTDLL,
    KERNEL32,
    KERNELBASE,
    BCRYPTPRIMITIVES,
    WS2_32,
    USER32,
    ADVAPI32,
    WINMM,
    IPHLPAPI,
    CRYPT32,
    DBGHELP,
];

const fn go(file: &'static str, package: &'static str) -> Kept {
    Kept {
        file,
        package,
        kind: Kind::Go,
    }
}
/// The programs that are written in Go. No recording is of them.
pub const GO: &[Kept] = &[
    go(
        "go_prints_a_line.exe",
        "crates/carrick-conformance-nt/fixtures/go_prints_a_line",
    ),
    go(
        "shelf_tests.exe",
        "crates/carrick-conformance-nt/fixtures/shelf_tests",
    ),
];
/// Every file that has a line in the list.
pub fn every_file() -> impl Iterator<Item = &'static Kept> {
    ALL.iter().chain(GO)
}

/// What no compiler reads, and it changes a library all the same: versions, profiles and flags.
const HOW_IT_IS_BUILT: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "crates/carrick-built-files/src/package.rs",
    "crates/carrick-nt-programs/src/lib.rs",
];
const TARGET: &str = "x86_64-pc-windows-msvc";

/// The folder of this repository: the one that Cargo was started in, or its nearest one above. It's asked for when the program runs. Two
/// checkouts with one target folder share the programs in there, and a folder that was compiled in would be the other's.
pub fn root() -> PathBuf {
    let from = env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from);
    let from = from.or_else(|| env::current_dir().ok()).unwrap_or_default();
    let mut above = from.ancestors();
    let its = above.find(|folder| folder.join("rust-toolchain.toml").is_file());
    its.unwrap_or(&from).to_owned()
}

/// The folder with the files and their list.
pub fn folder() -> Folder {
    Folder::at(root().join("programs"))
}
/// The kept file with this name, if it's the one that the list means.
pub fn kept(name: &str) -> Vec<u8> {
    let its = every_file().find(|one| one.file == name);
    let said = its.map_or(Said::InGit, Kept::said);
    let its = folder().read(name, said);
    its.unwrap_or_else(|why| panic!("{why}. `cargo xtask programs` makes it."))
}

impl Kept {
    pub fn path(&self) -> PathBuf {
        root().join("programs").join(self.file)
    }
    /// The kept file. If it isn't there or isn't the one that the list means, nobody has seen anything, and that is no success.
    pub fn read(&self) -> Vec<u8> {
        kept(self.file)
    }
    /// Who says which bytes are meant. A program was recorded on Windows, and so nobody changes it without a word in Git.
    pub fn said(&self) -> Said {
        match self.kind {
            Kind::Program | Kind::Go => Said::InGit,
            Kind::Library => Said::ByTheBuild,
        }
    }
    /// Its hash, as it's meant.
    pub fn hash(&self) -> Hash {
        let its = folder().hash_of(self.file, self.said());
        its.unwrap_or_else(|why| panic!("{why}"))
    }
    /// The source of a program. If it has other files, the kept program says whether they are still the same.
    pub fn source(&self) -> PathBuf {
        root().join(self.package).join("src/main.rs")
    }
    /// Makes it from its source.
    pub fn build_from(&self, sources: &Sources) -> Result<Vec<u8>, String> {
        if self.kind == Kind::Go {
            return self.build_with_go(sources);
        }
        self.package(sources, |its| its.build(self.file))
    }
    /// From what it was made, right after that. Only whoever has a library compiled in asks.
    pub fn made_of(&self, sources: &Sources) -> Result<MadeOf, String> {
        let read = self.package(sources, |its| its.sources(self.file))?;
        let root = fs::canonicalize(&sources.folder);
        let root = root.map_err(|why| format!("{}: {why}", sources.folder.display()))?;
        let ours = HOW_IT_IS_BUILT.iter().map(|path| root.join(path));
        MadeOf::now(&root, read.into_iter().chain(ours))
    }
    fn package<R>(
        &self,
        sources: &Sources,
        does: impl FnOnce(&Package<'_>) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut flags = vec![
            "-Cpanic=abort",
            // Rust brings this one along.
            "-Clinker=rust-lld",
            // A list of names for a debugger has the folder in it where this was built, and the program has a hash of
            // that list.
            "-Clink-arg=/debug:none",
            "-Clink-arg=/nodefaultlib",
            "-Clink-arg=/subsystem:console",
        ];
        // Otherwise the linker writes the time into the file, and no two builds are the same.
        if !wrong!(TheClockIsInTheFile) {
            flags.push("-Clink-arg=/Brepro")
        }
        flags.push(match self.kind {
            Kind::Program | Kind::Go => "-Clink-arg=/entry:mainCRTStartup",
            Kind::Library => "-Clink-arg=/entry:DllMain",
        });
        // The folder counts in this one, as it does for a part that lies outside of its workspace.
        let folder = format!("-Cmetadata={}", sources.folder.display());
        if wrong!(TheFolderIsInTheFile) {
            flags.push(&folder)
        }
        // The profile of our libraries is in `Cargo.toml`. A program has one of its own.
        let profile = match self.kind {
            Kind::Program | Kind::Go => "release",
            Kind::Library => "library",
        };
        does(&Package {
            folder: &sources.folder.join(self.package),
            target: TARGET,
            profile,
            flags: &flags,
            toolchain: &sources.toolchain(),
            into: &sources.into,
        })
    }
    /// The script has the one version of Go that makes these, and takes nothing of the machine's own Go. It's asked again only if it or a source has
    /// changed.
    fn build_with_go(&self, sources: &Sources) -> Result<Vec<u8>, String> {
        let script = sources.folder.join("scripts/build-go-programs.sh");
        let from = made_of(&script, &sources.folder.join(self.package))
            .map_err(|why| format!("{}: {why}", self.package))?;
        let into = sources.into.join("go");
        let (made, note) = (
            into.join(self.file),
            into.join(self.file).with_extension("made-of"),
        );
        if fs::read_to_string(&note).is_ok_and(|its| its == from)
            && let Ok(file) = fs::read(&made)
        {
            return Ok(file);
        }
        fs::create_dir_all(&into).map_err(|why| format!("{}: {why}", into.display()))?;
        let name = self.file.trim_end_matches(".exe");
        let built = Command::new("sh")
            .arg(&script)
            .arg(&into)
            .arg(name)
            .output();
        let built = built.map_err(|why| format!("can't start {}: {why}", script.display()))?;
        if !built.status.success() {
            let said = String::from_utf8_lossy(&built.stderr);
            return Err(format!("{} can't be built:\n{said}", self.file));
        }
        let file = fs::read(&made).map_err(|why| format!("no {}: {why}", made.display()))?;
        fs::write(&note, from).map_err(|why| format!("{}: {why}", note.display()))?;
        Ok(file)
    }
}
/// The hashes of the script and of each file in this folder.
fn made_of(script: &Path, folder: &Path) -> io::Result<String> {
    let mut all = fs::read_dir(folder)?
        .map(|one| Ok(one?.path()))
        .collect::<io::Result<Vec<_>>>()?;
    all.sort();
    let mut says = String::new();
    for path in [script].into_iter().chain(all.iter().map(PathBuf::as_path)) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        says += &format!("{}  {name}\n", Hash::of(&fs::read(path)?));
    }
    Ok(says)
}

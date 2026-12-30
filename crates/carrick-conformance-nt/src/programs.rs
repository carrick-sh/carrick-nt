//! The programs that this repository keeps in `programs/`, and how each is made from its source.
//!
//! They are our own code. Tests read the kept files, and one test makes them again and compares. So whoever has only Linux and no
//! Windows can run every test, and everybody runs the very same programs.
use crate::receipt::{compute_sha256, OracleReceipt};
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
        for one in ["crates", "xtask"] {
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

/// One kept file, and the package that it is made from.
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
/// [`RECORDINGS`] has them, it ends in one way, and its exit code is the answer.
pub const EXCEPTIONS: Kept = Kept {
    file: "exceptions.exe",
    package: "crates/carrick-conformance-nt/fixtures/exceptions",
    kind: Kind::Program,
};
/// What happens far down a stack, and at its end. With [`RECORDINGS`]' word the program ends there.
pub const EXCEPTIONS_STACK: Kept = Kept {
    file: "exceptions_stack.exe",
    package: "crates/carrick-conformance-nt/fixtures/exceptions_stack",
    kind: Kind::Program,
};
/// The edges of handling an exception: a list that changes, answers that aren't allowed, and which registers count at "go on". Without
/// an argument it asks what it can survive. Each word of [`RECORDINGS`] asks for one thing that it may not.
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
pub const ALL: [Kept; 117] = [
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
];

/// What a recording is of: a kept program, and what it was told.
#[derive(Clone, Copy, Debug)]
pub struct Recording {
    /// Its file in `tests/oracle/receipts`, without `.json`.
    pub name: &'static str,
    pub kept: Kept,
    pub words: &'static [&'static str],
}
const fn plain(name: &'static str, kept: Kept) -> Recording {
    Recording {
        name,
        kept,
        words: &[],
    }
}
/// A program with a word. It asks for one thing, and may end with it.
const fn ends(name: &'static str, kept: Kept, words: &'static [&'static str]) -> Recording {
    Recording { name, kept, words }
}
/// Every recording that there must be.
pub static RECORDINGS: [Recording; 242] = [
    plain("adapters", ADAPTERS),
    plain("node_small", NODE_SMALL),
    plain("late_goes", LATE_GOES),
    plain("late_delayed", LATE_DELAYED),
    plain("late_ends", LATE_ENDS),
    plain("late_orders", LATE_ORDERS),
    ends("late_orders-exits", LATE_ORDERS, &["exits"]),
    plain("late_linked", LATE_LINKED),
    plain("late_data", LATE_DATA),
    plain("late_libraries", LATE_LIBRARIES),
    plain("hello_console", HELLO_CONSOLE),
    Recording {
        name: "echo_cmdline_env",
        kept: ECHO_CMDLINE_ENV,
        words: &["arg1", "arg2"],
    },
    plain("start_state", START_STATE),
    plain("wide_exit", WIDE_EXIT),
    plain("returns", RETURNS),
    plain("faults", FAULTS),
    plain("write_edges", WRITE_EDGES),
    plain("write_to_pipes", WRITE_TO_PIPES),
    plain("write_partial", WRITE_PARTIAL),
    plain("exceptions", EXCEPTIONS),
    ends("exceptions-fault", EXCEPTIONS, &["fault"]),
    ends("exceptions-break", EXCEPTIONS, &["break"]),
    ends("exceptions-raise", EXCEPTIONS, &["raise"]),
    ends("exceptions-filter", EXCEPTIONS, &["filter"]),
    ends("exceptions-fastfail", EXCEPTIONS, &["fastfail"]),
    ends("exceptions-terminate", EXCEPTIONS, &["terminate"]),
    plain("exceptions_stack", EXCEPTIONS_STACK),
    ends("exceptions_stack-overflow", EXCEPTIONS_STACK, &["overflow"]),
    plain("handler_rules", HANDLER_RULES),
    ends("handler_rules-final-list", HANDLER_RULES, &["final-list"]),
    ends(
        "handler_rules-final-list-always",
        HANDLER_RULES,
        &["final-list-always"],
    ),
    ends(
        "handler_rules-final-frame-always",
        HANDLER_RULES,
        &["final-frame-always"],
    ),
    ends(
        "handler_rules-final-filter",
        HANDLER_RULES,
        &["final-filter"],
    ),
    ends(
        "handler_rules-final-filter-always",
        HANDLER_RULES,
        &["final-filter-always"],
    ),
    ends("handler_rules-answers-2", HANDLER_RULES, &["answers-2"]),
    ends("handler_rules-answers-3", HANDLER_RULES, &["answers-3"]),
    ends("handler_rules-answers-4", HANDLER_RULES, &["answers-4"]),
    ends(
        "handler_rules-answers-minus-1",
        HANDLER_RULES,
        &["answers-minus-1"],
    ),
    ends("handler_rules-outside", HANDLER_RULES, &["outside"]),
    ends("handler_rules-odd", HANDLER_RULES, &["odd"]),
    ends("handler_rules-segments", HANDLER_RULES, &["segments"]),
    plain("image_rules", IMAGE_RULES),
    plain("memory_rules", MEMORY_RULES),
    plain("waits_many", WAITS_MANY),
    plain("thread_control", THREAD_CONTROL),
    plain("file_rules", FILE_RULES),
    plain("unwinding", UNWINDING),
    plain("left_twice", LEFT_TWICE),
    plain("calls_first", CALLS_FIRST),
    plain("thread_rules", THREAD_RULES),
    Recording {
        name: "thread_rules-alone",
        kept: THREAD_RULES,
        words: &["alone"],
    },
    Recording {
        name: "thread_rules-last",
        kept: THREAD_RULES,
        words: &["last"],
    },
    Recording {
        name: "thread_rules-other-exits",
        kept: THREAD_RULES,
        words: &["other-exits"],
    },
    plain("timer_rules", TIMER_RULES),
    plain("library_names", LIBRARY_NAMES),
    plain("small_answers", SMALL_ANSWERS),
    plain("more_answers", MORE_ANSWERS),
    ends("more_answers-fail-fast", MORE_ANSWERS, &["fail-fast"]),
    ends(
        "more_answers-fail-fast-record",
        MORE_ANSWERS,
        &["fail-fast-record"],
    ),
    plain("pipes_and_words", PIPES_AND_WORDS),
    plain("pipe_rules", PIPE_RULES),
    ends("pipe_rules-close", PIPE_RULES, &["close"]),
    ends("pipe_rules-suspended", PIPE_RULES, &["suspended"]),
    plain("tls_rules", TLS_RULES),
    plain("heap_rules", HEAP_RULES),
    plain("address_waits", ADDRESS_WAITS),
    plain("address_rules", ADDRESS_RULES),
    ends(
        "address_rules-value-nowhere",
        ADDRESS_RULES,
        &["value-nowhere"],
    ),
    ends(
        "address_rules-other-nowhere",
        ADDRESS_RULES,
        &["other-nowhere"],
    ),
    plain("rust_asks", RUST_ASKS),
    plain("text_rules", TEXT_RULES),
    plain("file_opens", FILE_OPENS),
    plain("winsock_start", WINSOCK_START),
    plain("library_numbers", LIBRARY_NUMBERS),
    plain("version_plain", VERSION_PLAIN),
    plain("version_manifest", VERSION_MANIFEST),
    plain("first_calls", FIRST_CALLS),
    plain("section_waits", SECTION_WAITS),
    ends("section_waits-ends", SECTION_WAITS, &["ends"]),
    ends("section_waits-stops", SECTION_WAITS, &["stops"]),
    plain("runtime_calls", RUNTIME_CALLS),
    plain("left_behind", LEFT_BEHIND),
    ends("left_behind-values", LEFT_BEHIND, &["values"]),
    ends("left_behind-lock", LEFT_BEHIND, &["watch", "lock"]),
    ends("left_behind-once", LEFT_BEHIND, &["watch", "once"]),
    ends("left_behind-address", LEFT_BEHIND, &["watch", "address"]),
    plain("left_to_run", LEFT_TO_RUN),
    plain("condition_waits", CONDITION_WAITS),
    plain("slot_frees", SLOT_FREES),
    ends("slot_leaves-caught", SLOT_LEAVES, &["watch", "caught"]),
    ends("slot_exits-returns", SLOT_EXITS, &["returns"]),
    ends("slot_exits-five", SLOT_EXITS, &["five"]),
    ends("slot_exits-zero", SLOT_EXITS, &["zero"]),
    ends("slot_exits-twelve", SLOT_EXITS, &["twelve"]),
    ends("slot_exits-meanwhile", SLOT_EXITS, &["meanwhile"]),
    plain("slot_others", SLOT_OTHERS),
    plain("slot_sets", SLOT_SETS),
    ends("slot_ends-main", SLOT_ENDS, &["main"]),
    ends("slot_ends-other", SLOT_ENDS, &["other"]),
    ends("slot_leaves-itself", SLOT_LEAVES, &["watch", "itself"]),
    ends("slot_leaves-twice", SLOT_LEAVES, &["watch", "twice"]),
    ends("slot_leaves-both", SLOT_LEAVES, &["watch", "both"]),
    ends("slot_leaves-over", SLOT_LEAVES, &["watch", "over"]),
    ends("left_to_run-returns", LEFT_TO_RUN, &["watch"]),
    plain("text_flags", TEXT_FLAGS),
    plain("node_prints", NODE_PRINTS),
    ends("node_prints-gone", NODE_PRINTS, &["gone"]),
    ends("node_prints-pipes", NODE_PRINTS, &["pipes"]),
    ends("node_prints-names", NODE_PRINTS, &["names"]),
    plain("node_reads", NODE_READS),
    ends("node_reads-folder", NODE_READS, &["folder"]),
    ends("node_reads-pipes", NODE_READS, &["pipes"]),
    ends("node_reads-zone", NODE_READS, &["zone"]),
    ends("node_reads-memory", NODE_READS, &["memory"]),
    plain("node_spends", NODE_SPENDS),
    ends("node_spends-title", NODE_SPENDS, &["title"]),
    ends("node_spends-host", NODE_SPENDS, &["host"]),
    ends("node_spends-path", NODE_SPENDS, &["path"]),
    ends("node_spends-depth", NODE_SPENDS, &["depth"]),
    ends("node_spends-elsewhere", NODE_SPENDS, &["elsewhere"]),
    plain("own_code", OWN_CODE),
    ends("own_code-gone", OWN_CODE, &["gone"]),
    ends("own_code-three", OWN_CODE, &["three"]),
    ends("own_code-short", OWN_CODE, &["short"]),
    ends("own_code-empty", OWN_CODE, &["empty"]),
    ends("own_code-within", OWN_CODE, &["within"]),
    ends("own_code-backwards", OWN_CODE, &["backwards"]),
    ends("own_code-odd", OWN_CODE, &["odd"]),
    ends("own_code-many", OWN_CODE, &["many"]),
    ends("own_code-none", OWN_CODE, &["none"]),
    plain("step_edges", STEP_EDGES),
    ends("step_edges-three", STEP_EDGES, &["three"]),
    ends("step_edges-changes", STEP_EDGES, &["changes"]),
    ends("step_edges-jumps", STEP_EDGES, &["jumps"]),
    ends("step_edges-parts", STEP_EDGES, &["parts"]),
    plain("late_wakes", LATE_WAKES),
    ends("late_wakes-failed", LATE_WAKES, &["failed"]),
    ends("late_wakes-denies", LATE_WAKES, &["denies"]),
    ends("late_wakes-leaves", LATE_WAKES, &["leaves"]),
    ends("late_wakes-end", LATE_WAKES, &["end"]),
    plain("null_device", NULL_DEVICE),
    plain("what_follows", WHAT_FOLLOWS),
    ends("what_follows-leaves", WHAT_FOLLOWS, &["leaves"]),
    ends("what_follows-stays", WHAT_FOLLOWS, &["stays"]),
    ends("what_follows-twice", WHAT_FOLLOWS, &["twice"]),
    plain("rust_names", RUST_NAMES),
    plain("folder_lists", FOLDER_LISTS),
    plain("last_words", LAST_WORDS),
    ends("last_words-makes", LAST_WORDS, &["makes"]),
    ends("last_words-twice", LAST_WORDS, &["twice"]),
    plain("end_edges", END_EDGES),
    ends("end_edges-makes", END_EDGES, &["makes"]),
    ends("end_edges-crashes", END_EDGES, &["crashes"]),
    ends("end_edges-terminates", END_EDGES, &["terminates"]),
    ends("end_breaks-fastfail", END_BREAKS, &["fastfail"]),
    ends("end_breaks-heap", END_BREAKS, &["heap"]),
    ends("end_breaks-raise", END_BREAKS, &["raise"]),
    ends("end_breaks-crashes", END_BREAKS, &["crashes"]),
    plain("ends_below", ENDS_BELOW),
    plain("list_fails", LIST_FAILS),
    plain("ends_inside", ENDS_INSIDE),
    ends("ends_inside-begins", ENDS_INSIDE, &["begins"]),
    ends("ends_inside-ends", ENDS_INSIDE, &["ends"]),
    plain("fails_inside", FAILS_INSIDE),
    plain("one_at_a_time", ONE_AT_A_TIME),
    ends("one_at_a_time-exits", ONE_AT_A_TIME, &["exits"]),
    ends("one_at_a_time-forever", ONE_AT_A_TIME, &["forever"]),
    ends("one_at_a_time-suspended", ONE_AT_A_TIME, &["suspended"]),
    ends("one_at_a_time-itself", ONE_AT_A_TIME, &["itself"]),
    ends("one_at_a_time-leaves", ONE_AT_A_TIME, &["leaves"]),
    ends("end_asks-heap", END_ASKS, &["heap"]),
    ends("end_asks-crashes", END_ASKS, &["crashes"]),
    ends("end_asks-caught", END_ASKS, &["caught"]),
    ends("caught_ends-filter", CAUGHT_ENDS, &["filter"]),
    ends("caught_ends-heap", CAUGHT_ENDS, &["heap"]),
    ends("caught_ends-again", CAUGHT_ENDS, &["again"]),
    ends("caught_ends-thread", CAUGHT_ENDS, &["thread"]),
    ends("caught_ends-returns", CAUGHT_ENDS, &["returns"]),
    plain("child_lists", CHILD_LISTS),
    plain("local_blocks", LOCAL_BLOCKS),
    plain("entry_points", ENTRY_POINTS),
    ends("odd_unwinds-nowhere", ODD_UNWINDS, &["nowhere"]),
    ends("odd_unwinds-keeps", ODD_UNWINDS, &["keeps"]),
    ends("odd_unwinds-changes", ODD_UNWINDS, &["changes"]),
    ends("odd_unwinds-takes", ODD_UNWINDS, &["takes"]),
    ends("odd_unwinds-puts", ODD_UNWINDS, &["puts"]),
    ends("odd_unwinds-bad", ODD_UNWINDS, &["bad"]),
    plain("pipe_edges", PIPE_EDGES),
    ends("pipe_edges-freed", PIPE_EDGES, &["freed"]),
    ends("pipe_edges-cancelled", PIPE_EDGES, &["cancelled"]),
    ends("pipe_edges-terminated", PIPE_EDGES, &["terminated"]),
    ends("pipe_edges-readers", PIPE_EDGES, &["readers"]),
    ends("pipe_edges-writers", PIPE_EDGES, &["writers"]),
    plain("pipe_handles", PIPE_HANDLES),
    plain("pipe_cancels", PIPE_CANCELS),
    plain("pipe_stops", PIPE_STOPS),
    plain("pipe_and_end", PIPE_AND_END),
    plain("child_rules", CHILD_RULES),
    plain("start_rules", START_RULES),
    plain("start_files", START_FILES),
    plain("environment_rules", ENVIRONMENT_RULES),
    plain("machine_says", MACHINE_SAYS),
    plain("handler_looks", HANDLER_LOOKS),
    plain("mutex_edges", MUTEX_EDGES),
    plain("last_one", LAST_ONE),
    ends("last_one-another", LAST_ONE, &["another"]),
    ends("last_one-before", LAST_ONE, &["before"]),
    ends("heap_wrong-size-null", HEAP_WRONG, &["size-null"]),
    ends("heap_wrong-size-middle", HEAP_WRONG, &["size-middle"]),
    ends("heap_wrong-again-freed", HEAP_WRONG, &["again-freed"]),
    ends("heap_wrong-again-middle", HEAP_WRONG, &["again-middle"]),
    ends("heap_wrong-long-twice", HEAP_WRONG, &["long-twice"]),
    ends("tls_rules-terminate", TLS_RULES, &["terminate"]),
    ends("tls_rules-returns", TLS_RULES, &["returns"]),
    ends("handler_ends-no-filter", HANDLER_ENDS, &["no-filter"]),
    ends("handler_ends-filter-asks", HANDLER_ENDS, &["filter-asks"]),
    ends("handler_ends-filter-takes", HANDLER_ENDS, &["filter-takes"]),
    ends("handler_ends-nowhere", HANDLER_ENDS, &["nowhere"]),
    ends(
        "handler_ends-raises-when-left",
        HANDLER_ENDS,
        &["raises-when-left"],
    ),
    ends(
        "handler_ends-filter-changes-code",
        HANDLER_ENDS,
        &["filter-changes-code"],
    ),
    ends(
        "handler_ends-frame-changes-code",
        HANDLER_ENDS,
        &["frame-changes-code"],
    ),
    ends(
        "handler_ends-filter-changes-registers",
        HANDLER_ENDS,
        &["filter-changes-registers"],
    ),
    ends("handler_ends-leaves-all", HANDLER_ENDS, &["leaves-all"]),
    ends(
        "handler_ends-leaves-all-alone",
        HANDLER_ENDS,
        &["leaves-all-alone"],
    ),
    plain("thread_stops", THREAD_STOPS),
    plain("memory_pages", MEMORY_PAGES),
    ends("thread_stops-wait", THREAD_STOPS, &["wait"]),
    ends("thread_stops-vectors", THREAD_STOPS, &["vectors"]),
    plain("handler_edges", HANDLER_EDGES),
    ends("handler_edges-list-raises", HANDLER_EDGES, &["list-raises"]),
    ends(
        "handler_edges-filter-raises",
        HANDLER_EDGES,
        &["filter-raises"],
    ),
    ends("handler_edges-instead", HANDLER_EDGES, &["instead"]),
    ends("handler_edges-no-stack", HANDLER_EDGES, &["no-stack"]),
    ends("handler_edges-nowhere", HANDLER_EDGES, &["nowhere"]),
    ends("handler_edges-mxcsr", HANDLER_EDGES, &["mxcsr"]),
    ends(
        "handler_edges-lands-nowhere",
        HANDLER_EDGES,
        &["lands-nowhere"],
    ),
    ends("handler_edges-left-0", HANDLER_EDGES, &["left-0"]),
    ends("handler_edges-left-2", HANDLER_EDGES, &["left-2"]),
    ends("handler_edges-left-3", HANDLER_EDGES, &["left-3"]),
    ends("handler_edges-left-4", HANDLER_EDGES, &["left-4"]),
    plain("completion_port", COMPLETION_PORT),
    plain("completion_port_threads", COMPLETION_PORT_THREADS),
];
/// Programs that a person runs and reads, and why no recording of them can be the same twice.
pub const NEVER_RECORDED: [(Kept, &str); 4] = [
    (
        IMAGE_ENDS,
        "it counts how a race in Windows' own loader ends, and says how long that took",
    ),
    (CLOCK_STEPS, "it measures times"),
    (
        WORDS_MEET,
        "it asks what our own library does with its memory",
    ),
    (LAST_THREAD, "Windows says 0 in most runs, and 5 in some"),
];
impl Recording {
    pub fn path(&self) -> PathBuf {
        let folder = root().join("tests/oracle/receipts");
        folder.join(self.name).with_extension("json")
    }
    /// Is this what Windows did with the program that we keep, and with these words? Whoever changes a program has to have it
    /// recorded again.
    pub fn check(&self, receipt: &OracleReceipt) -> Result<(), String> {
        let file = self.kept.file;
        let ran = &receipt.metadata;
        if ran.binary_hash_sha256 != compute_sha256(&self.kept.read())
            && !wrong!(ARecordOfAnotherBuild)
        {
            return Err(format!("{}: Windows ran another {file}", self.name));
        }
        let source = self.kept.source();
        let source = fs::read(&source).map_err(|why| format!("no {}: {why}", source.display()))?;
        if ran.source_hash_sha256 != Some(compute_sha256(&source)) {
            return Err(format!("{}: {file} had another source", self.name));
        }
        let told: Vec<_> = [file]
            .into_iter()
            .chain(self.words.iter().copied())
            .collect();
        if receipt.execution.command != told {
            let did = &receipt.execution.command;
            return Err(format!(
                "{}: it ran as {did:?}, and not as {told:?}",
                self.name
            ));
        }
        Ok(())
    }
}

const TARGET: &str = "x86_64-pc-windows-msvc";

/// The folder of this repository.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

impl Kept {
    pub fn path(&self) -> PathBuf {
        root().join("programs").join(self.file)
    }
    /// The kept file. If it isn't there, nobody has seen anything, and that is no success.
    pub fn read(&self) -> Vec<u8> {
        let path = self.path();
        fs::read(&path).unwrap_or_else(|why| panic!("no program at {}: {why}", path.display()))
    }
    /// The source of a program. If it has other files, the kept program says whether they are still the same.
    pub fn source(&self) -> PathBuf {
        root().join(self.package).join("src/main.rs")
    }
    /// Makes it from its source.
    pub fn build(&self) -> Result<Vec<u8>, String> {
        self.build_from(&Sources::here())
    }
    pub fn build_from(&self, sources: &Sources) -> Result<Vec<u8>, String> {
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
            Kind::Program => "-Clink-arg=/entry:mainCRTStartup",
            Kind::Library => "-Clink-arg=/entry:DllMain",
        });
        // The folder counts in this one, as it does for a part that lies outside of its workspace.
        let folder = format!("-Cmetadata={}", sources.folder.display());
        if wrong!(TheFolderIsInTheFile) {
            flags.push(&folder)
        }
        // The profile of our libraries is in `Cargo.toml`. A program has one of its own.
        let profile = match self.kind {
            Kind::Program => "release",
            Kind::Library => "library",
        };
        let built = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args([
                "build",
                "--quiet",
                "--locked",
                "--profile",
                profile,
                "--target",
                TARGET,
            ])
            .arg("--manifest-path")
            .arg(sources.folder.join(self.package).join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&sources.into)
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"))
            .output()
            .map_err(|why| format!("can't start cargo: {why}"))?;
        if !built.status.success() {
            let said = String::from_utf8_lossy(&built.stderr);
            return Err(format!("{} can't be built:\n{said}", self.file));
        }
        let made = sources.into.join(TARGET).join(profile).join(self.file);
        fs::read(&made).map_err(|why| format!("no {}: {why}", made.display()))
    }
}

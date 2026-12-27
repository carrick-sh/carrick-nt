//! The programs that this repository keeps in `programs/`, and how each is made from its source.
//!
//! They are our own code. Tests read the kept files, and one test makes them again and compares. So whoever has only Linux and no
//! Windows can run every test, and everybody runs the very same programs.
use crate::receipt::{compute_sha256, OracleReceipt};
use carrick_wire::wrong;
use std::{
    env, fs,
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
/// Only Windows can run this one: our `kernel32` makes no pipes.
pub const WRITE_TO_PIPES: Kept = Kept {
    file: "write_to_pipes.exe",
    package: "crates/carrick-conformance-nt/fixtures/write_to_pipes",
    kind: Kind::Program,
};
/// Only Windows can run this one: our `kernel32` has no `VirtualAlloc` or `CreatePipe`.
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
pub const ALL: [Kept; 21] = [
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
    MEMORY_RULES,
    WAITS_MANY,
    THREAD_CONTROL,
    FILE_RULES,
    UNWINDING,
    THREAD_RULES,
    TIMER_RULES,
    LIBRARY_NAMES,
    SMALL_ANSWERS,
    NTDLL,
    KERNEL32,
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
/// [`EXCEPTIONS`] with a word ends in the way that this word says.
const fn ends(name: &'static str, words: &'static [&'static str]) -> Recording {
    Recording {
        name,
        kept: EXCEPTIONS,
        words,
    }
}
/// Every recording that there must be.
pub const RECORDINGS: [Recording; 29] = [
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
    ends("exceptions-fault", &["fault"]),
    ends("exceptions-break", &["break"]),
    ends("exceptions-raise", &["raise"]),
    ends("exceptions-filter", &["filter"]),
    ends("exceptions-fastfail", &["fastfail"]),
    ends("exceptions-overflow", &["overflow"]),
    ends("exceptions-terminate", &["terminate"]),
    plain("memory_rules", MEMORY_RULES),
    plain("waits_many", WAITS_MANY),
    plain("thread_control", THREAD_CONTROL),
    plain("file_rules", FILE_RULES),
    plain("unwinding", UNWINDING),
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
    /// The source of a program, which is one file.
    pub fn source(&self) -> PathBuf {
        root().join(self.package).join("src/main.rs")
    }
    /// Makes it from its source.
    pub fn build(&self) -> Result<Vec<u8>, String> {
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
        let into = root().join("target/programs");
        let built = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args([
                "build",
                "--quiet",
                "--release",
                "--locked",
                "--target",
                TARGET,
            ])
            .arg("--manifest-path")
            .arg(root().join(self.package).join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&into)
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"))
            .output()
            .map_err(|why| format!("can't start cargo: {why}"))?;
        if !built.status.success() {
            let said = String::from_utf8_lossy(&built.stderr);
            return Err(format!("{} can't be built:\n{said}", self.file));
        }
        let made = into.join(TARGET).join("release").join(self.file);
        fs::read(&made).map_err(|why| format!("no {}: {why}", made.display()))
    }
}

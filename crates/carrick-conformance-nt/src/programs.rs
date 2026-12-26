//! The programs that this repository keeps in `programs/`, and how each is made from its source.
//!
//! They are our own code. Tests read the kept files, and one test makes them again and compares. So whoever has only Linux and no
//! Windows can run every test, and everybody runs the very same programs.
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
pub const ALL: [Kept; 11] = [
    HELLO_CONSOLE,
    ECHO_CMDLINE_ENV,
    START_STATE,
    WIDE_EXIT,
    RETURNS,
    FAULTS,
    WRITE_EDGES,
    WRITE_TO_PIPES,
    WRITE_PARTIAL,
    NTDLL,
    KERNEL32,
];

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
            // Otherwise the linker writes the time into the file, and no two builds are the same.
            "-Clink-arg=/Brepro",
            "-Clink-arg=/nodefaultlib",
            "-Clink-arg=/subsystem:console",
        ];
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

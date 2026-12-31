//! Our libraries are compiled into this crate (`src/libraries.rs`). This looks first whether they are there, and whether each is the one that
//! `programs/SHA256SUMS` means: Git may have changed the list, and nobody has built them since.
use carrick_built_files::{Folder, LIST};
use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    let programs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../programs");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", programs.join(LIST).display());
    match libraries(&programs) {
        Ok(names) => {
            for name in names {
                println!("cargo::rerun-if-changed={}", programs.join(name).display())
            }
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("cargo::error={why}. Run: cargo xtask programs");
            ExitCode::FAILURE
        }
    }
}

/// The names of our libraries, if each is the one that is meant.
pub fn libraries(programs: &Path) -> Result<Vec<String>, String> {
    let folder = Folder::at(programs);
    let list = folder.list()?;
    let names = list.names().filter(|name| name.ends_with(".dll"));
    names
        .map(|name| folder.read(name).map(|_| name.to_owned()))
        .collect()
}

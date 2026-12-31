//! Our libraries are compiled into this crate (`src/libraries.rs`). This looks first whether they are there, and whether each is the one that
//! `programs/SHA256SUMS` means. Git has only the list, so after a clone they aren't there, and after another branch they may be the wrong ones.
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
            println!("cargo::error={}", what_to_do(&why));
            ExitCode::FAILURE
        }
    }
}

/// Somebody who has a checkout can make them. Whoever has this crate only as a Git dependency has nobody who does.
pub fn what_to_do(why: &str) -> String {
    format!(
        "{why}. In a checkout of carrick-nt, run: cargo xtask programs. A Git dependency has no built libraries, and README.md there says what to do instead"
    )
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

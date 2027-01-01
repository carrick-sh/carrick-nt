//! Our libraries are compiled into this crate (`src/libraries.rs`). This looks first whether they are there, whether all come from the last build, and whether their sources are
//! still the ones of that build. Git has none of the libraries, so after a clone they aren't there, and after another branch they are old.
use carrick_built_files::{Folder, LIST, Said};
use std::{collections::BTreeSet, fs, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/libraries.rs");
    let text = fs::read_to_string(here.join("src/libraries.rs"));
    let names = text.map(|text| compiled_in(&text));
    let sources = names
        .map_err(|why| format!("src/libraries.rs: {why}"))
        .and_then(|names| libraries(&root, &names));
    match sources {
        Ok(files) => {
            for file in files {
                println!("cargo::rerun-if-changed={}", root.join(file).display())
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

/// The libraries that this source has inside.
pub fn compiled_in(source: &str) -> Vec<String> {
    let parts = source.split("/programs/").skip(1);
    let names = parts.filter_map(|part| part.split_once('"'));
    names.map(|(name, _)| name.to_owned()).collect()
}

/// All files of this repository on which these libraries depend, if each library is what they make.
pub fn libraries(root: &Path, names: &[String]) -> Result<BTreeSet<String>, String> {
    let folder = Folder::at(root.join("programs"));
    if names.is_empty() {
        return Err("no library is compiled in".into());
    }
    let mut files = BTreeSet::from([format!("programs/{LIST}")]);
    for name in names {
        folder.read(name, Said::ByTheBuild)?;
        let made_of = folder.made_of(name)?;
        if let Some(file) = made_of.changed(root) {
            return Err(format!("{file} isn't as it was when {name} was built"));
        }
        files.extend(made_of.files().map(str::to_owned));
        files.extend([
            format!("programs/{name}"),
            format!("programs/{name}.sources"),
        ])
    }
    Ok(files)
}

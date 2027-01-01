//! What is done by hand in this repository: making the kept programs, and counting what programs for Windows import.

use carrick_built_files::{may_keep, Against, Folder, Made, Said, Which, SUMS};
use carrick_nt_programs::{every_file, folder, Kept, Sources};
use clap::{Parser, Subcommand};
use std::env::consts::{ARCH, OS};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Parser)]
#[command(name = "xtask", about = "What is done by hand in carrick-nt")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Makes the files in `programs/` from their sources, and their hashes
    Programs {
        /// Changes nothing. It's red if a file isn't what its source makes
        #[arg(long)]
        check: bool,
        /// Puts what was built into this folder too, once all of it is right
        #[arg(long, value_name = "FOLDER", requires = "check")]
        into: Option<PathBuf>,
        /// Only these files, such as `hello_console.exe`
        names: Vec<String>,
    },
    /// Builds clean-room census fixtures and executes the NT import census (NT-014)
    ImportCensus {
        /// What `carrick-make-census` gets
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        words: Vec<String>,
    },
}

fn main() -> ExitCode {
    let done = match Cli::parse().command {
        Commands::Programs { check, into, names } => programs(check, into.as_deref(), &names),
        Commands::ImportCensus { words } => import_census(&words),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn programs(check: bool, into: Option<&Path>, names: &[String]) -> Result<(), String> {
    if !check {
        may_keep(OS, ARCH)?;
    }
    if let Some(name) = names
        .iter()
        .find(|name| every_file().all(|one| one.file != **name))
    {
        return Err(format!("nothing makes {name}"));
    }
    let which = match names {
        [] => Which::All,
        _ => Which::Some,
    };
    let wanted = |one: &&Kept| which == Which::All || names.iter().any(|name| name == one.file);
    let sources = Sources::here();
    sources.can_be_built()?;
    // One that can't be built mustn't hide what is wrong with the others.
    let (mut made, mut errors) = (Vec::new(), Vec::new());
    let mut made_of = Vec::new();
    for one in every_file().filter(wanted) {
        match one.build_from(&sources) {
            Ok(bytes) => {
                made.push(Made {
                    name: one.file.into(),
                    said: one.said(),
                    bytes,
                });
                if one.said() == Said::ByTheBuild {
                    made_of.push((one.file, one.made_of(&sources)?))
                }
            }
            Err(why) => errors.push(why),
        }
    }
    let kept = folder();
    let notes = |folder: &Folder| {
        let mut all = made_of.iter();
        all.try_for_each(|(name, its)| folder.is_made_of(name, its))
    };
    if check {
        let against = match into {
            Some(_) => Against::Nothing,
            None => Against::TheLastBuild,
        };
        errors.extend(kept.check(&made, which, against)?);
        if !errors.is_empty() {
            return Err(format!(
                "{}\nThese aren't the files that are meant. If you have changed a source, run `cargo xtask programs`.",
                errors.join("\n")
            ));
        }
        if let Some(into) = into {
            let into = Folder::at(into);
            into.get(&made)?;
            notes(&into)?
        }
        println!("{} files are what their sources make", made.len());
        return Ok(());
    }
    if !errors.is_empty() {
        return Err(format!("{}\nNothing was written.", errors.join("\n")));
    }
    let new = kept.keep(&made, which)?;
    notes(&kept)?;
    new.iter().for_each(|line| println!("{line}"));
    println!(
        "{} files, {} of them new. Git has the hashes in programs/{SUMS}",
        made.len(),
        new.len()
    );
    Ok(())
}

/// It needs the readers of program files, and those take long to build.
fn import_census(words: &[String]) -> Result<(), String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let ran = Command::new(cargo)
        .args(["run", "--locked", "--package", "carrick-conformance-nt"])
        .args(["--bin", "carrick-make-census", "--"])
        .args(words)
        .status();
    match ran {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("the census ended with {status}")),
        Err(why) => Err(format!("can't start cargo: {why}")),
    }
}

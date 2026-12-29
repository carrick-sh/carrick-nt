//! Makes recordings of the answers in a log of `ask-windows`, which comes in on the input. It writes all of them, or none.
use carrick_conformance_nt::answers::recordings;
use std::{io, process::ExitCode};

fn main() -> ExitCode {
    let made = io::read_to_string(io::stdin())
        .map_err(|why| why.to_string())
        .and_then(|log| recordings(&log));
    let made = match made {
        Ok(made) => made,
        Err(why) => {
            eprintln!("nothing is recorded: {why}");
            return ExitCode::FAILURE;
        }
    };
    for (of, its) in made {
        if let Err(why) = its.write_to_file(of.path()) {
            eprintln!("{} can't be written: {why}", of.name);
            return ExitCode::FAILURE;
        }
        let (code, host) = (its.execution.exit_code, its.metadata.oracle_host);
        let library = host
            .library
            .map(|its| format!("{} {}", its.file, its.version));
        let library = library.unwrap_or_default();
        println!(
            "{}: exit code {code}, Windows {}, {library}",
            of.name, host.build
        );
    }
    ExitCode::SUCCESS
}

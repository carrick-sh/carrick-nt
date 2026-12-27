//! Plants every mistake that our crates list, one in each run, and wants their tests to notice. The runner is carrick's own: here is only
//! whose lists it gets, and how a test is started. `scripts/mistakes.sh` builds this.
use std::process::ExitCode;

#[cfg(not(carrick_planted))]
fn main() -> ExitCode {
    eprintln!("There are no mistakes in this build. Run scripts/mistakes.sh");
    ExitCode::FAILURE
}

#[cfg(carrick_planted)]
fn main() -> ExitCode {
    use carrick_ladder::plant::{check, watch};
    use std::{env, process::Command, time::Duration};

    /// Far longer than any test takes. Each has a limit of its own.
    const LIMIT: Duration = Duration::from_secs(300);
    let lists = [
        carrick_conformance_nt::mistakes::MISTAKES,
        carrick_guest_nt::mistakes::MISTAKES,
        carrick_kernel_both::mistakes::MISTAKES,
        carrick_nt::mistakes::MISTAKES,
        carrick_nt_payload::mistakes::MISTAKES,
        carrick_nt_user::mistakes::MISTAKES,
        carrick_pe_loader::mistakes::MISTAKES,
    ];
    let all = lists.into_iter().flatten().copied().flatten().copied();
    // With a word, only those that have it in their names.
    let only = env::args().nth(1).unwrap_or_default();
    let all: Vec<_> = all.filter(|one| one.name.contains(&only)).collect();
    if all.is_empty() {
        eprintln!("No mistake has {only:?} in its name");
        return ExitCode::FAILURE;
    }
    let report = check(&all, env::consts::ARCH, &|test, planted| {
        let (package, path) = test.split_once(' ').expect("a package and a test");
        let mut cargo = Command::new(env!("CARGO"));
        cargo.args([
            "test",
            "--locked",
            "--package",
            package,
            "--",
            "--exact",
            path,
        ]);
        match planted {
            Some(name) => cargo.env("CARRICK_PLANTED", name),
            None => cargo.env_remove("CARRICK_PLANTED"),
        };
        watch(cargo, LIMIT)
    });
    for why in &report.errors {
        eprintln!("ERROR: {why}")
    }
    println!("{report}");
    if report.errors.is_empty() && report.not_tried == 0 && report.noticed.len() == all.len() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

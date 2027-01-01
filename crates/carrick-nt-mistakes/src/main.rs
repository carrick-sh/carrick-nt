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
    use carrick_bare::{build_kernel, build_kernel_as};
    use carrick_ladder::{
        part::Part,
        plant::{How, check, share, watch},
    };
    use carrick_nt_mistakes::{Build, KERNEL, builds};
    use carrick_wire::{Planted, Witness};
    use std::{env, process::Command, time::Duration};

    /// One of carrick's own mistakes that a test here has to notice too: the kernel sets the alarm anew at each turn.
    const OF_CARRICK: &[&[Planted]] = &[&[Planted {
        name: "carrick_kernel::EarlyAlarmIsReplaced",
        list: "carrick_kernel::mistakes::sched",
        tests: &[Witness {
            test: carrick_nt_mistakes::PAYS,
            says: "more alarms than the clock has time for",
            only_on: Some("x86_64"),
        }],
        only_on: Some("x86_64"),
        beside: None,
    }]];

    /// Far longer than any test takes. Each has a limit of its own. What they need is built before.
    const LIMIT: Duration = Duration::from_secs(300);
    let lists = [
        carrick_built_files::mistakes::MISTAKES,
        carrick_conformance_nt::mistakes::MISTAKES,
        carrick_guest_nt::mistakes::MISTAKES,
        carrick_nt::mistakes::MISTAKES,
        carrick_nt_mistakes::mistakes::MISTAKES,
        carrick_nt_payload::mistakes::MISTAKES,
        carrick_nt_programs::mistakes::MISTAKES,
        carrick_nt_user::mistakes::MISTAKES,
        carrick_pe_loader::mistakes::MISTAKES,
        OF_CARRICK,
    ];
    let all = lists.into_iter().flatten().copied().flatten().copied();
    // `1/2` is the first of two parts, which GitHub tries side by side. With any other word, only those that have it in their names.
    let only = env::args().nth(1).unwrap_or_default();
    let all: Vec<_> = match Part::named(&only) {
        Some(part @ Part::OneOf { .. }) => {
            let all: Vec<_> = all.collect();
            let ours = share(all.clone(), part, &[]);
            println!("part {only}: {} of {} mistakes", ours.len(), all.len());
            ours
        }
        _ => all.filter(|one| one.name.contains(&only)).collect(),
    };
    if all.is_empty() {
        eprintln!("No mistake has {only:?} in its name");
        return ExitCode::FAILURE;
    }
    let tests = all.iter().flat_map(|one| one.tests).map(|one| one.test);
    for build in builds(tests) {
        match build {
            Build::Tests(package) => {
                let mut cargo = Command::new(env!("CARGO"));
                cargo.args([
                    "test",
                    "--no-run",
                    "--quiet",
                    "--locked",
                    "--package",
                    package,
                ]);
                cargo.env_remove("CARRICK_PLANTED");
                if !cargo.status().is_ok_and(|its| its.success()) {
                    eprintln!("ERROR: the tests of {package} don't build");
                    return ExitCode::FAILURE;
                }
            }
            Build::Checked => drop(build_kernel(KERNEL, KERNEL)),
            Build::Release => drop(build_kernel_as("release", KERNEL, KERNEL)),
        }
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
        let ran = watch(cargo, LIMIT);
        // `check` judges, and gives its reasons at the end. A job that is stopped before that has said them here.
        let as_wanted = match planted {
            None => ran.how == How::Passed,
            Some(name) => {
                let of_it = all.iter().filter(|one| one.name == name);
                let mut witnesses = of_it
                    .flat_map(|one| one.tests)
                    .filter(|one| one.test == test);
                ran.how == How::Failed && witnesses.all(|one| ran.said.contains(one.says))
            }
        };
        if !as_wanted {
            let planted = planted.unwrap_or("nothing");
            println!(
                "UNEXPECTED with {planted} planted, `{test}` {}:\n{}",
                ran.how, ran.said
            )
        }
        ran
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

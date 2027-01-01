//! Whoever needs a kernel gets it before its clock starts.
use carrick_nt_mistakes::{Build, PAYS, builds};
use std::{fs, path::Path};

#[test]
fn a_kernel_is_built_before_the_clock_starts() {
    let of = |test: &'static str| builds([test].into_iter()).into_iter().collect::<Vec<_>>();
    let tests = Build::Tests("carrick-nt");
    assert_eq!(
        of("carrick-nt some_test"),
        [tests, Build::Checked],
        "nobody builds it before"
    );
    assert_eq!(of(PAYS), [tests, Build::Checked, Build::Release]);
    assert_eq!(
        of("carrick-nt-user some::test"),
        [Build::Tests("carrick-nt-user")]
    );
}
/// The two places that we know, and no other one: a new one has to be added here, and to `builds`.
#[test]
fn nobody_else_builds_a_kernel() {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    let mut folders = vec![ours.join("..")];
    while let Some(folder) = folders.pop() {
        for its in fs::read_dir(folder).expect("a folder") {
            let its = its.expect("something in it").path();
            if its.is_dir() {
                folders.push(its)
            } else if its.extension().is_some_and(|its| its == "rs") {
                let text = fs::read_to_string(&its).expect("a source");
                for line in text
                    .lines()
                    .filter(|line| line.contains("carrick_bare::build_kernel"))
                {
                    let name = its.file_name().expect("a name").to_string_lossy();
                    found.push(format!("{name}: {}", line.trim()))
                }
            }
        }
    }
    // This file only looks for it.
    found.retain(|its| !its.starts_with("builds.rs"));
    found.sort();
    assert_eq!(
        found,
        [
            "mod.rs: LazyLock::new(|| carrick_bare::build_kernel(\"carrick-kernel-both\", \"carrick-kernel-both\"));",
            "what_linux_pays.rs: let file = carrick_bare::build_kernel_as(\"release\", name, name);",
        ],
        "its test may be stopped while it builds: `builds` has to know it"
    );
}

//! What has to be built before a planted mistake is tried. A test has a limit, and a build may take as long as it wants: so nothing that can be built before is built while a test's clock runs.
pub mod mistakes;
use carrick_wire::wrong;
use std::collections::BTreeSet;

/// The package and the program of the kernel in which a test of ours runs.
pub const KERNEL: &str = "carrick-kernel-both";
/// The only test that wants the kernel as it ships.
pub const PAYS: &str = "carrick-nt linux_programs_cost_what_they_cost_alone";

/// One thing to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Build<'a> {
    /// The programs with a package's tests.
    Tests(&'a str),
    /// The kernel that checks itself.
    Checked,
    /// The kernel as it ships.
    Release,
}
/// What these tests need, each named as `package test::path`.
pub fn builds<'a>(tests: impl Iterator<Item = &'a str>) -> BTreeSet<Build<'a>> {
    let mut all = BTreeSet::new();
    for test in tests {
        let (package, _) = test.split_once(' ').expect("a package and a test");
        all.insert(Build::Tests(package));
        if package == "carrick-nt" && !wrong!(TheClockRunsWhileAKernelIsBuilt) {
            all.insert(Build::Checked);
        }
        if test == PAYS {
            all.insert(Build::Release);
        }
    }
    all
}

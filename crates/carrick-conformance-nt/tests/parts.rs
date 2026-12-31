//! Whether the workflow `checks` runs every test and plants every mistake, in however many parts.
use carrick_ladder::plant::parts_missing;

const CHECKS: &str = include_str!("../../../.github/workflows/checks.yml");

/// A job is red if a part of it is red. This one is red too if a part has never started, and GitHub calls that neither red nor green.
fn adds_up(checks: &str, name: &str, job: &str) -> bool {
    checks.contains(&format!(
        "
  {name}:
    needs: {job}
    if: always()
    runs-on: ubuntu-24.04
    timeout-minutes: 5
    steps:
      - run: test \"$RESULT\" = success
        env:
          RESULT: ${{{{ needs.{job}.result }}}}
"
    ))
}
/// The lines of a job, without remarks.
fn job<'a>(checks: &'a str, name: &str) -> Vec<&'a str> {
    let begins = format!("\n  {name}:\n");
    let (_, job) = checks.split_once(&begins).unwrap_or_default();
    job.lines()
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .filter(|line| !line.trim().is_empty() && !line.trim().starts_with('#'))
        .collect()
}

/// What is wrong with the two jobs. The first one tries the mistakes, and the other is red if a part of it is red or has never started.
fn wrong_with_the_mistakes(checks: &str) -> Vec<String> {
    let mut errors = parts_missing(checks, "");
    // A job of carrick's own may have one, because another test there knows them all.
    if job(checks, "mistakes")
        .iter()
        .any(|line| line.starts_with("    if:"))
    {
        errors.push("`mistakes` has an `if`".to_owned())
    }
    if !adds_up(checks, "every-mistake", "mistakes") {
        errors.push("nobody adds up the parts".to_owned())
    }
    errors
}
#[test]
fn every_mistake_is_planted_in_one_part() {
    assert_eq!(wrong_with_the_mistakes(CHECKS), [""; 0]);
}
#[test]
fn a_missing_part_is_noticed() {
    for (from, to, what) in [
        ("part: [1/2, 2/2]", "part: [1/2]", "all parts"),
        ("part: [1/2, 2/2]", "part: [1/2, 1/2]", "all parts"),
        (" ${{ matrix.part }}\n", "\n", "lacks"),
        (
            "    needs: mistakes\n    if: always()\n",
            "    needs: mistakes\n",
            "adds up",
        ),
        ("    needs: mistakes\n", "", "adds up"),
        (
            "\n  mistakes:\n",
            "\n  mistakes:\n    if: false\n",
            "an `if`",
        ),
        (
            "\n  mistakes:\n",
            "\n  mistakes:\n    continue-on-error: true\n",
            "continue-on-error",
        ),
    ] {
        is_noticed(wrong_with_the_mistakes, from, to, what)
    }
}

/// How the job `test` starts a part. Cargo then runs all tests of the packages that the part names, and the examples in their documentation.
const RUNS: &str = "      - run: cargo test --locked --no-fail-fast ${{ matrix.tests }}";
/// The parts of the job `test`, by the packages that each has.
const PARTS: &str = "        tests: [\"";
/// All that the job itself may say, and its matrix. So nobody has to know each way to leave a part out, or to be green without its work.
const MAY_SAY: [&str; 7] = [
    "    needs: programs",
    "    runs-on: ",
    "    timeout-minutes: ",
    "    strategy:",
    "      fail-fast: false",
    "      matrix:",
    "    steps:",
];
/// What is wrong with the job `test`, or with the one that adds up its parts.
fn wrong_with_the_tests(checks: &str) -> Vec<String> {
    let job = job(checks, "test");
    let mut errors = Vec::new();
    if !job.contains(&RUNS) {
        errors.push(format!("`test` lacks `{RUNS}`"))
    }
    let head = job.iter().take_while(|line| **line != "    steps:");
    let head = head.filter(|line| !MAY_SAY.iter().any(|may| line.starts_with(may)));
    let (parts, more): (Vec<&str>, Vec<&str>) = head.partition(|line| line.starts_with(PARTS));
    errors.extend(more.iter().map(|line| format!("`test` has `{line}`")));
    // A step may look at the machine after a failure, and has no other condition.
    let excuses = job.iter().filter(|line| {
        let says = line.trim().trim_start_matches("- ");
        let is_one = says.starts_with("if:") || says.starts_with("continue-on-error:");
        is_one && **line != "      - if: failure()"
    });
    errors.extend(excuses.map(|line| format!("`test` has `{line}`")));
    match parts[..] {
        [parts] => errors.extend(not_in_one(parts)),
        _ => errors.push("`test` needs one line with its parts".to_owned()),
    }
    if !adds_up(checks, "every-test", "test") {
        errors.push("nobody adds up the parts".to_owned())
    }
    errors
}
/// Which packages aren't in exactly one part. One part has the whole workspace without some packages, and each of those is in one of the others.
/// So a new package needs no line here, nor does a new file of tests.
fn not_in_one(parts: &str) -> Vec<String> {
    let parts = parts.trim_start_matches(PARTS).trim_end_matches("\"]");
    let parts: Vec<Vec<&str>> = parts
        .split("\", \"")
        .map(|part| part.split(' ').collect())
        .collect();
    let (whole, some): (Vec<_>, Vec<_>) = parts.iter().partition(|part| part[0] == "--workspace");
    let [whole] = whole[..] else {
        return vec![format!("{} parts have the workspace", whole.len())];
    };
    let mut errors = Vec::new();
    let mut names = |words: &[&str], flag: &str| -> Vec<String> {
        let (pairs, rest) = words.as_chunks::<2>();
        if !rest.is_empty() || pairs.iter().any(|[its, _]| *its != flag) {
            errors.push(format!("{words:?} says more than `{flag} NAME`"))
        }
        let mut names: Vec<_> = pairs.iter().map(|[_, name]| (*name).to_owned()).collect();
        names.sort();
        names
    };
    let left_out = names(&whole[1..], "--exclude");
    let mut named: Vec<_> = some
        .iter()
        .flat_map(|part| names(part, "--package"))
        .collect();
    named.sort();
    if left_out != named {
        errors.push(format!(
            "one part leaves out {left_out:?}, and the others have {named:?}"
        ))
    }
    errors
}
#[test]
fn every_test_runs_in_one_part() {
    assert_eq!(wrong_with_the_tests(CHECKS), [""; 0]);
}
#[test]
fn a_test_in_no_part_or_in_two_is_noticed() {
    const RUNS: &str = "--no-fail-fast ${{ matrix.tests }}\n";
    const NT: &str = "[\"--package carrick-nt\", ";
    for (from, to, what) in [
        // One of the two parts is gone.
        (NT, "[", "leaves out"),
        (
            ", \"--workspace --exclude carrick-nt\"]",
            "]",
            "0 parts have the workspace",
        ),
        // A package is in none, in two, or twice in one.
        (NT, "[\"--package carrick-nt-abi\", ", "leaves out"),
        (" --exclude carrick-nt\"", "\"", "leaves out"),
        (
            NT,
            "[\"--package carrick-nt\", \"--package carrick-nt\", ",
            "leaves out",
        ),
        // A part has only some tests of its packages.
        (NT, "[\"--package carrick-nt --lib\", ", "says more"),
        (NT, "[\"--package carrick-nt --test go\", ", "says more"),
        (RUNS, "--no-fail-fast\n", "lacks"),
        (
            RUNS,
            "--no-fail-fast ${{ matrix.tests }} --tests\n",
            "lacks",
        ),
        (
            RUNS,
            "--no-fail-fast ${{ matrix.tests }}\n        continue-on-error: true\n",
            "continue-on-error",
        ),
        (
            RUNS,
            "--no-fail-fast ${{ matrix.tests }}\n        if: false\n",
            "if: false",
        ),
        // GitHub leaves a part out, or the whole job.
        (
            "\n        tests: [",
            "\n        exclude: [{tests: \"--package carrick-nt\"}]\n        tests: [",
            "exclude",
        ),
        ("\n  test:\n", "\n  test:\n    if: false\n", "if: false"),
        (
            "\n  test:\n",
            "\n  test:\n    continue-on-error: true\n",
            "continue-on-error",
        ),
        (
            "    needs: test\n    if: always()\n",
            "    needs: test\n",
            "adds up",
        ),
        ("    needs: test\n", "", "adds up"),
    ] {
        is_noticed(wrong_with_the_tests, from, to, what)
    }
}

/// With `to` instead of `from`, somebody has to say `what` is wrong.
fn is_noticed(wrong: fn(&str) -> Vec<String>, from: &str, to: &str, what: &str) {
    assert!(CHECKS.contains(from), "{from:?} isn't there");
    let errors = wrong(&CHECKS.replacen(from, to, 1));
    let says = errors.iter().any(|error| error.contains(what));
    assert!(says, "{to:?} instead of {from:?}: {errors:?}");
}

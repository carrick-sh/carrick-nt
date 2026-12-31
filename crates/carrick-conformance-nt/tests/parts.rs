//! Whether the workflow `checks` plants every mistake, in however many parts.
use carrick_ladder::plant::parts_missing;

const CHECKS: &str = include_str!("../../../.github/workflows/checks.yml");
const ADDS_UP: &str = "
  every-mistake:
    needs: mistakes
    if: always()
    runs-on: ubuntu-24.04
    timeout-minutes: 5
    steps:
      - run: test \"$RESULT\" = success
        env:
          RESULT: ${{ needs.mistakes.result }}
";

/// What is wrong with the two jobs. The first one tries the mistakes, and the other is red if a part of it is red or has never started.
fn wrong_with(checks: &str) -> Vec<String> {
    let mut errors = parts_missing(checks, "");
    let (_, job) = checks.split_once("\n  mistakes:\n").unwrap_or_default();
    let mut its = job.lines().take_while(|line| line.starts_with("   "));
    // A job of carrick's own may have one, because another test there knows them all.
    if its.any(|line| line.starts_with("    if:")) {
        errors.push("`mistakes` has an `if`".to_owned())
    }
    if !checks.contains(ADDS_UP) {
        errors.push("nobody adds up the parts".to_owned())
    }
    errors
}
#[test]
fn every_mistake_is_planted_in_one_part() {
    assert_eq!(wrong_with(CHECKS), [""; 0]);
}
#[test]
fn a_missing_part_is_noticed() {
    for (from, to, what) in [
        ("part: [1/2, 2/2]", "part: [1/2]", "all parts"),
        ("part: [1/2, 2/2]", "part: [1/2, 1/2]", "all parts"),
        (" ${{ matrix.part }}\n", "\n", "lacks"),
        ("    if: always()\n", "", "adds up"),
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
        assert!(CHECKS.contains(from), "{from:?} isn't there");
        let errors = wrong_with(&CHECKS.replacen(from, to, 1));
        let says = errors.iter().any(|error| error.contains(what));
        assert!(says, "{to:?} instead of {from:?}: {errors:?}");
    }
}

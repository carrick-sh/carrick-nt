//! A program is recorded only if it says the same in every run.
use carrick_conformance_nt::{
    receipt::{OracleHostInfo, OracleReceipt, Took},
    runs::{agreed, in_one_line, NoRule},
};
use std::time::Duration;

fn run(output: &[u8], code: i32) -> OracleReceipt {
    run_with(output, b"", code)
}
fn run_with(output: &[u8], error_output: &[u8], code: i32) -> OracleReceipt {
    let host = OracleHostInfo {
        os: "Windows".into(),
        build: "1".into(),
        container_image: "one".into(),
        user: None,
    };
    let command = vec!["asks.exe".into()];
    OracleReceipt::new(
        "asks",
        "x86_64",
        host,
        None,
        b"asks",
        "now",
        command,
        code,
        output,
        error_output,
    )
}
fn differs(runs: Vec<OracleReceipt>) -> Vec<String> {
    match agreed(runs).expect_err("a line that differs was recorded") {
        NoRule::Differs(all) => all.into_iter().map(|one| one.what).collect(),
        other => panic!("{other}"),
    }
}

/// Nineteen say the same, and one doesn't. It's named, with the run that said it.
#[test]
fn a_line_that_differs_once_is_no_rule() {
    let mut runs = vec![run(b"one: 1\r\ntwo: 2\r\n", 0); 20];
    runs[7] = run(b"one: 1\r\ntwo: 3\r\n", 0);
    let why = agreed(runs).expect_err("a line that differs was recorded");
    let NoRule::Differs(all) = &why else {
        panic!("{why}")
    };
    assert_eq!(all.len(), 1, "{why}");
    assert_eq!(all[0].what, "output, line 2");
    assert_eq!(all[0].said["two: 3\r"], [8]);
    assert_eq!(all[0].said["two: 2\r"].len(), 19);
}
#[test]
fn a_line_too_many_and_another_code_are_no_rule() {
    let shorter = vec![run(b"one\n", 0), run(b"one\ntwo\n", 0)];
    assert_eq!(differs(shorter), ["output, line 2", "output, line 3"]);
    assert_eq!(differs(vec![run(b"", 0), run(b"", 1)]), ["exit code"]);
}
#[test]
fn error_output_counts_too() {
    let said = |error_output| run_with(b"one\n", error_output, 0);
    assert_eq!(
        differs(vec![said(b"bad\n"), said(b"worse\n")]),
        ["error output, line 1"]
    );
    assert_eq!(
        differs(vec![said(b"\xff"), said(b"\xfe")]),
        ["the error output's bytes"]
    );
}
/// Both bytes are shown as the same sign, because neither is text.
#[test]
fn bytes_that_look_alike_are_told_apart() {
    assert_eq!(
        differs(vec![run(b"\xff", 0), run(b"\xfe", 0)]),
        ["the output's bytes"]
    );
}
#[test]
fn runs_of_something_else_dont_count() {
    let mut other = run(b"", 0);
    other.metadata.oracle_host.build = "2".into();
    let why = agreed(vec![run(b"", 0), other]).expect_err("two kinds of Windows");
    assert!(matches!(why, NoRule::NotTheSame(_)), "{why}");
    assert_eq!(agreed(vec![]), Err(NoRule::NoRuns));
}
/// The time is another one in each run, and says nothing about the program.
#[test]
fn runs_that_agree_are_one_recording() {
    let first = run(b"one\n", 5);
    let mut later = first.clone();
    later.metadata.captured_at_utc = "later".into();
    let [short, long] = [4_500, 132_007].map(|its| Took::from(Duration::from_millis(its)));
    let mut first = first;
    first.metadata.took = vec![short];
    later.metadata.took = vec![long];
    let recorded = agreed(vec![first.clone(), later]).expect("they agree");
    assert_eq!(recorded.metadata.runs.map(usize::from), Some(2));
    assert_eq!(recorded.metadata.took, [short, long]);
    assert_eq!(recorded.execution, first.execution);
    let again = OracleReceipt::from_json_str(&recorded.to_json_string_pretty().expect("text"));
    assert_eq!(again.expect("a recording"), recorded);
}
/// If the runs don't agree there is no recording, and only this says which of them took long.
#[test]
fn each_run_says_how_long_it_took() {
    let mut one = run(b"", -1_073_740_940);
    assert_eq!(
        in_one_line(1, &one),
        "run 1: exit code -1073740940 (0xc0000374), nobody knows how long"
    );
    one.metadata.took = vec![Duration::from_millis(132_007).into()];
    assert_eq!(
        in_one_line(20, &one),
        "run 20: exit code -1073740940 (0xc0000374), 132.007 s"
    );
}

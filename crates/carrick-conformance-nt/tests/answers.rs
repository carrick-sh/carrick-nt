//! What GitHub's Windows machine has said becomes a recording, or a reason why not.
use base64::{prelude::BASE64_STANDARD, Engine};
use carrick_conformance_nt::{
    answers::{recordings, RUNS},
    programs::{Kept, COPIES, HELLO_CONSOLE},
    receipt::{compute_sha256, AskedOn, OracleReceipt},
};
use serde_json::{json, Value};

fn answer(of: &Kept, run: usize) -> Value {
    let library = json!({"file": "vcruntime140.dll", "version": "14.0.1.2", "hash_sha256": "ab"});
    json!({
        "recording": of.file.trim_end_matches(".exe"),
        "run": run,
        "binary_hash_sha256": compute_sha256(&of.read()),
        "captured_at_utc": "2026-12-29T00:00:00Z",
        "oracle_host": {
            "os": "Microsoft Windows Server 2025 Datacenter",
            "build": "26100.1",
            "asked_on": "GitHub's Windows machine",
            "machine_image": "win25 20261213.363.1",
            "library": library,
        },
        "did": {
            "exit_code": 7,
            "took_ms": 10 + run,
            "stdout_base64": BASE64_STANDARD.encode(b"one: \xff\r\n"),
            "stderr_base64": "",
        },
    })
}
/// As GitHub gives a log, with other lines in it.
fn log(answers: &[Value]) -> String {
    let line = |text: String| format!("ask\tUNKNOWN STEP\t2026-12-29T00:00:00.0000000Z {text}\r\n");
    let mut all = line("Microsoft Windows Server 2025 Datacenter 26100.1".into());
    all.extend(answers.iter().map(|one| line(format!("answer: {one}"))));
    all + &line("copies ran 20 times, and did 1 thing(s)".into())
}
fn all_runs(of: &Kept) -> Vec<Value> {
    (1..=RUNS).map(|run| answer(of, run)).collect()
}
fn refused(answers: &[Value], what: &str) -> String {
    recordings(&log(answers))
        .err()
        .unwrap_or_else(|| panic!("{what} makes a recording"))
}

#[test]
fn a_log_becomes_a_recording() {
    let made = recordings(&log(&all_runs(&COPIES))).expect("a recording");
    let [(of, its)] = &made[..] else {
        panic!("{} recordings", made.len())
    };
    assert_eq!(of.name, "copies");
    assert_eq!(its.execution.exit_code, 7);
    assert_eq!(its.execution.command, ["copies.exe"]);
    assert_eq!(its.decode_stdout().expect("bytes"), b"one: \xff\r\n");
    assert_eq!(its.metadata.runs.map(usize::from), Some(RUNS));
    assert_eq!(its.metadata.took.len(), RUNS);
    // The file says from which machine it is, and which library that had.
    let text = its.to_json_string_pretty().expect("a text");
    for says in [
        "GitHub's Windows machine",
        "win25 20261213.363.1",
        "14.0.1.2",
        "26100.1",
    ] {
        assert!(text.contains(says), "it doesn't say {says}");
    }
    assert_eq!(
        &OracleReceipt::from_json_str(&text).expect("a recording"),
        its
    );
}
#[test]
fn a_log_has_all_runs() {
    let all = all_runs(&COPIES);
    let why = refused(&all[..RUNS - 1], "a log without its last run");
    assert!(why.contains("runs 1 to 20"), "{why}");
    let mut twice = all.clone();
    twice[3] = twice[2].clone();
    refused(&twice, "one run twice");
    assert!(recordings("nothing").is_err(), "nothing makes a recording");
}
#[test]
fn a_run_that_differs_is_no_answer() {
    let mut all = all_runs(&COPIES);
    all[7]["did"]["exit_code"] = json!(8);
    let why = refused(&all, "a run with another end");
    assert!(why.contains("exit code") && why.contains("[8]"), "{why}");
    // The library is a part of the machine.
    let mut all = all_runs(&COPIES);
    all[7]["oracle_host"]["library"]["version"] = json!("14.0.1.3");
    let why = refused(&all, "another library in one run");
    assert!(why.contains("the machine"), "{why}");
    let mut all = all_runs(&COPIES);
    for one in &mut all {
        one["binary_hash_sha256"] = json!("another")
    }
    let why = refused(&all, "another program");
    assert!(why.contains("Windows ran another"), "{why}");
}
/// GitHub's has a library that ours doesn't have. It answers nothing else, and always says which library it had.
#[test]
fn each_machine_has_its_questions() {
    refused(
        &all_runs(&HELLO_CONSOLE),
        "GitHub's machine was asked about something else, and that",
    );
    let (of, good) = recordings(&log(&all_runs(&COPIES)))
        .expect("a recording")
        .remove(0);
    of.check(&good).expect("what we have just made");
    type Change = fn(&mut OracleReceipt);
    let changes: [(&str, Change); 3] = [
        ("our own machine", |its| {
            its.metadata.oracle_host.asked_on = AskedOn::Ours
        }),
        ("no library", |its| its.metadata.oracle_host.library = None),
        ("no image", |its| {
            its.metadata.oracle_host.machine_image = None
        }),
    ];
    for (what, change) in changes {
        let mut other = good.clone();
        change(&mut other);
        assert!(of.check(&other).is_err(), "it passes with {what}");
    }
}
/// The recordings that were there before don't say it, and all of them are from our own.
#[test]
fn an_old_recording_is_from_our_own_machine() {
    let mut old =
        serde_json::to_value(&recordings(&log(&all_runs(&COPIES))).unwrap()[0].1).unwrap();
    let host = old["metadata"]["oracle_host"].as_object_mut().unwrap();
    host.remove("asked_on");
    let old = OracleReceipt::from_json_str(&old.to_string()).expect("a recording");
    assert_eq!(old.metadata.oracle_host.asked_on, AskedOn::Ours);
    let text = old.to_json_string_pretty().expect("a text");
    assert!(text.contains("our own Windows machine"), "{text}");
}

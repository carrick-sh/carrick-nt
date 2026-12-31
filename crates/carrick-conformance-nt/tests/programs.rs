//! The kept programs are what real Windows has run.
use carrick_conformance_nt::{
    programs::{root, Kind, Recording, ALL, HELLO_CONSOLE, NEVER_RECORDED, RECORDINGS},
    receipt::{compute_sha256, OracleReceipt},
};
use std::{fs, path::Path, process::Command};

fn receipt(of: &Recording) -> OracleReceipt {
    let read = OracleReceipt::from_file(of.path());
    read.unwrap_or_else(|why| panic!("no recording {}: {why}", of.name))
}
/// Whoever changes a recorded program, or its source, has to have it recorded again.
#[test]
fn every_recording_is_of_the_program_we_keep() {
    let wrong: Vec<_> = RECORDINGS
        .iter()
        .filter_map(|one| one.check(&receipt(one)).err())
        .collect();
    assert_eq!(wrong, [""; 0]);
}
/// There is no file that nobody checks, and no program without a recording, unless `NEVER_RECORDED` has the reason.
#[test]
fn every_program_is_recorded() {
    let names = |mut all: Vec<String>| {
        all.sort();
        all
    };
    let there = fs::read_dir(root().join("tests/oracle/receipts")).expect("the recordings");
    let there = there.map(|file| file.expect("a recording").path());
    let there = there.filter(|path| path.extension().is_some_and(|its| its == "json"));
    let there = there.map(|path| path.file_stem().unwrap().to_string_lossy().into_owned());
    let wanted = RECORDINGS.iter().map(|one| one.name.to_string());
    assert_eq!(names(there.collect()), names(wanted.collect()));
    for one in ALL.iter().filter(|one| one.kind == Kind::Program) {
        let recorded = RECORDINGS.iter().any(|its| its.kept.file == one.file);
        let never = NEVER_RECORDED.iter().any(|(its, _)| its.file == one.file);
        assert!(recorded || never, "nobody recorded {}", one.file);
        assert!(
            !(recorded && never),
            "{} is recorded, and never can be",
            one.file
        );
    }
}
#[test]
fn a_recording_of_something_else_is_refused() {
    let hello = RECORDINGS.iter().find(|one| one.name == "hello_console");
    let hello = hello.expect("the first program");
    let good = receipt(hello);
    hello.check(&good).expect("what we have");
    let refused = |change: fn(&mut OracleReceipt)| {
        let mut other = good.clone();
        change(&mut other);
        hello
            .check(&other)
            .expect_err("a recording of another program passes")
    };
    let why = refused(|its| its.metadata.binary_hash_sha256 = compute_sha256(b"another"));
    assert!(why.contains("Windows ran another"), "{why}");
    let why = refused(|its| its.metadata.source_hash_sha256 = Some(compute_sha256(b"another")));
    assert!(why.contains("another source"), "{why}");
    let why = refused(|its| its.execution.command.push("fault".into()));
    assert!(why.contains("it ran as"), "{why}");
}
/// The tool that records looks at the list before it does anything, so also before it only says what it would do.
#[test]
fn only_a_program_of_the_list_is_recorded() {
    let says = |file: &Path| {
        let mut tool = Command::new(env!("CARGO_BIN_EXE_carrick-oracle-capture"));
        tool.arg("--dry-run").arg("--binary").arg(file);
        let its = tool.output().expect("it starts");
        let err = String::from_utf8_lossy(&its.stderr).into_owned();
        (its.status.success(), err)
    };
    let (good, why) = says(&HELLO_CONSOLE.path());
    assert!(good, "{why}");
    // The same name, and one byte more.
    let other = Path::new(env!("CARGO_TARGET_TMPDIR")).join(HELLO_CONSOLE.file);
    let mut bytes = HELLO_CONSOLE.read();
    bytes.push(0);
    fs::write(&other, bytes).expect("another program");
    let (taken, why) = says(&other);
    assert!(!taken, "a program that nobody knows would be recorded");
    assert!(why.contains("isn't a program that the list means"), "{why}");
}

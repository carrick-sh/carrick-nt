//! The kept programs are what their sources make, and what real Windows has run.
use carrick_conformance_nt::{
    programs::{root, Kind, Recording, Sources, ALL, NEVER_RECORDED, RECORDINGS},
    receipt::{compute_sha256, OracleReceipt},
};
use std::fs::{self, TryLockError};

/// Another build of the same source gives the same file, to the last byte, wherever it is made.
#[test]
fn the_kept_programs_are_what_their_sources_make() {
    let other = ALL
        .iter()
        .filter(|one| one.build().expect("it builds") != one.read());
    let other: Vec<_> = other.map(|one| one.file).collect();
    assert_eq!(
        other, [""; 0],
        "these differ. If you have changed a source, run `cargo xtask programs`"
    );
}

/// The folder doesn't count, nor how long its name is. Somebody else's is always another one.
#[test]
fn another_folder_makes_the_same_files() {
    let sources = Sources::copied_to("a-folder-with-another-name").expect("a copy");
    // One is enough. To build all the others takes minutes, and more with each new program.
    let other = ALL
        .iter()
        .find(|one| one.build_from(&sources).expect("it builds") != one.build().expect("here too"));
    let other = other.map(|one| one.file);
    assert_eq!(other, None, "another folder makes others of these");
}

/// Whoever has a copy keeps it until they are done, also from another test run.
#[test]
fn a_copy_has_one_user() {
    const NAME: &str = "a-copy-for-one";
    let sources = Sources::copied_to(NAME).expect("a copy");
    let other = Sources::lock_of(NAME).expect("its lock");
    let is_held = matches!(other.try_lock(), Err(TryLockError::WouldBlock));
    assert!(is_held, "somebody else could take it away");
    drop(sources);
    other.lock().expect("nobody has it any more");
}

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

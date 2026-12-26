//! The kept programs are what their sources make, and what real Windows has run.
use carrick_conformance_nt::{
    programs::{root, Kept, ALL},
    receipt::{compute_sha256, OracleReceipt},
};
use std::fs;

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

/// Every recording that there is, and the kept program with its name.
fn recorded() -> Vec<(Kept, OracleReceipt)> {
    let all = fs::read_dir(root().join("tests/oracle/receipts")).expect("the recordings");
    let all = all.map(|file| file.expect("a recording").path());
    let all: Vec<_> = all
        .filter(|path| path.extension().is_some_and(|its| its == "json"))
        .map(|path| {
            let name = path.with_extension("exe");
            let kept = ALL.iter().find(|one| name.ends_with(one.file));
            let kept = *kept.unwrap_or_else(|| panic!("nobody keeps {}", name.display()));
            (kept, OracleReceipt::from_file(&path).expect("it reads"))
        })
        .collect();
    assert!(!all.is_empty(), "nothing is recorded");
    all
}
/// Whoever changes the source of a recorded program has to have it recorded again.
#[test]
fn the_recorded_source_is_the_one_we_build() {
    for (kept, recording) in recorded() {
        let source = fs::read(kept.source()).expect("its source");
        assert_eq!(
            recording.metadata.source_hash_sha256.as_deref(),
            Some(&*compute_sha256(&source)),
            "Windows ran another {}",
            kept.file
        );
    }
}
/// The recordings of October 2026 are of builds that nobody has kept. Those had the time of their build in them, so nobody can make
/// them again either.
#[test]
#[ignore = "real Windows has not run the kept programs yet: the director records them again"]
fn the_recorded_program_is_the_one_we_keep() {
    for (kept, recording) in recorded() {
        assert_eq!(
            recording.metadata.binary_hash_sha256,
            compute_sha256(&kept.read()),
            "Windows ran another {}",
            kept.file
        );
    }
}

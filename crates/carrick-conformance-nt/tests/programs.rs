//! The kept programs are what their sources make, and what real Windows has run.
use carrick_conformance_nt::{
    programs::{root, ALL, ECHO_CMDLINE_ENV, HELLO_CONSOLE},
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

fn recorded() -> [(&'static str, OracleReceipt); 2] {
    ["hello_console", "echo_cmdline_env"].map(|name| {
        let file = root()
            .join("tests/oracle/receipts")
            .join(format!("{name}.json"));
        let text = fs::read_to_string(file).expect("a recording");
        (name, OracleReceipt::from_json_str(&text).expect("it reads"))
    })
}
/// Whoever changes the source of a recorded program has to have it recorded again.
#[test]
fn the_recorded_source_is_the_one_we_build() {
    for ((name, recording), kept) in recorded().iter().zip([HELLO_CONSOLE, ECHO_CMDLINE_ENV]) {
        let source = fs::read(kept.source()).expect("its source");
        assert_eq!(
            recording.metadata.source_hash_sha256.as_deref(),
            Some(&*compute_sha256(&source)),
            "Windows ran another {name}"
        );
    }
}
/// The recordings of October 2026 are of builds that nobody has kept. Those had the time of their build in them, so nobody can make
/// them again either.
#[test]
#[ignore = "real Windows has not run the kept programs yet: the director records them again"]
fn the_recorded_program_is_the_one_we_keep() {
    for ((name, recording), kept) in recorded().iter().zip([HELLO_CONSOLE, ECHO_CMDLINE_ENV]) {
        assert_eq!(
            recording.metadata.binary_hash_sha256,
            compute_sha256(&kept.read()),
            "Windows ran another {name}"
        );
    }
}

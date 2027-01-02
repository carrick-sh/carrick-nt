//! The kept programs are what real Windows has run.
use carrick_conformance_nt::{
    programs::{
        root, Kind, Recording, ALL, BY_THE_ADMINISTRATOR, FILE_LINKS, HELLO_CONSOLE,
        NEVER_RECORDED, RECORDINGS,
    },
    receipt::{compute_sha256, OracleReceipt, User},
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
/// Each program has one user who starts it on Windows. A recording by the other one is refused, and one that says nothing is by
/// `ContainerUser`.
#[test]
fn a_recording_says_who_started_it() {
    let hello = RECORDINGS.iter().find(|one| one.name == "hello_console");
    let hello = hello.expect("the first program");
    // Nobody has to have recorded this one: it gets another program's answer with its own hashes.
    let links = RECORDINGS.iter().find(|one| one.name == "file_links");
    let links = links.expect("the program that makes links");
    let of = |one: &Recording, user| {
        let mut its = receipt(hello);
        its.metadata.binary_hash_sha256 = one.kept.hash().to_string();
        let source = fs::read(one.kept.source()).expect("its source");
        its.metadata.source_hash_sha256 = Some(compute_sha256(&source));
        its.execution.command = vec![one.kept.file.into()];
        its.metadata.oracle_host.user = user;
        its
    };
    let (user, administrator) = (User::ContainerUser, User::ContainerAdministrator);
    for good in [None, Some(user)] {
        hello.check(&of(hello, good)).expect("its own user");
        let why = links.check(&of(links, good));
        let why = why.expect_err("a recording by the wrong user passes");
        assert!(why.contains("ContainerUser started it"), "{why}");
    }
    let good = of(links, Some(administrator));
    links.check(&good).expect("its own user");
    let why = hello.check(&of(hello, Some(administrator)));
    let why = why.expect_err("a recording by the wrong user passes");
    assert!(why.contains("ContainerAdministrator started it"), "{why}");

    // What is written is read again, and a third user is nobody we know.
    let text = good.to_json_string_pretty().expect("JSON");
    assert_eq!(OracleReceipt::from_json_str(&text).expect("it"), good);
    let other = text.replace("\"ContainerAdministrator\"", "\"SYSTEM\"");
    assert_ne!(other, text);
    OracleReceipt::from_json_str(&other).expect_err("an unknown user");

    let others: Vec<_> = BY_THE_ADMINISTRATOR
        .iter()
        .map(|(its, _)| its.file)
        .collect();
    assert_eq!(
        others,
        [FILE_LINKS.file],
        "who else needs the administrator?"
    );
}
/// Older recordings don't say who started the program. That is read as `ContainerUser`, and never written into them.
#[test]
fn nobody_adds_a_user_to_an_old_recording() {
    let user = |text: &str| {
        let its: serde_json::Value = serde_json::from_str(text).expect("JSON");
        its["metadata"]["oracle_host"].get("user").cloned()
    };
    for one in RECORDINGS.iter().filter(|one| one.path().exists()) {
        let text = fs::read_to_string(one.path()).expect("a recording");
        let again = receipt(one).to_json_string_pretty().expect("JSON");
        assert_eq!(user(&text), user(&again), "{}", one.name);
    }
}
/// Whoever records a program needn't know who has to start it: the tool does.
#[test]
fn the_tool_says_who_starts_a_program() {
    for (kept, flag) in [
        (HELLO_CONSOLE, "-User ContainerUser"),
        (FILE_LINKS, "-User ContainerAdministrator"),
    ] {
        let mut tool = Command::new(env!("CARGO_BIN_EXE_carrick-oracle-capture"));
        tool.arg("--dry-run").arg("--binary").arg(kept.path());
        let its = tool.output().expect("it starts");
        let plan = String::from_utf8_lossy(&its.stdout);
        assert!(plan.contains(flag), "{}: {plan}", kept.file);
    }
}
/// The tool that records asks for the hash before it does anything, so also before it only says what it would do.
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
    assert!(why.contains("isn't a program whose hash Git has"), "{why}");
}

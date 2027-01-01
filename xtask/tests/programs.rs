//! `cargo xtask programs --check`, in a copy of this repository in which one thing is wrong.
use carrick_built_files::{Folder, Said};
use carrick_nt_programs::{root, Sources};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

/// The command, for the checkout in this folder.
fn command(folder: &Path, file: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command.args(["programs", "--check", file]);
    // Cargo says this to a program that it starts, and so it says which checkout is meant.
    command.env("CARGO_MANIFEST_DIR", folder.join("xtask"));
    command
}
fn into_folder(folder: &Path, into: &Path) -> Output {
    let mut command = command(folder, HELLO);
    command.arg("--into").arg(into);
    command.output().expect("it starts")
}
/// Runs it in this folder, for one small program.
fn check(folder: &Path, file: &str, more: &[(&str, &str)]) -> Output {
    let mut command = command(folder, file);
    command.envs(more.iter().copied());
    command.output().expect("it starts")
}
fn said(its: &Output) -> String {
    let [out, err] = [&its.stdout, &its.stderr].map(|its| String::from_utf8_lossy(its));
    format!("{out}{err}")
}
fn change(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).expect("a file to change");
    assert!(text.contains(from), "{from:?} isn't in {}", path.display());
    fs::write(path, text.replacen(from, to, 1)).expect("it can be changed");
}
const HELLO: &str = "hello_console.exe";
const HELLO_SOURCE: &str = "crates/carrick-conformance-nt/fixtures/hello_console/src/main.rs";

#[test]
fn a_changed_source_needs_a_new_hash() {
    let copy = Sources::copied_to("a-changed-source").expect("a copy");
    let good = check(copy.folder(), HELLO, &[]);
    assert!(good.status.success(), "before the change: {}", said(&good));
    change(
        &copy.folder().join(HELLO_SOURCE),
        "b\"Hello, ",
        "b\"Hullo, ",
    );
    let its = check(copy.folder(), HELLO, &[]);
    assert!(
        !its.status.success(),
        "a changed source passes with its old hash"
    );
    let says = said(&its);
    assert!(
        says.contains("hello_console.exe: its source makes "),
        "{says}"
    );
    assert!(says.contains("run `cargo xtask programs`"), "{says}");
}
#[test]
fn a_changed_hash_needs_a_changed_source() {
    let copy = Sources::copied_to("a-changed-hash").expect("a copy");
    let list = copy.folder().join("programs/sums/hello_console.exe.sha256");
    let text = fs::read_to_string(&list).expect("its hash");
    let line = text
        .lines()
        .find(|line| line.ends_with(HELLO))
        .expect("its line");
    let digit = if line.starts_with('0') { "1" } else { "0" };
    change(&list, line, &format!("{digit}{}", &line[1..]));
    let before = fs::read(&list).expect("the list");
    let its = check(copy.folder(), HELLO, &[]);
    assert!(
        !its.status.success(),
        "a changed hash passes with its old source"
    );
    let says = said(&its);
    assert!(
        says.contains("hello_console.exe: its source makes "),
        "{says}"
    );
    assert_eq!(fs::read(&list).expect("the list"), before, "it was written");
}
/// Cargo gives a part another name if somebody's compiler has a wrapper, even one that does nothing. `text_flags.exe` comes out otherwise then.
///
/// It's built in a copy. Cargo takes the two for different files, and puts both in one place. Afterwards it says that the first is ready, and what lies
/// there is the second. That mustn't happen where the kept programs are built.
#[cfg(unix)]
#[test]
fn a_wrapper_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let copy = Sources::copied_to("a-wrapper").expect("a copy");
    let wrapper = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wrapper");
    fs::write(&wrapper, "#!/bin/sh\nexec \"$@\"\n").expect("a wrapper");
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).expect("it can run");
    let wrapper = wrapper.to_str().expect("a plain path");
    let its = check(
        copy.folder(),
        "text_flags.exe",
        &[("RUSTC_WORKSPACE_WRAPPER", wrapper)],
    );
    let says = said(&its);
    assert!(
        its.status.success(),
        "with a wrapper it's another file: {says}"
    );
    drop(copy);
    let copy = Sources::copied_to("a-wrapper").expect("a copy");
    let theirs = [
        ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "1"),
        ("RUSTFLAGS", "-Cdebuginfo=2"),
    ];
    let its = check(copy.folder(), "text_flags.exe", &theirs);
    let says = said(&its);
    assert!(
        its.status.success(),
        "with somebody's settings it's another file: {says}"
    );
}
/// GitHub's other jobs get what was built, and not what lay in `programs/`.
#[test]
fn what_was_built_can_go_elsewhere() {
    let copy = Sources::copied_to("goes-elsewhere").expect("a copy");
    let programs = copy.folder().join("programs");
    let good = fs::read(programs.join(HELLO)).expect("the kept program");
    // It isn't there, as in a fresh checkout without built files.
    fs::remove_file(programs.join(HELLO)).expect("it goes");
    let into = copy.folder().join("built");
    let its = into_folder(copy.folder(), &into);
    assert!(its.status.success(), "{}", said(&its));
    let names = fs::read_dir(&into).expect("a folder");
    let mut names: Vec<_> = names.map(|one| one.expect("a file").file_name()).collect();
    names.sort();
    assert_eq!(
        names,
        ["SHA256SUMS", HELLO],
        "only what was built, and its list"
    );
    assert_eq!(fs::read(into.join(HELLO)).expect("the program"), good);
    assert!(!programs.join(HELLO).exists(), "it only looks there");
    fs::remove_dir_all(&into).expect("it goes");
    change(
        &copy.folder().join(HELLO_SOURCE),
        "b\"Hello, ",
        "b\"Hullo, ",
    );
    let its = into_folder(copy.folder(), &into);
    assert!(!its.status.success(), "a wrong file goes on");
    assert!(!into.exists(), "it was put there all the same");
}
/// Git has no hash of a library. So whoever builds it says what it is, and from which sources.
#[test]
fn a_library_goes_with_its_list_and_its_sources() {
    const LIBRARY: &str = "crypt32.dll";
    const SOURCE: &str = "crates/carrick-crypt32/src/lib.rs";
    let copy = Sources::copied_to("a-library").expect("a copy");
    let good = check(copy.folder(), LIBRARY, &[]);
    assert!(good.status.success(), "before the change: {}", said(&good));
    let source = copy.folder().join(SOURCE);
    let text = fs::read_to_string(&source).expect("its source");
    fs::write(&source, format!("{text}\n#[unsafe(no_mangle)]\npub extern \"system\" fn OneMore() -> u32 {{\n    7\n}}\n"))
        .expect("another source");
    // Here somebody has the old one.
    let its = check(copy.folder(), LIBRARY, &[]);
    assert!(
        !its.status.success(),
        "an old library is as its source makes it"
    );
    // A job builds the first one of its run.
    let into = copy.folder().join("built");
    let mut first = command(copy.folder(), LIBRARY);
    let its = first.arg("--into").arg(&into).output().expect("it starts");
    assert!(its.status.success(), "{}", said(&its));
    let there = Folder::at(&into);
    there
        .read(LIBRARY, Said::ByTheBuild)
        .expect("its own list means it");
    let made_of = there.made_of(LIBRARY).expect("its sources");
    for file in [SOURCE, "crates/carrick-crypt32/Cargo.toml", "Cargo.lock"] {
        assert!(made_of.files().any(|one| one == file), "{file} counts too");
    }
    assert_eq!(made_of.changed(copy.folder()), None);
    assert_eq!(made_of.changed(&root()).as_deref(), Some(SOURCE));
}
#[test]
fn an_unknown_name_is_refused() {
    let its = check(&root(), "nobody.exe", &[]);
    assert!(!its.status.success());
    assert!(said(&its).contains("nothing makes nobody.exe"));
}

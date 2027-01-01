//! The list by itself: how it's written, and what a file has to do with its line.
use carrick_built_files::{
    Against, Folder, Hash, LIST, List, Made, MadeOf, SUMS, Said, Which, has_target, may_keep,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// `sha256sum` says this of a file with nothing in it, and of one with `abc`.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn made(name: &str, bytes: &[u8]) -> Made {
    Made {
        name: name.into(),
        said: Said::InGit,
        bytes: bytes.into(),
    }
}
/// An empty folder of this test's own.
fn folder(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if path.exists() {
        fs::remove_dir_all(&path).expect("the one from the last time goes");
    }
    fs::create_dir_all(&path).expect("a folder");
    path
}

#[test]
fn a_list_reads_as_it_was_written() {
    let text = format!("{ABC}  a.exe\n{EMPTY}  b.dll\n");
    let list: List = text.parse().expect("a good list");
    assert_eq!(list.hash_of("a.exe"), Some(Hash::of(b"abc")));
    assert_eq!(list.hash_of("b.dll"), Some(Hash::of(b"")));
    assert_eq!(list.hash_of("c.exe"), None);
    assert_eq!(list.to_string(), text);
}
#[test]
fn a_line_that_is_no_line_is_refused() {
    let [short, long] = [&ABC[1..], &format!("{ABC}0")];
    let large = ABC.to_uppercase();
    for line in [
        format!("{ABC} one-space"),
        format!("{ABC}  "),
        format!("{ABC}  ../elsewhere"),
        format!("{ABC}  a/b"),
        format!("{ABC}  /a"),
        format!("{short}  a"),
        format!("{long}  a"),
        format!("{large}  a"),
        format!("{ABC}  a\n{EMPTY}  a"),
        "a".into(),
        String::from("\n"),
    ] {
        assert!(line.parse::<List>().is_err(), "{line:?} was taken");
    }
}
#[test]
fn only_what_is_new_is_written() {
    let path = folder("only_what_is_new_is_written");
    let its = Folder::at(&path);
    let two = [made("a", b"abc"), made("b", b"")];
    let new = its.keep(&two, Which::All).expect("it's kept");
    assert_eq!(new, [format!("{ABC}  a"), format!("{EMPTY}  b")]);
    // Nobody can write to these any more, and nobody has to.
    for name in ["a", "b", LIST] {
        let mut rights = fs::metadata(path.join(name)).expect("it").permissions();
        rights.set_readonly(true);
        fs::set_permissions(path.join(name), rights).expect("read only");
    }
    let before = |name| fs::metadata(path.join(name)).and_then(|its| its.modified());
    let then = ["a", "b", LIST].map(|name| before(name).expect("a time"));
    assert_eq!(its.keep(&two, Which::All).expect("again"), [""; 0]);
    let now = ["a", "b", LIST].map(|name| before(name).expect("a time"));
    assert_eq!(then, now, "a file that was right was written again");
}
#[test]
fn some_files_leave_the_other_lines_alone() {
    let its = Folder::at(folder("some_files_leave_the_other_lines_alone"));
    let two = [made("a", b"abc"), made("b", b"")];
    its.keep(&two, Which::All).expect("both");
    let other = [made("b", b"abc")];
    assert_eq!(
        its.check(&other, Which::Some, Against::TheLastBuild)
            .expect("a list")
            .len(),
        1
    );
    assert_eq!(
        its.keep(&other, Which::Some).expect("one"),
        [format!("{ABC}  b")]
    );
    assert_eq!(
        its.check(&other, Which::Some, Against::TheLastBuild)
            .expect("a list"),
        [""; 0]
    );
    let list = its.list().expect("a list");
    assert_eq!(list.names().collect::<Vec<_>>(), ["a", "b"]);
}
/// A file without a line, and a line without a file.
#[test]
fn whatever_only_one_side_has_is_named() {
    let its = Folder::at(folder("whatever_only_one_side_has_is_named"));
    its.keep(&[made("old", b"")], Which::All).expect("one");
    let wrong = its
        .check(&[made("new", b"")], Which::All, Against::TheLastBuild)
        .expect("a list");
    assert_eq!(wrong.len(), 2, "{wrong:?}");
    assert!(wrong[0].starts_with("new: nobody has its hash"));
    assert!(wrong[1].starts_with("old: there is a hash"));
}
#[test]
fn only_one_kind_of_machine_writes_the_list() {
    assert_eq!(may_keep("linux", "x86_64"), Ok(()));
    for (os, cpu) in [
        ("linux", "aarch64"),
        ("macos", "aarch64"),
        ("macos", "x86_64"),
    ] {
        assert!(may_keep(os, cpu).is_err(), "{os} on {cpu}");
    }
}
#[test]
fn an_old_file_is_refused() {
    let path = folder("an_old_file_is_refused");
    let its = Folder::at(&path);
    its.keep(&[made("a", b"abc")], Which::All).expect("one");
    assert_eq!(
        its.read("a", Said::InGit).expect("it's the right one"),
        b"abc"
    );
    fs::write(path.join("a"), b"abd").expect("another one");
    let why = its
        .read("a", Said::InGit)
        .expect_err("a file from another branch was read");
    assert!(why.ends_with("a isn't the file that is meant"), "{why}");
    // Without a line, nobody knows which one is meant.
    fs::write(path.join("b"), b"").expect("one without a line");
    let why = its.read("b", Said::InGit).expect_err("nobody knows it");
    assert!(why.starts_with("no hash at "), "{why}");
    fs::remove_file(path.join("a")).expect("it goes");
    let why = its.read("a", Said::InGit).expect_err("it has gone");
    assert!(why.starts_with("no "), "{why}");
}

/// What changes with every branch has no hash in Git. It's compared with the last build, and the first one goes elsewhere, with a list of its own.
#[test]
fn a_library_has_no_hash_in_git() {
    let path = folder("a_library_has_no_hash_in_git");
    let its = Folder::at(path.join("here"));
    fs::create_dir(path.join("here")).expect("a folder");
    let library = |bytes: &[u8]| Made {
        said: Said::ByTheBuild,
        ..made("b.dll", bytes)
    };
    its.keep(&[made("a", b"abc"), library(b"")], Which::All)
        .expect("both");
    let sums = its.sums().expect("what Git has");
    assert_eq!(
        sums.names().collect::<Vec<_>>(),
        ["a"],
        "two branches would change it"
    );
    let other = [made("a", b"abc"), library(b"other")];
    let check = |against| its.check(&other, Which::All, against).expect("a list");
    assert_eq!(check(Against::Nothing), [""; 0]);
    let wrong = check(Against::TheLastBuild);
    assert!(
        wrong.len() == 1 && wrong[0].starts_with("b.dll: its source makes "),
        "{wrong:?}"
    );
    let there = Folder::at(path.join("there"));
    there.get(&other).expect("they go there");
    assert!(!path.join("there").join(SUMS).exists(), "Git has those");
    assert_eq!(
        there
            .read("b.dll", Said::ByTheBuild)
            .expect("it's from there"),
        b"other"
    );
    let hash = there.hash_of("a", Said::ByTheBuild);
    assert_eq!(hash, Ok(Hash::of(b"abc")), "the list has all of that build");
    // Somebody takes the line along from an old branch.
    let line = format!("{EMPTY}  b.dll\n");
    fs::write(path.join("here").join(SUMS).join("b.dll.sha256"), line).expect("a line");
    let wrong = its.check(&[library(b"")], Which::Some, Against::TheLastBuild);
    assert_eq!(
        wrong.expect("a list"),
        ["b.dll: its hash doesn't belong into sums"]
    );
}
/// A hash lies in the file of its own name, alone.
#[test]
fn a_hash_has_a_file_of_its_own() {
    let path = folder("a_hash_has_a_file_of_its_own");
    let its = Folder::at(&path);
    its.keep(&[made("a", b"abc"), made("old", b"")], Which::All)
        .expect("both");
    let file = |name: &str| path.join(SUMS).join(name);
    let text = fs::read_to_string(file("a.sha256")).expect("its hash");
    assert_eq!(text, format!("{ABC}  a\n"));
    its.keep(&[made("a", b"abc")], Which::All).expect("one");
    assert!(!file("old.sha256").exists(), "nothing makes it any more");
    for wrong in [
        format!("{ABC}  b\n"),
        format!("{ABC}  a\n{EMPTY}  b\n"),
        String::new(),
    ] {
        fs::write(file("a.sha256"), wrong).expect("a wrong one");
        its.read("a", Said::InGit).expect_err("that isn't its hash");
        its.sums().expect_err("nor for all of them");
    }
}
#[test]
fn a_source_that_changes_is_named() {
    let root = folder("a_source_that_changes_is_named");
    let files = ["a.rs", "b.rs"].map(|name| root.join(name));
    for file in &files {
        fs::write(file, "as it was").expect("a source")
    }
    let made_of = MadeOf::now(&root, files.iter().cloned()).expect("both");
    let again: MadeOf = made_of.to_string().parse().expect("as it was written");
    assert_eq!(again, made_of);
    assert_eq!(again.changed(&root), None);
    fs::write(&files[1], "as it is").expect("a change");
    let changed = again.changed(&root);
    assert_eq!(
        changed.as_deref(),
        Some("b.rs"),
        "nobody hears that a source is another one"
    );
    let none: MadeOf = "".parse().expect("no lines");
    assert!(
        none.changed(&root).is_some(),
        "nobody knows from what it is"
    );
    MadeOf::now(&root, [PathBuf::from("/elsewhere")].into_iter()).expect_err("it isn't ours");
    for line in ["a.rs", &format!("{ABC}  ../a.rs"), &format!("{ABC}  /a.rs")] {
        line.parse::<MadeOf>().expect_err("no source of ours");
    }
}

/// Nobody can have this one: Rust builds nothing for it.
#[test]
fn a_missing_target_is_named() {
    const NEVER: &str = "i686-win7-windows-msvc";
    let toolchain = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rust-toolchain.toml");
    let why = has_target(NEVER, &toolchain).expect_err("nobody can build for it");
    assert!(why.contains("Run: rustup target add"), "{why}");
    assert!(why.contains(NEVER), "{why}");
    has_target("x86_64-unknown-linux-gnu", &toolchain).expect("this very test is for it");
}

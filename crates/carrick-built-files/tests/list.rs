//! The list by itself: how it's written, and what a file has to do with its line.
use carrick_built_files::{Folder, Hash, LIST, List, Made, Which, has_target, may_keep};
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
    assert_eq!(its.check(&other, Which::Some).expect("a list").len(), 1);
    assert_eq!(
        its.keep(&other, Which::Some).expect("one"),
        [format!("{ABC}  b")]
    );
    assert_eq!(its.check(&other, Which::Some).expect("a list"), [""; 0]);
    let list = its.list().expect("a list");
    assert_eq!(list.names().collect::<Vec<_>>(), ["a", "b"]);
}
/// A file without a line, and a line without a file.
#[test]
fn whatever_only_one_side_has_is_named() {
    let its = Folder::at(folder("whatever_only_one_side_has_is_named"));
    its.keep(&[made("old", b"")], Which::All).expect("one");
    let wrong = its.check(&[made("new", b"")], Which::All).expect("a list");
    assert_eq!(wrong.len(), 2, "{wrong:?}");
    assert!(wrong[0].starts_with("new: it isn't in the list"));
    assert!(wrong[1].starts_with("old: it's in the list"));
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
    assert_eq!(its.read("a").expect("it's the right one"), b"abc");
    fs::write(path.join("a"), b"abd").expect("another one");
    let why = its
        .read("a")
        .expect_err("a file from another branch was read");
    assert!(
        why.ends_with("a isn't the file that the list means"),
        "{why}"
    );
    // Without a line, nobody knows which one is meant.
    fs::write(path.join("b"), b"").expect("one without a line");
    let why = its.read("b").expect_err("nobody knows it");
    assert!(why.starts_with("b isn't in "), "{why}");
    fs::remove_file(path.join("a")).expect("it goes");
    let why = its.read("a").expect_err("it has gone");
    assert!(why.starts_with("no "), "{why}");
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

//! The kept programs are what their sources make, and each has a line in the list.
use carrick_nt_programs::{KERNEL32, Sources, TEXT_FLAGS, every_file, folder};
use std::fs::TryLockError;

/// The files in the folder are those of the list, and each has a source.
#[test]
fn each_file_has_its_line() {
    let list = folder().list().expect("the list");
    let mut names: Vec<_> = every_file().map(|one| one.file).collect();
    names.sort();
    assert_eq!(list.names().collect::<Vec<_>>(), names);
    // Reading one compares it with its line.
    every_file().for_each(|one| drop(one.read()));
}

/// Another build of the same source gives the same file, to the last byte. The folder doesn't count, nor how long its name is. Somebody else's is
/// always another one.
///
/// One program and one library are enough here, but not any two: if the folder gets into the name of a part, only some files come out otherwise. These
/// two do, and `hello_console.exe` doesn't. `cargo xtask programs --check` builds all of them, and so does one job of each run on GitHub.
#[test]
fn another_folder_makes_the_same_files() {
    let sources = Sources::copied_to("a-folder-with-another-name").expect("a copy");
    let mut other = vec![TEXT_FLAGS, KERNEL32];
    other.retain(|one| one.build_from(&sources).expect("it builds") != one.read());
    let other: Vec<_> = other.iter().map(|one| one.file).collect();
    assert_eq!(other, [""; 0], "another folder makes others of these");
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

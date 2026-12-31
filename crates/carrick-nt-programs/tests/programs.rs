//! The kept programs are what their sources make, and each has a line in the list.
use carrick_built_files::{Folder, Hash};
use carrick_nt_programs::{ALL, Sources, every_file, root};
use std::fs::TryLockError;

/// The files in the folder are those of the list, and each has a source.
#[test]
fn each_file_has_its_line() {
    let list = Folder::at(root().join("programs"))
        .list()
        .expect("the list");
    let mut names: Vec<_> = every_file().map(|one| one.file).collect();
    names.sort();
    assert_eq!(list.names().collect::<Vec<_>>(), names);
    let other = every_file().filter(|one| list.hash_of(one.file) != Some(Hash::of(&one.read())));
    assert_eq!(other.map(|one| one.file).collect::<Vec<_>>(), [""; 0]);
}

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

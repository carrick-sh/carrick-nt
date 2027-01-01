//! What the build of this crate says of our libraries.
use carrick_built_files::{Folder, LIST, Made, MadeOf, Said, Which};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[expect(dead_code, reason = "Cargo calls its `main`, and nobody does here")]
#[path = "../build.rs"]
mod build;

/// A repository with one library and its source.
fn with_a_library(name: &str) -> (PathBuf, Folder) {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    for folder in ["programs", "crates"] {
        fs::create_dir_all(root.join(folder)).expect("a folder")
    }
    let source = root.join("crates/one.rs");
    fs::write(&source, "as it was").expect("a source");
    let folder = Folder::at(root.join("programs"));
    let one = Made {
        name: "one.dll".into(),
        said: Said::ByTheBuild,
        bytes: b"new".into(),
    };
    folder.keep(&[one], Which::All).expect("it's kept");
    let made_of = MadeOf::now(&root, [source].into_iter()).expect("its source");
    folder.is_made_of("one.dll", &made_of).expect("a note");
    (root, folder)
}
fn says(root: &Path) -> Result<Vec<String>, String> {
    let all = build::libraries(root, &["one.dll".into()]);
    all.map(|all| all.into_iter().collect())
}
#[test]
fn an_old_library_stops_the_build() {
    let (root, _) = with_a_library("an_old_library_stops_the_build");
    let all = [
        "crates/one.rs",
        "programs/SHA256SUMS",
        "programs/one.dll",
        "programs/one.dll.sources",
    ];
    assert_eq!(says(&root).expect("it's the right one"), all);
    let library = root.join("programs/one.dll");
    fs::write(&library, b"old").expect("an old library");
    let why = says(&root).expect_err("a library from another branch gets in");
    assert!(
        why.contains("one.dll isn't the file that is meant"),
        "{why}"
    );
    fs::remove_file(&library).expect("it goes");
    let why = says(&root).expect_err("it isn't there");
    let says = build::what_to_do(&why);
    for word in ["one.dll", "cargo xtask programs", "Git dependency"] {
        assert!(says.contains(word), "{says}")
    }
}
/// The library is what the last build made, and that was before somebody has changed its source.
#[test]
fn a_changed_source_stops_the_build() {
    let (root, _) = with_a_library("a_changed_source_stops_the_build");
    says(&root).expect("nothing has changed");
    fs::write(root.join("crates/one.rs"), "as it is").expect("a change");
    let why = says(&root).expect_err("a library is older than its source");
    assert!(
        why.contains("crates/one.rs isn't as it was when one.dll was built"),
        "{why}"
    );
    assert!(build::what_to_do(&why).contains("run: cargo xtask programs"));
    fs::remove_file(root.join("crates/one.rs")).expect("it goes");
    says(&root).expect_err("its source has gone");
}
/// Other machines get the list and the sources along with the libraries. Without one of them nobody knows which build it was.
#[test]
fn a_library_without_its_notes_stops_the_build() {
    for note in [LIST, "one.dll.sources"] {
        let (root, _) = with_a_library("a_library_without_its_notes");
        fs::remove_file(root.join("programs").join(note)).expect("it goes");
        let why = says(&root).expect_err("nobody knows which build it was");
        assert!(why.contains(note), "{why}")
    }
}
/// Each library of ours that is compiled in, and nothing else.
#[test]
fn the_build_knows_what_is_compiled_in() {
    let mut names = build::compiled_in(include_str!("../src/libraries.rs"));
    names.sort();
    let ours =
        carrick_conformance_nt::programs::every_file().filter(|one| one.said() == Said::ByTheBuild);
    let mut ours: Vec<_> = ours.map(|one| one.file).collect();
    ours.sort();
    assert_eq!(names, ours)
}

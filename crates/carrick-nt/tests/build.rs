//! What the build of this crate says of our libraries.
use carrick_built_files::{Folder, Made, Which};
use std::{fs, path::Path};

#[expect(dead_code, reason = "Cargo calls its `main`, and nobody does here")]
#[path = "../build.rs"]
mod build;

#[test]
fn an_old_library_stops_the_build() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("an_old_library_stops_the_build");
    fs::create_dir_all(&path).expect("a folder");
    let one = |name: &str| Made {
        name: name.into(),
        bytes: b"new".into(),
    };
    let two = [one("one.dll"), one("one.exe")];
    Folder::at(&path)
        .keep(&two, Which::All)
        .expect("both are kept");
    assert_eq!(
        build::libraries(&path).expect("it's the right one"),
        ["one.dll"]
    );
    // No program is compiled in, so an old one changes nothing.
    fs::write(path.join("one.exe"), b"old").expect("an old program");
    assert_eq!(
        build::libraries(&path).expect("it's still right"),
        ["one.dll"]
    );
    fs::write(path.join("one.dll"), b"old").expect("an old library");
    let why = build::libraries(&path).expect_err("a library from another branch gets in");
    assert!(
        why.contains("one.dll isn't the file that the list means"),
        "{why}"
    );
    fs::remove_file(path.join("one.dll")).expect("it goes");
    let why = build::libraries(&path).expect_err("it isn't there");
    let says = build::what_to_do(&why);
    for word in ["one.dll", "cargo xtask programs", "Git dependency"] {
        assert!(says.contains(word), "{says}")
    }
}

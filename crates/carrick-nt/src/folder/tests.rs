use super::*;

#[test]
fn a_name_is_there_once() {
    let mut files = Folder::default();
    let added = files.file("a/B.txt", b"1".as_slice());
    assert_eq!(added, Ok(()));
    for again in ["a/b.TXT", r"A\B.txt"] {
        let end = files.file(again, b"2".as_slice());
        assert!(
            matches!(end, Err(BadPath::Twice(_))),
            "{again} is there twice"
        );
    }
    let end = files.folder("a/b.txt/c");
    assert_eq!(end, Err(BadPath::NoFolder("b.txt".into())));
    assert!(matches!(
        files.file("A", b"".as_slice()),
        Err(BadPath::Twice(_))
    ));
    // It's one folder, by whatever letters somebody calls it.
    let added = files.file(r"A\c", b"".as_slice());
    assert_eq!(added, Ok(()));
    assert_eq!(
        format!("{files:?}"),
        r#"{"a": Some({"B.txt": None, "c": None})}"#
    );
}
#[test]
fn a_name_is_one_for_windows() {
    let long = "n".repeat(256);
    for name in [
        "", ".", "..", "a.", "a ", "a:b", "a|b", "a\0b", &long, "a//b", "/a",
    ] {
        let end = Folder::default().file(name, b"".as_slice());
        assert!(
            matches!(end, Err(BadPath::Name(_))),
            "a file is called {name:?}"
        );
    }
}
/// A program can't ask for a path that is so deep, and whoever drops or copies the folders goes into each from the one above it.
#[test]
fn a_folder_has_a_deepest_one() {
    let names = |many| vec!["a"; many].join("/");
    let mut files = Folder::default();
    let deepest = names(256);
    assert_eq!(files.folder(&deepest), Ok(()));
    let added = files.file(&format!("{deepest}/b"), b"".as_slice());
    assert_eq!(added, Ok(()));
    for deeper in [257, 10_000] {
        let mut files = Folder::default();
        let end = files.folder(&names(deeper));
        // Whoever finds this wrong has to end without dropping it.
        let files = std::mem::ManuallyDrop::new(files);
        assert_eq!(end, Err(BadPath::TooDeep), "{deeper} folders");
        assert!(files.all.is_empty(), "some of them are there");
    }
}
/// Nobody needs a file of 17 GiB for that.
#[test]
fn too_many_bytes_have_a_limit_with_a_number() {
    let data = 17 << 30;
    let end = head(Sizes {
        data,
        ..Sizes::default()
    });
    let end = end.expect_err("it has an end");
    assert_eq!(
        end.to_string(),
        "a program and its files may have 16 GiB together"
    );
}

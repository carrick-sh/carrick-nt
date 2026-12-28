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

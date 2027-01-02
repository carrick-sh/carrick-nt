use super::*;
use std::{io, num::NonZeroU32};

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
#[test]
fn the_folder_in_memory_begins_empty() {
    let room = Room {
        files: NonZeroU32::MIN,
        bytes: 0,
    };
    for there in ["t/a", "T"] {
        let mut files = Folder::default();
        files.file(there, b"".as_slice()).expect("a name");
        let end = files.in_memory(room);
        assert_eq!(
            end,
            Err(BadPath::Twice("t".into())),
            "somebody has the name"
        );
    }
    let mut files = Folder::default();
    assert_eq!(files.in_memory(room), Ok(()));
    let into = [
        files.file("t/a", b"".as_slice()),
        files.folder(r"T\a\b"),
        files.folder("t"),
    ];
    for (end, called) in into.iter().zip(["t", "T", "t"]) {
        assert_eq!(*end, Err(BadPath::BeginsEmpty(called.into())))
    }
    assert!(matches!(
        files.file("T", b"".as_slice()),
        Err(BadPath::Twice(_))
    ));
    // A program can begin there.
    let below = Folders::from(&files).begins_in(r"C:\T\");
    assert_eq!(below, Some("T".encode_utf16().collect()));
}
/// As `start_rules.json` has it for a program that another one starts.
#[test]
fn a_program_begins_only_in_a_folder() {
    let mut files = Folder::default();
    files
        .file("Sub/inner/x.txt", b"".as_slice())
        .expect("a name");
    files.folder("\u{e4}").expect("a name");
    let deep = vec!["n".repeat(127); 2].join("/");
    files.folder(&deep).expect("a name");
    let folders = Folders::from(&files);
    let deep = format!(r"C:\{}", deep.replace('/', r"\"));
    for (said, below) in [
        (r"C:\", ""),
        (r"\", ""),
        (r"C:\Sub", "Sub"),
        (r"C:\Sub\", "Sub"),
        ("c:/SUB/Inner/", r"SUB\Inner"),
        (r"Sub\.\inner\..\", "Sub"),
        (r"\\?\C:\Sub\", "Sub"),
        ("C:\\\u{c4}", "\u{c4}"),
        (&deep, &deep[3..]),
    ] {
        let below: Vec<u16> = below.encode_utf16().collect();
        assert_eq!(folders.begins_in(said), Some(below), "{said:?}");
    }
    let longer = format!(r"\\?\{deep}\n");
    for said in [
        "",
        " ",
        "nobody",
        r"C:\nobody\Sub",
        r"C:\Sub\inner\x.txt",
        r"C:\Sub\inner\x.txt\",
        r"C:\Sub\in?er",
        r"\\?\C:\Sub/inner",
        r"D:\",
        r"\\server\share",
        "NUL",
        "C:\\Sub\0",
        &longer,
    ] {
        assert_eq!(folders.begins_in(said), None, "{said:?}");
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
/// The first program's file is beside its drive, and mostly it's one of the files there as well. Then both are the same bytes, and nobody needs room for them twice.
#[test]
fn the_first_programs_file_is_there_once() {
    let its = [0x5a; 3 * PAGE];
    let mut files = Folder::default();
    files
        .file("app/a.exe", b"another one".as_slice())
        .expect("a name");
    files.file("app/p.exe", its.as_slice()).expect("a name");
    files
        .file("app/q.exe", b"one more".as_slice())
        .expect("a name");
    let packed = |first: Option<&[u8]>| {
        let mut to = io::Cursor::new(Vec::new());
        pack((b"parts", MayLack::default()), first, &files, &mut to).expect("there is room");
        let all = to.into_inner();
        all.chunks(PAGE)
            .filter(|page| **page == its[..PAGE])
            .count()
    };
    assert_eq!(packed(None), 3);
    let on_its_drive = files.get(&["app"], "p.exe").expect("it's there").1;
    assert_eq!(packed(Some(on_its_drive)), 3, "its bytes are there twice");
    // Somebody else's copy is another file.
    assert_eq!(packed(Some(&its)), 6);
}

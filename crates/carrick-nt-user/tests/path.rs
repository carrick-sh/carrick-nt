//! From what a program says to a whole path. `file_opens.json` has what real Windows says to some of these.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{Spot, Wants, WholePath, names_in, names_no_folder};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
/// The path, and where its last name is, for a program in this folder.
fn whole(said: &str, folder: &str) -> Option<(String, Option<usize>)> {
    let (said, folder) = (units(said), units(folder));
    let path = WholePath::of(&said, &folder)?;
    let mut all: Vec<_> = path.units_backwards().collect();
    all.reverse();
    assert_eq!(all.len(), path.count(), "how long it is");
    Some((String::from_utf16_lossy(&all), path.last_name_at()))
}

#[test]
fn a_whole_path_has_no_points() {
    for (said, folder, its, last) in [
        ("hello.txt", "", r"C:\hello.txt", Some(3)),
        ("hello.txt", r"a\b", r"C:\a\b\hello.txt", Some(7)),
        (r"./FOLDER/../Hello.TXT", "a", r"C:\a\Hello.TXT", Some(5)),
        (r"C:\a\..\b.txt", "x", r"C:\b.txt", Some(3)),
        ("c:/a/./b/", "x", r"c:\a\b\", None),
        (r"C:\..\..\x", "a", r"C:\x", Some(3)),
        (r"..\..\..\x", r"a\b", r"C:\x", Some(3)),
        (r"..\x", r"a\b", r"C:\a\x", Some(5)),
        ("..", r"a\b", r"C:\a", Some(3)),
        ("..", "a", r"C:\", None),
        (".", "", r"C:\", None),
        (".", "a", r"C:\a", Some(3)),
        (r"\x", r"a\b", r"C:\x", Some(3)),
        (r"a\\\b", "", r"C:\a\b", Some(5)),
        (" .", "a", r"C:\a", Some(3)),
        (r" \", "", r"C:\ \", None),
        (r"a\..\..\b\c\..", "x", r"C:\b", Some(3)),
        ("c:x", r"a\b", r"c:\a\b\x", Some(7)),
        ("C:", r"a\b", r"C:\a\b", Some(5)),
        ("d:x", r"a\b", r"d:\x", Some(3)),
        ("hello.txt.", "", r"C:\hello.txt", Some(3)),
        ("hello. . ", "", r"C:\hello", Some(3)),
        (r"a.\b..\c", "", r"C:\a\b..\c", Some(9)),
        (r"a \b", "", r"C:\a \b", Some(6)),
        ("nul", "a", r"\\.\nul", None),
        (r"C:\nul", "a", r"\\.\nul", None),
        (r"C:\nul\x", "a", r"C:\nul\x", Some(7)),
        (r"\\server\share\..\x", "a", r"\\server\share\x", Some(15)),
        ("//server/share", "a", r"\\server\share", None),
        (r"\\.\pipe\x", "a", r"\\.\pipe\x", Some(9)),
    ] {
        let is = whole(said, folder).expect("something was said");
        assert_eq!(is, (its.to_owned(), last), "the whole path of {said}");
    }
    for nothing in ["", " ", "  "] {
        assert_eq!(whole(nothing, "a"), None, "blanks are no name");
    }
}

#[test]
fn a_path_has_a_place_or_an_error() {
    let place = |said: &str| {
        let said = units(said);
        let path = WholePath::of(&said, &[]).expect("something was said");
        path.place().map(|its| match its {
            Spot::Made => None,
            Spot::Said(rest) => Some(String::from_utf16_lossy(rest)),
            Spot::Nothing => Some("the empty device".to_owned()),
        })
    };
    let long = |n: usize| "n".repeat(n);
    for made in [r"C:\a", "a", ".", "C:/", r"a\", "\u{e4}", &long(256)] {
        assert_eq!(place(made), Ok(None), "{made}");
    }
    // The last two are how Go's `os` asks for it in its tests.
    for its in ["nul", r"a\NUL", r"\\.\NUL", "./nul", "//./nul"] {
        let is = Ok(Some("the empty device".to_owned()));
        assert_eq!(place(its), is, "{its} is the empty device");
    }
    let mut cant_be: Vec<_> = r#"<>|"?*"#.chars().map(|its| format!("a{its}b")).collect();
    cant_be.extend(
        [
            "a\tb",
            "a\0b",
            r"a\b:c",
            r"a*\b",
            r"\\?\C:\a*",
            r"\\?\C:\a\\",
            r"\\?\c:\a\\b",
            r"\\?\C:\a/b",
        ]
        .map(str::to_owned),
    );
    for name in cant_be {
        assert_eq!(
            place(&name),
            Err(Win32Error::INVALID_NAME),
            "no file can be called {name}"
        );
    }
    for (said, why) in [
        (r"q:\hello.txt", Win32Error::PATH_NOT_FOUND),
        ("a:b", Win32Error::PATH_NOT_FOUND),
        (r"\\?\D:\a", Win32Error::PATH_NOT_FOUND),
        (&long(257), Win32Error::PATH_NOT_FOUND),
        (r"\\server\share\a", Win32Error::BAD_NETPATH),
        (r"\\.\pipe\a", Win32Error::FILE_NOT_FOUND),
        (r"\\.\nul\a", Win32Error::FILE_NOT_FOUND),
        (r"\\.\pipe\nul", Win32Error::FILE_NOT_FOUND),
    ] {
        assert_eq!(place(said), Err(why), "{said}");
    }
    // Such a path is taken as it is, however long it is.
    let long = long(300);
    for rest in [r"a\..\b", r"a\b\", "a. ", "", &long] {
        assert_eq!(place(&format!(r"\\?\C:\{rest}")), Ok(Some(rest.to_owned())));
    }
}
/// `node_small.json` has one space, and `start_rules.json` no letter at all.
#[test]
fn a_space_names_no_folder() {
    for said in ["", " "] {
        assert!(
            names_no_folder(&units(said)),
            "nobody has named one: {said:?}"
        );
    }
    for said in [".", " a", "a ", r"\ "] {
        assert!(!names_no_folder(&units(said)), "{said:?} is a name");
    }
}
/// `null_device.json`: what `GetFileAttributesW` says, and `GetFileAttributesExW`.
#[test]
fn the_empty_device_says_little_by_its_name() {
    let no = Some(Err(Win32Error::INVALID_PARAMETER));
    for (said, attributes, all) in [
        ("NUL", Some(Ok(0x20)), no),
        (r"C:\NUL", Some(Ok(0x20)), no),
        (r".\NUL", Some(Ok(0x20)), no),
        (r"\\.\NUL", no, no),
        ("//./nul", no, no),
        ("NUL.txt", None, None),
        (r"\\.\pipe\nul", None, None),
    ] {
        let units = units(said);
        let path = WholePath::of(&units, &[]).expect("something was said");
        let its = path.is_the_device(Wants::Attributes);
        assert_eq!(its, attributes, "the attributes of {said}");
        assert_eq!(path.is_the_device(Wants::All), all, "all of it: {said}");
    }
}

#[test]
fn a_path_says_where_its_names_are() {
    let names = |said: &str| {
        let said = units(said);
        let all = names_in(&said).map(|at| String::from_utf16_lossy(&said[at]));
        all.collect::<Vec<_>>().join(" ")
    };
    for (said, its) in [
        (r"W\ONE", "W ONE"),
        ("w/one/", "w one"),
        (r"C:\W\\ONE", "W ONE"),
        ("c:W", "W"),
        (r"\\?\C:\W\ONE", "W ONE"),
        (r"C:\", ""),
        ("", ""),
    ] {
        assert_eq!(names(said), its, "{said}")
    }
    for (said, its) in [
        (r"w\.\ONE", "w ONE"),
        (r"w\..\w\ONE", "w w ONE"),
        (r"w\ONE.", "w"),
        (r"w\ONE ", "w"),
    ] {
        assert_eq!(
            names(said),
            its,
            "{said}: a point is no name, and no end of one"
        )
    }
}

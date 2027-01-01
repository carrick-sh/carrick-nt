//! In which folders a library is looked for that another file names, against what `other_files.exe` and `late_libraries.exe` have heard from Windows.
use carrick_nt_user::{LibraryIn, LooksFor, SaidAs};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
/// What Windows said, line by line.
fn lines(record: &str) -> Vec<String> {
    let its = record
        .split_once("\"stdout_raw\": \"")
        .expect("it says something")
        .1;
    let its = its.split_once("\",\n").expect("it ends").0;
    its.split("\\r\\n").map(Into::into).collect()
}
fn folders(looks: LooksFor, name: &str, path: &str) -> Vec<String> {
    let path = wide(path);
    let all = looks.folders(&wide(name), &path);
    all.map(|its| match its {
        LibraryIn::Listed(its) => String::from_utf16(its).expect("a text"),
        its @ (LibraryIn::Loaded
        | LibraryIn::Programs
        | LibraryIn::System
        | LibraryIn::Windows
        | LibraryIn::Current) => format!("{its:?}"),
    })
    .collect()
}

/// Each case of `other_files.exe`: in which folders the library lies, and the one that Windows takes, and then the same without that one.
#[test]
fn what_a_program_needs_is_looked_for_as_on_windows() {
    let all = lines(include_str!(
        "../../../tests/oracle/receipts/other_files.json"
    ));
    let asked = [
        "a program's library, and a folder to begin in is given",
        "and none is given",
    ];
    // The folder in which the new program begins: the given one, or the one in which its maker is.
    let begins = [
        "the folder that it gives to the new program",
        "the folder in which that one is",
    ];
    for (asked, begins) in asked.into_iter().zip(begins) {
        let from = all
            .iter()
            .position(|line| line == asked)
            .expect("it was asked")
            + 1;
        let here: Vec<_> = all
            .iter()
            .skip(from)
            .take_while(|line| line.starts_with("  "))
            .collect();
        let mut there = vec![];
        let mut cases = 0;
        for line in here {
            if let Some(its) = line.strip_prefix("    the one in ") {
                assert_eq!(
                    takes(&there, begins),
                    Some(its),
                    "{asked}: {there:?}: the one in the"
                );
                there.retain(|folder| *folder != its);
                cases += 1
            } else if line == "    it ends with 0xc0000135" {
                assert_eq!(
                    takes(&there, begins),
                    None,
                    "{asked}: {there:?}: the one in the"
                );
                cases += 1
            } else if line.starts_with("  in all five") {
                there = ALL.to_vec()
            } else {
                let its = line.strip_prefix("  only in ").expect("where it is");
                there = vec![
                    ALL.into_iter()
                        .find(|folder| *folder == its)
                        .expect("a folder"),
                ]
            }
        }
        assert_eq!(cases, 12, "{asked}")
    }
}
const ALL: [&str; 5] = [
    "the new program's own folder",
    "the folder of the one that starts it",
    "the folder in which that one is",
    "the folder that it gives to the new program",
    "the PATH",
];
fn takes(there: &[&'static str], begins: &'static str) -> Option<&'static str> {
    let path = wide("the PATH");
    let mut all = LooksFor::AsForAProgram.folders(&wide("found.dll"), &path);
    all.find_map(|its| {
        let its = match its {
            LibraryIn::Programs => "the new program's own folder",
            LibraryIn::Current => begins,
            LibraryIn::Listed(_) => "the PATH",
            LibraryIn::Loaded | LibraryIn::System | LibraryIn::Windows => return None,
        };
        there.contains(&its).then_some(its)
    })
}
/// The flags of `LoadLibraryExW`. Windows was asked about the first two cases: with a whole path, `d.dll` comes with its neighbour `f.dll` if the flag is there, and not without it.
#[test]
fn what_a_library_needs_is_looked_for_in_order() {
    let all = lines(include_str!(
        "../../../tests/oracle/receipts/late_libraries.json"
    ));
    let at = all
        .iter()
        .position(|line| line == "LoadLibrary, with a whole path")
        .expect("asked");
    assert_eq!(
        all.get(at + 1).map(String::as_str),
        Some("  d.dll: loaded false error 126")
    );
    let usual = ["Programs", "System", "Windows", "Current", "a", "b"];
    let beside = ["Loaded", "System", "Windows", "Current", "a", "b"];
    let cases: [(&str, u32, SaidAs, &[&str]); 9] = [
        ("nothing said of folders", 0, SaidAs::Path, &usual),
        ("beside it", 8, SaidAs::Path, &beside),
        ("beside it, and no folder said", 8, SaidAs::Name, &usual),
        ("only beside it", 0x100, SaidAs::Path, &["Loaded"]),
        (
            "only beside the program",
            0x200,
            SaidAs::Path,
            &["Programs"],
        ),
        ("only a user's own", 0x400, SaidAs::Path, &[]),
        ("only Windows' folder", 0x800, SaidAs::Path, &["System"]),
        (
            "the usual ones",
            0x1000,
            SaidAs::Path,
            &["Programs", "System"],
        ),
        (
            "the usual ones, and beside it",
            0x1100,
            SaidAs::Path,
            &["Loaded", "Programs", "System"],
        ),
    ];
    for (what, flags, said, wanted) in cases {
        let its = folders(LooksFor::of(flags, said), "f.dll", "a;;b");
        assert_eq!(its, wanted, "{what}");
    }
    let looks = LooksFor::of(8, SaidAs::Path);
    assert_eq!(
        folders(looks, "UCRTBASE.dll", "a"),
        ["System"],
        "Windows' own for C"
    );
    for name in [r"sub\f.dll", "sub/f.dll", "C:f.dll"] {
        assert!(folders(looks, name, "a").is_empty(), "{name}")
    }
}

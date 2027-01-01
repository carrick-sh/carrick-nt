//! What a program hears that wants more of a file than to read it.
use carrick_nt_abi::{FileMarks, NtStatus, OpenOptions, Opens, Win32Error};
use carrick_nt_user::{FileAsked, FileDone, Opening, There};

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/open_rules.json");
/// The lines of the program that follow this one, for as long as they belong to it.
fn below(head: &str) -> Vec<String> {
    let (_, from) = RECORDED
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let mut lines = its.split("\\r\\n").skip_while(|line| *line != head);
    lines.next().expect("somebody says so");
    let found = lines.take_while(|line| line.starts_with("  "));
    let found: Vec<String> = found.map(|line| line.trim().to_owned()).collect();
    assert!(!found.is_empty(), "nothing is below `{head}`");
    found
}
fn file(marks: u32) -> Option<There> {
    Some(There::File(FileMarks::of(marks)))
}
const ALL: u32 = 7;
const BACKUP: u32 = 0x0200_0000;

const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;
const NO: Win32Error = Win32Error::ACCESS_DENIED;

/// What a program hears if this is there: the last error, and whether there is a handle.
fn hears(
    (access, how, flags): (u32, u32, u32),
    there: Option<There>,
    asks: impl Fn(FileAsked, FileDone) -> Result<(), NtStatus>,
) -> (bool, Win32Error) {
    let its = Opening::of(access, how, flags).and_then(|wants| {
        let asked = wants.of_a_file(ALL)?;
        let refused =
            |why| wants.is_refused(Win32Error::of(why).expect("each of these is an error"));
        let done = asked.finds(there).map_err(refused)?;
        asks(asked, done).map_err(refused)?;
        Ok(wants.is_done(done))
    });
    match its {
        Ok(also) => (true, also),
        Err(why) => (false, why),
    }
}
/// Every line about `CreateFileW` and its dispositions, as Windows would hear it from a program that may do everything.
#[test]
fn each_way_to_open_has_the_error_of_windows() {
    let mut seen = 0;
    for (before, there) in [
        ("nothing", None),
        ("a file", file(0x20)),
        ("a read-only file", file(0x21)),
        ("a hidden file", file(0x22)),
        ("a file of the system", file(0x24)),
        ("a folder", Some(There::Folder)),
    ] {
        for line in below(&format!("`CreateFileW`, and before it was {before}")) {
            let (what, theirs) = line.split_once(": a handle ").expect("two parts");
            let (theirs, _) = theirs.split_once(';').expect("two parts");
            let words: Vec<&str> = what.split(", ").collect();
            let [how, wants, backup] = words[..] else {
                panic!("nobody knows `{what}`")
            };
            let how = match how {
                "CREATE_NEW" => 1,
                "CREATE_ALWAYS" => 2,
                "OPEN_EXISTING" => 3,
                "OPEN_ALWAYS" => 4,
                "TRUNCATE_EXISTING" => 5,
                number => number.parse().expect("a number"),
            };
            let access = if wants == "to read" { READ } else { WRITE };
            let flags = if backup == "with backup" { BACKUP } else { 0 };
            let (has, error) = hears((access, how, flags), there, |_, _| Ok(()));
            let ours = format!("{has}, error {}", error.as_u32());
            assert_eq!(ours, theirs, "{before}: {what}");
            seen += 1
        }
    }
    assert!(seen > 0)
}
#[test]
fn a_new_file_has_to_have_the_marks_of_the_old_one() {
    for line in below("the marks that a program says, with CREATE_ALWAYS") {
        let (before, rest) = line.split_once(", ").expect("two parts");
        let (marks, rest) = rest.split_once(": ").expect("two parts");
        let (theirs, _) = rest.split_once(';').expect("two parts");
        let there = match before {
            "nothing" => None,
            "a file" => file(0x20),
            "a read-only file" => file(0x21),
            "a hidden file" => file(0x22),
            "a file of the system" => file(0x24),
            "a folder" => Some(There::Folder),
            _ => panic!("nobody knows `{before}`"),
        };
        let marks = match marks {
            "read-only" => 1,
            "hidden" => 2,
            "of the system" => 4,
            "both" => 6,
            _ => panic!("nobody knows `{marks}`"),
        };
        let (has, error) = hears((WRITE, 2, marks), there, |_, _| Ok(()));
        let error = if has { 0 } else { error.as_u32() };
        assert_eq!(error.to_string(), theirs, "{line}")
    }
}
/// Nobody can write yet. Whoever wants more than to read hears that before anybody asks who shares the file.
#[test]
fn what_a_program_wants_of_a_file() {
    let none = Win32Error::FILE_NOT_FOUND;
    let yes = Ok(Win32Error::NONE);
    for (access, how, flags, there, missing) in [
        (READ, 3, 0, yes, none),
        (0, 3, 0, yes, none),
        (READ, 4, 0, Ok(Win32Error::ALREADY_EXISTS), NO),
        (READ, 1, 0, Err(Win32Error::FILE_EXISTS), NO),
        (READ, 2, 0, Err(NO), NO),
        (WRITE, 5, 0, Err(NO), none),
        (WRITE, 3, 0, Err(NO), none),
        (READ | WRITE, 4, 0, Err(NO), NO),
        (0x1_0000, 3, 0, Err(NO), none),
        (READ, 3, 0x0400_0000, Err(NO), none),
        // Not "all rights": writing is one of them.
        (0x1000_0000, 3, 0, Err(NO), none),
        // `MAXIMUM_ALLOWED`: what there is.
        (0x0200_0000, 3, 0, yes, none),
    ] {
        let only_reads = |asked: FileAsked, done| asked.only_reads(done).map(|_| ());
        let words = format!("nobody can write: {access:#x} {how} {flags:#x}");
        for (before, its) in [(file(0x21), there), (None, Err(missing))] {
            let its = its.map_or_else(|why| (false, why), |also| (true, also));
            assert_eq!(
                hears((access, how, flags), before, only_reads),
                its,
                "{words}"
            )
        }
    }
    for (access, how, flags, why) in [
        (READ, 0, 0, Win32Error::INVALID_PARAMETER),
        (READ, 9, 0, Win32Error::INVALID_PARAMETER),
        (READ, 5, 0, Win32Error::INVALID_PARAMETER),
        (READ, 3, 0x0100_0000, Win32Error::INVALID_FUNCTION),
    ] {
        assert_eq!(Opening::of(access, how, flags), Err(why));
    }
    // It could write, and still hasn't said `GENERIC_WRITE`, as the page wants it.
    let wants = Opening::of(0x2, 5, 0).expect("a way to open");
    assert_eq!(wants.of_a_file(ALL), Err(Win32Error::INVALID_PARAMETER));
}
/// What it says goes to the kernel in two words, and all of it comes out there.
#[test]
fn a_file_is_shared_as_the_program_says() {
    for shares in 0..8 {
        for (how, flags) in [
            (1, 0),
            (2, 6),
            (3, BACKUP),
            (4, 0x4000_0000),
            (3, 0x0400_0000),
        ] {
            let wants = Opening::of(READ, how, flags).expect("a way to open");
            let asked = wants.of_a_file(shares).expect("nothing is wrong");
            let words = if shares == 0 {
                "shared with nobody"
            } else {
                "shared"
            };
            assert_eq!(asked.shares.as_u32(), shares, "{words}: {shares}");
            assert_eq!(
                FileAsked::of_words(asked.words()),
                Ok(asked),
                "{how} {flags:#x}"
            );
            let waits = asked.options.has(OpenOptions::WAITS);
            assert_eq!(waits, flags & 0x4000_0000 == 0, "{flags:#x}");
        }
    }
    let wants = Opening::of(READ, 3, 0).expect("a way to open");
    let nobody_knows = Err(Win32Error::INVALID_PARAMETER);
    assert_eq!(wants.of_a_file(8), nobody_knows, "a share that nobody has");
}
/// It's always there, also for whoever wants a new one (`null_device.json`). For Go's `os/exec` and the tests of its `os`.
#[test]
fn everybody_may_write_to_the_empty_device() {
    for (access, how, flags, its) in [
        (READ, 3, 0x0200_0080, Ok(Win32Error::NONE)),
        (READ | WRITE, 3, 0x80, Ok(Win32Error::NONE)),
        // `os.OpenFile` with `O_CREATE`, and `os.Create`, which looks at the last error then.
        (WRITE, 4, 0x80, Ok(Win32Error::NONE)),
        // For whoever wants an empty one, and `os.OpenFile` with `O_EXCL`.
        (READ | WRITE, 2, 0x80, Ok(Win32Error::NONE)),
        (WRITE, 1, 0x80, Ok(Win32Error::NONE)),
        (WRITE, 5, 0x80, Err(Win32Error::INVALID_FUNCTION)),
        (READ, 3, 0x4000_0000, Err(Win32Error::INVALID_FUNCTION)),
    ] {
        let wants = Opening::of(access, how, flags).expect("a way to open");
        assert_eq!(wants.is_the_device(), its, "{access:#x} {how} {flags:#x}");
        assert_eq!(wants.device.has(Opens::TO_WRITE), access & WRITE != 0);
    }
}
/// Go's `O_APPEND` asks for `FILE_APPEND_DATA` and not for `GENERIC_WRITE`. Whoever wants to delete it or to change its attributes can't write.
#[test]
fn a_handle_writes_if_it_was_opened_for_that() {
    for (access, writes) in [
        (WRITE, true),
        (0x1000_0000, true),
        (0x2, true),
        (0x4, true),
        // What `os.OpenFile` wants with `O_APPEND` and `O_WRONLY`.
        (0x0012_0114, true),
        (READ, false),
        (0x10, false),
        (0x100, false),
        (0x1_0000, false),
        (0x4_0000, false),
        (0x8_0000, false),
    ] {
        let wants = Opening::of(access, 3, 0).expect("a way to open");
        assert_eq!(wants.device.has(Opens::TO_WRITE), writes, "{access:#x}");
        assert_eq!(wants.is_the_device(), Ok(Win32Error::NONE), "{access:#x}");
    }
}

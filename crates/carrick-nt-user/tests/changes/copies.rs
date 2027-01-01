//! The parts `r`, `c`, `o`, `d` and `m` of `copy_rules.exe`, asked on paper: what the programs about opens, deletes and names have left open.
use crate::{
    But, Said, lines,
    paper::{
        ALL, Asks, BACKUP, DELETE, EMPTIED, Handle, NEW, NO_DELETE, NOW, Paper, READ, READ_MARKS,
        Root, THERE, WAIT, WITH_ITS_HANDLE, WRITE, WRITE_MARKS, status,
    },
    say,
};
use carrick_nt_abi::{BasicInfo, FileTime, NtStatus, UserLength};
use carrick_nt_user::changes::{Copies, Sets};
use std::fmt::{self, Display, Formatter};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/copy_rules.json");
const ONE: &str = "one";
const TWO: &str = "two";
const THREE: &str = "three";
const PLACE: &str = "place";
const IN_PLACE: &str = "place\\in";
const COPY: &str = "copy.exe";
const NO_WRITE: u32 = 5;
const NO_READ: u32 = 6;

/// All lines from the one that begins so to the one before this other one.
fn part(from: &str, to: &str) -> Vec<String> {
    let all = lines(RECORDED);
    let at = |text: &str| {
        let mut its = all.iter().enumerate();
        let its = its.find(|(_, line)| line.starts_with(text));
        its.unwrap_or_else(|| panic!("nobody says `{text}`")).0
    };
    all[at(from)..at(to)].to_vec()
}

/// What is under a name before a question.
#[derive(Clone, Copy)]
enum There {
    Nothing,
    Marked(u32),
    Folder,
}
use There::*;
const PLAIN: There = Marked(0x80);
const FIXED: There = Marked(1);
/// When each file was written.
const LONG_AGO: FileTime = FileTime(NOW - 1);
const SETS_NOTHING: BasicInfo = BasicInfo {
    made: FileTime(0),
    read: FileTime(0),
    written: FileTime(0),
    changed: FileTime(0),
    marks: 0,
    unused: 0,
};
fn makes(paper: &Paper, name: &str, what: There) {
    let error = match what {
        Nothing => 0,
        Folder => paper.makes_folder(name),
        Marked(marks) => {
            let its = paper.sure(name, WRITE, ALL, NEW, marks);
            its.writes(5);
            its.is_told(&BasicInfo {
                written: LONG_AGO,
                ..SETS_NOTHING
            })
        }
    };
    assert_eq!(error, 0, "`{name}` can't be made");
}
fn with(one: There, two: There) -> Paper {
    let paper = Paper::default();
    makes(&paper, ONE, one);
    makes(&paper, TWO, two);
    paper
}
struct Hex(NtStatus);
impl Display for Hex {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0.as_u32())
    }
}
fn hex(its: Result<(), NtStatus>) -> Hex {
    Hex(status(its))
}
/// What is under a name now.
fn its(paper: &Paper, name: &str) -> String {
    let its = match paper.tries(name, 0, ALL, THERE, BACKUP) {
        Ok(its) => its,
        Err(error) => return format!("nothing ({error})"),
    };
    let (times, marks) = its.times();
    let written = if times.written == LONG_AGO {
        "long ago"
    } else {
        "now"
    };
    let (len, names) = (its.len(), its.counts().0);
    format!("{len} bytes, marks {marks:#x}, {names} names, written {written}")
}
fn listed(paper: &Paper, name: &str) -> &'static str {
    if paper.is_listed(name) {
        "in the list"
    } else {
        "not in the list (2)"
    }
}
/// The error of an open that isn't used for anything, or 0.
fn error_of(its: Result<Handle, u32>) -> u32 {
    its.err().unwrap_or(0)
}
fn starts(paper: &Paper) -> String {
    match paper.runs(COPY) {
        0 => "it ends with 77".to_owned(),
        error => format!("error {error}"),
    }
}

const BOTH: u32 = READ | WRITE;
const RIGHTS: [(u32, &str); 7] = [
    (READ, "read"),
    (0, "nothing"),
    (WRITE, "write"),
    (BOTH, "read and write"),
    (READ_MARKS, "read marks"),
    (WRITE_MARKS, "write marks"),
    (DELETE, "delete"),
];
fn reads(its: &Handle) -> String {
    match its.reads_on() {
        Ok(Some(letter)) => format!("`{letter}`"),
        Ok(None) => "nothing".to_owned(),
        Err(error) => format!("error {error}"),
    }
}
fn opens_again(out: &mut Said) {
    let paper = with(PLAIN, Nothing);
    let first = paper.holds(ONE, READ, ALL);
    say!(out, "the first one reads {}", reads(&first));
    let second = first.again(READ, ALL, 0);
    let second = second.unwrap_or_else(|error| panic!("no second handle: {error}"));
    say!(
        out,
        "ReOpenFile to read: 0; it reads {}, and the first one then {}",
        reads(&second),
        reads(&first)
    );
    for (one, what) in [(PLAIN, "a file"), (FIXED, "a read-only file")] {
        for (has, first) in [(READ, "reads"), (0, "may do nothing")] {
            say!(out, "{what}, and the first handle {first} and shares all");
            for (rights, to) in RIGHTS {
                let paper = with(one, Nothing);
                let its = paper.holds(ONE, has, ALL);
                let alone = error_of(its.again(rights, 0, 0));
                let how = match its.again(rights, ALL, 0) {
                    Ok(second) => {
                        let (reads, writes) = (reads(&second), second.writes(1));
                        format!("0; it reads {reads}, writes {writes}")
                    }
                    Err(error) => error.to_string(),
                };
                say!(out, "  to {to}: {how}; and if it shares nothing {alone}")
            }
        }
    }
    say!(out, "the first handle reads and shares only reading");
    for (rights, to) in RIGHTS {
        let paper = with(PLAIN, Nothing);
        let its = paper.holds(ONE, READ, 1);
        say!(out, "  to {to}: {}", error_of(its.again(rights, ALL, 0)))
    }
    say!(out, "flags, to read and all is shared");
    for (flags, what) in [
        (0, "none"),
        (BACKUP, "for a backup"),
        (0x4000_0000, "its calls go on"),
        (WITH_ITS_HANDLE, "it goes with its handle"),
        (0x80, "the mark for none"),
        (1, "a mark"),
        (0x0100_0000, "the names of POSIX"),
        (0x0080_0000, "for a session"),
        (0x0020_0000, "the link itself"),
        (0x0010_0000, "nothing is fetched"),
        (0x0040_0000, "a flag without a name"),
    ] {
        let paper = with(PLAIN, Nothing);
        let its = paper.holds(ONE, READ, ALL);
        let error = error_of(its.again(READ, ALL, flags));
        drop(its);
        let one = listed(&paper, ONE);
        say!(out, "  {what}: {error}, and then `one` is {one}")
    }
    let paper = with(PLAIN, Nothing);
    let its = paper.holds(ONE, READ, ALL);
    let error = error_of(its.again(DELETE, ALL, WITH_ITS_HANDLE));
    drop(its);
    let one = listed(&paper, ONE);
    say!(
        out,
        "  to delete, and it goes with its handle: {error}, and then `one` is {one}"
    );
    let paper = with(PLAIN, Folder);
    let file = paper.holds(ONE, READ, ALL);
    say!(
        out,
        "a share that nobody has: {}, a right that nobody has: {}",
        error_of(file.again(READ, 8, 0)),
        error_of(file.again(0x0800_0000, ALL, 0))
    );
    let folder = paper.holds(TWO, READ, ALL);
    let says = |rights, flags| error_of(folder.again(rights, ALL, flags));
    say!(
        out,
        "a folder: {}, for a backup {}, to write marks {}, and that for a backup {}",
        says(READ, 0),
        says(READ, BACKUP),
        says(WRITE_MARKS, 0),
        says(WRITE_MARKS, BACKUP)
    );
    say!(out, "what has become of the name");
    for (class, flags, what) in [
        (13, 1, "it goes with the last handle"),
        (64, 3, "it goes at once"),
    ] {
        let paper = with(PLAIN, Nothing);
        let (its, by) = (paper.holds(ONE, READ, ALL), paper.holds(ONE, DELETE, ALL));
        let said = hex(by.goes(class, flags));
        let going = error_of(its.again(READ, ALL, 0));
        drop(by);
        let gone = error_of(its.again(READ, ALL, 0));
        say!(
            out,
            "  {what}: {said}; again {going}, and with that handle closed {gone}"
        )
    }
    let paper = with(PLAIN, Nothing);
    let its = paper.holds(ONE, READ, ALL);
    let moved = paper.moves(ONE, TWO, 0);
    let again = error_of(its.again(READ, ALL, 0));
    say!(out, "  it has another one: {moved}; again {again}")
}

const HOW: [(Copies, &str); 2] = [
    (Copies::Over, "over it"),
    (Copies::OnlyNew, "only a new one"),
];
fn copies(out: &mut Said) {
    const HIDDEN: There = Marked(2);
    const NO_PLACE: &str = "nowhere\\two";
    let over = |paper: &Paper, from, to| paper.copies(from, to, Copies::Over);
    let paper = with(PLAIN, Nothing);
    let error = paper.copies(ONE, TWO, Copies::OnlyNew);
    say!(
        out,
        "CopyFileW onto nothing: {error}; two is {}",
        its(&paper, TWO)
    );
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (HIDDEN, "a hidden file"),
        (Folder, "a folder"),
        (Nothing, "nothing"),
    ] {
        for (two, onto) in [
            (Nothing, "nothing"),
            (PLAIN, "a file"),
            (FIXED, "a read-only file"),
            (HIDDEN, "a hidden file"),
            (Folder, "a folder"),
        ] {
            say!(out, "{what} onto {onto}");
            for (how, called) in HOW {
                let paper = with(one, two);
                let error = paper.copies(ONE, TWO, how);
                let (one, two) = (its(&paper, ONE), its(&paper, TWO));
                say!(out, "  {called}: {error}; one is {one}; two is {two}")
            }
        }
        let paper = with(one, Nothing);
        say!(
            out,
            "{what} into a folder that isn't there: {}, onto itself {}, and only a new one {}",
            over(&paper, ONE, NO_PLACE),
            over(&paper, ONE, ONE),
            paper.copies(ONE, ONE, Copies::OnlyNew)
        )
    }
    let paper = with(PLAIN, Nothing);
    assert_eq!(paper.links(TWO, ONE), 0, "a second name");
    let error = over(&paper, ONE, TWO);
    say!(
        out,
        "onto its own second name: {error}; one is {}",
        its(&paper, ONE)
    );
    let paper = with(PLAIN, Nothing);
    let long = paper.sure(THREE, WRITE, ALL, NEW, 0x80);
    long.writes(16);
    drop(long);
    let error = over(&paper, ONE, THREE);
    say!(
        out,
        "onto a longer one: {error}; three is {}",
        its(&paper, THREE)
    );
    let paper = with(Nothing, Nothing);
    let empty = paper.sure(ONE, WRITE, ALL, NEW, 0x80);
    empty.is_told(&BasicInfo {
        written: LONG_AGO,
        ..SETS_NOTHING
    });
    drop(empty);
    let error = over(&paper, ONE, TWO);
    say!(
        out,
        "a file without bytes: {error}; two is {}",
        its(&paper, TWO)
    );
    say!(out, "somebody has the first or the second one open");
    for (rights, does) in [
        (READ, "reads"),
        (WRITE, "writes"),
        (READ_MARKS, "only looks at the marks"),
        (DELETE, "may delete"),
    ] {
        for (shares, what) in [
            (ALL, "all"),
            (NO_DELETE, "no deleting"),
            (NO_WRITE, "no writing"),
            (0, "nothing"),
        ] {
            let [first, second] = [ONE, TWO].map(|name| {
                let paper = with(PLAIN, PLAIN);
                let _its = paper.holds(name, rights, shares);
                over(&paper, ONE, TWO)
            });
            say!(
                out,
                "  {does} and shares {what}: the first {first}, the second {second}"
            )
        }
    }
    let paper = with(PLAIN, PLAIN);
    let second = paper.holds(TWO, DELETE, ALL);
    let said = hex(second.goes(13, 1));
    let error = over(&paper, ONE, TWO);
    say!(
        out,
        "onto one that goes with its last handle: {said}, {error}"
    )
}

fn opens(out: &mut Said) {
    let paper = Paper::default();
    makes(&paper, COPY, PLAIN);
    say!(
        out,
        "nobody has the program's file open: {}, as a library {}",
        starts(&paper),
        paper.runs(COPY)
    );
    say!(out, "somebody has the program's file open");
    for (rights, does) in [
        (READ, "reads"),
        (WRITE, "writes"),
        (READ_MARKS, "only looks at the marks"),
        (DELETE, "may delete"),
    ] {
        for (shares, what) in [
            (ALL, "all"),
            (NO_DELETE, "no deleting"),
            (NO_WRITE, "no writing"),
            (NO_READ, "no reading"),
            (0, "nothing"),
        ] {
            let _file = paper.holds(COPY, rights, shares);
            let (program, library) = (starts(&paper), paper.runs(COPY));
            say!(
                out,
                "  {does} and shares {what}: {program}, as a library {library}"
            )
        }
    }
    say!(
        out,
        "somebody has a folder open, and another one lists it, and one lists its name"
    );
    let paper = with(PLAIN, Nothing);
    makes(&paper, PLACE, Folder);
    for (rights, does) in [(READ, "reads"), (0, "may do nothing")] {
        for (shares, what) in [(ALL, "all"), (NO_DELETE, "no deleting"), (0, "nothing")] {
            let _folder = paper.holds(PLACE, rights, shares);
            let inside = match paper.lists(PLACE) {
                Ok(_) => "in the list".to_owned(),
                Err(error) => format!("not in the list ({error})"),
            };
            let its = listed(&paper, PLACE);
            say!(out, "  {does} and shares {what}: {inside}, {its}")
        }
    }
    let list = paper.lists(PLACE);
    assert!(list.is_ok(), "a list");
    let error = error_of(paper.tries(PLACE, READ, 0, THERE, BACKUP));
    let deletes = error_of(paper.tries(PLACE, DELETE, ALL, THERE, BACKUP));
    drop(list);
    say!(
        out,
        "somebody lists a folder, and one comes for it alone {error}, and one to delete it {deletes}"
    );
    say!(
        out,
        "CREATE_ALWAYS by a handle that only reads, beside somebody who reads"
    );
    for (shares, what) in [
        (ALL, "all"),
        (NO_DELETE, "no deleting"),
        (NO_WRITE, "no writing"),
    ] {
        let paper = with(PLAIN, Nothing);
        let _first = paper.holds(ONE, READ, shares);
        let error = error_of(paper.tries(ONE, READ, ALL, EMPTIED, 0));
        let one = its(&paper, ONE);
        say!(out, "  and shares {what}: {error}; one is {one}")
    }
    say!(out, "CREATE_ALWAYS with a mark on a file that hasn't it");
    for (marks, what) in [(2, "hidden"), (1, "read-only")] {
        let paper = with(PLAIN, Nothing);
        let error = error_of(paper.tries(ONE, WRITE, ALL, EMPTIED, marks));
        say!(out, "  {what}: {error}; one is {}", its(&paper, ONE))
    }
}

/// It's called `two` then, beside where it is.
fn to_two() -> Asks<'static> {
    Asks {
        root: Root::None,
        name: TWO,
        class: 65,
        flags: 0,
        len: None,
        room: None,
    }
}
fn goes(out: &mut Said) {
    let paper = with(PLAIN, Nothing);
    let (first, other) = (paper.holds(ONE, DELETE, ALL), paper.holds(ONE, READ, ALL));
    let said = hex(first.goes(64, 3));
    drop(first);
    say!(out, "at once, and closed: {said}, {}", listed(&paper, ONE));
    drop(other);
    say!(
        out,
        "what a handle has said counts, or not, and somebody else has the file open"
    );
    let before: [(&[(u32, u32)], &str); 5] = [
        (&[], "nothing before"),
        (
            &[(64, 3), (13, 0)],
            "at once, and by class 13 that it stays",
        ),
        (
            &[(64, 3), (64, 0)],
            "at once, and by class 64 that it stays",
        ),
        (&[(64, 3)], "at once"),
        (
            &[(13, 1), (64, 0)],
            "that it goes, and by class 64 that it stays",
        ),
    ];
    for (before, what) in before {
        for class in [13, 64] {
            let paper = with(PLAIN, Nothing);
            let (first, other) = (paper.holds(ONE, DELETE, ALL), paper.holds(ONE, READ, ALL));
            let mut statuses = [0; 2];
            for (to, (class, flags)) in statuses.iter_mut().zip(before) {
                *to = status(first.goes(*class, *flags)).as_u32()
            }
            let said = hex(first.goes(class, 1));
            drop(first);
            let is = listed(&paper, ONE);
            drop(other);
            say!(
                out,
                "  {what} ({:#x}, {:#x}), then by class {class} that it goes: {said}; its handle is closed and it's {is}, the other one too and it's {}",
                statuses[0],
                statuses[1],
                listed(&paper, ONE)
            )
        }
    }
    say!(
        out,
        "the name goes, and then something is said by another handle"
    );
    for (class, flags, how) in [(13, 1, "with the last handle"), (64, 3, "at once")] {
        for (then, what) in [
            (10, "another name by class 10"),
            (65, "another name by class 65"),
            (13, "that it stays, by class 13"),
            (64, "that it stays, by class 64"),
        ] {
            let paper = with(PLAIN, Nothing);
            let (first, other) = (paper.holds(ONE, DELETE, ALL), paper.holds(ONE, DELETE, ALL));
            let said = hex(first.goes(class, flags));
            let answer = if then == 10 || then == 65 {
                Hex(other.renames(&Asks {
                    class: then,
                    ..to_two()
                }))
            } else {
                hex(other.goes(then, 0))
            };
            drop((first, other));
            say!(
                out,
                "  {how} ({said}), {what}: {answer}; both are closed and one is {}, two is {}",
                listed(&paper, ONE),
                listed(&paper, TWO)
            )
        }
    }
    say!(out, "flags of class 64 beside that it goes");
    for flags in [0x1, 0x4, 0x8, 0x10, 0x20, 0x8000_0000_u32] {
        let paper = with(PLAIN, Nothing);
        let its = paper.holds(ONE, DELETE, ALL);
        let both = hex(its.goes(64, flags | 1));
        let alone = hex(its.goes(64, flags & !1));
        drop(its);
        say!(
            out,
            "  {flags:#x}: {both}, and without that {alone}; then it's {}",
            listed(&paper, ONE)
        )
    }
    let with_its_handle = BACKUP | WITH_ITS_HANDLE;
    say!(
        out,
        "a file that goes with its handle by a flag of its open"
    );
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
    ] {
        let paper = with(one, Nothing);
        let opened = error_of(paper.tries(ONE, DELETE, ALL, THERE, with_its_handle));
        say!(out, "  {what}: {opened}, and it's {}", listed(&paper, ONE))
    }
    let paper = with(PLAIN, Nothing);
    let first = paper.sure(ONE, DELETE, ALL, THERE, WITH_ITS_HANDLE);
    let marked = paper.sets_marks(ONE, 1);
    drop(first);
    say!(
        out,
        "  it becomes read-only meanwhile: {marked}, and it's {}",
        listed(&paper, ONE)
    );
    let paper = with(Nothing, Nothing);
    makes(&paper, PLACE, Folder);
    let first = paper.sure(PLACE, DELETE, ALL, THERE, with_its_handle);
    let made = error_of(paper.tries(IN_PLACE, WRITE, ALL, NEW, 0));
    drop(first);
    say!(
        out,
        "  a folder gets a file meanwhile: {made}, and it's {}",
        listed(&paper, PLACE)
    );
    say!(
        out,
        "a file is called `one` and `two`, each is open, and `one` goes"
    );
    for (class, flags) in [(13, 1), (64, 1), (64, 3)] {
        let paper = with(PLAIN, Nothing);
        assert_eq!(paper.links(TWO, ONE), 0, "a second name");
        let (first, other) = (paper.holds(ONE, DELETE, ALL), paper.holds(TWO, READ, ALL));
        let said = hex(first.goes(class, flags));
        drop(first);
        let read = other.reads_on().ok().flatten().expect("a byte");
        say!(
            out,
            "  class {class} with {flags}: {said}; its handle is closed and one is {}, two is {}; the other one reads `{read}`",
            listed(&paper, ONE),
            listed(&paper, TWO)
        )
    }
}

/// Replaces `two` by `one`, in the three ways that programs have.
fn replaces(paper: &Paper, way: u32) -> String {
    if way == 0 {
        return paper.moves(ONE, TWO, 1).to_string();
    }
    let its = paper.holds(ONE, DELETE | WAIT, ALL);
    let (class, flags) = if way == 1 { (10, 1) } else { (65, 3) };
    Hex(its.renames(&Asks {
        class,
        flags,
        ..to_two()
    }))
    .to_string()
}
const WAYS: [&str; 3] = ["MoveFileExW", "class 10", "class 65 posix"];
fn mistakes(out: &mut Said) {
    say!(
        out,
        "one file replaces another one that is in the memory of this program, and nobody has it open"
    );
    for (way, how) in (0..).zip(WAYS) {
        let without = replaces(&with(PLAIN, PLAIN), way);
        let paper = with(PLAIN, PLAIN);
        let view = paper.holds(TWO, READ, ALL).is_mapped();
        let is_so = replaces(&paper, way);
        drop(view);
        say!(out, "  {how}: {is_so}, and if it isn't {without}")
    }
    say!(
        out,
        "a folder replaces an empty folder with the mark for reading only"
    );
    for (way, how) in (0..).zip(WAYS) {
        let paper = with(Folder, Folder);
        assert_eq!(paper.sets_marks(TWO, 1), 0, "the mark");
        let is_so = replaces(&paper, way);
        let without = replaces(&with(Folder, Folder), way);
        say!(out, "  {how}: {is_so}, and without the mark {without}")
    }
    let paper = with(PLAIN, PLAIN);
    let (reader, deleter) = (paper.holds(ONE, READ, ALL), paper.holds(ONE, DELETE, ALL));
    say!(
        out,
        "NtSetInformationFile, by which handle: no such class, a class that no file has, one byte too few"
    );
    let lasts = [
        ("it may read", None),
        ("no handle", Some(NtStatus::STATUS_INVALID_HANDLE)),
        ("an event", Some(NtStatus::STATUS_OBJECT_TYPE_MISMATCH)),
    ];
    for (who, no_file) in lasts {
        // The kernel looks for the file between the two halves of the rule.
        let says = |class, len| {
            hex(match no_file {
                None => reader.may_set(class, len),
                Some(why) => Sets::of(class, UserLength::new(len)).and(Err(why)),
            })
        };
        say!(
            out,
            "  {who}: {}, {}, and with class 4 {}, 10 {}, 13 {}, 20 {}, 64 {}, 65 {}",
            says(0, 64),
            says(200, 64),
            says(4, 39),
            says(10, 23),
            says(13, 0),
            says(20, 7),
            says(64, 3),
            says(65, 23)
        );
        say!(
            out,
            "    all the bytes: with class 4 {}, 10 {}, 13 {}, 20 {}, 64 {}, 65 {}",
            says(4, 40),
            says(10, 40),
            says(13, 1),
            says(20, 8),
            says(64, 4),
            says(65, 40)
        )
    }
    say!(
        out,
        "a wrong record of a name, by a handle that may read, and by one that may delete"
    );
    let odd = Some(5);
    for (asks, what) in [
        (
            Asks {
                flags: 0x8000_0000,
                ..to_two()
            },
            "a flag that nobody has",
        ),
        (
            Asks {
                len: odd,
                ..to_two()
            },
            "an odd length",
        ),
        (
            Asks {
                root: Root::Nobodys,
                ..to_two()
            },
            "a root that nobody has",
        ),
        (
            Asks {
                flags: 0x8000_0000,
                len: odd,
                ..to_two()
            },
            "that flag and an odd length",
        ),
        (
            Asks {
                root: Root::Nobodys,
                len: odd,
                ..to_two()
            },
            "that root and an odd length",
        ),
    ] {
        say!(
            out,
            "  {what}: {}, {}",
            Hex(reader.renames(&asks)),
            Hex(deleter.renames(&asks))
        )
    }
    say!(
        out,
        "a flag of class 64 that nobody has, by the one that may read: {}",
        hex(reader.goes(64, 0x8000_0001))
    );
    let marker = paper.holds(ONE, WRITE_MARKS, ALL);
    let wrong = BasicInfo {
        written: FileTime(-3),
        ..SETS_NOTHING
    };
    say!(
        out,
        "a wrong time with class 4: {}, and by a handle that may write marks {}",
        hex(reader.told(&wrong)),
        hex(marker.told(&wrong))
    )
}

#[test]
fn a_handle_opens_its_file_again_as_on_windows() {
    let mut out = Said::default();
    opens_again(&mut out);
    out.is_what_these_say(
        &part("the first one reads", "FindFirstFileW: "),
        &But {
            // There are only files and folders on paper. `changes.rs` in `carrick-nt` has asked about the others.
            unchecked: &[
                "NUL: 0",
                "a pipe: its reader 231, its writer 231",
                "an event: 6, no handle: 161",
            ],
            ..But::default()
        },
    )
}
#[test]
fn a_copy_is_made_and_refused_as_on_windows() {
    let mut out = Said::default();
    copies(&mut out);
    out.is_what_these_say(
        &part(
            "CopyFileW onto nothing",
            "nobody has the program's file open",
        ),
        &But {
            // What a wrong path is, `kernel32` knows. `changes.rs` in `carrick-nt` asks it.
            unchecked: &[
                "from a folder that isn't there: 3, from no name 3, to no name 3, in a file 3, out of a file 3",
            ],
            ..But::default()
        },
    )
}
#[test]
fn what_others_have_open_counts_as_on_windows() {
    let mut out = Said::default();
    opens(&mut out);
    out.is_what_these_say(
        &part("nobody has the program's file open", "at once, and closed"),
        &But {
            // The program's own file is the library then, and no rule here knows of that.
            unchecked: &[
                "a library is loaded, and somebody comes to read 0, to write 32, to delete 0, and shares nothing 0",
            ],            ..But::default()
        },
    )
}
#[test]
fn a_handles_last_word_counts_as_on_windows() {
    let mut out = Said::default();
    goes(&mut out);
    out.is_what_these_say(
        &part("at once, and closed", "one file replaces"),
        &But::default(),
    )
}
#[test]
fn two_mistakes_have_the_order_of_windows() {
    let mut out = Said::default();
    mistakes(&mut out);
    // What stands between these two is about calls of `kernel32`, and they are asked in a machine (`changes.rs` in `carrick-nt`).
    let mut windows = part("one file replaces", "flags of MoveFileExW");
    windows.extend(part(
        "NtSetInformationFile, by which",
        "SetFileInformationByHandle, by which",
    ));
    out.is_what_these_say(&windows, &But::default())
}

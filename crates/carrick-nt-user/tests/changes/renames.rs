//! `rename_rules.exe`, asked on paper.
use crate::{
    But, Said,
    paper::{
        ALL, Asks, BACKUP, DELETE, FileNr, Handle, NEW, NO_DELETE, Paper, READ, READ_MARKS, Root,
        THERE, WAIT, WITH_ITS_HANDLE, WRITE,
    },
    say,
};
use carrick_nt_abi::{NtStatus, OpenOptions};
use std::fmt::{self, Display, Formatter};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/rename_rules.json");

/// What is under a name before a question.
#[derive(Clone, Copy)]
enum Before {
    Nothing,
    Marked(u32),
    Folder,
    /// A folder with a file `in`.
    Full,
    /// A folder with a folder `in`, and that has a file `deep`.
    Deep,
}
use Before::*;
const PLAIN: Before = Marked(0x80);
const FIXED: Before = Marked(1);
const HIDDEN: Before = Marked(2);

/// In which way something gets another name.
#[derive(Clone, Copy)]
enum Way {
    Moves(u32),
    Says(u32, u32),
}
use Way::*;
const WAYS: [(Way, &str); 9] = [
    (Moves(0), "MoveFileExW"),
    (Moves(1), "MoveFileExW replaces"),
    (Says(10, 0), "class 10"),
    (Says(10, 1), "class 10 replaces"),
    (Says(65, 0), "class 65"),
    (Says(65, 1), "class 65 replaces"),
    (Says(65, 2), "class 65 posix"),
    (Says(65, 3), "class 65 posix replaces"),
    (Says(65, 0x43), "class 65 posix replaces even read-only"),
];
const REPLACING: [(Way, &str); 4] = [WAYS[1], WAYS[3], WAYS[5], WAYS[7]];
enum Answer {
    Error(u32),
    Status(NtStatus),
    /// It couldn't even be opened for that.
    Closed(u32),
}
impl Display for Answer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Answer::Error(error) => write!(f, "{error}"),
            Answer::Status(status) => write!(f, "{:#x}", status.as_u32()),
            Answer::Closed(error) => write!(f, "not opened, {error}"),
        }
    }
}
/// A status as the program writes it.
struct Hex(NtStatus);
impl Display for Hex {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0.as_u32())
    }
}

/// The folder of one question, and what was called `one`, `two` and `three` when it began.
struct Asked {
    paper: Paper,
    known: [Option<FileNr>; 3],
}
impl Asked {
    fn with(one: Before, two: Before) -> Asked {
        let paper = Paper::default();
        for (name, inside, what) in [("one", "one\\in", one), ("two", "two\\in", two)] {
            let is_made = |error| assert_eq!(error, 0, "`{name}` can't be made");
            match what {
                Nothing => {}
                Marked(marks) => is_made(paper.makes_file(name, marks)),
                Folder => is_made(paper.makes_folder(name)),
                Full => {
                    is_made(paper.makes_folder(name));
                    is_made(paper.makes_file(inside, 0x80))
                }
                Deep => {
                    is_made(paper.makes_folder(name));
                    is_made(paper.makes_folder(inside));
                    is_made(paper.makes_file("one\\in\\deep", 0x80))
                }
            }
        }
        let known = ["one", "two", "three"].map(|name| paper.number(name).ok());
        Asked { paper, known }
    }
    /// The same, and a folder `place`.
    fn with_a_place(one: Before) -> Asked {
        let its = Asked::with(one, Nothing);
        assert_eq!(its.paper.makes_folder("place"), 0);
        its
    }
    fn with_two_names() -> Asked {
        let its = Asked::with(PLAIN, Nothing);
        assert_eq!(its.paper.links("two", "one"), 0);
        its
    }
    fn who(&self, name: &str) -> String {
        let number = match self.paper.number(name) {
            Ok(number) => number,
            Err(error) => return format!("nothing ({error})"),
        };
        let at = self.known.iter().position(|its| *its == Some(number));
        let which = match at {
            Some(0) => "the first",
            Some(1) => "the second",
            Some(_) => "the third",
            None => "somebody else",
        };
        which.to_owned()
    }
    fn is_first(&self) -> bool {
        self.paper.number("one").ok() == self.known[0]
    }
    fn written(&self) -> String {
        self.written_as("one")
    }
    fn written_as(&self, name: &str) -> String {
        self.paper.holds(name, 0, ALL).called()
    }
    fn goes(&self, (way, _): (Way, &str), from: &str, to: &str) -> Answer {
        let (class, flags) = match way {
            Moves(flags) => return Answer::Error(self.paper.moves(from, to, flags)),
            Says(class, flags) => (class, flags),
        };
        let its = match self.paper.tries(from, DELETE | WAIT, ALL, THERE, BACKUP) {
            Ok(its) => its,
            Err(error) => return Answer::Closed(error),
        };
        Answer::Status(self.says(&its, to, class, flags))
    }
    /// With our folder's handle.
    fn says(&self, its: &Handle, name: &str, class: u32, flags: u32) -> NtStatus {
        let root = self.paper.root();
        its.renames(&asks(Root::Open(root.nr), name, class, flags))
    }
}
fn asks(root: Root, name: &str, class: u32, flags: u32) -> Asks<'_> {
    Asks {
        root,
        name,
        class,
        flags,
        len: None,
        room: None,
    }
}
fn counts(its: &Handle) -> String {
    let (names, goes) = its.counts();
    format!("{names} names, goes {goes}")
}
fn goes_away(its: &Handle, class: u32, flags: u32) -> Hex {
    Hex(crate::paper::status(its.goes(class, flags)))
}

fn names(out: &mut Said) {
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
        (Full, "a folder with a file"),
    ] {
        for (two, onto) in [
            (Nothing, "nothing"),
            (PLAIN, "a file"),
            (FIXED, "a read-only file"),
            (HIDDEN, "a hidden file"),
            (Folder, "a folder"),
            (Full, "a folder with a file"),
        ] {
            say!(out, "{what} onto {onto}");
            for way in WAYS {
                let its = Asked::with(one, two);
                let said = its.goes(way, "one", "two");
                let (one, two) = (its.who("one"), its.who("two"));
                say!(out, "  {}: {said}; one is {one}, two is {two}", way.1)
            }
        }
    }
    say!(out, "no such name, or no such folder");
    for way in WAYS {
        let nobody = Asked::with(Nothing, PLAIN).goes(way, "one", "two");
        let nowhere = Asked::with(PLAIN, Nothing).goes(way, "one", "three\\two");
        say!(
            out,
            "  {}: {nobody}, and into a folder that isn't there {nowhere}",
            way.1
        )
    }
}

fn open_files(out: &mut Said) {
    let holders = [
        (READ, ALL, "reads and shares all"),
        (READ, NO_DELETE, "reads and doesn't share deleting"),
        (READ, 4, "reads and shares only deleting"),
        (READ_MARKS, 0, "only asks for marks and shares nothing"),
        (READ | DELETE, ALL, "may delete and shares all"),
    ];
    for (rights, shares, holder) in holders {
        say!(
            out,
            "somebody {holder}, and has the file open that is replaced"
        );
        for way in REPLACING {
            let asked = Asked::with(PLAIN, PLAIN);
            let its = asked.paper.holds("two", rights, shares);
            let said = asked.goes(way, "one", "two");
            let (one, two) = (asked.who("one"), asked.who("two"));
            say!(out, "  {}: {said}; one is {one}, two is {two}", way.1);
            say!(
                out,
                "    it reads {}, is called {}, has {}",
                its.reads(),
                its.called(),
                counts(&its)
            );
            drop(its);
            let (one, two) = (asked.who("one"), asked.who("two"));
            say!(out, "    it has closed: one is {one}, two is {two}")
        }
    }
    for (rights, shares, holder) in holders {
        say!(
            out,
            "somebody {holder}, and has the file open that gets another name"
        );
        for way in [WAYS[0], WAYS[2], WAYS[4], WAYS[6]] {
            let asked = Asked::with(PLAIN, Nothing);
            let its = asked.paper.holds("one", rights, shares);
            let said = asked.goes(way, "one", "two");
            say!(
                out,
                "  {}: {said}; one is {}, two is {}; it reads {}, is called {}",
                way.1,
                asked.who("one"),
                asked.who("two"),
                its.reads(),
                its.called()
            )
        }
    }
    say!(
        out,
        "the file that is replaced is read-only, and somebody reads it and shares all"
    );
    for way in [WAYS[5], WAYS[7], WAYS[8]] {
        let asked = Asked::with(PLAIN, FIXED);
        let its = asked.paper.holds("two", READ, ALL);
        let said = asked.goes(way, "one", "two");
        say!(
            out,
            "  {}: {said}; two is {}, it has {}",
            way.1,
            asked.who("two"),
            counts(&its)
        )
    }
    say!(
        out,
        "a file has been replaced, and what may still be done with its handle"
    );
    for what in ["a delete", "another name"] {
        let asked = Asked::with(PLAIN, PLAIN);
        let its = asked.paper.holds("two", READ | WRITE | DELETE, ALL);
        let said = asked.goes(WAYS[7], "one", "two");
        let wrote = its.writes(1);
        let after = if what == "a delete" {
            goes_away(&its, 64, 3)
        } else {
            Hex(asked.says(&its, "three", 65, 2))
        };
        say!(
            out,
            "  replaced {said}, a write {wrote}, {what} {after}; it has {}, is called {}; two is {}, three is {}",
            counts(&its),
            its.called(),
            asked.who("two"),
            asked.who("three")
        );
        drop(its);
        say!(
            out,
            "    it has closed: two is {}, three is {}",
            asked.who("two"),
            asked.who("three")
        )
    }
}

fn folders(out: &mut Said) {
    let ways = [WAYS[0], WAYS[1], WAYS[2], WAYS[4], WAYS[6], WAYS[7]];
    for (one, name, rights, shares, holder) in [
        (Full, "one\\in", READ, ALL, "a file in it, and shares all"),
        (
            Full,
            "one\\in",
            READ,
            NO_DELETE,
            "a file in it, and doesn't share deleting",
        ),
        (
            Full,
            "one\\in",
            READ_MARKS,
            ALL,
            "a file in it, only for its marks",
        ),
        (
            Deep,
            "one\\in\\deep",
            READ,
            ALL,
            "a file two folders deep, and shares all",
        ),
        (Deep, "one\\in", READ, ALL, "a folder in it, and shares all"),
        (Deep, "one\\in", 0, ALL, "a folder in it, without any right"),
        (Full, "one", READ, ALL, "the folder, and shares all"),
        (
            Full,
            "one",
            READ,
            NO_DELETE,
            "the folder, and doesn't share deleting",
        ),
        (
            Full,
            "one",
            0,
            0,
            "the folder, without any right, and shares nothing",
        ),
    ] {
        say!(out, "somebody has open {holder}");
        for way in ways {
            let asked = Asked::with(one, Nothing);
            let its = asked.paper.holds(name, rights, shares);
            let said = asked.goes(way, "one", "two");
            let (first, second, name) = (asked.who("one"), asked.who("two"), its.called());
            say!(
                out,
                "  {}: {said}; one is {first}, two is {second}, and it's called {name}",
                way.1
            )
        }
    }
    say!(out, "it was open and has been closed");
    let asked = Asked::with(Deep, Nothing);
    drop(asked.paper.holds("one\\in\\deep", READ, ALL));
    let said = asked.goes(WAYS[0], "one", "two");
    let old = asked.paper.tries("one\\in\\deep", 0, ALL, THERE, 0);
    say!(
        out,
        "  {said}; the old way in {}, the old folder {}, the new way in is there {}",
        old.err().unwrap_or(0),
        asked.who("one"),
        asked.paper.number("two\\in").is_ok()
    );
    say!(out, "an empty folder is replaced, and somebody has it open");
    for (one, what) in [(PLAIN, "a file"), (Folder, "a folder")] {
        for way in REPLACING {
            for (shares, shared) in [(ALL, "all"), (NO_DELETE, "all but deleting")] {
                let asked = Asked::with(one, Folder);
                let its = asked.paper.holds("two", READ, shares);
                let said = asked.goes(way, "one", "two");
                let (first, second) = (asked.who("one"), asked.who("two"));
                drop(its);
                say!(
                    out,
                    "  by {what}, {}, it shares {shared}: {said}; one is {first}, two is {second}",
                    way.1
                )
            }
        }
    }
    say!(out, "a folder into itself, and a name in a file");
    for way in [WAYS[0], WAYS[1]] {
        let asked = Asked::with(Folder, PLAIN);
        let itself = asked.goes(way, "one", "one\\two");
        let first = asked.who("one");
        let in_a_file = Asked::with(Folder, PLAIN).goes(way, "one", "two\\in");
        say!(out, "  {}: {itself}, one is {first}; {in_a_file}", way.1)
    }
    for (class, flags, how) in [
        (10, 1, "class 10 replaces"),
        (65, 3, "class 65 posix replaces"),
    ] {
        let asked = Asked::with(Folder, Nothing);
        let its = asked.paper.holds("one", DELETE | WAIT, ALL);
        let itself = its.renames(&asks(Root::Open(its.nr), "two", class, flags));
        say!(
            out,
            "  {how}, the root is its own handle: {}, one is {}",
            Hex(itself),
            asked.who("one")
        )
    }
}

fn itself(out: &mut Said) {
    for (one, what) in [
        (PLAIN, "a file"),
        (FIXED, "a read-only file"),
        (Folder, "a folder"),
        (Full, "a folder with a file"),
    ] {
        for (to, letters) in [("one", "the same"), ("ONE", "large")] {
            say!(out, "{what}, its own name in {letters} letters");
            for way in WAYS {
                let asked = Asked::with(one, Nothing);
                let said = asked.goes(way, "one", to);
                say!(
                    out,
                    "  {}: {said}; it's the first {}, called {}",
                    way.1,
                    asked.is_first(),
                    asked.written()
                )
            }
        }
    }
    for (one, name, shares, holder) in [
        (PLAIN, "one", ALL, "the file, and shares all"),
        (
            PLAIN,
            "one",
            NO_DELETE,
            "the file, and doesn't share deleting",
        ),
        (Full, "one", ALL, "the folder, and shares all"),
        (Full, "one\\in", ALL, "a file in the folder, and shares all"),
    ] {
        say!(out, "large letters, and somebody has open {holder}");
        for way in REPLACING {
            let asked = Asked::with(one, Nothing);
            let its = asked.paper.holds(name, READ, shares);
            let said = asked.goes(way, "one", "ONE");
            say!(
                out,
                "  {}: {said}; it's the first {}, called {}, and that handle {}",
                way.1,
                asked.is_first(),
                asked.written(),
                its.called()
            )
        }
    }
    say!(
        out,
        "another file's name in large letters: how is it written then?"
    );
    for way in REPLACING {
        let asked = Asked::with(PLAIN, PLAIN);
        let said = asked.goes(way, "one", "TWO");
        say!(
            out,
            "  {}: {said}; two is {}, called {}",
            way.1,
            asked.who("two"),
            asked.written_as("two")
        )
    }
}

fn roots(out: &mut Said) {
    say!(out, "into another folder, by its handle");
    for (rights, opened) in [
        (READ, "read"),
        (WRITE, "write"),
        (0, "nothing"),
        (WAIT, "wait"),
    ] {
        for (class, flags) in [(10, 1), (65, 3)] {
            let asked = Asked::with_a_place(PLAIN);
            let place = asked.paper.holds("place", rights, ALL);
            let its = asked.paper.holds("one", DELETE | WAIT, ALL);
            let status = its.renames(&asks(Root::Open(place.nr), "two", class, flags));
            say!(
                out,
                "  opened to {opened}, class {class}: {}; one is {}, in there is {}, the handle is called {}",
                Hex(status),
                asked.who("one"),
                asked.who("place\\two"),
                its.called()
            )
        }
    }
    say!(out, "what a handle is told, if one thing is odd");
    let ours = Root::Open(usize::MAX);
    let good = asks(ours, "two", 65, 3);
    let named = |name| Asks { name, ..good };
    let long = |len| Asks {
        len: Some(len),
        ..good
    };
    let ends = |room| Asks {
        room: Some(room),
        ..good
    };
    let no_root = |name| Asks {
        root: Root::None,
        name,
        ..good
    };
    for (what, odd) in [
        ("nothing", good),
        ("no root", no_root("two")),
        ("no root, and a folder in the name", no_root("place\\two")),
        ("a root, and a folder in the name", named("place\\two")),
        ("a root, and a folder that isn't there", named("three\\two")),
        ("a root, and a `\\` first", named("\\two")),
        ("a `/` in the name", named("place/two")),
        ("a star in the name", named("tw*")),
        (
            "a handle that nobody has",
            Asks {
                root: Root::Nobodys,
                ..good
            },
        ),
        ("no letters", long(0)),
        ("a length of 5 bytes", long(5)),
        ("a name longer than the call", long(200)),
        ("a call that ends in the name", ends(22)),
        ("a call that ends behind the name", ends(26)),
        ("a call without a name", ends(16)),
        (
            "a flag that nobody has",
            Asks {
                flags: 0x8000_0000,
                ..good
            },
        ),
    ] {
        for class in [10, 65] {
            let asked = Asked::with_a_place(PLAIN);
            let its = asked.paper.holds("one", DELETE | WAIT, ALL);
            let folder = asked.paper.root();
            let root = match odd.root {
                Root::Open(_) => Root::Open(folder.nr),
                other @ (Root::None | Root::Nobodys) => other,
            };
            let flags = if class == 10 {
                odd.flags & 1
            } else {
                odd.flags
            };
            let status = its.renames(&Asks {
                root,
                class,
                flags,
                ..odd
            });
            say!(
                out,
                "  {what}, class {class}: {}; one is {}, two is {}, in the folder is {}, called {}",
                Hex(status),
                asked.who("one"),
                asked.who("two"),
                asked.who("place\\two"),
                its.called()
            )
        }
    }
    let asked = Asked::with(PLAIN, PLAIN);
    let file = asked.paper.holds("two", READ, ALL);
    let its = asked.paper.holds("one", DELETE | WAIT, ALL);
    let status = its.renames(&asks(Root::Open(file.nr), "three", 65, 3));
    say!(out, "the root is a file's handle: {}", Hex(status));
    for (rights, may) in [
        (READ, "read"),
        (READ | WRITE, "read and write"),
        (DELETE, "delete, and not wait"),
    ] {
        let asked = Asked::with(PLAIN, Nothing);
        let its = asked.paper.holds("one", rights, ALL);
        let status = asked.says(&its, "two", 65, 3);
        say!(out, "the handle may {may}: {}", Hex(status))
    }
}

fn handles(out: &mut Said) {
    let asked = Asked::with(PLAIN, Nothing);
    let paper = &asked.paper;
    let first = paper.holds("one", READ | DELETE, ALL);
    let other = paper.holds("one", READ, ALL);
    say!(
        out,
        "a file has two handles, called {} and {}",
        first.called(),
        other.called()
    );
    let status = Hex(asked.says(&first, "two", 65, 0));
    say!(out, "  the first one gives it a name: {status}");
    say!(
        out,
        "  called {} and {}, the other one reads {}",
        first.called(),
        other.called(),
        other.reads()
    );
    let made = paper.tries("one", WRITE, ALL, NEW, 0).err().unwrap_or(0);
    say!(
        out,
        "  a new file with the old name {made}: one is {}, two is {}",
        asked.who("one"),
        asked.who("two")
    );
    let status = Hex(asked.says(&first, "one", 65, 0));
    say!(out, "  back again: {status}, and called {}", first.called());
    let status = Hex(asked.says(&first, "one", 65, 3));
    say!(
        out,
        "  in place of the new one: {status}; one is {}, two is {}, called {} and {}",
        asked.who("one"),
        asked.who("two"),
        first.called(),
        other.called()
    );
    let gone = goes_away(&first, 64, 3);
    say!(
        out,
        "  and a delete: {gone}; one is {}, two is {}",
        asked.who("one"),
        asked.who("two")
    );
    drop(first);
    drop(other);

    let asked = Asked::with(Full, Nothing);
    let folder = asked.paper.holds("one", READ, ALL);
    say!(out, "a folder has a handle, called {}", folder.called());
    let status = asked.goes(WAYS[6], "one", "two");
    say!(out, "  somebody gives it a name: {status}");
    let made = asked.paper.makes_folder("one");
    let called = folder.called();
    let below = asked
        .paper
        .opens_as(&format!("{called}\\in"), READ | WAIT, OpenOptions::WAITS);
    say!(
        out,
        "  a new folder with the old name {made}; the handle is called {called}, a file below it {}",
        Hex(below)
    );

    let asked = Asked::with_a_place(Full);
    let place = asked.paper.holds("place", READ, ALL);
    let file = asked.paper.holds("one\\in", READ | DELETE, ALL);
    say!(out, "a file goes into another folder, and that gets a name");
    let status = file.renames(&asks(Root::Open(place.nr), "two", 65, 0));
    say!(out, "  {}, called {}", Hex(status), file.called());
    let said = asked.goes(WAYS[0], "one", "three");
    say!(out, "  the old folder, which has nothing now: {said}");
    let said = asked.goes(WAYS[0], "place", "one");
    say!(out, "  the new one: {said}, called {}", file.called())
}

/// What happens to a file with two names between the open and the delete.
#[derive(Clone, Copy)]
enum Between {
    Quiet,
    OneGoes,
    TwoGoes,
    Itself,
    Deleted,
}
fn two_names(out: &mut Said) {
    for (between, happens) in [
        (Between::Quiet, "nothing"),
        (Between::OneGoes, "somebody makes `three` of `one`"),
        (Between::TwoGoes, "somebody makes `three` of `two`"),
        (Between::Itself, "the handle gives itself the name `three`"),
        (
            Between::Deleted,
            "somebody deletes the name that it was opened by",
        ),
    ] {
        say!(
            out,
            "a file is called `one` and `two`, is opened by one of them, and then happens: {happens}"
        );
        for name in ["one", "two"] {
            for (class, flags, how) in [
                (13, 1, "class 13"),
                (64, 1, "class 64"),
                (64, 3, "class 64 posix"),
                (0, WITH_ITS_HANDLE, "delete on close"),
            ] {
                let asked = Asked::with_two_names();
                let paper = &asked.paper;
                let on_close = if class == 0 { flags } else { 0 };
                let its = paper.sure(name, READ | DELETE, ALL, THERE, on_close);
                let done = Answer::Status(NtStatus::STATUS_SUCCESS);
                let before = match between {
                    Between::Quiet => done,
                    Between::OneGoes => asked.goes(WAYS[4], "one", "three"),
                    Between::TwoGoes => asked.goes(WAYS[4], "two", "three"),
                    Between::Itself => Answer::Status(asked.says(&its, "three", 65, 0)),
                    Between::Deleted => {
                        let other = paper.holds(name, DELETE, ALL);
                        Answer::Status(goes_away(&other, 64, 3).0)
                    }
                };
                say!(
                    out,
                    "  by {name}, {how}: that was {before}, it's called {}, {}",
                    its.called(),
                    counts(&its)
                );
                let status = if class == 0 {
                    Hex(NtStatus::STATUS_SUCCESS)
                } else {
                    goes_away(&its, class, flags)
                };
                say!(
                    out,
                    "    deleted {status}: one is {}, two is {}, three is {}, {}",
                    asked.who("one"),
                    asked.who("two"),
                    asked.who("three"),
                    counts(&its)
                );
                drop(its);
                say!(
                    out,
                    "    closed: one is {}, two is {}, three is {}",
                    asked.who("one"),
                    asked.who("two"),
                    asked.who("three")
                )
            }
        }
    }
    say!(
        out,
        "a file is called `one` and `two`, and `one` becomes `two`"
    );
    for way in WAYS {
        let asked = Asked::with_two_names();
        let said = asked.goes(way, "one", "two");
        let (one, two) = (asked.who("one"), asked.who("two"));
        say!(out, "  {}: {said}; one is {one}, two is {two}", way.1)
    }
    say!(
        out,
        "a file is called `one` and `three`, somebody has it open by one of them, and `two` replaces `one`"
    );
    for name in ["one", "three"] {
        for way in REPLACING {
            let asked = Asked::with(PLAIN, PLAIN);
            assert_eq!(asked.paper.links("three", "one"), 0);
            let its = asked.paper.holds(name, READ, ALL);
            let said = asked.goes(way, "two", "one");
            say!(
                out,
                "  by {name}, {}: {said}; one is {}, two is {}, three is {}; it's called {}, {}",
                way.1,
                asked.who("one"),
                asked.who("two"),
                asked.who("three"),
                its.called(),
                counts(&its)
            )
        }
    }
    let asked = Asked::with_two_names();
    let paper = &asked.paper;
    let (by_one, by_two) = (paper.holds("one", READ, ALL), paper.holds("two", READ, ALL));
    say!(
        out,
        "both names are open: called {} and {}",
        by_one.called(),
        by_two.called()
    );
    let said = asked.goes(WAYS[4], "two", "three");
    say!(
        out,
        "  `two` becomes `three`: {said}, called {} and {}",
        by_one.called(),
        by_two.called()
    );
    let made = paper.tries("two", WRITE, ALL, NEW, 0).err().unwrap_or(0);
    let over = paper.links("two", "one");
    say!(
        out,
        "more names: a new file under `two` {made}, a name in its place {over}"
    );
    let made = paper.makes_folder("place");
    let of_folder = paper.links("place\\two", "place");
    let of_nobody = paper.links("place\\two", "nobody");
    say!(
        out,
        "  a new folder {made}, a second name for it {of_folder}, and for nobody {of_nobody}"
    )
}

/// Windows gives a folder another number if `MoveFileExW` shall put it into itself and refuses. By a handle it doesn't. Nobody knows why, and our folder stays the one that it was.
static DIFFERS: [(&str, &str); 2] = [
    (
        "  MoveFileExW: 87, one is somebody else; 87",
        "  MoveFileExW: 87, one is the first; 87",
    ),
    (
        "  MoveFileExW replaces: 87, one is somebody else; 87",
        "  MoveFileExW replaces: 87, one is the first; 87",
    ),
];
#[test]
fn names_change_as_on_windows() {
    let mut out = Said::default();
    for part in [
        names, open_files, folders, itself, roots, handles, two_names,
    ] {
        part(&mut out)
    }
    say!(out, "the folder goes: true");
    out.is_what_windows_says(
        RECORDED,
        &But {
            differs: &DIFFERS,
            ..But::default()
        },
    )
}

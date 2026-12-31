//! `delete_rules.exe`, asked on paper.
use crate::{
    But, Said,
    paper::{
        self, ALL, BACKUP, DELETE, Handle, NEW, NO_DELETE, Paper, READ, READ_MARKS, THERE,
        WITH_ITS_HANDLE, WRITE, error,
    },
    say,
};
use carrick_nt_abi::{NtStatus, OpenOptions};
use std::fmt::{self, Display, Formatter};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/delete_rules.json");
const FILE: &str = "file.txt";
const FOLDER: &str = "folder";
const INSIDE: &str = "folder\\file.txt";
/// How libuv opens what it removes.
const REMOVES: u32 = READ_MARKS | DELETE;
/// With `FILE_FLAG_OPEN_REPARSE_POINT`.
const AS_IT_IS: u32 = 0x20_0000 | BACKUP;

/// The ways to say by a handle that something goes.
#[derive(Clone, Copy)]
enum Way {
    Now,
    NowUnlessReadOnly,
    Later,
    /// By `SetFileInformationByHandle`, which says an error.
    LaterByGo,
}
const WAYS: [(Way, &str); 3] = [
    (Way::Now, "class 64"),
    (Way::Later, "class 13"),
    (Way::LaterByGo, "FileDispositionInfo"),
];
enum Answer {
    Status(NtStatus),
    Error(u32),
}
impl Display for Answer {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Answer::Status(its) => write!(f, "{:#x}", its.as_u32()),
            Answer::Error(its) => write!(f, "error {its}"),
        }
    }
}
fn goes(its: &Handle, way: Way) -> Answer {
    let says = |class, flags| paper::status(its.goes(class, flags));
    match way {
        Way::Now => Answer::Status(says(64, 0x13)),
        Way::NowUnlessReadOnly => Answer::Status(says(64, 3)),
        Way::Later => Answer::Status(says(13, 1)),
        Way::LaterByGo => Answer::Error(error(says(13, 1))),
    }
}
fn stays(its: &Handle) -> Answer {
    Answer::Status(paper::status(its.goes(13, 0)))
}
/// The error of an open that isn't used for anything, or 0.
fn error_of(its: Result<Handle, u32>) -> u32 {
    its.err().unwrap_or(0)
}
fn holds(paper: &Paper, name: &str) -> Handle {
    paper.sure(name, READ | WRITE, ALL, THERE, 0)
}
fn remover(paper: &Paper, name: &str) -> Handle {
    paper.sure(name, REMOVES, ALL, THERE, AS_IT_IS)
}
fn has_file() -> Paper {
    let paper = Paper::default();
    assert_eq!(paper.makes_file(FILE, 0x80), 0);
    paper
}
fn has_folder() -> Paper {
    let paper = Paper::default();
    assert_eq!(paper.makes_folder(FOLDER), 0);
    paper
}
/// The bytes of a file that began as `hello`, and to which `X` was written behind what was read.
fn goes_on(out: &mut Said, its: &Handle) {
    let len = its.len();
    let read = its.reads();
    let text = ["hello---", "helloX--", "helloXX-"][len as usize - 5];
    say!(out, "  it reads: error {read} count {len} `{text}`");
    let wrote = its.writes_at(len, 1);
    say!(
        out,
        "  it writes 1: error {wrote} count 1, its length: error 0, {}",
        its.len()
    );
    say!(out, "  how many names it has: error 0, {}", its.counts().0)
}
fn looks(out: &mut Said, paper: &Paper, when: &str, name: &str) {
    let listed = paper.is_listed(name);
    let asked = paper.marks(name).err().unwrap_or(0);
    let read = error_of(paper.tries(name, READ, ALL, THERE, AS_IT_IS));
    let remove = error_of(paper.tries(name, REMOVES, ALL, THERE, AS_IT_IS));
    say!(
        out,
        "  {when}: in the list {listed}, asked for its marks {asked}, opened to read {read}, to remove {remove}"
    );
    let new = if name == FILE {
        error_of(paper.tries(name, WRITE, ALL, NEW, 0))
    } else {
        paper.makes_folder(name)
    };
    if new != 0 {
        say!(out, "    a new one: {new}")
    } else {
        let gone = if name == FILE {
            paper.deletes(name)
        } else {
            paper.removes(name)
        };
        say!(out, "    a new one: 0, and it goes by its name: {gone}")
    }
}

fn by_handle(out: &mut Said) {
    let paper = has_file();
    looks(out, &paper, "a file that nobody removes", FILE);
    let held = holds(&paper, FILE);
    let gone = paper.deletes(FILE);
    say!(out, "somebody has it open, and `DeleteFileW`: {gone}");
    looks(out, &paper, "then", FILE);
    goes_on(out, &held);
    drop(held);
    looks(out, &paper, "closed", FILE);
    for (way, called) in WAYS {
        let paper = has_file();
        let its = remover(&paper, FILE);
        let said = goes(&its, way);
        say!(out, "{called}, and nobody else has it open: {said}");
        looks(out, &paper, "before the close", FILE);
        drop(its);
        looks(out, &paper, "closed", FILE);

        let paper = has_file();
        let held = holds(&paper, FILE);
        let its = remover(&paper, FILE);
        let said = goes(&its, way);
        say!(out, "{called}, and somebody has it open: {said}");
        looks(out, &paper, "before the close", FILE);
        goes_on(out, &held);
        drop(its);
        looks(out, &paper, "the one that removes is closed", FILE);
        goes_on(out, &held);
        say!(out, "  `DeleteFileW` then: {}", paper.deletes(FILE));
        drop(held);
        looks(out, &paper, "both are closed", FILE)
    }
}
fn taken_back(out: &mut Said) {
    for (way, called) in WAYS {
        let paper = has_file();
        let its = remover(&paper, FILE);
        let other = remover(&paper, FILE);
        say!(out, "{called}: {}", goes(&its, way));
        say!(out, "  once more: {}", goes(&its, way));
        say!(out, "  by another handle: {}", goes(&other, way));
        drop(other);
        let said = stays(&its);
        say!(out, "  that one is closed, and it's taken back: {said}");
        looks(out, &paper, "then", FILE);
        drop(its);
        looks(out, &paper, "closed", FILE);

        let paper = has_file();
        let its = remover(&paper, FILE);
        let other = remover(&paper, FILE);
        say!(out, "{called}: {}", goes(&its, way));
        drop(its);
        let said = stays(&other);
        say!(out, "  closed, and another handle takes it back: {said}");
        drop(other);
        let is_there = paper.is_there(FILE);
        say!(out, "  closed too, it's there: {is_there}")
    }
    let paper = has_file();
    let its = remover(&paper, FILE);
    let said = stays(&its);
    say!(out, "taken back, and nobody has said it: {said}");
    drop(its);
    say!(out, "  closed, it's there: {}", paper.is_there(FILE))
}
fn read_only(out: &mut Said) {
    let all = [
        WAYS[0],
        (Way::NowUnlessReadOnly, "class 64 that heeds the mark"),
        WAYS[1],
        WAYS[2],
    ];
    for (way, called) in all {
        let paper = Paper::default();
        assert_eq!(paper.makes_file(FILE, 1), 0);
        let its = remover(&paper, FILE);
        say!(out, "a read-only file, {called}: {}", goes(&its, way));
        drop(its);
        say!(out, "  closed, it's there: {}", paper.is_there(FILE));
        let paper = has_folder();
        assert_eq!(paper.sets_marks(FOLDER, 1), 0);
        let its = remover(&paper, FOLDER);
        say!(out, "  a read-only folder: {}", goes(&its, way));
        drop(its);
        say!(out, "  closed, it's there: {}", paper.is_there(FOLDER))
    }
    let paper = Paper::default();
    assert_eq!(paper.makes_file(FILE, 1), 0);
    let gone = paper.deletes(FILE);
    say!(out, "a read-only file, `DeleteFileW`: {gone}");
    assert_eq!(paper.sets_marks(FILE, 0x80), 0);
    say!(out, "  without the mark: {}", paper.deletes(FILE));
    let paper = has_folder();
    assert_eq!(paper.sets_marks(FOLDER, 1), 0);
    let gone = paper.removes(FOLDER);
    say!(out, "a read-only folder, `RemoveDirectoryW`: {gone}");
    say!(out, "  it's there: {}", paper.is_there(FOLDER));
    let paper = Paper::default();
    let its = paper.tries(FILE, WRITE | DELETE, ALL, NEW, 1 | WITH_ITS_HANDLE);
    let error = error_of(its);
    say!(
        out,
        "a new read-only file that goes with its handle: {error}"
    );
    say!(out, "  closed, it's there: {}", paper.is_there(FILE))
}
fn folders(out: &mut Said) {
    for (way, called) in WAYS {
        let paper = has_folder();
        assert_eq!(paper.makes_file(INSIDE, 0x80), 0);
        let its = remover(&paper, FOLDER);
        say!(out, "a folder with a file, {called}: {}", goes(&its, way));
        drop(its);
        say!(out, "  closed, it's there: {}", paper.is_there(FOLDER));

        let held = holds(&paper, INSIDE);
        let its = remover(&paper, INSIDE);
        let said = goes(&its, way);
        say!(out, "  its file goes, but somebody has it open: {said}");
        drop(its);
        say!(out, "  `RemoveDirectoryW`: {}", paper.removes(FOLDER));
        if paper.is_there(FOLDER) {
            let its = remover(&paper, FOLDER);
            say!(out, "  the folder in the same way: {}", goes(&its, way))
        }
        say!(out, "  it's there: {}", paper.is_there(FOLDER));
        drop(held);
        let gone = paper.removes(FOLDER);
        say!(out, "  the file is closed, `RemoveDirectoryW`: {gone}");

        let paper = has_folder();
        let held = paper.sure(FOLDER, READ, ALL, THERE, AS_IT_IS);
        let its = remover(&paper, FOLDER);
        let said = goes(&its, way);
        say!(
            out,
            "an empty folder that somebody has open, {called}: {said}"
        );
        looks(out, &paper, "before the close", FOLDER);
        let inside = error_of(paper.tries(INSIDE, WRITE, ALL, NEW, 0));
        say!(out, "  a new file in it: {inside}");
        drop(its);
        looks(out, &paper, "the one that removes is closed", FOLDER);
        let inside = error_of(paper.tries(INSIDE, WRITE, ALL, NEW, 0));
        say!(out, "  a new file in it: {inside}");
        drop(held);
        looks(out, &paper, "both are closed", FOLDER)
    }
    let paper = has_folder();
    assert_eq!(paper.makes_file(INSIDE, 0x80), 0);
    let held = holds(&paper, INSIDE);
    let gone = paper.deletes(INSIDE);
    say!(
        out,
        "a folder with an open file, `DeleteFileW` for the file: {gone}"
    );
    say!(out, "  `RemoveDirectoryW`: {}", paper.removes(FOLDER));
    drop(held)
}
fn rights(out: &mut Said) {
    for (way, called) in WAYS {
        let paper = has_file();
        let its = holds(&paper, FILE);
        let said = goes(&its, way);
        say!(out, "a handle that may read and write, {called}: {said}");
        drop(its);
        say!(out, "  closed, it's there: {}", paper.is_there(FILE));
        let its = paper.sure(FILE, DELETE, 0, THERE, AS_IT_IS);
        let said = goes(&its, way);
        say!(
            out,
            "  one with only the right to delete, that shares nothing: {said}"
        );
        looks(out, &paper, "before the close", FILE);
        drop(its);
        looks(out, &paper, "closed", FILE)
    }
    let paper = has_file();
    let held = paper.sure(FILE, READ, NO_DELETE, THERE, 0);
    let error = error_of(paper.tries(FILE, REMOVES, ALL, THERE, AS_IT_IS));
    say!(
        out,
        "somebody doesn't share it for that, opened to remove: {error}"
    );
    say!(out, "  `DeleteFileW`: {}", paper.deletes(FILE));
    drop(held);
    let its = remover(&paper, FILE);
    let error = error_of(paper.tries(FILE, READ, NO_DELETE, THERE, 0));
    say!(
        out,
        "  somebody comes who doesn't share it, beside one that may remove: {error}"
    );
    drop(its);
    let paper = has_folder();
    let held = paper.sure(FOLDER, READ, NO_DELETE, THERE, AS_IT_IS);
    let error = error_of(paper.tries(FOLDER, REMOVES, ALL, THERE, AS_IT_IS));
    say!(
        out,
        "a folder that isn't shared for that, opened to remove: {error}"
    );
    say!(out, "  `RemoveDirectoryW`: {}", paper.removes(FOLDER));
    drop(held)
}
/// A copy in another program is one more handle too, and whoever ends or kills it closes that.
fn copies(out: &mut Said) {
    for (way, called) in WAYS {
        let paper = has_file();
        let its = remover(&paper, FILE);
        let copied = its.copy();
        say!(out, "a handle with a copy, {called}: {}", goes(&its, way));
        drop(its);
        looks(out, &paper, "the first is closed", FILE);
        drop(copied);
        looks(out, &paper, "the copy too", FILE)
    }
    let ends = ["the other program ends", "the other program is killed"];
    for (way, called) in WAYS {
        for ended in ends {
            let paper = has_file();
            let its = remover(&paper, FILE);
            let theirs = its.copy();
            let said = goes(&its, way);
            say!(out, "another program has the handle too, {called}: {said}");
            drop(its);
            looks(out, &paper, "ours is closed", FILE);
            drop(theirs);
            looks(out, &paper, ended, FILE)
        }
    }
    for ended in ends {
        let paper = Paper::default();
        let its = with_its_handle(&paper, ALL);
        let theirs = its.copy();
        say!(out, "another program has the handle with which a file goes");
        drop(its);
        looks(out, &paper, "ours is closed", FILE);
        drop(theirs);
        looks(out, &paper, ended, FILE)
    }
}
fn with_its_handle(paper: &Paper, shares: u32) -> Handle {
    let flags = 0x100 | WITH_ITS_HANDLE;
    let its = paper.sure(FILE, READ | WRITE | DELETE, shares, NEW, flags);
    assert_eq!(its.writes(5), 0);
    its
}
fn with_the_handle(out: &mut Said) {
    let paper = Paper::default();
    let its = with_its_handle(&paper, ALL);
    say!(out, "a file that goes with its handle");
    looks(out, &paper, "open", FILE);
    let held = holds(&paper, FILE);
    drop(its);
    looks(out, &paper, "closed, but somebody else has it open", FILE);
    goes_on(out, &held);
    say!(out, "  `DeleteFileW` then: {}", paper.deletes(FILE));
    drop(held);
    looks(out, &paper, "both are closed", FILE);

    let paper = Paper::default();
    let its = with_its_handle(&paper, ALL);
    say!(out, "the same, taken back by class 13: {}", stays(&its));
    drop(its);
    say!(out, "  closed, it's there: {}", paper.is_there(FILE));

    let paper = Paper::default();
    let its = with_its_handle(&paper, ALL);
    let gone = paper.deletes(FILE);
    say!(out, "the same, and `DeleteFileW` while it's open: {gone}");
    looks(out, &paper, "then", FILE);
    drop(its);
    looks(out, &paper, "closed", FILE);

    let paper = Paper::default();
    let its = with_its_handle(&paper, NO_DELETE);
    say!(out, "the same as SQLite shares it");
    looks(out, &paper, "open", FILE);
    let other = error_of(paper.tries(FILE, READ, NO_DELETE, THERE, 0));
    say!(out, "  somebody who shares it in the same way: {other}");
    say!(out, "  `DeleteFileW`: {}", paper.deletes(FILE));
    drop(its);
    looks(out, &paper, "closed", FILE);

    let paper = has_file();
    let its = error_of(paper.tries(FILE, READ, ALL, THERE, WITH_ITS_HANDLE));
    say!(
        out,
        "a file that was there, opened in this way without the right to delete: {its}"
    );
    say!(out, "  closed, it's there: {}", paper.is_there(FILE))
}
fn names(out: &mut Said) {
    let paper = has_folder();
    assert_eq!(paper.makes_file(FILE, 0x80), 0);
    for (called, name) in [
        ("a file", FILE),
        ("a folder", FOLDER),
        ("no such name", "nothing"),
        ("no such folder before it", "nothing\\file.txt"),
        ("a file before it", "file.txt\\file.txt"),
        ("no such name in a folder", INSIDE),
        ("a file with a `\\` at its end", "file.txt\\"),
        ("no such name with a `\\` at its end", "nothing\\"),
    ] {
        say!(out, "{called}");
        if name != FILE {
            say!(out, "  `DeleteFileW`: {}", paper.deletes(name))
        }
        if name != FOLDER {
            say!(out, "  `RemoveDirectoryW`: {}", paper.removes(name))
        }
        let error = error_of(paper.tries(name, REMOVES, ALL, THERE, AS_IT_IS));
        say!(out, "  opened to remove, as libuv does it: {error}");
        let by = |option| paper.opens_as(name, REMOVES, option).as_u32();
        say!(
            out,
            "  by the folder's handle, as Go does it: {:#x}, as a file {:#x}, as a folder {:#x}",
            by(OpenOptions::NONE),
            by(OpenOptions::NO_FOLDER),
            by(OpenOptions::A_FOLDER)
        );
        say!(
            out,
            "  both are there: {} {}",
            paper.is_there(FILE),
            paper.is_there(FOLDER)
        )
    }
    say!(out, "`DeleteFileW` for the file: {}", paper.deletes(FILE));
    say!(
        out,
        "`RemoveDirectoryW` for the folder with a `\\` at its end: {}",
        paper.removes("folder\\")
    );
    say!(
        out,
        "  both are there: {} {}",
        paper.is_there(FILE),
        paper.is_there(FOLDER)
    )
}
#[test]
fn names_go_as_on_windows() {
    let mut out = Said::default();
    // The first line of the program has no head. It's the looks at a file that nobody removes.
    for part in [
        by_handle,
        taken_back,
        read_only,
        folders,
        rights,
        copies,
        with_the_handle,
        names,
    ] {
        part(&mut out)
    }
    say!(out, "the folder goes: true");
    out.is_what_windows_says(RECORDED, &But::default())
}

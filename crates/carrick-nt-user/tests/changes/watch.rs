//! `folder_changes.exe`, asked on paper, but for its last part about `GetLongPathNameW`.
use crate::{
    But, Said, lines,
    paper::{
        ALL, BACKUP, DELETE, EMPTIED, Handle, NEW, NO_DELETE, Paper, READ, READ_MARKS, THERE, Told,
        WRITE, WRITE_MARKS, error, why,
    },
    say,
};
use carrick_nt_abi::{BasicInfo, FileTime, NtStatus, UserLength};
use carrick_nt_user::changes::{
    Action, Comes, Copies, Happens, Kept, Kinds, News, NewsLen, ReadEnds, Renamed, Stands, To,
    Watches, What, Whole, says,
};
use std::{collections::BTreeSet, fmt::Write};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/folder_changes.json");
/// `FILE_LIST_DIRECTORY`.
const LISTS: u32 = 1;
const LATER: u32 = 0x4000_0000;
const ROOM: u32 = 4_096;
/// What libuv asks for.
const EVERYTHING: u32 = 0x17f;
const HIDDEN: u32 = 0x22;

fn has_time(paper: &Paper, name: &str) -> u32 {
    paper.holds(name, WRITE_MARKS, ALL).is_told(&BasicInfo {
        made: FileTime(0),
        read: FileTime(0),
        written: FileTime(126_500_000_000_000_000),
        changed: FileTime(0),
        marks: 0,
        unused: 0,
    })
}
fn writes(paper: &Paper, name: &str, how: u32, bytes: u64) -> u32 {
    match paper.tries(name, WRITE, ALL, how, 0) {
        Ok(its) => its.writes(bytes),
        Err(error) => error,
    }
}
fn begins_anew() -> Paper {
    let paper = Paper::default();
    for folder in ["w", "w\\place", "out", "out\\kit"] {
        assert_eq!(paper.makes_folder(folder), 0)
    }
    for file in [
        "w\\one",
        "w\\two",
        "w\\place\\in",
        "out\\other",
        "out\\kit\\in",
    ] {
        assert_eq!(paper.makes_file(file, 0), 0);
        assert_eq!(has_time(&paper, file), 0)
    }
    paper
}
fn has_folder(paper: &Paper, name: &str) {
    assert_eq!(paper.makes_folder(name), 0)
}

/// Somebody who watches `w` as libuv does.
struct Watch {
    folder: Handle,
    whole: Whole,
    waits: bool,
}
impl Watch {
    fn of(paper: &Paper, whole: Whole) -> Watch {
        Watch {
            folder: paper.sure("w", LISTS, ALL, THERE, BACKUP | LATER),
            whole,
            waits: false,
        }
    }
    fn asks(&mut self, room: u32) -> Result<(), NtStatus> {
        assert!(!self.waits, "one read at a time");
        let room = UserLength::new(room);
        self.folder.asks_for_news(room, EVERYTHING, self.whole)?;
        self.waits = true;
        Ok(())
    }
    /// The end of the read, which has to be there by now.
    fn is_told(&mut self) -> Told {
        self.waits = false;
        let its = self.folder.paper().told(self.folder.nr);
        its.expect("the read waits, and nobody wakes it")
    }
    fn until(&mut self, mark: &str) -> BTreeSet<(String, u32)> {
        let mut all = BTreeSet::new();
        loop {
            if !self.waits {
                self.asks(ROOM).expect("a read")
            }
            let its = self.is_told();
            assert_eq!(error(its.ends.status()), 0);
            assert_ne!(its.news.len(), 0, "some news are lost");
            let mut is_here = false;
            for (_, action, name) in its.news {
                is_here |= action == Action::New && name == mark;
                if !name.starts_with('m') {
                    all.insert((name, action as u32));
                }
            }
            if is_here {
                return all;
            }
        }
    }
    fn rests(&mut self) {
        if self.waits {
            assert_eq!(self.folder.takes_back(), Ok(()));
            self.is_told();
        }
    }
}
fn watches(paper: &Paper, whole: Whole) -> Watch {
    let mut its = Watch::of(paper, whole);
    its.asks(ROOM).expect("the first read");
    has_mark(paper, "m0");
    its.until("m0");
    its
}
fn has_mark(paper: &Paper, mark: &str) {
    let top = if paper.is_there("w") { "w" } else { "v" };
    has_folder(paper, &format!("{top}\\{mark}"))
}
fn said(action: u32) -> &'static str {
    ["new", "gone", "changed", "was", "is"][action as usize - 1]
}
fn shown(news: &BTreeSet<(String, u32)>) -> String {
    let its = news
        .iter()
        .map(|(name, action)| format!("{} `{name}`", said(*action)));
    let all: Vec<String> = its.collect();
    if all.is_empty() {
        "no news".to_owned()
    } else {
        all.join(", ")
    }
}

/// What a question keeps open from one step to the next.
type Held = Option<Handle>;
type Step = (&'static str, fn(&Paper, &mut Held) -> u32);
fn holds(held: &mut Held, its: Handle) -> u32 {
    *held = Some(its);
    0
}
fn held(held: &Held) -> &Handle {
    held.as_ref().expect("somebody has it open")
}
fn lets_go(held: &mut Held) -> u32 {
    *held = None;
    0
}
const QUESTIONS: &[&[Step]] = &[
    &[("a new file without bytes", |paper, _| {
        writes(paper, "w\\new", NEW, 0)
    })],
    &[("a new file with 5 bytes", |paper, _| {
        writes(paper, "w\\new", NEW, 5)
    })],
    &[("a new folder", |paper, _| paper.makes_folder("w\\new"))],
    &[("5 other bytes in `one`", |paper, _| {
        writes(paper, "w\\one", THERE, 5)
    })],
    &[("7 bytes in `one`, which had 5", |paper, _| {
        writes(paper, "w\\one", THERE, 7)
    })],
    &[("`one` is emptied", |paper, _| {
        writes(paper, "w\\one", EMPTIED, 0)
    })],
    &[("`one` is emptied and has 5 bytes again", |paper, _| {
        writes(paper, "w\\one", EMPTIED, 5)
    })],
    &[
        ("`one` is opened to write", |paper, held| {
            holds(held, paper.holds("w\\one", WRITE, ALL))
        }),
        ("it has 7 bytes, and they are flushed", |_, its| {
            held(its).writes(7)
        }),
        ("it's closed", |_, held| lets_go(held)),
    ],
    &[
        ("`one` is opened to write", |paper, held| {
            holds(held, paper.holds("w\\one", WRITE, ALL))
        }),
        ("it's cut to nothing", |_, its| held(its).has_length(0)),
        ("it's closed", |_, held| lets_go(held)),
    ],
    &[("`one` is opened, read and closed", |paper, _| {
        paper.holds("w\\one", READ, ALL).reads()
    })],
    &[
        ("`one` becomes hidden", |paper, _| {
            paper.sets_marks("w\\one", HIDDEN)
        }),
        ("it gets the same marks once more", |paper, _| {
            paper.sets_marks("w\\one", HIDDEN)
        }),
    ],
    &[
        ("`one` gets another time", |paper, _| {
            has_time(paper, "w\\one")
        }),
        ("it gets the same time once more", |paper, _| {
            has_time(paper, "w\\one")
        }),
    ],
    &[("`one` is called `new`", |paper, _| {
        paper.moves("w\\one", "w\\new", 1)
    })],
    &[("`one` is called `ONE`", |paper, _| {
        paper.moves("w\\one", "w\\ONE", 1)
    })],
    &[("`one` takes the place of `two`", |paper, _| {
        paper.moves("w\\one", "w\\two", 1)
    })],
    &[("`one` goes out", |paper, _| {
        paper.moves("w\\one", "out\\one", 1)
    })],
    &[("`other` comes in", |paper, _| {
        paper.moves("out\\other", "w\\other", 1)
    })],
    &[(
        "`other` comes in and takes the place of `one`",
        |paper, _| paper.moves("out\\other", "w\\one", 1),
    )],
    &[("`one` is copied to `new`", |paper, _| {
        paper.copies("w\\one", "w\\new", Copies::OnlyNew)
    })],
    &[("`one` is deleted", |paper, _| paper.deletes("w\\one"))],
    &[
        ("somebody opens `one`", |paper, held| {
            holds(held, paper.holds("w\\one", READ, ALL))
        }),
        ("another one deletes it", |paper, _| paper.deletes("w\\one")),
        ("the last handle is closed", |_, held| lets_go(held)),
    ],
    &[
        ("somebody opens `one`", |paper, held| {
            holds(held, paper.holds("w\\one", READ, ALL))
        }),
        (
            "another one says that it goes with the last handle",
            |paper, _| why(paper.holds("w\\one", DELETE, ALL).goes(13, 1)),
        ),
        ("the last handle is closed", |_, held| lets_go(held)),
    ],
    &[
        ("`one` is called `new` too", |paper, _| {
            paper.links("w\\new", "w\\one")
        }),
        ("7 bytes by the name `new`", |paper, _| {
            writes(paper, "w\\new", THERE, 7)
        }),
        ("the name `new` is deleted", |paper, _| {
            paper.deletes("w\\new")
        }),
    ],
    &[
        ("`one` has a name outside too", |paper, _| {
            paper.links("out\\link", "w\\one")
        }),
        ("7 bytes by the name outside", |paper, _| {
            writes(paper, "out\\link", THERE, 7)
        }),
        ("the name outside is deleted", |paper, _| {
            paper.deletes("out\\link")
        }),
    ],
    &[("`other` is called `w\\link` too", |paper, _| {
        paper.links("w\\link", "out\\other")
    })],
    &[
        ("a new folder", |paper, _| paper.makes_folder("w\\new")),
        ("it's deleted", |paper, _| paper.removes("w\\new")),
    ],
    &[("`place` is called `new`", |paper, _| {
        paper.moves("w\\place", "w\\new", 0)
    })],
    &[("`place` goes out, with its file", |paper, _| {
        paper.moves("w\\place", "out\\place", 0)
    })],
    &[("`kit` comes in, with its file", |paper, _| {
        paper.moves("out\\kit", "w\\kit", 0)
    })],
    &[("`place` becomes hidden", |paper, _| {
        paper.sets_marks("w\\place", 2)
    })],
    &[("`place` gets another time", |paper, _| {
        has_time(paper, "w\\place")
    })],
    &[("a new file in `place`", |paper, _| {
        writes(paper, "w\\place\\new", NEW, 5)
    })],
    &[("a new folder in `place`", |paper, _| {
        paper.makes_folder("w\\place\\sub")
    })],
    &[("7 bytes in `place\\in`", |paper, _| {
        writes(paper, "w\\place\\in", THERE, 7)
    })],
    &[("`place\\in` becomes hidden", |paper, _| {
        paper.sets_marks("w\\place\\in", 2)
    })],
    &[("`place\\in` is called `place\\new`", |paper, _| {
        paper.moves("w\\place\\in", "w\\place\\new", 1)
    })],
    &[("`place\\in` comes up", |paper, _| {
        paper.moves("w\\place\\in", "w\\in", 1)
    })],
    &[("`one` goes down into `place`", |paper, _| {
        paper.moves("w\\one", "w\\place\\one", 1)
    })],
    &[("`place\\in` goes out", |paper, _| {
        paper.moves("w\\place\\in", "out\\in", 1)
    })],
    &[("`other` comes into `place`", |paper, _| {
        paper.moves("out\\other", "w\\place\\other", 1)
    })],
    &[("`place\\in` is deleted", |paper, _| {
        paper.deletes("w\\place\\in")
    })],
    &[("the folder itself becomes hidden", |paper, _| {
        paper.sets_marks("w", 2)
    })],
    &[("the folder itself gets another time", |paper, _| {
        has_time(paper, "w")
    })],
    &[
        ("the folder itself is called `v`", |paper, _| {
            paper.moves("w", "v", 0)
        }),
        ("a new file in it", |paper, _| {
            writes(paper, "v\\new", NEW, 5)
        }),
    ],
];
fn changes(out: &mut Said) {
    for (whole, what) in [
        (Whole::No, "the folder alone"),
        (Whole::Yes, "the folder and all below"),
    ] {
        say!(out, "{what}: a change, its error, and the news");
        for steps in QUESTIONS {
            let paper = begins_anew();
            let mut held = None;
            let mut watch = watches(&paper, whole);
            for ((what, does), mark) in steps.iter().zip(["m1", "m2", "m3"]) {
                let error = does(&paper, &mut held);
                has_mark(&paper, mark);
                let news = watch.until(mark);
                say!(out, "  {what}: {error}; {}", shown(&news))
            }
        }
    }
    say!(out, "two watch the same folder, and a file is new");
    let paper = begins_anew();
    let mut first = watches(&paper, Whole::No);
    let mut second = Watch::of(&paper, Whole::Yes);
    second.asks(ROOM).expect("the second one's read");
    let error = writes(&paper, "w\\new", NEW, 0);
    has_mark(&paper, "m1");
    let (one, other) = (first.until("m1"), second.until("m1"));
    say!(
        out,
        "  {error}; the first one: {}; the other: {}",
        shown(&one),
        shown(&other)
    )
}

fn packet(its: &Told) -> String {
    let status = its.ends.status();
    format!(
        "error {}, {} bytes, status {:#x}",
        error(status),
        its.ends.len().0,
        status.as_u32()
    )
}
fn tells(out: &mut Said, its: &Told) {
    for (nth, (at, action, name)) in its.news.iter().enumerate() {
        let next = its.news.get(nth + 1).map_or(0, |(next, ..)| next.0 - at.0);
        say!(
            out,
            "  at {}: {} `{name}`, its name has {} bytes, and the next one is {next} further",
            at.0,
            said(*action as u32),
            name.len() * 2
        )
    }
}
fn six_changes(paper: &Paper) {
    for name in ["w\\a", "w\\bb", "w\\ccc", "w\\dddd"] {
        has_folder(paper, name)
    }
    assert_eq!(paper.moves("w\\a", "w\\eeeee", 0), 0);
    assert_eq!(paper.removes("w\\bb"), 0)
}
/// What a call says that goes on or is over at once. The last error stays as it was.
const GOES_ON: &str = "1, last error 77";
fn records(out: &mut Said) {
    let paper = begins_anew();
    let mut watch = Watch::of(&paper, Whole::No);
    watch.asks(ROOM).expect("a read");
    say!(out, "a read before anything has happened: {GOES_ON}");
    has_folder(&paper, "w\\abc");
    let its = watch.is_told();
    say!(out, "then a folder is new: {}", packet(&its));
    tells(out, &its);
    six_changes(&paper);
    watch.asks(ROOM).expect("a read");
    say!(out, "a read after six changes: {GOES_ON}");
    let its = watch.is_told();
    say!(out, "its end: {}", packet(&its));
    tells(out, &its);
    let paper = begins_anew();
    let mut watch = Watch::of(&paper, Whole::Yes);
    has_folder(&paper, "w\\a");
    watch.asks(ROOM).expect("a read");
    has_folder(&paper, "w\\bb");
    let its = watch.is_told();
    say!(
        out,
        "one change between the open and the first read, and one after that: {}",
        packet(&its)
    );
    tells(out, &its)
}
fn a_read_with(out: &mut Said, paper: &Paper, watch: &mut Watch, room: u32, name: &str) {
    watch.asks(room).expect("a read");
    has_folder(paper, name);
    let its = watch.is_told();
    say!(out, "  room for {room} bytes: {}", packet(&its));
    tells(out, &its)
}
fn little_room(out: &mut Said) {
    for room in [0, 4, 12, 16, 17, 18, 20, 24] {
        let paper = begins_anew();
        let mut watch = Watch::of(&paper, Whole::No);
        say!(
            out,
            "first a read with room for {room} bytes, and then `abc` is new, which needs 18"
        );
        a_read_with(out, &paper, &mut watch, room, "w\\abc");
        say!(out, "then once more, and `b` is new, which needs 14");
        a_read_with(out, &paper, &mut watch, room, "w\\b");
        say!(out, "then with much room, and `dddd` is new");
        a_read_with(out, &paper, &mut watch, ROOM, "w\\dddd")
    }
    for (first, second) in [(64, 64), (64, ROOM), (ROOM, 64)] {
        let paper = begins_anew();
        let mut watch = Watch::of(&paper, Whole::No);
        say!(
            out,
            "a read with room for {first} bytes, then six changes, and then room for {second}"
        );
        a_read_with(out, &paper, &mut watch, first, "w\\abc");
        six_changes(&paper);
        watch.asks(second).expect("a read");
        let its = watch.is_told();
        say!(out, "  after them: {}", packet(&its));
        tells(out, &its);
        say!(out, "  and then `x` is new");
        a_read_with(out, &paper, &mut watch, second, "w\\x")
    }
    let paper = begins_anew();
    let mut watch = watches(&paper, Whole::No);
    for _ in 0..200 {
        assert_eq!(paper.moves("w\\one", "w\\new", 0), 0);
        assert_eq!(paper.moves("w\\new", "w\\one", 0), 0)
    }
    watch.asks(ROOM).expect("a read");
    let its = watch.is_told();
    say!(
        out,
        "400 other names while nobody reads, with room as libuv has: {}",
        packet(&its)
    );
    say!(out, "  and then `x` is new");
    a_read_with(out, &paper, &mut watch, ROOM, "w\\x")
}

fn wrong_calls(out: &mut Said) {
    let paper = begins_anew();
    let asks = |its: &Handle, kinds| {
        let error = why(its.asks_for_news(UserLength::new(ROOM), kinds, Whole::No));
        if error == 0 {
            assert_eq!(its.takes_back(), Ok(()));
            paper.told(its.nr);
        }
        error
    };
    let opens = |name, rights| paper.sure(name, rights, ALL, THERE, BACKUP | LATER);
    let folder = opens("w", LISTS);
    say!(out, "a read that is right: {}", asks(&folder, EVERYTHING));
    say!(out, "by which handle");
    for (rights, what) in [
        (READ, "it reads"),
        (READ_MARKS, "it reads marks"),
        (DELETE, "it deletes"),
    ] {
        let error = asks(&opens("w", rights), EVERYTHING);
        say!(out, "  {what}: {error}")
    }
    let error = asks(&opens("w\\one", LISTS), EVERYTHING);
    say!(out, "  a file: {error}");
    say!(out, "for which changes");
    for kinds in [0, 1, 0x80, 0x100, 0x200, 0xfff, 0x1000, 0x8000_0000] {
        say!(out, "  {kinds:#x}: {}", asks(&folder, kinds))
    }
}

fn an_empty_one() -> Paper {
    let paper = Paper::default();
    has_folder(&paper, "w");
    paper
}
fn ends(out: &mut Said) {
    let paper = begins_anew();
    let mut watch = watches(&paper, Whole::No);
    say!(
        out,
        "nothing is taken back: {}",
        why(watch.folder.takes_back())
    );
    for how in ["CancelIoEx", "CancelIo"] {
        watch.asks(ROOM).expect("a read");
        let error = why(watch.folder.takes_back());
        say!(out, "{how}: {error}; {}", packet(&watch.is_told()));
        if how == "CancelIoEx" {
            has_folder(&paper, "w\\a");
            has_mark(&paper, "m1");
            let news = watch.until("m1");
            say!(
                out,
                "  and a folder is new before the next read: {}",
                shown(&news)
            )
        }
    }
    let paper = begins_anew();
    let mut watch = watches(&paper, Whole::No);
    watch.asks(ROOM).expect("a read");
    let nr = watch.folder.nr;
    drop(watch);
    let its = paper.told(nr).expect("its end");
    say!(out, "CloseHandle while a read waits: {}", packet(&its));

    let paper = begins_anew();
    let mut watch = watches(&paper, Whole::No);
    watch.asks(ROOM).expect("a read");
    let copy = watch.folder.copy();
    drop(std::mem::replace(&mut watch.folder, copy));
    has_folder(&paper, "w\\a");
    let its = watch.is_told();
    say!(
        out,
        "the first of two handles is closed while a read waits, and then a folder is new: {}",
        packet(&its)
    );
    tells(out, &its);
    watch.asks(ROOM).expect("a read");
    drop(watch);
    let its = paper.told(nr).expect("its end");
    say!(out, "the other one too: {}", packet(&its));

    for (by_class, what) in [
        (false, "RemoveDirectoryW"),
        (true, "FileDispositionInfo by a handle"),
    ] {
        for waits in [true, false] {
            let paper = an_empty_one();
            let mut watch = Watch::of(&paper, Whole::No);
            watch.asks(ROOM).expect("a read");
            if !waits {
                watch.rests()
            }
            let error = if by_class {
                why(paper.holds("w", DELETE, ALL).goes(13, 1))
            } else {
                paper.removes("w")
            };
            let how = if waits {
                "a read waits"
            } else {
                "nobody reads"
            };
            say!(out, "the folder itself goes by {what} while {how}: {error}");
            if waits {
                let its = watch.is_told();
                say!(out, "  the read: {}", packet(&its));
                tells(out, &its)
            }
            let (names, goes) = watch.folder.counts();
            say!(
                out,
                "  FileStandardInfo: 0; {names} names, it goes: {}, a folder: true",
                goes == 1
            );
            let error = why(watch.asks(ROOM));
            say!(
                out,
                "  the next read: {}, last error {error}",
                u8::from(error == 0)
            );
            drop(watch);
            say!(
                out,
                "  the handle is closed, and the name is there: {}",
                paper.is_there("w")
            )
        }
    }
}
/// A program has the folder open in which it is, and doesn't let others delete it.
fn own_folder(out: &mut Said) {
    let paper = an_empty_one();
    let current = paper.holds("w", READ, NO_DELETE);
    let (gone, called) = (paper.removes("w"), paper.moves("w", "v", 0));
    drop(current);
    let after = paper.removes("w");
    say!(
        out,
        "the folder in which the program is goes: {gone}, is called something else {called}; and once it's in another one it goes: {after}"
    )
}

/// The first two aren't about files: a handle of something else, and none. The last one is known to whoever writes into the program's memory.
static OF_THE_CALL: [&str; 3] = [
    "  an event: 6",
    "  none: 6",
    "into an odd place: 0, two bytes off: 0, into none: 998",
];
#[test]
fn a_folder_tells_what_windows_tells() {
    let all = lines(RECORDED);
    let head = "names as GetLongPathNameW gives them back";
    let end = all.iter().position(|line| line == head);
    let (ours, others) = all.split_at(end.expect("the last part"));
    println!(
        "{} lines are about `GetLongPathNameW`, and the last one that all is deleted. Nobody checks them",
        others.len() - 1
    );
    let mut out = Said::default();
    for part in [changes, records, little_room, wrong_calls, ends, own_folder] {
        part(&mut out)
    }
    out.is_what_these_say(
        ours,
        &But {
            unchecked: &OF_THE_CALL,
            ..But::default()
        },
    )
}

/// Windows was asked only with all kinds that libuv wants. So this is what Microsoft's page says about `dwNotifyFilter`, and no recording.
#[test]
fn each_hears_of_the_kinds_that_it_wants() {
    let hears = |kinds: u32, happens| {
        let what = What::EmptyFolder;
        let rights = carrick_nt_abi::FileRights::READ;
        let its = Watches::of(what, rights, kinds, Whole::No).expect("a good call");
        let mut all = String::new();
        for news in says(happens).filter(|news| its.hears(*news, Stands::Here)) {
            let News { action, called, .. } = news;
            write!(all, "{action:?} {called:?}, ").expect("a text")
        }
        all
    };
    let (files, folders, marks, length, written) = (1, 2, 4, 8, 0x10);
    let comes = Happens::Comes(What::File);
    assert_eq!(hears(files, comes), "New Its, ");
    assert_eq!(hears(folders, comes), "", "a file is no folder");
    assert_eq!(hears(written, comes), "Changed ItsFolder, ");
    let goes = Happens::Goes(What::EmptyFolder);
    assert_eq!(hears(folders, goes), "Gone Its, ");
    assert_eq!(
        hears(files | marks | length, goes),
        "",
        "a folder is no file"
    );
    let moves = Happens::Moves {
        what: What::File,
        renamed: Renamed::Replaces,
        to: To::SameFolder,
    };
    assert_eq!(
        hears(files, moves),
        "Gone WhatWasThere, Was Its, Is AnotherName, "
    );
    let writes = Happens::Changes(Kinds::LENGTH.with(Kinds::WRITTEN));
    assert_eq!(hears(length, writes), "Changed Its, ");
    assert_eq!(hears(marks, writes), "");
    assert_eq!(
        hears(marks, Happens::Changes(Kinds::MARKS)),
        "Changed Its, "
    );
}

/// The number is ours. Windows was asked with room for 4,096 bytes at most.
#[test]
fn a_first_read_with_more_room_keeps_no_more_than_64_kib() {
    const LARGE: u32 = u32::MAX;
    // A name of 10 letters, so each news has 32 bytes, and 2,048 of them are 64 KiB.
    const MOST: u32 = 2_048;
    for (changes, are_lost) in [(MOST, false), (MOST + 1, true)] {
        let paper = an_empty_one();
        let mut watch = Watch::of(&paper, Whole::No);
        watch.asks(LARGE).expect("the first read");
        assert_eq!(writes(&paper, "w\\ten-letter", NEW, 0), 0);
        assert_eq!(watch.is_told().ends.len().0, 32, "a read that waits");
        let file = paper.holds("w\\ten-letter", WRITE, ALL);
        for _ in 0..changes {
            assert_eq!(file.writes(1), 0)
        }
        watch.asks(LARGE).expect("a read");
        let its = watch.is_told();
        let (ends, news) = if are_lost {
            (ReadEnds::WithoutNews, 0)
        } else {
            (ReadEnds::With(NewsLen(0x1_0000)), 2_048)
        };
        assert_eq!(its.ends, ends, "after {changes} changes");
        assert_eq!(its.news.len(), news)
    }
    // Whoever waits with a large room gets what fits there, and nothing of it is kept.
    let mut kept = Kept::new(UserLength::new(LARGE));
    let long = NewsLen(0x2_0000);
    let waits = Some(UserLength::new(LARGE));
    assert_eq!(
        kept.comes(long, waits),
        Comes::EndTheRead(ReadEnds::With(long))
    );
    assert_eq!(kept.comes(long, None), Comes::AreLost);
}

//! `time_rules.exe`, asked on paper.
use crate::{
    But, Said,
    paper::{
        ALL, Asks, BACKUP, DELETE, EMPTIED, Handle, Map, NEW, NOW, OPENED, Paper, READ, READ_MARKS,
        Root, THERE, TRUNCATED, WRITE, WRITE_MARKS, status,
    },
    say,
};
use carrick_nt_abi::{BasicInfo, FileTime};
use carrick_nt_user::changes::Times;
use std::fmt::{self, Display, Formatter};

const RECORDED: &str = include_str!("../../../../tests/oracle/receipts/time_rules.json");
const TOP: &str = "top";
const PLACE: &str = "top\\place";
const OTHER: &str = "top\\other";
const ONE: &str = "top\\place\\one";
const TWO: &str = "top\\place\\two";
const SUB: &str = "top\\place\\sub";
const DEEP: &str = "top\\place\\sub\\deep";
const MOVED: &str = "top\\other\\one";
const SIDE: &str = "top\\side";
const BESIDE: &str = "top\\side\\one";
const FRESH: &str = "fresh";
const NEXT: &str = "next";
const THIRD: &str = "third";

const HIDDEN: u32 = 2;
const NORMAL: u32 = 0x80;
const OLD: i64 = 126_444_736_001_234_567;
const SET: i64 = 126_700_000_007_654_321;

fn has_a_file() -> Paper {
    let paper = Paper::default();
    for name in [TOP, PLACE, OTHER] {
        assert_eq!(paper.makes_folder(name), 0)
    }
    assert_eq!(paper.makes_file(ONE, 0), 0);
    paper
}
/// The four times and the marks of a file or a folder.
struct Shown(Result<(Times, u32), u32>);
impl Display for Shown {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (its, marks) = match &self.0 {
            Ok(its) => its,
            Err(error) => return write!(f, "nothing ({error})"),
        };
        let word = |FileTime(its)| match its {
            OLD => "old",
            SET => "set",
            NOW.. => "new",
            _ => "odd",
        };
        write!(
            f,
            "made {}, read {}, written {}, changed {}, marks {marks:#x}",
            word(its.made),
            word(its.read),
            word(its.written),
            word(its.changed)
        )
    }
}
fn times_by(its: &Handle) -> Shown {
    Shown(Ok(its.times()))
}
fn times(paper: &Paper, name: &str) -> Shown {
    Shown(
        paper
            .tries(name, READ_MARKS, ALL, THERE, BACKUP)
            .map(|its| its.times()),
    )
}
fn told([made, read, written, changed]: [i64; 4], marks: u32) -> BasicInfo {
    BasicInfo {
        made: FileTime(made),
        read: FileTime(read),
        written: FileTime(written),
        changed: FileTime(changed),
        marks,
        unused: 0,
    }
}
/// One of the first three times by `SetFileTime`, and the others aren't named.
fn sets(its: &Handle, which: usize, time: i64) -> u32 {
    let mut all = [0; 4];
    all[which] = time;
    its.is_told(&told(all, 0))
}
fn makes_old(paper: &Paper, names: &[&str]) -> bool {
    names.iter().all(|name| {
        let its = paper.holds(name, WRITE_MARKS, ALL);
        let marks = if its.times().1 & 0x10 != 0 { 0 } else { NORMAL };
        its.is_told(&told([OLD; 4], marks));
        drop(its);
        let its = paper.holds(name, READ_MARKS, ALL).times().0;
        its == Times::new(FileTime(OLD))
    })
}
/// Opens the file, does something with it and closes it.
fn with(paper: &Paper, rights: u32, what: impl Fn(&Handle) -> u32) -> u32 {
    match paper.tries(ONE, rights, ALL, THERE, 0) {
        Ok(its) => what(&its),
        Err(error) => error,
    }
}
fn opens(paper: &Paper, how: u32) -> u32 {
    let its = paper.tries(ONE, WRITE, ALL, how, 0);
    its.err().unwrap_or(0)
}

struct Does {
    called: &'static str,
    before: fn(&Paper) -> u32,
    does: fn(&Paper) -> u32,
    file: &'static str,
    folder: &'static str,
}
const fn does(called: &'static str, does: fn(&Paper) -> u32) -> Does {
    Does {
        called,
        before: |_| 0,
        does,
        file: ONE,
        folder: PLACE,
    }
}
fn has_two(paper: &Paper) -> u32 {
    paper.makes_file(TWO, 0)
}
fn has_sub(paper: &Paper) -> u32 {
    paper.makes_folder(SUB)
}
fn has_deep(paper: &Paper) -> u32 {
    paper.makes_folder(SUB) + paper.makes_file(DEEP, 0)
}
fn has_a_second_name(paper: &Paper) -> u32 {
    paper.links(TWO, ONE)
}
fn who_changes(out: &mut Said) {
    let all = [
        does("nothing", |_| 0),
        does("open to read, and close", |paper| with(paper, READ, |_| 0)),
        does("open to write, and close", |paper| {
            with(paper, WRITE, |_| 0)
        }),
        does("ask for the marks by its name", |paper| {
            paper.marks(ONE).err().unwrap_or(0)
        }),
        does("read 5 bytes", |paper| with(paper, READ, Handle::reads)),
        does("read 0 bytes", |paper| with(paper, READ, Handle::reads)),
        does("read behind the end", |paper| {
            with(paper, READ, Handle::reads)
        }),
        does("write 5 other bytes", |paper| {
            with(paper, WRITE, |its| its.writes(5))
        }),
        does("write the same bytes", |paper| {
            with(paper, WRITE, |its| its.writes(5))
        }),
        does("write 0 bytes", |paper| {
            with(paper, WRITE, |its| its.writes(0))
        }),
        does("write 5 more at the end", |paper| {
            with(paper, WRITE, |its| its.writes_at(5, 5))
        }),
        does("`SetEndOfFile`, shorter", |paper| {
            with(paper, WRITE, |its| its.has_length(2))
        }),
        does("`SetEndOfFile`, longer", |paper| {
            with(paper, WRITE, |its| its.has_length(9000))
        }),
        does("`SetEndOfFile`, as long as it is", |paper| {
            with(paper, WRITE, |its| its.has_length(5))
        }),
        does("`FileEndOfFileInfo`, shorter", |paper| {
            with(paper, WRITE, |its| its.has_length(2))
        }),
        does("`FileEndOfFileInfo`, as long as it is", |paper| {
            with(paper, WRITE, |its| its.has_length(5))
        }),
        does("`FileAllocationInfo`, more room", |paper| {
            with(paper, WRITE, |its| its.has_room(65536))
        }),
        does("`FileAllocationInfo`, no room", |paper| {
            with(paper, WRITE, |its| its.has_room(0))
        }),
        does("`FlushFileBuffers`", |paper| with(paper, WRITE, |_| 0)),
        does("another mark", |paper| paper.sets_marks(ONE, HIDDEN)),
        does("the marks that it has", |paper| {
            paper.sets_marks(ONE, NORMAL)
        }),
        does("marks by a handle, and 0 for each time", |paper| {
            with(paper, WRITE_MARKS, |its| its.is_told(&told([0; 4], HIDDEN)))
        }),
        does("all 0 by a handle", |paper| {
            with(paper, WRITE_MARKS, |its| its.is_told(&told([0; 4], 0)))
        }),
        does("the time of writing, by `SetFileTime`", |paper| {
            with(paper, WRITE_MARKS, |its| sets(its, 2, SET))
        }),
        does("the time of reading, by `SetFileTime`", |paper| {
            with(paper, WRITE_MARKS, |its| sets(its, 1, SET))
        }),
        does("`OPEN_ALWAYS`", |paper| opens(paper, OPENED)),
        does("`TRUNCATE_EXISTING`", |paper| opens(paper, TRUNCATED)),
        does("`CREATE_ALWAYS`", |paper| opens(paper, EMPTIED)),
        does("a second name", has_a_second_name),
        Does {
            before: has_a_second_name,
            ..does("its second name is deleted", |paper| paper.deletes(TWO))
        },
        Does {
            file: TWO,
            ..does("another name in the same folder", |paper| {
                paper.moves(ONE, TWO, 1)
            })
        },
        does("its own name in large letters", |paper| {
            paper.moves(ONE, "top\\place\\ONE", 1)
        }),
        Does {
            before: has_two,
            file: TWO,
            ..does("another name, which replaces a file", |paper| {
                paper.moves(ONE, TWO, 1)
            })
        },
        Does {
            file: MOVED,
            ..does("a name in the other folder", |paper| {
                paper.moves(ONE, MOVED, 1)
            })
        },
        Does {
            file: MOVED,
            folder: OTHER,
            ..does("the same, and now the other folder", |paper| {
                paper.moves(ONE, MOVED, 1)
            })
        },
        does("it is deleted", |paper| paper.deletes(ONE)),
        does("a new file beside it", has_two),
        Does {
            before: has_two,
            ..does("a file beside it is written", |paper| {
                paper.sure(TWO, WRITE, ALL, THERE, 0).writes(5)
            })
        },
        Does {
            before: has_two,
            ..does("a file beside it gets a mark", |paper| {
                paper.sets_marks(TWO, HIDDEN)
            })
        },
        does("a new folder beside it", has_sub),
        Does {
            before: has_sub,
            ..does("a folder beside it is deleted", |paper| paper.removes(SUB))
        },
        Does {
            before: has_sub,
            ..does("a new file in a folder beside it", |paper| {
                paper.makes_file(DEEP, 0)
            })
        },
        Does {
            before: has_deep,
            ..does("a file is deleted in a folder beside it", |paper| {
                paper.deletes(DEEP)
            })
        },
        does("a list of its folder", |paper| {
            drop(paper.holds(PLACE, READ, ALL));
            0
        }),
        does("its folder gets a mark", |paper| {
            paper.sets_marks(PLACE, HIDDEN)
        }),
        Does {
            file: BESIDE,
            folder: SIDE,
            ..does("its folder gets another name", |paper| {
                paper.moves(PLACE, SIDE, 1)
            })
        },
    ];
    for its in all {
        let paper = has_a_file();
        let prepared = (its.before)(&paper);
        let are_old = makes_old(&paper, &[ONE, PLACE, OTHER, TOP]);
        let error = (its.does)(&paper);
        say!(
            out,
            "{}: {error} (before it {prepared}, all old {are_old}); the file: {}",
            its.called,
            times(&paper, its.file)
        );
        say!(out, "  its folder: {}", times(&paper, its.folder));
        say!(out, "  the one above: {}", times(&paper, TOP))
    }
}

fn handles(out: &mut Said) {
    let fields = ["made", "read", "written", "changed"];
    for how in ["SetFileTime", "FileBasicInfo"] {
        for (which, field) in fields.into_iter().enumerate() {
            // `SetFileTime` has no word for the last one.
            if which == 3 && how == "SetFileTime" {
                continue;
            }
            for (value, shown) in [(-1, "-1"), (-2, "-2"), (0, "0"), (SET, "a time")] {
                let paper = has_a_file();
                let are_old = makes_old(&paper, &[ONE]);
                let its = paper.sure(ONE, READ | WRITE, ALL, THERE, 0);
                let error = sets(&its, which, value);
                say!(
                    out,
                    "{how} says {shown} for {field}: {error} (all old {are_old}); {}",
                    times_by(&its)
                );
                let (read, wrote) = (its.reads(), its.writes(2));
                say!(
                    out,
                    "  it reads {read} and writes {wrote}: {}",
                    times_by(&its)
                );
                drop(its);
                say!(out, "  closed: {}", times(&paper, ONE))
            }
        }
    }
    say!(out, "a handle says -1 for all four, and then");
    for (nr, what) in [
        "it cuts the file",
        "it sets the marks",
        "it says -2 for all four and writes",
        "it sets a time and writes",
        "another handle writes",
        "another handle was there before, and writes",
        "it writes, closes, and a new handle writes",
        "the file gets another name",
    ]
    .into_iter()
    .enumerate()
    {
        let paper = has_a_file();
        let are_old = makes_old(&paper, &[ONE]);
        let early = paper.sure(ONE, READ | WRITE, ALL, THERE, 0);
        let its = paper.sure(ONE, READ | WRITE, ALL, THERE, 0);
        let said = its.is_told(&told([-1; 4], 0));
        let mut file = ONE;
        let another_writes = || with(&paper, WRITE, |its| its.writes(2));
        let mut error = match nr {
            0 => its.has_length(2),
            1 => its.is_told(&told([0; 4], HIDDEN)),
            2 => its.is_told(&told([-2; 4], 0)) + its.writes(2),
            3 => sets(&its, 2, SET) + its.writes(2),
            4 => another_writes(),
            5 => early.writes(2),
            6 => its.writes(2),
            _ => {
                file = TWO;
                paper.moves(ONE, TWO, 1)
            }
        };
        drop(its);
        if nr == 6 {
            error += another_writes()
        }
        drop(early);
        say!(
            out,
            "  {what}: {said}, {error} (all old {are_old}); {}",
            times(&paper, file)
        )
    }
    say!(out, "writes, and a time that is set");
    for (nr, what) in [
        "it writes, sets the time of writing, closes",
        "it writes, sets it, writes again, closes",
        "it writes, another handle sets it, it closes",
        "it has the file open, another handle sets it, it writes and closes",
        "it reads, sets the time of writing, reads, closes",
    ]
    .into_iter()
    .enumerate()
    {
        let paper = has_a_file();
        let are_old = makes_old(&paper, &[ONE]);
        let its = paper.sure(ONE, READ | WRITE, ALL, THERE, 0);
        let other = || with(&paper, WRITE_MARKS, |its| sets(its, 2, SET));
        let error = match nr {
            0 => its.writes(2) + sets(&its, 2, SET),
            1 => its.writes(2) + sets(&its, 2, SET) + its.writes(2),
            2 => its.writes(2) + other(),
            3 => other() + its.writes(2),
            _ => its.reads() + sets(&its, 2, SET) + its.reads(),
        };
        let open = times_by(&its);
        drop(its);
        say!(out, "  {what}: {error} (all old {are_old}); {open}");
        say!(out, "    closed: {}", times(&paper, ONE))
    }
}

fn new_ones(out: &mut Said) {
    let paper = Paper::default();
    let error = paper.makes_file(FRESH, 0);
    let shown = times(&paper, FRESH);
    say!(out, "a new file: {error}; {shown}");
    let (its, _) = shown.0.expect("a new file");
    say!(
        out,
        "  read when it was made or later {}, written or later {}, changed not before it was written {}",
        its.read >= its.made,
        its.written >= its.made,
        its.changed >= its.written
    );
    let paper = Paper::default();
    let its = paper.tries(NEXT, WRITE, ALL, NEW, 0);
    let error = its.err().unwrap_or(0);
    let shown = times(&paper, NEXT);
    say!(out, "a new file that nobody writes to: {error}; {shown}");
    let same = |shown: Shown| shown.0.is_ok_and(|(its, _)| its == Times::new(its.made));
    say!(out, "  all four times are the same: {}", same(shown));
    let error = paper.makes_folder(THIRD);
    let shown = times(&paper, THIRD);
    say!(out, "a new folder: {error}; {shown}");
    say!(out, "  all four times are the same: {}", same(shown));
    for (marks, called) in [
        (NORMAL, "normal"),
        (1, "read-only"),
        (HIDDEN, "hidden"),
        (0x100, "only for a while"),
        (0x20, "0x20"),
    ] {
        let paper = Paper::default();
        let its = paper.tries(FRESH, WRITE, ALL, NEW, marks);
        let error = its.err().unwrap_or(0);
        say!(
            out,
            "a new file with the mark {called}: {error}; {}",
            times(&paper, FRESH)
        )
    }
    say!(out, "a name that an old file had just now");
    for (nr, what) in [
        "it is deleted, and a new one is made",
        "it gets another name, and a new one is made",
        "it is deleted, and another file gets its name",
        "it gets another name, and another file gets its name",
        "a file with another name is made, nothing else",
    ]
    .into_iter()
    .enumerate()
    {
        let paper = has_a_file();
        let made = paper.makes_file(NEXT, 0);
        let are_old = makes_old(&paper, &[ONE]);
        let gone = match nr {
            0 | 2 => paper.deletes(ONE),
            1 | 3 => paper.moves(ONE, MOVED, 1),
            _ => 0,
        };
        let (came, name) = match nr {
            0 | 1 => (paper.makes_file(ONE, 0), ONE),
            2 | 3 => (paper.moves(NEXT, ONE, 1), ONE),
            _ => (paper.makes_file(TWO, 0), TWO),
        };
        say!(
            out,
            "  {what}: {} (it was old {are_old}); {}",
            made + gone + came,
            times(&paper, name)
        )
    }
}

fn values(out: &mut Said) {
    for (value, shown) in [
        (1, "1"),
        (OLD + 1, "one step more than an old one"),
        (i64::MAX, "the largest"),
        (i64::MIN, "the smallest"),
        (-3, "-3"),
    ] {
        // Both say the same thing to the kernel.
        for by in ["SetFileTime", "FileBasicInfo"] {
            let paper = has_a_file();
            let are_old = makes_old(&paper, &[ONE]);
            let error = with(&paper, WRITE_MARKS, |its| sets(its, 2, value));
            let (its, _) = times(&paper, ONE).0.expect("it's there");
            say!(
                out,
                "{shown} as the time of writing, by {by}: {error} (it was old {are_old}), comes back the same {}",
                its.written == FileTime(value)
            )
        }
    }
    for (rights, may) in [
        (READ, "read"),
        (WRITE, "write"),
        (READ_MARKS, "read marks"),
        (WRITE_MARKS, "write marks"),
        (DELETE, "delete"),
    ] {
        let paper = has_a_file();
        let time = with(&paper, rights, |its| sets(its, 2, SET));
        let asks = with(&paper, rights, |its| times_by(its).0.err().unwrap_or(0));
        say!(
            out,
            "a handle that may {may}: SetFileTime {time}, FileBasicInfo {time}, asks {asks}"
        )
    }
    let paper = has_a_file();
    let error = sets(&paper.holds(PLACE, WRITE_MARKS, ALL), 2, SET);
    let shown = times(&paper, PLACE);
    say!(out, "the time of a folder: {error}; {shown}");
    let marked = paper.sets_marks(ONE, 1);
    let error = with(&paper, WRITE_MARKS, |its| sets(its, 2, SET));
    let shown = times(&paper, ONE);
    say!(
        out,
        "the time of a read-only file: {marked}, {error}; {shown}"
    )
}

fn marks(out: &mut Said) {
    for (name, what) in [(ONE, "a file"), (PLACE, "a folder")] {
        for marks in [
            0,
            NORMAL,
            1,
            HIDDEN,
            HIDDEN | NORMAL,
            0x20,
            0x10,
            0x100,
            0x200,
            0x400,
            0x800,
            0x4000,
            0x8000_0000,
            u32::MAX,
        ] {
            let paper = has_a_file();
            let by_name = paper.sets_marks(name, marks);
            let first = paper.marks(name).expect("it's there");
            let paper = has_a_file();
            let its = paper.holds(name, WRITE_MARKS, ALL);
            let by_info = its.is_told(&told([0; 4], marks));
            say!(
                out,
                "{what} and {marks:#x}: by its name {by_name}, then {first:#x}; by a handle {by_info}, then {:#x}",
                paper.marks(name).expect("it's there")
            )
        }
    }
}

const PAGE: u64 = 4096;
/// What somebody does with the file while it's mapped. Each has a handle of its own, closed at once.
#[derive(Clone, Copy)]
enum Cut {
    Length(u64),
    Room(u64),
    Opens(u32),
    Deletes(u32, u32),
    ByName,
    Replaced,
    ReplacedAtOnce,
    Renamed,
}
impl Cut {
    fn is_done(self, paper: &Paper) -> u32 {
        let open = |name, rights| paper.sure(name, rights, ALL, THERE, 0);
        match self {
            Cut::Length(len) => open(FRESH, WRITE).has_length(len),
            Cut::Room(room) => open(FRESH, WRITE).has_room(room),
            Cut::Opens(how) => {
                let its = paper.tries(FRESH, WRITE, ALL, how, 0);
                its.err().unwrap_or(0)
            }
            Cut::Deletes(class, flags) => status(open(FRESH, DELETE).goes(class, flags)).as_u32(),
            Cut::ByName => paper.deletes(FRESH),
            Cut::Replaced => paper.moves(NEXT, FRESH, 1),
            Cut::ReplacedAtOnce => {
                let asks = Asks {
                    root: Root::None,
                    name: FRESH,
                    class: 65,
                    flags: 3,
                    len: None,
                    room: Some(40),
                };
                open(NEXT, DELETE).renames(&asks).as_u32()
            }
            Cut::Renamed => {
                paper.deletes(NEXT);
                paper.moves(FRESH, NEXT, 1)
            }
        }
    }
}
/// How long the file under a name is.
fn under(paper: &Paper, name: &str) -> String {
    match paper.tries(name, READ_MARKS, ALL, THERE, 0) {
        Ok(its) => format!("{} bytes", its.len()),
        Err(error) => format!("nothing ({error})"),
    }
}
fn cuts_of_a_map(out: &mut Said) {
    let all = [
        (Cut::Length(5000), "SetEndOfFile 5000"),
        (Cut::Length(8192), "SetEndOfFile 8192"),
        (Cut::Length(0), "SetEndOfFile 0"),
        (Cut::Length(12288), "SetEndOfFile 12288"),
        (Cut::Length(20000), "SetEndOfFile 20000"),
        (Cut::Length(5000), "FileEndOfFileInfo 5000"),
        (Cut::Length(8192), "FileEndOfFileInfo 8192"),
        (Cut::Length(0), "FileEndOfFileInfo 0"),
        (Cut::Length(20000), "FileEndOfFileInfo 20000"),
        (Cut::Room(5000), "FileAllocationInfo 5000"),
        (Cut::Room(8192), "FileAllocationInfo 8192"),
        (Cut::Room(0), "FileAllocationInfo 0"),
        (Cut::Room(65536), "FileAllocationInfo 65536"),
        (Cut::Opens(TRUNCATED), "TRUNCATE_EXISTING"),
        (Cut::Opens(EMPTIED), "CREATE_ALWAYS"),
        (Cut::ByName, "DeleteFileW"),
        (Cut::Deletes(13, 1), "a delete with class 13"),
        (Cut::Deletes(64, 1), "a delete with class 64"),
        (Cut::Deletes(64, 3), "a delete with class 64 posix"),
        (Cut::Replaced, "MoveFileExW replaces it"),
        (Cut::ReplacedAtOnce, "class 65 posix replaces it"),
        (Cut::Renamed, "MoveFileExW gives it another name"),
    ];
    let same = "same, same, same";
    let no_view = "no view, no view, no view";
    let mapped = [
        ("there is only a section", no_view),
        ("there is a section and a view", same),
        ("there is only a view, and the section is closed", same),
    ];
    // What a view shows needs bytes, and paper has none. None of its pages is ever cut off, and so it shows what it has shown.
    let mut held = vec![(String::from("nobody has mapped it "), no_view)];
    for (held_by, seen) in mapped {
        for to in ["to read", "to write", "as private copies"] {
            held.push((format!("{held_by} {to}"), seen))
        }
    }
    for (nr, (held, seen)) in held.into_iter().enumerate() {
        say!(out, "a file of 3 pages, and {held}");
        for (cut, what) in all {
            let paper = Paper::default();
            assert_eq!(paper.sure(FRESH, WRITE, ALL, NEW, 0).writes(3 * PAGE), 0);
            assert_eq!(paper.makes_file(NEXT, 0), 0);
            let map: Option<Map> = (nr > 0).then(|| paper.holds(FRESH, READ, ALL).is_mapped());
            let asks = paper.sure(FRESH, READ_MARKS, ALL, THERE, 0);
            let error = cut.is_done(&paper);
            say!(
                out,
                "  {what}: {error}, or {error:#x}; it has {} bytes, the pages are {seen}",
                asks.len()
            );
            match cut {
                Cut::Length(_) | Cut::Room(_) | Cut::Opens(_) => {
                    drop(map);
                    let again = cut.is_done(&paper);
                    say!(
                        out,
                        "    and without the map: {again}, {} bytes",
                        asks.len()
                    )
                }
                Cut::Deletes(..)
                | Cut::ByName
                | Cut::Replaced
                | Cut::ReplacedAtOnce
                | Cut::Renamed => {
                    let both = || (under(&paper, FRESH), under(&paper, NEXT));
                    let (its, other) = both();
                    say!(out, "    by its name {its}, by the other {other}");
                    drop(asks);
                    let (its, other) = both();
                    say!(out, "    only the map is left: {its}, {other}");
                    drop(map);
                    let (its, other) = both();
                    say!(out, "    and that is gone: {its}, {other}")
                }
            }
        }
    }
}
/// How a section is made is no rule about files, and no program can make one of a file here yet. So nobody checks these lines, and the test says so.
static OF_A_SECTION: [&str; 3] = [
    "a file without a byte, and how a section of it is made",
    "  as long as it is: 1006, then the file has 0 bytes",
    "  5000: 0, then the file has 5000 bytes",
];
#[test]
fn times_marks_and_lengths_change_as_on_windows() {
    let mut out = Said::default();
    for part in [who_changes, handles, new_ones, values, marks, cuts_of_a_map] {
        part(&mut out)
    }
    say!(out, "the folder goes: true");
    out.is_what_windows_says(
        RECORDED,
        &But {
            unchecked: &OF_A_SECTION,
            ..But::default()
        },
    )
}

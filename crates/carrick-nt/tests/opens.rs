//! `NtCreateFile` below a folder's handle, and who may have a file open beside whom. What Windows says is in `open_rules.json`. That program makes its own files, so it can't run here yet. The
//! lines are read here instead, and the same questions are asked about files that are there from the beginning.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{How, LaunchSpec, Machine};
use carrick_arch::PAGE;
use carrick_nt::{Folder, Parameters, Program};
use carrick_nt_abi::{FileRights, NtServiceId as Of, NtStatus, OpenOptions};
use carrick_wire::bytes_of;
use common::*;
use ours::*;

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/open_rules.json");
/// All lines of the program, as it has written them.
fn lines() -> Vec<String> {
    let (_, from) = RECORDED
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = from.split_once("\",\n").expect("it ends");
    let lines = its.split("\\r\\n").map(|line| line.replace("\\\\", "\\"));
    lines.collect()
}
/// The answer to this question. It has to be there once.
fn windows_says(question: &str) -> String {
    let all = lines();
    let mut its = all.iter().filter_map(|line| line.strip_prefix(question));
    let answer = its
        .next()
        .unwrap_or_else(|| panic!("nobody has asked `{question}`"));
    assert_eq!(its.next(), None, "`{question}` is there twice");
    answer.to_owned()
}
/// Those below this line that begin with two spaces.
fn below(head: &str) -> Vec<String> {
    let all = lines();
    let at = all.iter().position(|line| line == head);
    let at = at.unwrap_or_else(|| panic!("nobody says `{head}`"));
    let its = all[at + 1..]
        .iter()
        .take_while(|line| line.starts_with("  "));
    its.map(|line| line.trim_start().to_owned()).collect()
}

const READS: u32 = 0x8000_0000;
const WRITES: u32 = 0x4000_0000;
const WAIT: u32 = 0x10_0000;
const WAITS: u32 = 0x20;
const ALL_SHARED: u32 = 7;
const ANY_CASE: u32 = 0x40;
const GOES_ALONG: u32 = 2;
const A_FOLDER: u32 = 1;
const NO_FOLDER: u32 = 0x40;
const UNTOUCHED: u64 = 77;
/// The handle of the drive's own folder. Each program here opens that first.
const ROOT: u64 = FIRST;
const NOBODYS: u64 = 0x7ff0;

/// What a program says to `NtCreateFile`.
#[derive(Clone, Copy)]
struct Open<'a> {
    root: u64,
    name: &'a [u16],
    len: Option<u16>,
    named: u32,
    rights: u32,
    marks: u32,
    shares: u32,
    how: u32,
    options: u32,
}
fn letters(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
impl<'a> Open<'a> {
    /// It reads, and shares everything.
    fn of(name: &'a [u16]) -> Open<'a> {
        Open {
            root: ROOT,
            name,
            len: None,
            named: ANY_CASE,
            rights: READS | WAIT,
            marks: 0x80,
            shares: ALL_SHARED,
            how: 1,
            options: WAITS,
        }
    }
    fn alone(name: &'a [u16]) -> Open<'a> {
        Open {
            shares: 0,
            ..Open::of(name)
        }
    }
}
/// What came of it, as the program with the questions says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Came {
    status: NtStatus,
    told: u64,
    handle: u64,
}
impl std::fmt::Display for Came {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:#x}, the block says {}",
            self.status.as_u32(),
            self.told
        )
    }
}
/// Where the names are, each with its two records.
const NAMES: u64 = DATA + 2 * PAGE as u64;
/// Three words for each open: its handle and its status block.
const ITS: u64 = 24;
/// The calls of one program.
struct Calls {
    all: Vec<Asks>,
    names: Vec<u8>,
    /// Which of the calls open something.
    opens: Vec<usize>,
}
impl Calls {
    fn new() -> Calls {
        let root = opens_file(NAMES, 0, FileRights::TO_ASK, OpenOptions::NONE);
        Calls {
            all: vec![root],
            names: vec![],
            opens: vec![],
        }
    }
    fn also(&mut self, call: Asks) {
        self.all.push(call)
    }
    fn open(&mut self, its: &Open<'_>) {
        let at = NAMES + self.names.len() as u64;
        let len = its.len.unwrap_or(its.name.len() as u16 * 2);
        let len = u64::from(len) | u64::from(len) << 16;
        let words = [48, its.root, at + 48, its.named.into(), 0, 0, len, at + 64];
        self.names.extend(words.iter().flat_map(bytes_of));
        self.names.extend(its.name.iter().flat_map(bytes_of));
        self.names.resize(self.names.len().next_multiple_of(8), 0);
        let to = BLOCKS + self.opens.len() as u64 * ITS;
        self.opens.push(self.all.len());
        self.all.push(Asks {
            number: Of::NtCreateFile.as_u32().into(),
            first: [to, its.rights.into(), at, to + 8],
            more: [
                0,
                its.marks.into(),
                its.shares.into(),
                its.how.into(),
                its.options.into(),
            ],
        })
    }
    fn data(&self) -> Vec<u8> {
        let mut data = the_calls(&self.all);
        data.resize((BLOCKS - DATA) as usize, 0);
        let blocks = self.opens.iter().flat_map(|_| [0, 0, UNTOUCHED]);
        data.extend(blocks.flat_map(|word: u64| bytes_of(&word).to_vec()));
        assert!(data.len() <= (NAMES - DATA) as usize, "too many files");
        data.resize((NAMES - DATA) as usize, 0);
        data.extend(&self.names);
        data
    }
    fn spec(&self, files: &Folder) -> LaunchSpec {
        let (hears, data) = (ends_with_its_code(), self.data());
        program_with(makes_calls(), hears, DATA, THREAD, &data, DATA_PAGES, files)
    }
    /// What came of each open, and all answers.
    fn run(&self, machine: &Machine, files: &Folder) -> (Vec<Came>, Found) {
        let found = found(&self.all, run(machine, self.spec(files)));
        assert_eq!(found.end, DONE, "how the program ends");
        let came = self.opens.iter().enumerate().map(|(nth, call)| {
            let at = BLOCKS + nth as u64 * ITS;
            let raw = u32::try_from(found.answers[*call]).expect("a status");
            Came {
                status: NtStatus::from_raw(raw),
                told: found.block(at + 8)[1],
                handle: found.block(at)[0],
            }
        });
        (came.collect(), found)
    }
}
/// Each of these alone, one after the other. There can be more than one program has room for.
fn come(machine: &Machine, files: &Folder, all: &[Open<'_>]) -> Vec<Came> {
    let some = |some: &[Open<'_>]| {
        let mut calls = Calls::new();
        for its in some {
            calls.open(its);
            // It has its own handle, if it has one, so nobody closes another one's.
            calls.also(asks(Of::NtClose, [ROOT + 4]))
        }
        calls.run(machine, files).0
    };
    all.chunks(24).flat_map(some).collect()
}
fn files() -> Folder {
    let mut files = Folder::default();
    for path in ["file.txt", "folder/file.txt"] {
        files.file(path, b"bytes".as_slice()).expect("a name");
    }
    files
}
const GOOD: NtStatus = NtStatus::STATUS_SUCCESS;
const DENIED: NtStatus = NtStatus::STATUS_ACCESS_DENIED;
const SHARING: NtStatus = NtStatus::STATUS_SHARING_VIOLATION;

#[test]
fn a_name_below_a_folder_means_what_it_means_on_windows() {
    alone(|| {
        let machine = machine(1);
        let names = [
            ("file.txt", "a file"),
            ("FILE.TXT", "a file in large letters"),
            ("folder\\file.txt", "a file in a folder"),
            ("folder/file.txt", "the same with a `/`"),
            ("\\file.txt", "a `\\` first"),
            ("folder\\\\file.txt", "two of them in the middle"),
            ("folder\\", "a folder and a `\\`"),
            ("file.txt\\", "a file and a `\\`"),
            (".", "a point"),
            ("..", "two points"),
            ("folder\\..\\file.txt", "two points in the middle"),
            ("folder\\.\\file.txt", "one in the middle"),
            ("file.txt.", "a point at the end"),
            ("file.txt ", "a space at the end"),
            ("nothing", "no such name"),
            ("nothing\\file.txt", "no such folder"),
            ("file.txt\\file.txt", "a file before it"),
            ("file*", "a star"),
            ("file?txt", "a question mark"),
            ("a|b", "a bar"),
            ("a<b", "a smaller sign"),
            ("nul", "nul"),
            ("", "no letters"),
        ];
        let names = names.map(|(name, called)| (letters(name), called));
        let each = names.iter().flat_map(|(name, _)| {
            [ANY_CASE, 0, ANY_CASE | 0x1000].map(|named| Open {
                named,
                ..Open::of(name)
            })
        });
        let each: Vec<_> = each.collect();
        let came = come(&machine, &files(), &each);
        for (its, (_, called)) in came.chunks(3).zip(&names) {
            let said = format!(
                "{}; the letters' case counts {:#x}; no links {:#x}; `NtOpenFile` {:#x}",
                its[0],
                its[1].status.as_u32(),
                its[2].status.as_u32(),
                // The next test asks that one.
                its[0].status.as_u32()
            );
            assert_eq!(said, windows_says(&format!("{called}: ")), "{called}")
        }
        let (file, longer) = (letters("file.txt"), letters("filenames"));
        let zero = [0x66, 0x69, 0, 0x6c];
        let odd = [
            (
                Open {
                    len: Some(15),
                    ..Open::of(&file)
                },
                "a length of 15 bytes: ",
            ),
            (
                Open {
                    len: Some(8),
                    ..Open::of(&longer)
                },
                "only the first 4 letters count, and nobody has that name: ",
            ),
            (Open::of(&zero), "a zero in the name: "),
            (
                Open {
                    root: NOBODYS,
                    ..Open::of(&file)
                },
                "a handle that nobody has: ",
            ),
            (
                Open {
                    root: 0,
                    ..Open::of(&file)
                },
                "no root, and a name without a folder: ",
            ),
        ];
        let came = come(&machine, &files(), &odd.map(|(its, _)| its));
        for (its, (_, called)) in came.iter().zip(odd) {
            assert_eq!(its.to_string(), windows_says(called), "{called}")
        }
        nothing_is_left(machine);
    })
}
#[test]
fn a_path_can_begin_at_many_handles() {
    alone(|| {
        let machine = machine(1);
        let [file, folder, none] = ["file.txt", "folder", ""].map(letters);
        let mut calls = Calls::new();
        // Its own event, a file that is only waited for, and a folder with no right that counts.
        calls.also(asks(Of::MakesEvent, [0, 0]));
        calls.open(&Open::of(&file));
        calls.open(&Open {
            rights: WAIT,
            ..Open::of(&folder)
        });
        let [event, a_file, a_folder] = [ROOT + 4, ROOT + 8, ROOT + 12];
        for (root, name) in [
            (a_file, &file),
            (a_file, &none),
            (event, &file),
            (a_folder, &file),
        ] {
            calls.open(&Open {
                root,
                ..Open::of(name)
            })
        }
        // The mark of the handle.
        for named in [ANY_CASE | GOES_ALONG, ANY_CASE] {
            calls.open(&Open {
                named,
                ..Open::of(&file)
            })
        }
        let marks = calls.all.len();
        for nth in [6, 7] {
            calls.also(asks(Of::TellsMark, [ROOT + 4 * nth]))
        }
        let (came, found) = calls.run(&machine, &files());
        let [.., below, again, not_one, inside, _, _] = &came[..] else {
            panic!("so many files")
        };
        let theirs = windows_says("a file's handle as the root, a name ");
        assert_eq!(format!("{below}, no letters {again}"), theirs);
        assert_eq!(not_one.to_string(), windows_says("an event's: "));
        let theirs = windows_says("the folder was opened to wait: a file in it ");
        assert!(theirs.starts_with("0x0,"), "{theirs}");
        assert_eq!((inside.status, inside.told), (GOOD, 1), "a folder's handle");
        for (nth, called) in ["with the mark: ", "without it: "].iter().enumerate() {
            let theirs = windows_says(&format!("a handle that goes along to a child, {called}"));
            assert_eq!(found.more[marks + nth][0].to_string(), theirs, "{called}")
        }
        nothing_is_left(machine);
    })
}
/// Two mistakes at once: the first one that Windows looks for is named.
#[test]
fn the_same_mistake_is_named_first() {
    alone(|| {
        let machine = machine(1);
        let [file, nothing, no_folder, star, no_star] = [
            "file.txt",
            "nothing",
            "nothing\\file.txt",
            "a*",
            "nothing\\a*",
        ]
        .map(letters);
        let good = Open::of(&file);
        let both = WAITS | A_FOLDER | NO_FOLDER;
        let reads = 1;
        let all = [
            ("nothing wrong", good),
            ("a sixth disposition", Open { how: 6, ..good }),
            (
                "an option that nobody has",
                Open {
                    options: WAITS | 0x8000_0000,
                    ..good
                },
            ),
            (
                "both kinds",
                Open {
                    options: both,
                    ..good
                },
            ),
            ("a share that nobody has", Open { shares: 8, ..good }),
            (
                "a mark that nobody has",
                Open {
                    marks: 0x8000_0000,
                    ..good
                },
            ),
            (
                "a right that nobody has",
                Open {
                    rights: 0x0c00_0000 | WAIT,
                    ..good
                },
            ),
            (
                "it waits without the right to",
                Open {
                    rights: reads,
                    ..good
                },
            ),
            (
                "both ways to wait",
                Open {
                    options: WAITS | 0x10,
                    ..good
                },
            ),
            (
                "it goes with its handle, without the right to",
                Open {
                    options: WAITS | 0x1000,
                    ..good
                },
            ),
            (
                "a folder that is overwritten",
                Open {
                    options: WAITS | A_FOLDER,
                    how: 4,
                    ..good
                },
            ),
            (
                "a folder that is superseded",
                Open {
                    options: WAITS | A_FOLDER,
                    how: 0,
                    ..good
                },
            ),
            (
                "a sixth disposition, no such name",
                Open {
                    how: 6,
                    name: &nothing,
                    ..good
                },
            ),
            (
                "a sixth disposition, a handle that nobody has",
                Open {
                    how: 6,
                    root: NOBODYS,
                    ..good
                },
            ),
            (
                "a sixth disposition, a share that nobody has",
                Open {
                    how: 6,
                    shares: 8,
                    ..good
                },
            ),
            (
                "both kinds, no such folder",
                Open {
                    options: both,
                    name: &no_folder,
                    ..good
                },
            ),
            (
                "both kinds, a handle that nobody has",
                Open {
                    options: both,
                    root: NOBODYS,
                    ..good
                },
            ),
            (
                "a share that nobody has, no such name",
                Open {
                    shares: 8,
                    name: &nothing,
                    ..good
                },
            ),
            (
                "it waits without the right to, no such name",
                Open {
                    rights: reads,
                    name: &nothing,
                    ..good
                },
            ),
            (
                "a star in the name, a handle that nobody has",
                Open {
                    name: &star,
                    root: NOBODYS,
                    ..good
                },
            ),
            (
                "a star in the name, no such folder",
                Open {
                    name: &no_star,
                    ..good
                },
            ),
            (
                "an odd length, a handle that nobody has",
                Open {
                    len: Some(15),
                    root: NOBODYS,
                    ..good
                },
            ),
            (
                "an odd length, a sixth disposition",
                Open {
                    len: Some(15),
                    how: 6,
                    ..good
                },
            ),
            (
                "a new file with a star",
                Open {
                    name: &star,
                    how: 2,
                    ..good
                },
            ),
        ];
        let came = come(&machine, &files(), &all.map(|(_, its)| its));
        for (its, (called, _)) in came.iter().zip(all) {
            assert_eq!(
                its.to_string(),
                windows_says(&format!("{called}: ")),
                "{called}"
            )
        }
        nothing_is_left(machine);
    })
}
/// Each way to open, on nothing, a read-only file and a folder. Whatever makes something new or changes something is refused here, because nobody can do that yet. All else is as on Windows.
#[test]
fn what_is_there_opens_and_nothing_new_comes() {
    alone(|| {
        let machine = machine(1);
        let [file, folder, nothing] = ["file.txt", "folder", "nothing"].map(letters);
        let hows = [
            ("supersede", 0),
            ("open", 1),
            ("create", 2),
            ("open or create", 3),
            ("overwrite", 4),
            ("overwrite or create", 5),
            ("a sixth one", 6),
        ];
        let mut asked = vec![];
        for (called, name) in [
            ("nothing", &nothing),
            ("a read-only file", &file),
            ("a folder", &folder),
        ] {
            let theirs = below(&format!("`NtCreateFile`, and before it was {called}"));
            for (word, how) in hows {
                for (does, rights) in [("to read", READS), ("to write", WRITES)] {
                    let question = format!("{word}, {does}: ");
                    let line = theirs.iter().find_map(|line| line.strip_prefix(&question));
                    let (answer, _) = line.expect("a line").split_once(';').expect("two parts");
                    let its = Open {
                        how,
                        rights: rights | WAIT,
                        ..Open::of(name)
                    };
                    asked.push((format!("{called}: {question}"), answer.to_owned(), its))
                }
            }
        }
        for (called, name) in [("nothing", &nothing), ("a folder", &folder)] {
            for (word, how) in [
                ("open", 1),
                ("create", 2),
                ("open or create", 3),
                ("supersede", 0),
            ] {
                for (wants, options) in [
                    ("either", 0),
                    ("a folder", A_FOLDER),
                    ("a file", NO_FOLDER),
                    ("both", A_FOLDER | NO_FOLDER),
                    ("either, for a backup", 0x4000),
                ] {
                    let question = format!("there is {called}, {word}, and it wants {wants}: ");
                    let answer = windows_says(&question);
                    let (answer, _) = answer.split_once(';').expect("two parts");
                    let its = Open {
                        how,
                        options: options | WAITS,
                        ..Open::of(name)
                    };
                    asked.push((question, answer.to_owned(), its))
                }
            }
        }
        let each: Vec<_> = asked.iter().map(|(.., its)| *its).collect();
        let came = come(&machine, &files(), &each);
        let mut refused = 0;
        for (is, (question, theirs, its)) in came.iter().zip(asked) {
            let is_new =
                theirs.starts_with("0x0,") && (theirs != OPENED || its.rights & WRITES != 0);
            if is_new {
                refused += 1;
                assert_eq!((is.status, is.told), (DENIED, UNTOUCHED), "{question}")
            } else {
                assert_eq!(is.to_string(), theirs, "{question}")
            }
        }
        assert!(refused > 0, "Windows makes nothing new");
        nothing_is_left(machine);
    })
}
const OPENED: &str = "0x0, the block says 1";
/// Sharing is asked last. The file is read-only, as all of ours are.
#[test]
fn whoever_shares_nothing_has_a_file_alone() {
    alone(|| {
        let machine = machine(1);
        let [file, folder] = ["file.txt", "folder"].map(letters);
        let good = Open::of(&file);
        let writes = WRITES | WAIT;
        let all = [
            ("read it", good),
            (
                "write it",
                Open {
                    rights: writes,
                    ..good
                },
            ),
            ("make it", Open { how: 2, ..good }),
            (
                "open it as a folder",
                Open {
                    options: WAITS | A_FOLDER,
                    ..good
                },
            ),
            ("overwrite it", Open { how: 4, ..good }),
            (
                "overwrite it with another mark",
                Open {
                    how: 4,
                    marks: 2,
                    ..good
                },
            ),
        ];
        let mut calls = Calls::new();
        calls.open(&Open::alone(&file));
        all.iter().for_each(|(_, its)| calls.open(its));
        // Whoever only asks is never in the way, and nobody is in its way.
        calls.open(&Open {
            rights: WAIT,
            shares: 0,
            ..good
        });
        // To run it is to read it.
        calls.open(&Open {
            rights: 0x20 | WAIT,
            ..good
        });
        // The same for a folder. A path goes through it all the same.
        calls.open(&Open::alone(&folder));
        calls.open(&Open::of(&folder));
        let inside = letters("folder\\file.txt");
        calls.open(&Open::of(&inside));
        calls.open(&Open {
            options: WAITS | NO_FOLDER,
            ..Open::of(&folder)
        });
        calls.open(&Open {
            how: 2,
            ..Open::of(&folder)
        });
        let (came, _) = calls.run(&machine, &files());
        assert_eq!(came[0].status, GOOD, "the first one");
        for (its, (called, _)) in came[1..].iter().zip(all) {
            let theirs = windows_says(&format!("  read-only, {called}: "));
            assert_eq!(its.to_string(), theirs, "{called}")
        }
        let its: Vec<_> = came[7..].iter().map(|its| its.status).collect();
        assert_eq!(
            its[..5],
            [GOOD, SHARING, GOOD, SHARING, GOOD],
            "it asks, it runs, a folder, the same again, and a file in it"
        );
        let theirs = windows_says("a folder that is shared with nobody, as a file: ");
        assert_eq!(format!("{}, to make it: {}", came[12], came[13]), theirs);
        nothing_is_left(machine);
    })
}
/// One who shares only reading lets readers in, and one who shares only something else doesn't.
#[test]
fn a_share_lets_in_who_does_that() {
    alone(|| {
        let machine = machine(1);
        let file = letters("file.txt");
        for (called, shares) in [("reading", 1), ("writing", 2), ("deleting", 4)] {
            let mut calls = Calls::new();
            calls.open(&Open {
                shares,
                ..Open::of(&file)
            });
            for rights in [0x20 | WAIT, 0x0200_0000 | WAIT] {
                calls.open(&Open {
                    rights,
                    ..Open::of(&file)
                })
            }
            let (came, _) = calls.run(&machine, &files());
            let head =
                "somebody reads and shares only one thing, and another one comes who shares all";
            let theirs = below(head);
            let its = theirs.iter().find_map(|line| line.strip_prefix(called));
            let runs = if its.expect("a line").contains("it executes 0") {
                GOOD
            } else {
                SHARING
            };
            // "All that it may" is only reading here.
            let is = [came[0], came[1], came[2]].map(|its| its.status);
            assert_eq!(is, [GOOD, runs, runs], "it shares {called}")
        }
        nothing_is_left(machine);
    })
}
/// However a handle comes, it counts: as a copy, or in a new program.
#[test]
fn a_file_is_open_until_its_last_handle_goes() {
    alone(|| {
        let machine = machine(2);
        let file = letters("file.txt");
        let theirs = windows_says("a handle that shares nothing, and its copy: ");
        assert_eq!(theirs, "32, the first closed 32, both 0");
        let [first, copy] = [ROOT + 4, ROOT + 8];
        let mut calls = Calls::new();
        calls.open(&Open::alone(&file));
        calls.also(asks(Of::CopiesHandle, [first]));
        calls.open(&Open::of(&file));
        calls.also(asks(Of::NtClose, [first]));
        calls.open(&Open::of(&file));
        calls.also(asks(Of::NtClose, [copy]));
        calls.open(&Open::of(&file));
        let (came, found) = calls.run(&machine, &files());
        assert_eq!(found.more[2][0], copy, "a second handle");
        let its = came.iter().map(|its| its.status);
        let its: Vec<_> = its.collect();
        assert_eq!(its[1], SHARING, "both are there");
        assert_eq!(its[2], SHARING, "its copy is there");
        assert_eq!(its[3], GOOD, "both have gone");
        nothing_is_left(machine);
    })
}
#[test]
fn two_names_are_one_file() {
    alone(|| {
        let machine = machine(1);
        let [small, large] = ["file.txt", "FILE.TXT"].map(letters);
        let mut calls = Calls::new();
        calls.open(&Open::alone(&small));
        calls.open(&Open::of(&large));
        // By the path below the drive, as our `kernel32` asks for it.
        let at = NAMES + 64;
        for rights in [FileRights::TO_READ, FileRights::TO_ASK] {
            let units = large.len() as u64;
            calls.also(opens_file(at, units, rights, OpenOptions::NO_FOLDER))
        }
        let (came, found) = calls.run(&machine, &files());
        let its = [came[0].status, came[1].status];
        assert_eq!(its, [GOOD, SHARING], "by its other name");
        let its = [3, 4].map(|nth| found.answers[nth]);
        let sharing = SHARING.as_u32().into();
        assert_eq!(its, [sharing, 0], "below the drive: to read, and to ask");
        nothing_is_left(machine);
    })
}
/// Where the list for a new program is, and the four words that say so to the kernel. The names come before it.
const LISTS: u64 = DATA + 16 * PAGE as u64;
const SAYS: u64 = LISTS - 64;
/// The program has these calls, and starts others with this list. Handles that are marked go along.
fn with_a_child(calls: &Calls, list: &[u8]) -> LaunchSpec {
    let mut data = calls.data();
    assert!(data.len() <= (SAYS - DATA) as usize, "too many names");
    data.resize((SAYS - DATA) as usize, 0);
    let words = [LISTS, list.len() as u64, 1, 0, 0];
    data.extend(words.iter().flat_map(bytes_of));
    data.resize((LISTS - DATA) as usize, 0);
    data.extend(list);
    let hears = ends_with_its_code();
    program_with(
        makes_calls(),
        hears,
        DATA,
        THREAD,
        &data,
        DATA_PAGES,
        &files(),
    )
}
fn statuses(calls: &Calls, found: &Found) -> Vec<NtStatus> {
    let raw = |call: &usize| u32::try_from(found.answers[*call]).expect("a status");
    calls
        .opens
        .iter()
        .map(|call| NtStatus::from_raw(raw(call)))
        .collect()
}
/// A handle that has gone along keeps the file open. Whoever hears that its program is over can have the file: one that is killed, one that is killed before its first step, and one that never came.
#[test]
fn whoever_goes_leaves_no_file_open() {
    alone(|| {
        let machine = machine(2);
        let file = letters("file.txt");
        for suspended in [0, 1] {
            let [first, child] = [ROOT + 4, ROOT + 8];
            let mut calls = Calls::new();
            calls.open(&Open {
                named: ANY_CASE | GOES_ALONG,
                ..Open::alone(&file)
            });
            calls.also(asks(Of::StartsProgram, [SAYS, suspended]));
            calls.also(asks(Of::NtClose, [first]));
            calls.open(&Open::of(&file));
            calls.also(ends(child, 5));
            calls.also(waits_for(child));
            calls.open(&Open::of(&file));
            let output = run(&machine, with_a_child(&calls, &list_of(&[sleeps()])));
            let found = found(&calls.all, output);
            assert_eq!(found.more[2][0], child, "a new program");
            let its = statuses(&calls, &found);
            assert_eq!(its[1], SHARING, "the child has it, suspended {suspended}");
            assert_eq!(its[2], GOOD, "after its end, suspended {suspended}");
        }
        // Nobody can make a program of such a list.
        let mut calls = Calls::new();
        calls.open(&Open {
            named: ANY_CASE | GOES_ALONG,
            ..Open::alone(&file)
        });
        calls.also(asks(Of::StartsProgram, [SAYS, 0]));
        calls.also(asks(Of::NtClose, [ROOT + 4]));
        calls.open(&Open::of(&file));
        let output = run(&machine, with_a_child(&calls, &[7; 4096]));
        let found = found(&calls.all, output);
        assert_ne!(found.answers[2], 0, "a list that says nothing");
        assert_eq!(statuses(&calls, &found)[1], GOOD, "it never came");
        nothing_is_left(machine);
    })
}
/// Each container has its own table, although both have the same files.
#[test]
fn two_containers_never_meet() {
    alone(|| {
        let machine = machine(2);
        let file = letters("file.txt");
        // It has the file, and says so with a write that nobody reads. So it's still there while the other one runs.
        let mut calls = Calls::new();
        calls.open(&Open::alone(&file));
        calls.also(Asks::write(8, DATA, UNREAD as u64 + 1, BLOCKS + ITS));
        let what = LaunchSpec {
            stdout: carrick::Stdio::Piped,
            ..calls.spec(&files())
        };
        let mut running = machine.run(what).expect("it starts");
        let mut says = running.take_stdout().expect("its output");
        std::io::Read::read_exact(&mut says, &mut [0]).expect("it has begun");
        let mut calls = Calls::new();
        calls.open(&Open::alone(&file));
        let (came, _) = calls.run(&machine, &files());
        assert_eq!(came[0].status, GOOD, "somebody else has it");
        drop(says);
        let end = running.wait().expect("it ends").how;
        assert_eq!(end, How::Exited);
        nothing_is_left(machine);
    })
}

// Two threads open the same file at the same moment, and share it with nobody. `[rbx]` is how often. After each round the first one looks: exactly one of them has the file, and that one closes it. It ends with
// 77, or with 1 if both have it or nobody.
code!(
    two_open_one_file,
    "mov rbx, rcx",
    "sub rsp, 0x88",
    "mov r12, [rbx]",
    // The second thread: from where, and what it begins with.
    "lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, [rbx + 8]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    // Its own words, and those of the other one: how often it has come to the door, its handle, its block, its status.
    "lea rsi, [rbx + 0x100]",
    "lea rdi, [rbx + 0x180]",
    "2: call 7f",
    "call 6f",
    "call 7f",
    "xor eax, eax",
    "cmp dword ptr [rsi + 0x20], 0",
    "sete al",
    "xor ecx, ecx",
    "cmp dword ptr [rdi + 0x20], 0",
    "sete cl",
    "add eax, ecx",
    "cmp eax, 1",
    "jne 9f",
    "call 8f",
    "dec r12",
    "jnz 2b",
    "mov edx, 77",
    "jmp 4f",
    "9: mov edx, 1",
    "4: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
    // The other thread. It ends with its program.
    "5: mov rbx, rcx",
    "sub rsp, 0x88",
    "lea rsi, [rbx + 0x180]",
    "lea rdi, [rbx + 0x100]",
    "3: call 7f",
    "call 6f",
    "call 7f",
    "call 8f",
    "jmp 3b",
    // The door: nobody goes on until both have come.
    "7: inc dword ptr [rsi]",
    "mov eax, [rsi]",
    "71: cmp dword ptr [rdi], eax",
    "jae 72f",
    "pause",
    "jmp 71b",
    "72: ret",
    // `NtCreateFile` with the words at `[rbx + 0x20]`.
    "6: sub rsp, 0x68",
    "mov qword ptr [rsp + 0x28], 0",
    "mov qword ptr [rsp + 0x30], 0x80",
    "mov qword ptr [rsp + 0x38], 0",
    "mov qword ptr [rsp + 0x40], 1",
    "mov qword ptr [rsp + 0x48], 0x20",
    "mov qword ptr [rsp + 0x50], 0",
    "mov qword ptr [rsp + 0x58], 0",
    "lea r10, [rsi + 8]",
    "mov edx, 0x80100000",
    "lea r8, [rbx + 0x20]",
    "lea r9, [rsi + 0x10]",
    "mov eax, [rbx + 12]",
    "syscall",
    "mov [rsi + 0x20], eax",
    "add rsp, 0x68",
    "ret",
    // Closes what it has.
    "8: cmp dword ptr [rsi + 0x20], 0",
    "jne 81f",
    "mov r10, [rsi + 8]",
    "mov eax, 3",
    "syscall",
    "81: ret",
);
/// The words of a program that opens `file.txt` again and again, from [`DATA`] on: how often, two numbers of calls, and what it says to `NtCreateFile`. Its root is still to come.
fn words(rounds: u64, numbers: [Of; 2], named: u32) -> Vec<u8> {
    let [first, second] = numbers.map(|its| u64::from(its.as_u32()));
    let both = first | second << 32;
    let text = 16 | 16 << 16;
    let [named, at] = [named.into(), DATA + 0x60];
    let all = [
        rounds,
        both,
        0,
        0,
        48,
        0,
        DATA + 0x50,
        named,
        0,
        0,
        text,
        at,
    ];
    let mut data: Vec<u8> = all.iter().flat_map(bytes_of).copied().collect();
    data.extend(letters("file.txt").iter().flat_map(bytes_of));
    data
}
/// Runs it, with the drive's own folder as the root.
fn goes_round(machine: &Machine, code: &[u8], data: &[u8]) -> carrick::End {
    let code = [opens_the_drive(), code].concat();
    let hears = ends_with_its_code();
    let what = program_with(&code, hears, DATA, THREAD, data, DATA_PAGES, &files());
    run(machine, what).end
}
/// The look at the others and the entry are one step.
#[test]
fn two_who_share_nothing_never_both_have_a_file() {
    alone(|| {
        let machine = machine(2);
        let data = words(2_000, [Of::MakesThread, Of::NtCreateFile], ANY_CASE);
        let end = goes_round(&machine, two_open_one_file(), &data);
        assert_eq!(end, DONE, "both have the file, or nobody");
        nothing_is_left(machine);
    })
}
// So often: it opens the file for itself, starts a program that gets the handle and never takes a step, starts one that can't load, closes its handle, and ends the first one. The next round can only have the
// file if nothing of all that is left. It ends with 77, or with the number of the step that went wrong.
code!(
    opens_for_children,
    "mov rbx, rcx",
    "sub rsp, 0x88",
    "mov r12, [rbx]",
    "2: mov qword ptr [rsp + 0x28], 0",
    "mov qword ptr [rsp + 0x30], 0x80",
    "mov qword ptr [rsp + 0x38], 0",
    "mov qword ptr [rsp + 0x40], 1",
    "mov qword ptr [rsp + 0x48], 0x20",
    "mov qword ptr [rsp + 0x50], 0",
    "mov qword ptr [rsp + 0x58], 0",
    "lea r10, [rbx + 0x108]",
    "mov edx, 0x80100000",
    "lea r8, [rbx + 0x20]",
    "lea r9, [rbx + 0x110]",
    "mov eax, 96",
    "syscall",
    "mov edx, 1",
    "test eax, eax",
    "jnz 9f",
    "lea r10, [rbx + 0x200]",
    "mov edx, 1",
    "mov eax, [rbx + 8]",
    "syscall",
    "mov rdi, rdx",
    "mov r14, r8",
    "mov edx, 2",
    "test eax, eax",
    "jnz 9f",
    "lea r10, [rbx + 0x240]",
    "xor edx, edx",
    "mov eax, [rbx + 8]",
    "syscall",
    "mov edx, 3",
    "test eax, eax",
    "jz 9f",
    "mov r10, [rbx + 0x108]",
    "mov eax, 3",
    "syscall",
    "mov r10, rdi",
    "mov edx, 5",
    "mov eax, 1",
    "syscall",
    "mov r10, rdi",
    "mov edx, 60000",
    "mov eax, [rbx + 12]",
    "syscall",
    "mov edx, 4",
    "test eax, eax",
    "jnz 9f",
    "mov r10, rdi",
    "mov eax, 3",
    "syscall",
    "mov r10, r14",
    "mov eax, 3",
    "syscall",
    "dec r12",
    "jnz 2b",
    "mov edx, 77",
    "9: mov r10, -1",
    "mov eax, 1",
    "syscall",
    "ud2",
);
#[test]
fn children_that_never_run_leave_nothing_open() {
    alone(|| {
        let machine = machine(2);
        let both = ANY_CASE | GOES_ALONG;
        let numbers = [Of::StartsProgram, Of::WaitsForOne];
        let mut data = words(2_000, numbers, both);
        let good = list_of(&[]);
        let bad = LISTS + good.len() as u64;
        for (at, list, len) in [(0x200, LISTS, good.len()), (0x240, bad, PAGE)] {
            data.resize(at, 0);
            let its = [list, len as u64, 1, 0, 0];
            data.extend(its.iter().flat_map(bytes_of));
        }
        data.resize((LISTS - DATA) as usize, 0);
        data.extend(good);
        data.resize(data.len() + PAGE, 7);
        let end = goes_round(&machine, opens_for_children(), &data);
        assert_eq!(end, DONE, "the step that went wrong");
        nothing_is_left(machine);
    })
}
// The drive's own folder is the root of what comes next.
code!(
    opens_the_drive,
    "mov rbx, rcx",
    "mov r10, rcx",
    "xor edx, edx",
    // To ask, and its calls wait. All is shared, and it has to be there.
    "movabs r8, 0x2000100080",
    "movabs r9, 0x10700000000",
    "mov eax, 41",
    "syscall",
    "mov [rbx + 0x28], rdx",
    "mov rcx, rbx",
);

// `NtOpenFile` for a file below the drive's own folder, shared with nobody, and then once more. It ends with 77 if the first one opens it, its block says so, and the second one hears that somebody has it.
// Otherwise with a number that says how far it came.
file!(
    opens_by_ntdll,
    [
        50 "LoadLibraryA",
        51 "GetProcAddress",
        52 "CreateFileW",
        53 "ExitProcess",
    ],
    "sub rsp, 0x148",
    "lea rcx, [rip + 7f]",
    "call qword ptr [rip + 50f]",
    "mov rcx, rax",
    "lea rdx, [rip + 8f]",
    "call qword ptr [rip + 51f]",
    "mov rbx, rax",
    "mov ecx, 1",
    "test rbx, rbx",
    "jz 6f",
    // Its root, with no right that counts.
    "lea rcx, [rip + 4f]",
    "xor edx, edx",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov qword ptr [rsp + 0x28], 0x2000000",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 52f]",
    "mov ecx, 2",
    "cmp rax, -1",
    "je 6f",
    "xor edx, edx",
    "mov qword ptr [rsp + 0x80], 48",
    "mov [rsp + 0x88], rax",
    "lea rax, [rsp + 0xb0]",
    "mov [rsp + 0x90], rax",
    "mov qword ptr [rsp + 0x98], 0x40",
    "mov [rsp + 0xa0], rdx",
    "mov [rsp + 0xa8], rdx",
    "mov qword ptr [rsp + 0xb0], 0x100010",
    "lea rax, [rip + 5f]",
    "mov [rsp + 0xb8], rax",
    "call 3f",
    "mov ecx, 3",
    "test eax, eax",
    "jnz 6f",
    "mov ecx, 4",
    "cmp qword ptr [rsp + 0xd0], 1",
    "jne 6f",
    "call 3f",
    "mov ecx, 5",
    "cmp eax, 0xc0000043",
    "jne 6f",
    "mov ecx, 77",
    "6: call qword ptr [rip + 53f]",
    "ud2",
    "3: sub rsp, 0x38",
    "mov qword ptr [rsp + 0x20], 0",
    "mov qword ptr [rsp + 0x28], 0x20",
    "lea rcx, [rsp + 0x40 + 0xc0]",
    "mov edx, 0x80100000",
    "lea r8, [rsp + 0x40 + 0x80]",
    "lea r9, [rsp + 0x40 + 0xc8]",
    "call rbx",
    "add rsp, 0x38",
    "ret",
    "7: .asciz \"ntdll.dll\"",
    "8: .asciz \"NtOpenFile\"",
    ".balign 2",
    "4: .word 'C', ':', 92, 0",
    "5: .word 'f', 'i', 'l', 'e', '.', 't', 'x', 't'",
);
/// Windows gave the same answers to `NtOpenFile` and to `NtCreateFile` for each name (`open_rules.json`). Here one is made of the other, in our `ntdll`.
#[test]
fn a_program_opens_a_file_by_ntdll() {
    alone(|| {
        let machine = machine(1);
        let program = Program::with_files(opens_by_ntdll(), &files()).expect("a program");
        let told = Parameters {
            command_line: "p".into(),
            ..Parameters::default()
        };
        let what = program.launch(&told).expect("it can start");
        assert_eq!(run(&machine, what).end, DONE, "how far it came");
        nothing_is_left(machine);
    })
}

/// `NtSetInformationFile` with a handle that may only read, as in `rename_rules.json`, `delete_rules.json` and `time_rules.json`. The class comes first, and Windows says so of one that nobody has
/// (`first_calls.json`).
#[test]
fn a_handle_that_may_only_read_sets_nothing() {
    alone(|| {
        let machine = machine(1);
        let mut calls = Calls::new();
        calls.open(&Open::of(&letters("file.txt")));
        let file = ROOT + 4;
        let too_short = NtStatus::STATUS_INFO_LENGTH_MISMATCH;
        let not_written = NtStatus::STATUS_NOT_IMPLEMENTED;
        let mut wanted = vec![
            (0, 0x7fff_0000, 64, NtStatus::STATUS_INVALID_INFO_CLASS),
            (file, 0, 64, NtStatus::STATUS_INVALID_INFO_CLASS),
            (file, 5, 64, not_written),
        ];
        for (class, len) in [(4, 40), (10, 24), (13, 1), (20, 8), (64, 4), (65, 24)] {
            wanted.extend([
                (file, class, len, DENIED),
                (ROOT, class, len, DENIED),
                (file, class, len - 1, too_short),
                (NOBODYS, class, len, NtStatus::STATUS_INVALID_HANDLE),
            ])
        }
        let block = BLOCKS + 2 * ITS;
        for (handle, class, len, _) in &wanted {
            calls.also(Asks {
                number: Of::NtSetInformationFile.as_u32().into(),
                first: [*handle, block, NAMES, *len],
                more: [*class, 0, 0, 0, 0],
            })
        }
        let (_, found) = calls.run(&machine, &files());
        for ((handle, class, len, theirs), answer) in wanted.iter().zip(&found.answers[2..]) {
            assert_eq!(
                *answer,
                u64::from(theirs.as_u32()),
                "handle {handle:#x}, class {class}, {len} bytes"
            )
        }
        assert_eq!(found.block(block), [0; 2], "the block stays as it was");
        nothing_is_left(machine);
    })
}

// Reads what to do from `C:\table`, 64 bytes each time, and writes two numbers for each to its output.
// `[rsp + 0x80]` is the access, then what is shared, how to open, the flags, and the name. The answer is the handle and the last error, which was 77 before.
// If the access is all ones, it closes the handle that came of the entry with that number, and says what `CloseHandle` says.
file!(
    opens_a_table,
    [
        50 "CreateFileW",
        51 "ReadFile",
        52 "WriteFile",
        53 "CloseHandle",
        54 "GetStdHandle",
        55 "SetLastError",
        56 "GetLastError",
        57 "ExitProcess",
    ],
    "sub rsp, 0x2c8",
    "mov ecx, -11",
    "call qword ptr [rip + 54f]",
    "mov r12, rax",
    "lea rcx, [rip + 7f]",
    "mov edx, 0x80000000",
    "mov r8d, 7",
    "xor r9d, r9d",
    "mov qword ptr [rsp + 0x20], 3",
    "mov [rsp + 0x28], r9",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "mov r13, rax",
    "xor ebx, ebx",
    "2: mov rcx, r13",
    "lea rdx, [rsp + 0x80]",
    "mov r8d, 64",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 51f]",
    "mov ecx, 1",
    "test eax, eax",
    "jz 6f",
    "mov ecx, 77",
    "cmp dword ptr [rsp + 0x40], 64",
    "jne 6f",
    "mov ecx, 77",
    "call qword ptr [rip + 55f]",
    "mov edx, [rsp + 0x80]",
    "mov r8d, [rsp + 0x84]",
    "cmp edx, -1",
    "je 3f",
    "lea rcx, [rsp + 0x90]",
    "xor r9d, r9d",
    "mov eax, [rsp + 0x88]",
    "mov [rsp + 0x20], rax",
    "mov eax, [rsp + 0x8c]",
    "mov [rsp + 0x28], rax",
    "mov [rsp + 0x30], r9",
    "call qword ptr [rip + 50f]",
    "jmp 4f",
    "3: mov rcx, [rsp + r8 * 8 + 0xc0]",
    "call qword ptr [rip + 53f]",
    "4: mov [rsp + rbx * 8 + 0xc0], rax",
    "mov [rsp + 0x50], rax",
    "call qword ptr [rip + 56f]",
    "mov eax, eax",
    "mov [rsp + 0x58], rax",
    "inc ebx",
    "mov rcx, r12",
    "lea rdx, [rsp + 0x50]",
    "mov r8d, 16",
    "lea r9, [rsp + 0x40]",
    "mov qword ptr [rsp + 0x20], 0",
    "call qword ptr [rip + 52f]",
    "jmp 2b",
    "6: call qword ptr [rip + 57f]",
    "ud2",
    ".balign 2",
    "7: .word 'C', ':', 92, 't', 'a', 'b', 'l', 'e', 0",
);
/// One entry of that table.
struct Step<'a> {
    access: u32,
    shares: u32,
    how: u32,
    flags: u32,
    name: &'a str,
}
impl<'a> Step<'a> {
    fn opens(access: u32, shares: u32, name: &'a str) -> Step<'a> {
        Step {
            access,
            shares,
            how: 3,
            flags: BACKUP,
            name,
        }
    }
    /// Closes what the entry with this number has opened.
    fn closes(nth: usize) -> Step<'a> {
        Step::opens(u32::MAX, u32::try_from(nth).expect("a small number"), "")
    }
}
const BACKUP: u32 = 0x0200_0000;
const NO_HANDLE: u64 = u64::MAX;
/// What `CreateFileW` gives back for each, and the last error. There is room for 64 of them.
fn by_kernel32(machine: &Machine, steps: &[Step<'_>]) -> Vec<(u64, u64)> {
    assert!(steps.len() <= 64, "too many steps for one program");
    let mut table = vec![];
    for step in steps {
        let words = [step.access, step.shares, step.how, step.flags];
        table.extend(words.iter().flat_map(bytes_of));
        let mut name = letters(step.name);
        assert!(name.len() < 24, "a long name");
        name.resize(24, 0);
        table.extend(name.iter().flat_map(bytes_of));
    }
    let mut files = files();
    files.file("table", table).expect("a name");
    let program = Program::with_files(opens_a_table(), &files).expect("a program");
    let told = Parameters {
        command_line: "p".into(),
        ..Parameters::default()
    };
    let output = run(machine, program.launch(&told).expect("it can start"));
    assert_eq!(output.end, DONE, "how the program ends");
    let words: Vec<u64> = output.stdout.bytes.chunks(8).map(word).collect();
    let its: Vec<_> = words.chunks(2).map(|both| (both[0], both[1])).collect();
    assert_eq!(its.len(), steps.len(), "an answer for each");
    its
}
/// Every line of `open_rules.json` about `CreateFileW` and something that can be there at the beginning. A program that wants to change something hears error 5 here.
#[test]
fn create_file_answers_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        for (before, name) in [
            ("nothing", r"C:\nothing"),
            ("a read-only file", r"C:\file.txt"),
            ("a folder", r"C:\folder"),
        ] {
            let lines = below(&format!("`CreateFileW`, and before it was {before}"));
            let steps: Vec<_> = lines
                .iter()
                .map(|line| {
                    let how = match line.split_once(',').expect("two parts").0 {
                        "CREATE_NEW" => 1,
                        "CREATE_ALWAYS" => 2,
                        "OPEN_EXISTING" => 3,
                        "OPEN_ALWAYS" => 4,
                        "TRUNCATE_EXISTING" => 5,
                        number => number.parse().expect("a number"),
                    };
                    let writes = line.contains("to write");
                    let access = if writes { WRITES } else { READS };
                    let flags = if line.contains("with backup") {
                        BACKUP
                    } else {
                        0
                    };
                    Step {
                        how,
                        flags,
                        ..Step::opens(access, ALL_SHARED, name)
                    }
                })
                .collect();
            let came = by_kernel32(&machine, &steps);
            for (line, (handle, error)) in lines.iter().zip(came) {
                let (what, theirs) = line.split_once(": a handle ").expect("two parts");
                let (theirs, _) = theirs.split_once(';').expect("two parts");
                // It has made something new, or can write now.
                let changes = before == "nothing" || what.contains("to write");
                let theirs = if theirs.starts_with("true") && changes {
                    "false, error 5"
                } else {
                    theirs
                };
                let ours = format!("{}, error {error}", handle != NO_HANDLE);
                assert_eq!(ours, theirs, "{before}: {what}");
            }
        }
        nothing_is_left(machine);
    })
}
/// The first one opens it, then the second one comes, who shares all. The first one closes it, and the second one comes once more: then nobody is in its way.
fn beside_the_first(machine: &Machine, name: &str, first: (u32, u32), second: u32) -> u64 {
    let (access, shares) = first;
    let steps = [
        Step::opens(access, shares, name),
        Step::opens(second, ALL_SHARED, name),
        Step::closes(0),
        Step::opens(second, ALL_SHARED, name),
    ];
    let came = by_kernel32(machine, &steps);
    let (handle, error) = came[1];
    assert_eq!(handle == NO_HANDLE, error != 0, "a handle or an error");
    assert_eq!(came[2].0, 1, "it closes the first one");
    let errors = [came[0].1, came[3].1];
    assert_eq!(errors, [0, 0], "whoever is alone: {access:#x}, {second:#x}");
    error
}
/// The rights that a program can have here, each beside a reader who shares nothing, and the other way round. And then somebody shares only one thing.
#[test]
fn create_file_shares_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let name = r"C:\file.txt";
        let number = |its: &str| -> u64 { its.trim().parse().expect("a number") };
        for line in below(
            "somebody reads and shares nothing, and then one comes with this right; the other way round, one is there with this right and shares nothing, and somebody comes to read, to write and to delete",
        ) {
            let (word, rest) = line.split_once(": it comes ").expect("two parts");
            let (comes, was) = rest.split_once("; it was there ").expect("two parts");
            let access = match word {
                "nothing" => 0,
                "read" => 1,
                "execute" => 0x20,
                "read marks" => 0x80,
                "read more marks" => 8,
                "see who may" => 0x2_0000,
                "all reading" => READS,
                "all that it may" => 0x0200_0000,
                // They change something.
                "write" | "append" | "delete" | "write marks" | "write more marks"
                | "say who may" | "all writing" => continue,
                _ => panic!("nobody knows the right `{word}`"),
            };
            let its = beside_the_first(&machine, name, (READS, 0), access);
            assert_eq!(its, number(comes), "it comes: {line}");
            let reads = was.split(' ').next().expect("a number");
            let its = beside_the_first(&machine, name, (access, 0), READS);
            assert_eq!(its, number(reads), "it was there: {line}")
        }
        let lines =
            below("somebody reads and shares only one thing, and another one comes who shares all");
        assert_eq!(lines.len(), 3, "each thing that can be shared");
        for (line, share) in lines.iter().zip([1, 2, 4]) {
            let (_, rest) = line.split_once("it executes ").expect("two parts");
            let executes = rest.split(',').next().expect("a number");
            let its = beside_the_first(&machine, name, (1, share), 0x20);
            assert_eq!(its, number(executes), "{line}")
        }
        let its = windows_says("a folder that somebody has open and shares with nobody: again ");
        let again = its.split(',').next().expect("a number");
        let its = beside_the_first(&machine, r"C:\folder", (READS, 0), READS);
        assert_eq!(its, number(again), "a folder");
        // What is in it is something else. On Windows that was a new file.
        let steps = [
            Step::opens(READS, 0, r"C:\folder"),
            Step::opens(READS, ALL_SHARED, r"C:\folder\file.txt"),
        ];
        assert_eq!(
            by_kernel32(&machine, &steps)[1].1,
            0,
            "a file in the folder"
        );
        nothing_is_left(machine);
    })
}

//! The folder in memory, `C:\t`: what programs make there, and who finds it. What it should be is from `open_rules.json`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
mod opening;
use carrick::LaunchSpec;
use carrick_arch::PAGE;
use carrick_nt::{Folder, Room};
use carrick_nt_abi::{FileFacts, Lists, NtServiceId as Of, NtStatus};
use carrick_wire::{Cursor, bytes_of};
use common::*;
use opening::*;
use ours::*;
use std::num::NonZeroU32;

const NONE: NtStatus = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
const TAKEN: NtStatus = NtStatus::STATUS_OBJECT_NAME_COLLISION;
const FULL: NtStatus = NtStatus::STATUS_DISK_FULL;
const FACTS: u64 = BLOCKS + 1024;

/// Two files that are there from the beginning, and a folder with room for so many.
fn room_for(most: u32) -> Folder {
    let mut files = files();
    let most = NonZeroU32::new(most).expect("room for one");
    let room = Room {
        files: most,
        bytes: 0,
    };
    files.in_memory(room).expect("nobody else is called so");
    files
}
/// The same, and the files can have some bytes.
fn with_bytes(most: u32) -> Folder {
    let mut files = files();
    let room = Room {
        files: NonZeroU32::new(most).expect("room for one"),
        bytes: 1 << 20,
    };
    files.in_memory(room).expect("nobody else is called so");
    files
}
fn makes<'a>(name: &'a [u16], how: u32) -> Open<'a> {
    Open {
        how,
        ..Open::of(name)
    }
}
fn a_folder(name: &[u16]) -> Open<'_> {
    Open {
        options: WAITS | A_FOLDER,
        ..makes(name, 2)
    }
}
const CLOSES: u64 = ROOT + 4;
/// The status block of a write. Nobody reads it.
const WRITTEN: u64 = BLOCKS + 1024 - 16;
impl Calls {
    /// It gets so many bytes, if it opens, and is closed again.
    fn writes(&mut self, its: &Open<'_>, bytes: u64) {
        self.open(its);
        self.also(Asks::write(CLOSES, DATA, bytes, WRITTEN));
        self.also(asks(Of::NtClose, [CLOSES]))
    }
    /// It's closed again at once.
    fn only(&mut self, its: &Open<'_>) {
        self.open(its);
        self.also(asks(Of::NtClose, [CLOSES]))
    }
    /// What is known of whatever has the next handle then. It goes to the place with this number.
    fn tells(&mut self, its: &Open<'_>, nth: usize) {
        self.open(its);
        let at = FACTS + (nth * size_of::<FileFacts>()) as u64;
        self.also(asks(Of::TellsFacts, [CLOSES, at]));
        self.also(asks(Of::NtClose, [CLOSES]))
    }
}
/// What [`Calls::tells`] has written.
fn facts(found: &Found, nth: usize) -> FileFacts {
    facts_at(found, FACTS, nth)
}

/// Each way to open, on nothing and on all that a program can put there. A file has 5 bytes before that, as it had on Windows.
#[test]
fn a_new_file_comes_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let hows = [
            ("supersede", 0),
            ("open", 1),
            ("create", 2),
            ("open or create", 3),
            ("overwrite", 4),
            ("overwrite or create", 5),
            ("a sixth one", 6),
        ];
        let mut all = vec![];
        for (called, marks) in [
            ("nothing", None),
            ("a file", Some(0x80)),
            ("a read-only file", Some(1)),
            ("a hidden file", Some(2)),
            ("a file of the system", Some(4)),
            ("a folder", Some(0x10)),
        ] {
            let theirs = below(&format!("`NtCreateFile`, and before it was {called}"));
            for (word, how) in hows {
                for (does, rights) in [("to read", READS), ("to write", WRITES)] {
                    let question = format!("{word}, {does}: ");
                    let line = theirs.iter().find_map(|line| line.strip_prefix(&question));
                    let line = line.expect("a line").to_owned();
                    all.push((format!("{called}: {question}"), line, marks, (how, rights)))
                }
            }
        }
        let (mut new, mut emptied) = (0, 0);
        for some in all.chunks(5) {
            let names: Vec<_> = (0..some.len())
                .map(|nth| {
                    [
                        letters(&format!(r"t\N{nth}")),
                        letters(&format!(r"T\n{nth}")),
                    ]
                })
                .collect();
            let mut calls = Calls::new();
            for (nth, ((.., before, (how, rights)), [name, again])) in
                some.iter().zip(&names).enumerate()
            {
                let first = match *before {
                    None => makes(name, 1),
                    Some(0x10) => a_folder(name),
                    Some(marks) => Open {
                        marks,
                        rights: WRITES | WAIT,
                        ..makes(name, 2)
                    },
                };
                calls.writes(&first, 5);
                calls.only(&Open {
                    rights: rights | WAIT,
                    ..makes(again, *how)
                });
                calls.tells(&Open::of(name), nth)
            }
            let (came, found) = calls.run(&machine, &with_bytes(100));
            for (nth, ((question, line, before, _), came)) in
                some.iter().zip(came.chunks(3)).enumerate()
            {
                let [first, its, after] = came else {
                    unreachable!("three for each")
                };
                let is_there = if before.is_some() { GOOD } else { NONE };
                assert_eq!(first.status, is_there, "{question}what was before it");
                let (theirs, now) = line.split_once("; now ").expect("two parts");
                new += usize::from(its.told == 2);
                emptied += usize::from(matches!(its.told, 0 | 3));
                assert_eq!(its.to_string(), theirs, "{question}");
                let Some((_, marks)) = now.split_once("marks ") else {
                    assert_eq!(after.status, NONE, "{question}{now}");
                    continue;
                };
                assert_eq!(after.status, GOOD, "{question}{now}");
                let bytes = now.split_once(" bytes").map_or("0", |(bytes, _)| bytes);
                let is = facts(&found, nth);
                assert_eq!(
                    format!("{:#x}", is.attributes),
                    marks,
                    "{question}its marks"
                );
                assert_eq!(is.len.to_string(), bytes, "{question}how long it is");
                assert_eq!(is.links, 1, "{question}")
            }
        }
        assert_eq!(new, 8, "four ways make a new file, to read and to write");
        assert!(emptied > 6, "Windows writes over some");
        nothing_is_left(machine);
    })
}
/// The lines about what a program wants: either, a folder or a file.
#[test]
fn a_new_folder_comes_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let mut all = vec![];
        for called in ["nothing", "a file", "a folder"] {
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
                ] {
                    let question = format!("there is {called}, {word}, and it wants {wants}: ");
                    all.push((windows_says(&question), question, called, (how, options)))
                }
            }
        }
        let mut new = 0;
        for some in all.chunks(5) {
            let names: Vec<_> = (0..some.len())
                .map(|nth| letters(&format!(r"t\{nth}")))
                .collect();
            let mut calls = Calls::new();
            for (nth, ((.., called, (how, options)), name)) in some.iter().zip(&names).enumerate() {
                calls.only(&match *called {
                    "nothing" => makes(name, 1),
                    "a file" => makes(name, 2),
                    _ => a_folder(name),
                });
                calls.only(&Open {
                    options: options | WAITS,
                    ..makes(name, *how)
                });
                calls.tells(&Open::of(name), nth)
            }
            let (came, found) = calls.run(&machine, &room_for(100));
            for (nth, ((line, question, ..), came)) in some.iter().zip(came.chunks(3)).enumerate() {
                let (theirs, now) = line.split_once("; now ").expect("two parts");
                let its = &came[1];
                new += usize::from(its.told == 2);
                assert_eq!(its.to_string(), theirs, "{question}");
                let is = facts(&found, nth);
                match now.split_once(", marks ") {
                    None => assert_eq!(came[2].status, NONE, "{question}{now}"),
                    Some((_, marks)) => {
                        assert_eq!(format!("{:#x}", is.attributes), marks, "{question}")
                    }
                }
            }
        }
        assert!(new > 5, "files and folders");
        nothing_is_left(machine);
    })
}
/// The marks that a program says count for a new file, and for one that it writes over. Whoever writes over a file that is hidden or the system's has to say that again.
#[test]
fn a_new_file_has_the_marks_that_somebody_says() {
    alone(|| {
        let machine = machine(1);
        let theirs = below(
            "the marks that a program says count for a new file, and for one that it writes over",
        );
        let name = letters(r"t\f");
        let mut written = 0;
        for line in &theirs {
            let (what, rest) = line.split_once(": ").expect("two parts");
            let (before, said) = what.split_once(", ").expect("two parts");
            let before = match before {
                "nothing" => None,
                "a file" => Some(0x80),
                "a read-only file" => Some(1),
                "a hidden file" => Some(2),
                "a file of the system" => Some(4),
                "a folder" => Some(0x10),
                other => panic!("nobody knows {other}"),
            };
            let marks = match said {
                "read-only" => 1,
                "hidden" => 2,
                "both others" => 6,
                other => panic!("nobody knows {other}"),
            };
            let writes = |marks, how| Open {
                marks,
                rights: WRITES | WAIT,
                ..makes(&name, how)
            };
            let mut calls = Calls::new();
            match before {
                None => {}
                Some(0x10) => calls.only(&a_folder(&name)),
                Some(marks) => calls.writes(&writes(marks, 2), 5),
            }
            calls.writes(&writes(marks, 5), 3);
            calls.tells(&Open::of(&name), 0);
            let (came, found) = calls.run(&machine, &with_bytes(3));
            let (status, rest) = rest.split_once(", it writes: ").expect("two parts");
            let (_, now) = rest.split_once("; now ").expect("two parts");
            let its = came[came.len() - 2];
            assert_eq!(format!("{:#x}", its.status.as_u32()), status, "{what}");
            written += usize::from(its.status == GOOD);
            let is = facts(&found, 0);
            let bytes = match before {
                Some(0x10) => "a folder".to_owned(),
                _ => format!("{} bytes", is.len),
            };
            let ours = format!("{bytes}, marks {:#x}", is.attributes);
            assert_eq!(ours, now, "{what}")
        }
        assert!(written > 3, "some are written over");
        nothing_is_left(machine);
    })
}
/// `CreateFileW` and `CreateDirectoryW` come to the same folder, by any path that leads there.
#[test]
fn kernel32_makes_files_and_folders() {
    alone(|| {
        let machine = machine(1);
        let all = below("`CreateFileW`, and before it was nothing");
        // Fewer than 64 steps for each program.
        for lines in all.chunks(20) {
            let names: Vec<_> = (0..lines.len()).map(|nth| format!(r"C:\T\{nth}")).collect();
            let steps = lines.iter().zip(&names).flat_map(|(line, name)| {
                let how = match line.split_once(',').expect("two parts").0 {
                    "CREATE_NEW" => 1,
                    "CREATE_ALWAYS" => 2,
                    "OPEN_EXISTING" => 3,
                    "OPEN_ALWAYS" => 4,
                    "TRUNCATE_EXISTING" => 5,
                    number => number.parse().expect("a number"),
                };
                let writes = line.contains("to write");
                let flags = if line.contains("with backup") {
                    BACKUP
                } else {
                    0
                };
                let opens = Step {
                    how,
                    flags,
                    ..Step::opens(if writes { WRITES } else { READS }, ALL_SHARED, name)
                };
                [opens, Step::marks(name)]
            });
            let came = with_kernel32(&machine, room_for(100), &steps.collect::<Vec<_>>());
            for (line, came) in lines.iter().zip(came.chunks(2)) {
                let (what, theirs) = line.split_once(": a handle ").expect("two parts");
                let (theirs, now) = theirs.split_once("; now ").expect("two parts");
                let [(handle, error), (marks, _)] = came else {
                    unreachable!("two for each")
                };
                let ours = format!("{}, error {error}", *handle != NO_HANDLE);
                assert_eq!(ours, theirs, "{what}");
                match now.split_once("marks ") {
                    Some((_, theirs)) => assert_eq!(format!("{marks:#x}"), theirs, "{what}"),
                    None => assert_eq!(*marks as u32, u32::MAX, "{what}"),
                }
            }
        }
        let folder = Step::makes_a_folder;
        let new = |name| Step {
            how: 1,
            ..Step::opens(READS, ALL_SHARED, name)
        };
        let [yes, taken] = [(1, 77), (0, 183)];
        let steps = [
            (folder(r"C:\t"), taken, "the folder itself"),
            (folder(r"C:\t\One"), yes, "a folder"),
            (folder(r"c:/T/one/"), taken, "the same in other letters"),
            (folder(r"C:\t\one\two\"), yes, "one in it, and a backslash"),
            (folder(r"C:\t\no\two"), (0, 3), "one in none"),
            (folder(r"C:\t\..\t\one\x"), yes, "a way out and in again"),
            (folder(r"C:\t\..\new"), (0, 5), "one beside it"),
            (folder(r"C:\folder"), taken, "one of the image"),
            (folder(r"C:\file.txt"), taken, "a file of the image"),
            (folder(r"C:\file.txt\x"), (0, 3), "one in a file"),
            (folder(r"C:\t\a*"), (0, 123), "a star"),
            (new(r"C:\t\.\ONE\f"), (0, 0), "a file"),
            (folder(r"C:\t\one\F"), taken, "a folder where a file is"),
            (folder(r"C:\t\one\f\x"), (0, 3), "a folder in a file"),
            (new(r"C:\new"), (NO_HANDLE, 5), "a file beside it"),
            (Step::marks(r"C:\T\oNe\TWO"), (0x10, 77), "marks"),
            (Step::marks(r"C:\t\one\f"), (0x20, 77), "a file's"),
            (Step::marks(r"C:\t\.."), (0x10, 77), "the drive's"),
        ];
        let asked: Vec<_> = steps.iter().map(|(step, ..)| Step { ..*step }).collect();
        let came = with_kernel32(&machine, room_for(5), &asked);
        for ((step, theirs, what), is) in steps.iter().zip(came) {
            let is = if step.how == 1 && is.0 != NO_HANDLE {
                (0, is.1)
            } else {
                is
            };
            assert_eq!(is, *theirs, "{what}: {}", step.name)
        }
        nothing_is_left(machine);
    })
}
/// `SetFileAttributesW` for a file, a folder, and where nothing is or nothing changes (`time_rules.json`).
#[test]
fn kernel32_gives_marks_to_files_and_folders() {
    alone(|| {
        let machine = machine(1);
        let [file, folder, given] = [r"C:\t\f", r"C:\t\d", r"C:\file.txt"];
        let new = Step {
            how: 1,
            ..Step::opens(0x4000_0000, 7, file)
        };
        let says =
            |name, marks, error| (Step::gets_marks(name, marks), u64::from(error == 0), error);
        let has = |name, marks| (Step::marks(name), marks, 77);
        let wanted = [
            (Step::closes(0), 1, 77),
            (Step::makes_a_folder(folder), 1, 77),
            says(file, 2, 0),
            has(file, 2),
            // No mark at all, and a file that is called a folder stays a file.
            says(file, 0, 0),
            has(file, 0x80),
            says(file, 0x11, 0),
            has(file, 1),
            (Step::opens(0x4000_0000, 7, file), NO_HANDLE, 5),
            says(folder, 2, 0),
            has(folder, 0x12),
            says(folder, 0x100, 87),
            has(folder, 0x12),
            says(r"C:\t\nothing", 2, 2),
            says(given, 1, 0),
            says(given, 2, 5),
        ];
        let mut steps = vec![new];
        steps.extend(wanted.iter().map(|(step, ..)| Step { ..*step }));
        let came = with_kernel32(&machine, room_for(4), &steps);
        for (nth, ((_, is, error), came)) in wanted.iter().zip(&came[1..]).enumerate() {
            let error = if *error == 0 { 77 } else { *error };
            assert_eq!(*came, (*is, error), "the step {nth}")
        }
        nothing_is_left(machine);
    })
}
/// Files and folders count alike, wherever they are. What is there still opens, and whoever is refused has made nothing.
#[test]
fn a_full_folder_takes_no_more() {
    alone(|| {
        let machine = machine(1);
        let [a, b, c, d] = ["t\\a", "t\\a\\b", "t\\c", "t\\d"].map(letters);
        let mut calls = Calls::new();
        let all = [
            (a_folder(&a), GOOD, "the first"),
            (makes(&b, 2), GOOD, "one in it"),
            (makes(&c, 3), GOOD, "the third"),
            (makes(&d, 2), FULL, "one more"),
            (a_folder(&d), FULL, "a folder more"),
            (makes(&d, 1), NONE, "it never came"),
            (makes(&b, 2), TAKEN, "one that is there"),
            (makes(&c, 3), GOOD, "one that is there, or a new one"),
        ];
        for (its, ..) in &all {
            calls.only(its)
        }
        let (came, _) = calls.run(&machine, &room_for(3));
        for (is, (_, theirs, what)) in came.iter().zip(&all) {
            assert_eq!(is.status, *theirs, "{what}")
        }
        nothing_is_left(machine);
    })
}
fn names_in(mut entry: &[u8]) -> Vec<String> {
    let mut names = vec![];
    loop {
        let next: u32 = Cursor::new(entry).take().expect("the next");
        let mut name = Cursor::starting(entry, 60).expect("a name");
        let len: u32 = name.take().expect("its length");
        let units = (0..len / 2).map(|_| name.take::<u16>().expect("a letter"));
        names.push(String::from_utf16(&units.collect::<Vec<_>>()).expect("a text"));
        if next == 0 {
            return names;
        }
        entry = &entry[next as usize..]
    }
}
/// A list and a path have each name as it was made, and a folder in memory is a part of the drive.
#[test]
fn names_stay_as_they_were_made() {
    alone(|| {
        let machine = machine(1);
        let [folder, other, file, again, itself, drive, theirs] = [
            r"t\Some Folder",
            r"t\some folder\First",
            r"T\some folder\Second.TXT",
            r"t\SOME FOLDER\second.txt",
            "T",
            "",
            "FILE.txt",
        ]
        .map(letters);
        let mut calls = Calls::new();
        let all = [
            (a_folder(&folder), r"\t\Some Folder"),
            (makes(&other, 2), r"\t\Some Folder\First"),
            (makes(&file, 2), r"\t\Some Folder\Second.TXT"),
            (makes(&again, 3), r"\t\Some Folder\Second.TXT"),
            (makes(&itself, 3), r"\t"),
            (makes(&drive, 1), r"\"),
            (makes(&theirs, 1), r"\file.txt"),
        ];
        for (its, _) in &all {
            calls.open(its)
        }
        let handle = |nth: usize| ROOT + 4 * (nth as u64 + 1);
        let at = |nth: usize| BLOCKS + 256 + 128 * nth as u64;
        for nth in 0..all.len() {
            calls.also(asks(Of::TellsPath, [handle(nth), at(nth), 60]))
        }
        let (came, found) = calls.run(&machine, &room_for(3));
        let room = |at: u64, len| &found.room[usize::try_from(at - ROOM).expect("there")..][..len];
        for (nth, (_, path)) in all.iter().enumerate() {
            assert_eq!(came[nth].status, GOOD, "{path}");
            let mut units = Cursor::new(room(at(nth), 128));
            let units = core::iter::from_fn(|| units.take::<u16>().filter(|unit| *unit != 0));
            let is = String::from_utf16(&units.collect::<Vec<_>>()).expect("a text");
            assert_eq!(is, *path, "path {nth}")
        }
        const EACH: u64 = 512;
        let at = |nth: usize| BLOCKS + 256 + EACH * nth as u64;
        let mut calls = Calls::new();
        for its in [makes(&itself, 1), makes(&drive, 1), a_folder(&folder)] {
            calls.open(&its)
        }
        for its in [makes(&other, 2), makes(&file, 2)] {
            calls.open(&its)
        }
        let how = Lists::PLAIN.as_u32().into();
        for nth in 0..3 {
            calls.also(asks(Of::ListsFolder, [handle(nth), at(nth), EACH, how]))
        }
        let (_, found) = calls.run(&machine, &room_for(3));
        let lists = &found.answers[found.answers.len() - 3..];
        assert_eq!(lists, [0; 3], "a list: {lists:#x?}");
        let names = |nth| {
            let from = usize::try_from(at(nth) - ROOM).expect("there");
            names_in(&found.room[from..])
        };
        assert_eq!(names(0), [".", "..", "Some Folder"], "the folder in memory");
        assert_eq!(names(1), ["file.txt", "folder", "t"], "the drive");
        assert_eq!(
            names(2),
            [".", "..", "First", "Second.TXT"],
            "in the order in which they came"
        );
        nothing_is_left(machine);
    })
}
/// A program that compares two numbers takes two files for one if they have the same. So nobody in memory has one of the image's.
#[test]
fn each_file_has_a_number_of_its_own() {
    alone(|| {
        let machine = machine(1);
        let [a, large, b, itself, drive, file, folder, inner] = [
            r"t\a",
            r"T\A",
            r"t\b",
            "t",
            "",
            "file.txt",
            "folder",
            r"folder\file.txt",
        ]
        .map(letters);
        let mut calls = Calls::new();
        for (nth, its) in [
            makes(&a, 2),
            makes(&large, 1),
            makes(&b, 2),
            makes(&itself, 1),
            makes(&drive, 1),
            makes(&file, 1),
            makes(&folder, 1),
            makes(&inner, 1),
        ]
        .iter()
        .enumerate()
        {
            calls.tells(its, nth)
        }
        let (_, found) = calls.run(&machine, &room_for(3));
        let mut all: Vec<_> = (0..8).map(|nth| facts(&found, nth).number).collect();
        assert_eq!(all[0], all[1], "a file in other letters");
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 7, "two files have one number: {all:#x?}");
        nothing_is_left(machine);
    })
}
/// A file has the time at which it came, and a folder is written to as a name comes in it (`time_rules.json`). What the image has is from 1970.
#[test]
fn what_is_new_has_the_time_of_now() {
    alone(|| {
        let machine = machine(1);
        let [folder, file, given] = [r"t\folder", r"t\folder\file", "file.txt"].map(letters);
        let mut calls = Calls::new();
        let all = [
            a_folder(&folder),
            makes(&file, 2),
            makes(&folder, 1),
            makes(&given, 1),
        ];
        for (nth, its) in all.iter().enumerate() {
            calls.tells(its, nth)
        }
        let (_, found) = calls.run(&machine, &room_for(2));
        let [before, file, after, given] = [0, 1, 2, 3].map(|nth| facts(&found, nth));
        let is = |its: &FileFacts| (its.made, its.changed);
        assert_eq!(before.made, before.changed, "a new folder");
        assert!(given.changed < before.made, "a file of the image");
        assert_eq!(file.made, file.changed, "a new file");
        assert!(before.made < file.made, "it came later");
        let now = (before.made, file.made);
        assert_eq!(is(&after), now, "the folder has a name more");
        nothing_is_left(machine);
    })
}
/// Whoever makes a file has it open, and shared as they say, before anybody finds it.
#[test]
fn whoever_makes_a_file_can_have_it_alone() {
    alone(|| {
        let machine = machine(1);
        let [name, other] = [r"t\a", r"T\A"].map(letters);
        let mut calls = Calls::new();
        let alone = Open {
            how: 2,
            ..Open::alone(&name)
        };
        for its in [
            &alone,
            &Open::of(&other),
            &makes(&other, 2),
            &makes(&other, 3),
        ] {
            calls.open(its)
        }
        // It has no bytes, and a read finds its end.
        calls.also(Asks {
            number: Of::NtReadFile.as_u32().into(),
            ..Asks::write(ROOT + 4, BLOCKS + 256, 8, BLOCKS + ITS)
        });
        calls.also(asks(Of::NtClose, [CLOSES]));
        calls.open(&Open::of(&other));
        let (came, found) = calls.run(&machine, &room_for(3));
        let is: Vec<_> = came.iter().map(|its| its.status).collect();
        assert_eq!(is, [GOOD, SHARING, TAKEN, SHARING, GOOD]);
        let end = u64::from(NtStatus::STATUS_END_OF_FILE.as_u32());
        assert!(found.answers.contains(&end), "{:#x?}", found.answers);
        nothing_is_left(machine);
    })
}
/// Nobody has asked for a folder in memory, and the image has one of that name with a file in it. Then it's one like all others.
#[test]
fn a_folder_of_the_image_can_have_the_name() {
    alone(|| {
        let machine = machine(1);
        let mut files = files();
        files.file("T/mine", b"".as_slice()).expect("a name");
        let [itself, file, new] = ["t", r"t\mine", r"t\new"].map(letters);
        let mut calls = Calls::new();
        for its in [&itself, &file] {
            calls.open(&makes(its, 1))
        }
        for its in [makes(&new, 2), a_folder(&new)] {
            calls.open(&its)
        }
        let how = Lists::PLAIN.as_u32().into();
        calls.also(asks(Of::ListsFolder, [ROOT + 4, BLOCKS + 256, 512, how]));
        let (came, found) = calls.run(&machine, &files);
        let is: Vec<_> = came.iter().map(|its| its.status).collect();
        assert_eq!(is, [GOOD, GOOD, DENIED, DENIED]);
        let from = usize::try_from(BLOCKS + 256 - ROOM).expect("there");
        assert_eq!(names_in(&found.room[from..]), [".", "..", "mine"]);
        nothing_is_left(machine);
    })
}
/// Two that somebody starts apart have a folder each, although both have the same image. The first one is still there as the second one comes.
#[test]
fn two_containers_have_a_folder_each() {
    alone(|| {
        let machine = machine(2);
        let name = letters(r"t\a");
        let files = room_for(1);
        let mut calls = Calls::new();
        calls.open(&makes(&name, 2));
        calls.also(Asks::write(8, DATA, UNREAD as u64 + 1, BLOCKS + ITS));
        let what = LaunchSpec {
            stdout: carrick::Stdio::Piped,
            ..calls.spec(&files)
        };
        let mut running = machine.run(what).expect("it starts");
        let mut says = running.take_stdout().expect("its output");
        std::io::Read::read_exact(&mut says, &mut [0]).expect("it has begun");
        let mut calls = Calls::new();
        calls.open(&makes(&name, 1));
        calls.open(&makes(&name, 2));
        let (came, _) = calls.run(&machine, &files);
        let is = [came[0].status, came[1].status];
        assert_eq!(is, [NONE, GOOD], "it finds what somebody else has made");
        drop(says);
        running.wait().expect("it ends");
        nothing_is_left(machine);
    })
}
/// What a program makes, the one that it starts finds too, and the other way round.
#[test]
fn a_child_has_the_same_folder() {
    alone(|| {
        let machine = machine(2);
        let files = room_for(2);
        let [ours, theirs, more] = [r"t\ours", r"T\Theirs", r"t\more"].map(letters);
        let mut child = Calls::new();
        for its in [makes(&ours, 1), makes(&theirs, 2), makes(&more, 2)] {
            child.open(&its)
        }
        let list = list_with(makes_calls(), &[], child.data());
        let mut calls = Calls::new();
        calls.open(&makes(&ours, 2));
        calls.also(asks(Of::StartsProgram, [SAYS, 0]));
        calls.also(waits_for(ROOT + 8));
        calls.open(&makes(&theirs, 1));
        let mut output = run(&machine, with_a_child(&calls, &files, &list));
        // Each has written a page of answers, and the child was there first.
        let ours = output.stderr.bytes.split_off(PAGE);
        let its: Vec<_> = (child.opens.iter())
            .map(|call| output.stderr.bytes[24 * call..][..4].to_vec())
            .collect();
        let status = |its: NtStatus| bytes_of(&its.as_u32()).to_vec();
        assert_eq!(its, [GOOD, GOOD, FULL].map(status), "the child: {output:?}");
        output.stderr.bytes = ours;
        let found = found(&calls.all, output);
        assert_eq!(found.answers, [0; 5], "its maker");
        nothing_is_left(machine);
    })
}
/// A child locks the beginning of its parent's open file and ends. The parent still has the file open, and nobody has any of it locked.
#[test]
fn what_a_child_has_locked_goes_with_it() {
    alone(|| {
        let machine = machine(2);
        let file = letters(r"t\ours");
        let (theirs, len) = (ROOT + 4, NAMES);
        let mut child = Calls::new();
        // So its first word is a length: 48.
        child.open(&Open::of(&file));
        child.also(Asks {
            number: Of::NtLockFile.as_u32().into(),
            first: [theirs, 0, 0, 0],
            more: [WRITTEN, WRITTEN - 8, len, 0, 1],
        });
        let list = list_with(makes_calls(), &[], child.data());
        let mut calls = Calls::new();
        calls.open(&Open {
            named: ANY_CASE | GOES_ALONG,
            rights: READS | WRITES | WAIT,
            ..makes(&file, 2)
        });
        calls.also(asks(Of::StartsProgram, [SAYS, 0]));
        calls.also(waits_for(ROOT + 8));
        calls.also(Asks::write(theirs, DATA, 5, WRITTEN));
        let mut output = run(&machine, with_a_child(&calls, &with_bytes(1), &list));
        // Each has written a page of answers, and the child was there first.
        let ours = output.stderr.bytes.split_off(PAGE);
        let locked = &output.stderr.bytes[24 * 2..][..4];
        assert_eq!(locked, [0; 4], "the child's lock");
        output.stderr.bytes = ours;
        let found = found(&calls.all, output);
        assert_eq!(found.answers, [0; 5], "its parent writes there");
        nothing_is_left(machine);
    })
}
// One thread makes a file and shares it with nobody, and another one looks for it all the time. `[rbx]` is how often, and each round has a name of its own. Whoever makes it always has it, and the other
// one hears that somebody does. It ends with 77, or with 1 if somebody else was there first.
code!(
    makes_what_another_looks_for,
    "mov rbx, rcx",
    "sub rsp, 0x88",
    "mov r12, [rbx]",
    "lea r10, [rip + 5f]",
    "mov rdx, rbx",
    "xor r8d, r8d",
    "mov r9d, 0x10000",
    "mov eax, [rbx + 8]",
    "syscall",
    "test eax, eax",
    "jnz 9f",
    // Its own words, and those of the other one: how often it has come to the door, its handle, its block, its status, how it opens, what it shares.
    "lea rsi, [rbx + 0x100]",
    "lea rdi, [rbx + 0x180]",
    // Three letters of sixteen are the name.
    "2: mov eax, r12d",
    "mov ecx, 3",
    "lea rdx, [rbx + 0x64]",
    "21: mov r8d, eax",
    "and r8d, 15",
    "add r8d, 0x61",
    "mov [rdx], r8w",
    "add rdx, 2",
    "shr eax, 4",
    "dec ecx",
    "jnz 21b",
    "call 7f",
    "call 6f",
    "call 7f",
    "cmp dword ptr [rsi + 0x20], 0",
    "jne 9f",
    "cmp dword ptr [rdi + 0x20], 0xc0000043",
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
    "31: call 6f",
    "cmp dword ptr [rsi + 0x20], 0xc0000034",
    "je 31b",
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
    "mov eax, [rsi + 0x2c]",
    "mov [rsp + 0x38], rax",
    "mov eax, [rsi + 0x28]",
    "mov [rsp + 0x40], rax",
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
/// The file and its entry among the open ones come in one hold.
#[test]
fn nobody_comes_between_a_new_file_and_its_maker() {
    alone(|| {
        const ROUNDS: u32 = 1_000;
        let machine = machine(2);
        let both = u64::from(Of::MakesThread.as_u32()) | u64::from(Of::NtCreateFile.as_u32()) << 32;
        let (text, name) = (10 | 10 << 16, letters(r"t\..."));
        let mut words = vec![
            ROUNDS.into(),
            both,
            0,
            0,
            48,
            0,
            DATA + 0x50,
            ANY_CASE.into(),
            0,
            0,
        ];
        words.extend([text, DATA + 0x60]);
        let mut data: Vec<u8> = words.iter().flat_map(bytes_of).copied().collect();
        data.extend(name.iter().flat_map(bytes_of));
        // The first one makes it and shares nothing, and the other one opens it and shares all.
        for (at, how) in [(0x128, [2u32, 0]), (0x1a8, [1, ALL_SHARED])] {
            data.resize(at, 0);
            data.extend(how.iter().flat_map(bytes_of))
        }
        let code = [opens_the_drive(), makes_what_another_looks_for()].concat();
        let hears = ends_with_its_code();
        let what = program_with(
            &code,
            hears,
            DATA,
            THREAD,
            &data,
            DATA_PAGES,
            &room_for(ROUNDS),
        );
        let end = run(&machine, what).end;
        assert_eq!(end, DONE, "somebody has the file before its maker");
        nothing_is_left(machine);
    })
}
/// As many names as there is room for, and then the program ends and leaves them. The kernel has nothing any more of two thousand such programs and their folders: whatever it would keep of each shows
/// at the machine's end.
#[test]
fn nothing_is_left_of_two_thousand_folders() {
    alone(|| {
        let machine = machine(1);
        let names: Vec<_> = (0..8).map(|nth| letters(&format!(r"t\{nth}"))).collect();
        let mut calls = Calls::new();
        for (nth, name) in names.iter().enumerate() {
            calls.only(&if nth % 2 == 0 {
                a_folder(name)
            } else {
                makes(name, 2)
            })
        }
        let files = room_for(8);
        for round in 0..2_000 {
            let (came, _) = calls.run(&machine, &files);
            assert!(
                came.iter().all(|its| its.status == GOOD),
                "round {round}: {came:?}"
            )
        }
        nothing_is_left(machine);
    })
}
/// There is room for one file. Each of many goes with its handle, and with it all that it took: so the next one finds room, and another name is there for it as for a new one.
#[test]
fn a_file_that_goes_makes_room() {
    alone(|| {
        let machine = machine(1);
        let names = ["one", "two"].map(|name| letters(&format!(r"t\{name}")));
        let mut calls = Calls::new();
        for nth in 0..20 {
            let goes = Open {
                rights: 0x1_0000 | WAIT,
                options: WAITS | NO_FOLDER | 0x1000,
                ..makes(&names[nth / 2 % 2], 2)
            };
            calls.only(&goes)
        }
        let (came, _) = calls.run(&machine, &room_for(1));
        for (nth, its) in came.iter().enumerate() {
            assert_eq!(its.status, GOOD, "the file before {nth} is still there")
        }
        nothing_is_left(machine);
    })
}

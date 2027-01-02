//! A program starts another file. What Windows says and does is in `other_files.json`, and each answer here stands beside the words that it has there.
//!
//! **Two kinds of no.** What the file's heads say, and who has it open, the call itself says: there is no new program then. What the new program finds as it reads the whole file is how that one ends, and the
//! call has said yes.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[path = "../../carrick-conformance-nt/fixtures/other_files/src/files.rs"]
#[expect(
    clippy::disallowed_methods,
    clippy::little_endian_bytes,
    dead_code,
    reason = "it's a part of a program for Windows, which stands alone and has none of our crates"
)]
mod files;
use carrick::{How, Machine, Output};
use carrick_conformance_nt::programs::{
    ECHO_CMDLINE_ENV, GO, HELLO_CONSOLE, Kept, RUST_ASKS, STARTS_ONE, TLS_RULES,
};
use carrick_nt::{Folder, Parameters, Program};
use common::*;
use files::{AT_ITS_PLACE, COUNTED, Does, LONG, MOVED, Made, Room, make, make_narrow};

/// The call has failed, and the error is below this.
const NOT_STARTED: u32 = 0x4000_0000;
/// It has come back from deep down its stack.
const CAME_BACK: u32 = 0x33;
const STARTER: &str = r"C:\app\s.exe";
const NO_LIBRARY: u32 = 0xc000_0135;
const NO_FUNCTION: u32 = 0xc000_0139;
const DAMAGED: u32 = 0xc000_007b;
const TAKEN: u32 = 0xc000_0018;

fn file(made: Made) -> Room {
    let mut room = [0xaa; LONG];
    make(&made, &mut room);
    room
}
fn ends(code: u32) -> Vec<u8> {
    file(Made::new(Does::Ends(code))).into()
}
fn error(number: u32) -> u32 {
    NOT_STARTED | number
}
/// The program that starts others lies in `C:\app`, and these files beside it or elsewhere.
fn among(all: &[(&str, &[u8])]) -> Program {
    let mut files = Folder::default();
    files.file("app/s.exe", STARTS_ONE.read()).expect("a name");
    for (name, bytes) in all {
        files.file(name, *bytes).expect("a name")
    }
    Program::from_files(STARTER, &files).expect("a good program")
}
/// Its name, its line and its folder, as `starts_one.exe` wants them.
fn told(words: &str, folder: &str) -> Parameters {
    Parameters {
        path: STARTER.into(),
        command_line: format!("s.exe {words}"),
        folder: folder.into(),
        environment: vec![("PATH".into(), r"C:\listed;C:\more\".into())],
        ..Parameters::default()
    }
}
fn starts(machine: &Machine, program: &Program, words: &str) -> Output {
    let launch = program.launch(&told(words, r"C:\here"));
    run(machine, launch.expect("it can start"))
}
fn code(machine: &Machine, program: &Program, words: &str) -> u32 {
    let end = starts(machine, program, words).end;
    assert_eq!(end.how, How::Exited, "{words}");
    end.code
}
/// The same files, and for each what one word does.
fn each(all: &[(&str, &[u8])], asks: &[(&str, u32)]) {
    let program = among(all);
    let machine = machine(2);
    for &(words, wanted) in asks {
        let is = code(&machine, &program, words);
        assert_eq!(is, wanted, "{words}: {is:#x}, and not {wanted:#x}");
    }
    nothing_is_left(machine);
}

#[test]
fn a_program_starts_another_file_by_its_path() {
    alone(|| {
        each(
            &[("here/one.exe", &ends(0x11)), ("app/two.exe", &ends(0x12))],
            &[
                (r"C:\here\one.exe", 0x11),
                (r"C:\APP\TWO.EXE", 0x12),
                // From the folder in which the caller is, and not beside it.
                ("one.exe", 0x11),
                ("two.exe", error(2)),
                // "a name and another line: it ends with 0x11"
                (r"one.exe|nobody.exe x", 0x11),
                // A name gets no `.exe`.
                ("one", error(2)),
                (r"C:\here", error(5)),
            ],
        )
    })
}
#[test]
fn a_program_starts_another_file_by_its_line() {
    alone(|| {
        each(
            &[
                ("here/one.exe", &ends(0x11)),
                ("here/a b.exe", &ends(0x12)),
                ("app/both.exe", &ends(0x21)),
                ("here/both.exe", &ends(0x22)),
                ("listed/both.exe", &ends(0x23)),
                ("more/last.exe", &ends(0x24)),
                ("here/child/x", b""),
                ("sub/only.exe", &ends(0x25)),
            ],
            &[
                // "there is `one.exe`, which ends with 0x11"
                ("|one.exe", 0x11),
                ("|one x", 0x11),
                ("|\"one.exe\"x", 0x11),
                ("| one.exe", error(87)),
                ("|one.", error(2)),
                ("|./one.exe x", 0x11),
                ("|\"\"", error(87)),
                ("|nobody.exe", error(2)),
                (r"|nowhere\one.exe", error(2)),
                ("|child", error(2)),
                (r"|.\child", error(5)),
                // "there is `a b.exe`, which ends with 0x12"
                ("|a b.exe x", 0x12),
                ("|\"a b\" x", 0x12),
                // "no name and no line"
                ("|", error(87)),
                // "in all five, and then without the one that was found"
                ("|both", 0x21),
                (r"|.\both", 0x22),
                ("|last.exe", 0x24),
                // "only in the folder that it gives to the new program: error 2"
                (r"|only.exe|C:\sub", error(2)),
            ],
        )
    })
}
/// What the call says, and no new program is there then.
#[test]
fn the_call_says_what_the_heads_say() {
    alone(|| {
        let plain = Made::new(Does::Ends(0x11));
        let of = |made: Made| Vec::from(file(made));
        let for_system = |subsystem| of(Made { subsystem, ..plain });
        let arm = of(Made {
            cpu: 0xaa64,
            ..plain
        });
        let odd = of(Made {
            place: 0x2_0000_1000,
            ..plain
        });
        let mut narrow = [0; LONG];
        make_narrow(&mut narrow);
        each(
            &[
                ("here/text.exe", b"this is a text"),
                ("here/empty.exe", b""),
                ("here/one.exe", &of(plain)),
                ("here/arm.exe", &arm),
                ("here/narrow.exe", &narrow),
                ("here/odd.exe", &odd),
                ("here/driver.exe", &for_system(1)),
                ("here/windows.exe", &for_system(2)),
            ],
            &[
                // "neither the file nor the folder is there", and "it's a text, and the folder isn't there": error 267
                (r"nobody.exe||C:\nowhere", error(267)),
                (r"text.exe||C:\nowhere", error(267)),
                // "the folder to begin in is a file: error 267"
                (r"one.exe||C:\here\one.exe", error(267)),
                // Windows leaves the number from before, and we say that it's no program (`docs/windows.md`).
                ("text.exe", error(193)),
                ("empty.exe", error(193)),
                ("odd.exe", error(193)),
                // "arm64: error 216", and "1, none is needed: error 129"
                ("arm.exe", error(216)),
                ("driver.exe", error(129)),
                // These two start on Windows (`docs/windows.md`).
                ("narrow.exe", error(193)),
                ("windows.exe", error(193)),
            ],
        )
    })
}
/// What the new program finds itself: the call has said yes, and the number is how the program ends.
#[test]
fn the_new_program_ends_with_what_its_file_lacks() {
    alone(|| {
        let asks = Made::new(Does::Asks);
        let fixed = Made {
            can_move: false,
            may_be_moved: false,
            ..Made::new(Does::Looks)
        };
        let at = |place, made: Made| Vec::from(file(Made { place, ..made }));
        let free = Made::new(Does::Looks);
        // A function that nobody has, and a library whose name is outside of the file.
        let mut misses = file(free);
        let name = misses.windows(11).position(|its| its == b"ExitProcess");
        misses[name.expect("it ends itself") + 10] = b'z';
        let mut damaged = file(free);
        // "Import Directory Table": the name is the fourth word, and the section is the second one.
        damaged[0x400 + 0x200 + 12..][..4].fill(0xff);
        // The heads are whole, and the last section isn't.
        let cut = &file(free)[..LONG - 0x100];
        const CLOCK: u64 = 0x7ffe_0000;
        const BEHIND: u64 = 0x8000_0000_0000;
        each(
            &[
                ("here/asks.exe", &file(asks)),
                ("here/found.dll", &file(Made::new(Does::Says(0x21)))),
                ("alone/asks.exe", &file(asks)),
                ("listed/found.dll", &file(Made::new(Does::Says(0x23)))),
                ("app/found.dll", &file(Made::new(Does::Says(0x24)))),
                ("here/asks_more.exe", &file(Made::new(Does::AsksForNothing))),
                ("here/counts.exe", &file(Made::new(Does::Counts))),
                ("here/looks.exe", &file(free)),
                ("here/fixed.exe", &file(fixed)),
                ("here/clock.exe", &at(CLOCK, free)),
                ("here/fixed_clock.exe", &at(CLOCK, fixed)),
                ("here/fixed_0.exe", &at(0, fixed)),
                ("here/zero.exe", &at(0, free)),
                ("here/behind.exe", &at(BEHIND, free)),
                ("here/fixed_behind.exe", &at(BEHIND, fixed)),
                ("here/low.exe", &at(0x40_0000, fixed)),
                ("here/cut.exe", cut),
                ("here/misses.exe", &misses),
                ("here/damaged.exe", &damaged),
            ],
            &[
                // "one with a library: it ends with 0x21", and the same without it. It lies beside the new program, and not beside the one that starts it.
                ("asks.exe", 0x21),
                // And nothing is beside this one: "the one in the folder that it gives to the new program", "the one in the folder in which that one is" and "the one in the PATH".
                (r"C:\alone\asks.exe||C:\here", 0x21),
                (r"C:\alone\asks.exe", 0x21),
                (r"C:\alone\asks.exe||C:\alone", 0x23),
                // "its library hasn't got the function: it ends with 0xc0000139"
                ("asks_more.exe", NO_FUNCTION),
                ("counts.exe", COUNTED),
                ("looks.exe", AT_ITS_PLACE),
                ("fixed.exe", AT_ITS_PLACE),
                ("low.exe", AT_ITS_PLACE),
                // "it wants to lie where the page with the clock is", "at 0" and "behind a program's half"
                ("clock.exe", MOVED),
                ("fixed_clock.exe", TAKEN),
                ("fixed_0.exe", TAKEN),
                ("zero.exe", MOVED),
                ("behind.exe", MOVED),
                ("fixed_behind.exe", TAKEN),
                ("cut.exe", error(193)),
                // The same with a library of ours.
                ("misses.exe", NO_FUNCTION),
                ("damaged.exe", DAMAGED),
            ],
        )
    })
}
/// Programs by compilers, one with data for each thread, one of Go and one of Rust: what they say and how they end is the same as if the machine had started them.
#[test]
fn whoever_is_started_so_says_the_same() {
    alone(|| {
        let all: [(Kept, &str); 5] = [
            (HELLO_CONSOLE, ""),
            (ECHO_CMDLINE_ENV, " one two"),
            (TLS_RULES, ""),
            (GO[0], ""),
            (RUST_ASKS, ""),
        ];
        let machine = machine(2);
        for (kept, words) in all {
            let (name, bytes) = (kept.file, kept.read());
            let program = among(&[(&format!("here/{name}"), &bytes)]);
            let line = format!("{name}{words}");
            let here = starts(&machine, &program, &format!(r"C:\here\{name}|{line}"));
            let mut files = Folder::default();
            files.file("app/s.exe", STARTS_ONE.read()).expect("a name");
            files.file(&format!("here/{name}"), bytes).expect("a name");
            let path = format!(r"C:\here\{name}");
            let itself = Program::from_files(&path, &files).expect("a good program");
            let itself = itself.launch(&Parameters {
                path,
                command_line: line,
                ..told("", r"C:\here")
            });
            let itself = run(&machine, itself.expect("it can start"));
            let text = |its: &Output| String::from_utf8_lossy(&its.stdout.bytes).into_owned();
            let ends = (text(&here), here.end.code);
            let more = String::from_utf8_lossy(&here.stderr.bytes);
            assert_eq!(ends, (text(&itself), itself.end.code), "{name}: {more}");
        }
        nothing_is_left(machine);
    })
}
/// One that was started so has no list of its own file. Starting itself once more, or another one, goes the same way, as deep as anybody likes.
#[test]
fn whoever_is_started_so_can_start_others() {
    alone(|| {
        let (starter, one) = (STARTS_ONE.read(), ends(0x11));
        each(
            &[("here/t.exe", &starter), ("here/one.exe", &one)],
            // The first `|` ends the name, and the line goes on behind it.
            &[
                ("t.exe|t.exe one.exe", 0x11),
                ("t.exe|t.exe 64~", CAME_BACK),
            ],
        )
    })
}
/// The file is made here, in `C:\t`, and then started. And a program that runs can have other bytes in its file: it has read the file whole, and closed it, before its own first step. Whoever starts it has the file
/// open until its call is back, so `starts_one` lets the new program go only then. Windows says 32 to that (`other_files.json`, `docs/windows.md`).
#[test]
fn a_program_starts_a_file_that_it_has_made() {
    alone(|| {
        /// The bytes are there.
        const COPIED: u32 = 0x44;
        let room = carrick_nt::Room {
            files: 8.try_into().expect("some"),
            bytes: 1 << 20,
        };
        let mut files = Folder::default();
        files.in_memory(room).expect("nobody else is called so");
        files.file("app/s.exe", STARTS_ONE.read()).expect("a name");
        for (name, bytes) in [("one", ends(0x11)), ("text", b"this is a text".into())] {
            files
                .file(&format!("here/{name}.exe"), bytes)
                .expect("a name")
        }
        let program = Program::from_files(STARTER, &files).expect("a good program");
        let machine = machine(2);
        for (words, wanted) in [
            (r"+one.exe|C:\t\one.exe", 0x11),
            (r"+text.exe|C:\t\text.exe", error(193)),
            (r"+C:\app\s.exe|C:\t\s.exe|s.exe one.exe", 0x11),
            (
                r"+C:\app\s.exe|C:\t\s.exe|s.exe =one.exe|C:\t\s.exe",
                COPIED,
            ),
        ] {
            let is = code(&machine, &program, words);
            assert_eq!(is, wanted, "{words}: {is:#x}, and not {wanted:#x}");
        }
        nothing_is_left(machine);
    })
}
/// Its own file is as good as any other: the new program is what lies on the drive under that name. So here each drive has something else there than what was launched.
#[test]
fn a_program_that_starts_itself_gets_the_file_on_its_drive() {
    alone(|| {
        let ends = ends(0x11);
        let asks = file(Made::new(Does::Asks));
        let text = b"this is a text";
        let machine = machine(2);
        for (what, its, wanted) in [
            ("another program", Some(("app/s.exe", &ends[..])), 0x11),
            (
                "one without its library",
                Some(("app/s.exe", &asks)),
                NO_LIBRARY,
            ),
            ("a text", Some(("app/s.exe", text)), error(193)),
            ("nothing", Some(("app/other.exe", &ends)), error(2)),
            ("no folder", None, error(3)),
        ] {
            let mut files = Folder::default();
            files.file("here/x", b"x".as_slice()).expect("a name");
            if let Some((name, bytes)) = its {
                files.file(name, bytes).expect("a name")
            }
            let program = Program::with_files(&STARTS_ONE.read(), &files).expect("it can start");
            let is = code(&machine, &program, STARTER);
            assert_eq!(is, wanted, "{what}: {is:#x}, and not {wanted:#x}");
        }
        nothing_is_left(machine);
    })
}
/// Its stack is as long as its file says, and the overflow comes there, though the pages below it are there for a longer one.
#[test]
fn its_stack_is_as_long_as_its_file_says() {
    alone(|| {
        let starter = STARTS_ONE.read();
        let program = among(&[("here/t.exe", &starter)]);
        let machine = machine(2);
        // Its file says 1 MiB.
        for (words, is_over) in [("900~", false), ("1100~", true), ("4000~", true)] {
            let itself = starts(&machine, &program, words).end;
            let here = code(&machine, &program, &format!("t.exe|t.exe {words}"));
            assert_eq!(here, itself.code, "{words}");
            assert_eq!(here != CAME_BACK, is_over, "{words}: {here:#x}");
        }
        nothing_is_left(machine);
    })
}
/// Before its first step a new program costs what our own libraries, its blocks and its tables take. How long its stack and its heap may be costs nothing until somebody touches them, and its file is read only
/// then.
#[test]
fn a_start_costs_little_before_the_first_step() {
    alone(|| {
        let long = long(40 << 20);
        let program = among(&[("here/one.exe", &ends(0x11)), ("here/long.exe", &long)]);
        let machine = machine(2);
        for name in ["one.exe", "long.exe"] {
            let cost = code(&machine, &program, &format!("?{name}"));
            println!("{name}: {cost} KiB");
            assert!(cost < 4096, "{name}: {cost} KiB");
        }
        nothing_is_left(machine);
    })
}
/// A program that ends with 0x11, and has so many bytes more in its file. All of them are read, and none is a zero.
fn long(more: usize) -> Vec<u8> {
    /// The last of four sections: how long it is in memory, where, how long in the file, and where.
    const ITS_SECTION: usize = 0x40 + 24 + 0xf0 + 3 * 40 + 8;
    const WHOLE: usize = 0x40 + 24 + 56;
    const HAS_MOVES: usize = 0x40 + 24 + 112 + 5 * 8;
    let mut file = ends(0x11);
    let from = file.len() as u32;
    let word = |file: &mut Vec<u8>, at: usize, its: u32| {
        file[at..][..4].copy_from_slice(carrick_wire::bytes_of(&its))
    };
    file.resize(file.len() + more, 0x5a);
    // It lies behind all others, so the list of what moves goes.
    let at = 0x5000;
    for (nth, its) in [more as u32, at, more as u32, from].into_iter().enumerate() {
        word(&mut file, ITS_SECTION + 4 * nth, its)
    }
    for nth in 0..2 {
        word(&mut file, HAS_MOVES + 4 * nth, 0)
    }
    word(
        &mut file,
        WHOLE,
        at + (more as u32).next_multiple_of(0x1000),
    );
    file
}
/// There's memory for the call and not for the file, so the new program ends in the middle of reading it. All that it had goes back, and the next one starts.
#[test]
fn a_program_that_ends_as_it_reads_its_file_leaves_nothing() {
    alone(|| {
        let program = among(&[
            ("here/one.exe", &ends(0x11)),
            ("here/long.exe", &long(40 << 20)),
        ]);
        let machine = machine_with(2, 56 << 20);
        for _ in 0..20 {
            let its = code(&machine, &program, "long.exe");
            assert_eq!(its, 0xc000_0017, "{its:#x}");
            let its = code(&machine, &program, "one.exe");
            assert_eq!(its, 0x11, "{its:#x}");
        }
        nothing_is_left(machine);
    })
}

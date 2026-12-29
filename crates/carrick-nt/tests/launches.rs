//! How a program gets from its host into the machine: a list of parts, and a file with their bytes.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{Error, LaunchSpec, Machine, StartError, Stdio};
use carrick_conformance_nt::programs::{ECHO_CMDLINE_ENV, HELLO_CONSOLE};
use carrick_ladder::run::{image_of, runs};
use carrick_nt::{Parameters, Program};
use carrick_wire::{
    bytes_of,
    image::{PackedHead, PackedNode},
};
use common::*;
use ours::*;
use std::{collections::BTreeSet, io::Read, os::unix::fs::FileExt, sync::Arc};

const OUTPUT: u64 = 8;
/// A launch may have 1 MiB (`carrick_wire::MOST_BYTES`).
const LONG: usize = 3 << 20;

/// A program with `len` bytes at [`DATA`]. It prints the last 16 of them.
fn prints_its_end(len: usize) -> LaunchSpec {
    let last = DATA + len as u64 - 16;
    let mut data = the_calls(&[Asks::write(OUTPUT, last, 16, BLOCKS)]);
    data.resize(len - 16, 1);
    data.extend(b"the program's end");
    data.truncate(len);
    let pages = len.div_ceil(carrick_arch::PAGE);
    program_of(makes_calls(), DATA, THREAD, &data, pages)
}
#[test]
fn a_program_longer_than_a_launch() {
    alone(|| {
        let machine = machine(1);
        let long = prints_its_end(LONG);
        assert!(long.payload.len() < 4096, "its bytes are in the list");
        // Both have the same file.
        let image = long.image.clone();
        let again = LaunchSpec {
            image,
            ..prints_its_end(LONG)
        };
        for one in [long, again] {
            let output = run(&machine, one);
            assert_eq!(output.stdout.bytes, b"the program's en", "its last bytes");
            assert_eq!(output.end, DONE);
        }
        nothing_is_left(machine);
    })
}
/// The files of ours that machines of this process have. They have no name any more, and the host still knows what it was.
fn mapped() -> usize {
    let maps = std::fs::read_to_string("/proc/self/maps").expect("what is mapped");
    let ours = maps.lines().filter(|line| {
        let is_gone = line.ends_with("(deleted)");
        is_gone && line.contains("/carrick-nt-")
    });
    // Its number on the host is the fifth word.
    let files: BTreeSet<_> = ours.map(|line| line.split_whitespace().nth(4)).collect();
    files.len()
}
fn hello() -> Program {
    Program::new(&HELLO_CONSOLE.read()).expect("it can start")
}
/// A machine keeps every file until it stops, and has room for only so many.
#[test]
fn all_launches_of_a_program_share_its_file() {
    alone(|| {
        let machine = machine(2);
        let first = hello();
        for _ in 0..20 {
            let both = [(); 2].map(|()| {
                let what = LaunchSpec {
                    stdout: ALL,
                    ..first.launch(&Parameters::default()).expect("it can start")
                };
                machine.run(what).expect("it starts")
            });
            for one in both {
                let output = one.wait_with_output().expect("it ends");
                assert_eq!(output.stdout.bytes, b"Hello, Carrick NT!\r\n");
            }
        }
        assert_eq!(mapped(), 1, "each launch has a file of its own");
        run(
            &machine,
            hello()
                .launch(&Parameters::default())
                .expect("it can start"),
        );
        assert_eq!(mapped(), 2, "whoever lays it out again makes another file");
        nothing_is_left(machine);
    })
}
/// The environment goes with each launch, and not into the file that all of them share.
#[test]
fn a_program_with_two_environments() {
    alone(|| {
        let machine = machine(1);
        let echo = Program::new(&ECHO_CMDLINE_ENV.read()).expect("it can start");
        for word in ["the first word", "another word"] {
            let told = Parameters {
                command_line: format!("echo_cmdline_env.exe {word}"),
                environment: vec![("CARRICK_TEST".into(), word.into())],
                ..Parameters::default()
            };
            let what = LaunchSpec {
                stdout: ALL,
                ..echo.launch(&told).expect("it can start")
            };
            let word: Vec<u16> = word.encode_utf16().collect();
            let word: Vec<u8> = word.iter().flat_map(bytes_of).copied().collect();
            let has = |bytes: &[u8]| bytes.windows(word.len()).any(|some| some == word);
            assert!(has(&what.payload), "nobody tells the program");
            let image = what.image.as_ref().expect("its bytes");
            let len = image.metadata().expect("a file").len();
            let mut bytes = vec![0; usize::try_from(len).expect("a length")];
            image.read_exact_at(&mut bytes, 0).expect("its bytes");
            assert!(!has(&bytes), "the file has more than the program");
            let output = run(&machine, what);
            let says = String::from_utf8(output.stdout.bytes).expect("text");
            assert_eq!(says.matches(&told.environment[0].1).count(), 2, "{says}");
        }
        assert_eq!(mapped(), 1, "both have the same file");
        nothing_is_left(machine);
    })
}
/// Each writes over a word that came from the file, and both are there at the same time. So the second one would find what the first has written, if
/// they had the same page.
#[test]
fn two_programs_of_one_file_have_their_own_memory() {
    const WORD: [u64; 2] = [0x1111_2222_3333_4444, 0x5555_6666_7777_8888];
    let what = || LaunchSpec {
        stdout: Stdio::Piped,
        ..calls_with(
            &[
                Asks::write(OUTPUT, BLOCKS, 16, ROOM + 1024),
                // Its status goes to where the word is: it's well, and one byte was written.
                Asks::write(OUTPUT, DATA, 1, BLOCKS),
                Asks::write(OUTPUT, BLOCKS, 16, ROOM + 1024),
                // Nobody reads all of this, so the program stays.
                Asks::write(OUTPUT, DATA, UNREAD as u64 + 1, ROOM + 1024),
            ],
            &WORD,
        )
    };
    alone(move || {
        let machine = machine(2);
        let image = what().image;
        let both = [(); 2].map(|()| {
            let image = image.clone();
            let mut running = machine
                .run(LaunchSpec { image, ..what() })
                .expect("it starts");
            let mut output = running.take_stdout().expect("its output");
            let mut said = [0; 33];
            output.read_exact(&mut said).expect("it says what it finds");
            assert_eq!(said[..16], *bytes_of(&WORD), "another program's word");
            assert_eq!(said[17..], *bytes_of(&[0u64, 1]), "it hasn't written there");
            (running, output)
        });
        assert_eq!(mapped(), 1, "both have the same file");
        for (running, output) in both {
            drop(output);
            assert_eq!(running.wait().expect("it ends"), DONE);
        }
        nothing_is_left(machine);
    })
}
fn why(machine: &Machine, what: LaunchSpec) -> Option<StartError> {
    let end = machine.run(what).expect("a machine").wait();
    match end {
        Err(Error::NotStarted(why)) => Some(why),
        _ => None,
    }
}
#[test]
fn a_program_without_all_of_its_bytes() {
    alone(|| {
        let machine = machine(1);
        let with = |image| LaunchSpec {
            image,
            ..prints_its_end(LONG)
        };
        assert_eq!(
            why(&machine, with(prints_its_end(LONG / 2).image)),
            Some(StartError::BadProgram),
            "a program that isn't all there"
        );
        assert_eq!(why(&machine, with(None)), Some(StartError::BadProgram));
        // This image is right, and has other files.
        let other = image_of(vec![runs("other", vec![1])]);
        let other = other.file().try_clone().expect("one more descriptor");
        assert_eq!(
            why(&machine, with(Some(Arc::new(other)))),
            Some(StartError::NotFound)
        );
        nothing_is_left(machine);
    })
}
/// The host has no such bytes, though the file says that it's as long as it should be. Only this program ends, and the one beside it doesn't
/// notice.
#[test]
fn a_program_whose_file_is_damaged() {
    alone(|| {
        let machine = machine(2);
        let (beside, reader) = waits_for_a_reader(&machine);
        let bad = prints_its_end(LONG);
        let image = bad.image.as_ref().expect("its bytes");
        // Behind the head come the root, the drive and then the file. A record says how long the file is, and right behind that where its bytes are.
        let file = size_of::<PackedHead>() + 2 * size_of::<PackedNode>();
        let mut there = [0; 8];
        image
            .read_exact_at(&mut there, file as u64 + 16)
            .expect("a record");
        let len = word(&there);
        assert!(
            (LONG as u64..2 * LONG as u64).contains(&len),
            "the record is somewhere else"
        );
        let outside = u64::MAX / 2;
        let done = image.write_all_at(bytes_of(&outside), file as u64 + 24);
        done.expect("nobody has mapped it yet");
        assert_eq!(
            why(&machine, bad),
            Some(StartError::BadProgram),
            "it isn't the only one that ends"
        );
        drop(reader);
        assert_eq!(beside.wait().expect("it goes on"), DONE);
        nothing_is_left(machine);
    })
}

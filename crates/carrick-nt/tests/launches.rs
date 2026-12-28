//! How a program gets from its host into the machine: a list of parts, and a file with their bytes.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
use carrick::{Error, LaunchSpec, Machine, StartError};
use carrick_ladder::run::{image_of, runs};
use carrick_wire::{
    bytes_of,
    image::{PackedHead, PackedNode},
};
use common::*;
use ours::*;
use std::{os::unix::fs::FileExt, sync::Arc};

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
        // Behind the head come the root and then the file. A record says how long the file is, and right behind that where its bytes are.
        let file = size_of::<PackedHead>() + size_of::<PackedNode>();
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

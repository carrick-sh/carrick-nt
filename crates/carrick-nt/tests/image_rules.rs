//! The small program files with which `image_rules.exe` asks real Windows, started here.
//!
//! **This holds what we do, and for some files real Windows does something else.** Its answers are in `image_rules.json`, and
//! `docs/windows.md` has a table of the differences. No test compares the two yet. This one also shows that the files are what they
//! should be: each one that starts has looked at itself.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[path = "../../carrick-conformance-nt/fixtures/image_rules/src/images.rs"]
#[expect(
    clippy::disallowed_methods,
    clippy::little_endian_bytes,
    clippy::wildcard_enum_match_arm,
    dead_code,
    reason = "it's a part of a program for Windows, which stands alone and has none of our crates"
)]
mod images;
use carrick::{How, LaunchSpec};
use carrick_nt::{BadProgram, Program};
use carrick_pe_loader::{PeError, PeLoader, StubExportProvider, VirtualAddress};
use carrick_wire::Cursor;
use common::*;
use images::{Image, Kind, Moved, Question, Seen};

fn image(question: Question, kind: Kind) -> Box<Image> {
    let mut image = Box::new(Image::EMPTY);
    image.make(question, kind);
    image
}

/// What becomes of each file as a program here.
#[derive(Debug, PartialEq, Eq)]
enum Does {
    /// It has found so many of its functions.
    Runs { functions: u32 },
    /// One of its tables is refused.
    BadTable,
    /// It has no address for the function that it calls.
    Faults,
    /// It wants to lie where it can't.
    NoPlace,
}
fn does(question: Question) -> Does {
    use Question::*;
    match question {
        Nothing | PlaceTwiceInABlock | PlaceTwiceInTwoBlocks | PlaceInTheHeads | AnEmptyBlock => {
            Does::Runs { functions: 3 }
        }
        AddressesFillThePage | AddressesEndTheImage => Does::Runs { functions: 3 },
        AddressesGoOn | TwoLibraries | SizeOfOneLibrary | SizeIsTooLarge => {
            Does::Runs { functions: 4 }
        }
        RelocationsEndInMemory | NamesFillThePage | NamesGoOn | NamesEndTheImage => Does::BadTable,
        LibrariesFillThePage | LibrariesGoOn | LibrariesEndTheImage => Does::BadTable,
        SizeIsZero => Does::Faults,
        SectionOfNoSize => Does::NoPlace,
    }
}

#[test]
fn each_file_starts_or_is_refused_as_we_say() {
    alone(|| {
        let machine = machine(1);
        for (question, name) in images::ALL {
            let image = image(question, Kind::Program);
            let wants = does(question);
            let did = match LaunchSpec::try_from(Program::new(image.file().to_vec())) {
                Ok(what) => {
                    let end = run(&machine, what).end;
                    match Seen::from_exit_code(end.code) {
                        Some(seen) => {
                            assert_eq!(end.how, How::Exited, "{name}");
                            assert_eq!(seen.moved, Moved::NoNeed, "{name}");
                            assert_eq!(seen.word, image.word.is_some(), "{name}");
                            Does::Runs {
                                functions: seen.functions,
                            }
                        }
                        None => {
                            assert_eq!(end.how, How::Faulted, "{name}: {:#x}", end.code);
                            Does::Faults
                        }
                    }
                }
                Err(BadProgram::File(PeError::Import(_) | PeError::Relocation(_))) => {
                    Does::BadTable
                }
                Err(BadProgram::Place) => Does::NoPlace,
                Err(why) => panic!("{name}: {why}"),
            };
            assert_eq!(did, wants, "{name}");
        }
        nothing_is_left(machine);
    })
}

/// Our programs lie where they want to. So this loads each file somewhere else and looks into it, as `image_rules.exe` does with a
/// library.
#[test]
fn each_place_is_moved_as_often_as_we_say() {
    const BASE: u64 = 0x5_4321_0000;
    for (question, name) in images::ALL {
        let image = image(question, Kind::Library);
        let functions = StubExportProvider::with_synthetic_fallback(images::LEAST_ADDRESS);
        let loader = PeLoader::new(functions).with_base(VirtualAddress::new(BASE));
        let Ok(plan) = loader.load(image.file()) else {
            assert_eq!(does(question), Does::BadTable, "{name}");
            continue;
        };
        let room = usize::try_from(plan.total_virtual_size).expect("small");
        let mut memory = vec![0; room];
        plan.apply_to_buffer(image.file(), &mut memory)
            .expect("it fits");
        let its = Cursor::starting(&memory, image.cell.0 as usize).and_then(|mut at| at.take());
        let its = its.expect("eight bytes");
        let twice = [
            Question::PlaceTwiceInABlock,
            Question::PlaceTwiceInTwoBlocks,
        ];
        let times = 1 + u32::from(twice.contains(&question));
        assert_eq!(
            Moved::of(its, image.cell, BASE),
            Moved::Times(times),
            "{name}"
        );
    }
}

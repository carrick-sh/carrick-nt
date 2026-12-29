//! The small program files with which `image_rules.exe` asks real Windows, started here.
//!
//! Each has to do what the recording says. It also shows that the files are what they should be: each one that starts has looked at itself.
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
use carrick::How;
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_nt::{BadProgram, Parameters, Program};
use carrick_pe_loader::{PeLoader, StubExportProvider, VirtualAddress};
use carrick_wire::Cursor;
use common::*;
use images::{Image, Kind, Moved, Question, Seen};

fn image(question: Question, kind: Kind) -> Box<Image> {
    let mut image = Box::new(Image::EMPTY);
    image.make(question, kind);
    image
}

/// What `image_rules.exe` saw on real Windows: its line about this file, as a library or as a program.
fn on_windows(name: &str, who: &str) -> String {
    let file = root().join("tests/oracle/receipts/image_rules.json");
    let receipt = OracleReceipt::from_file(file).expect("what Windows did");
    let said = receipt.execution.stdout_raw;
    let its = said.lines().skip_while(|line| *line != name).skip(1);
    let mut its = its.take_while(|line| line.starts_with(' '));
    let line = its.find_map(|line| line.trim_start().strip_prefix(who));
    let line = line.and_then(|line| line.strip_prefix(": "));
    line.unwrap_or_else(|| panic!("nobody asked about this one {who}: {name}"))
        .to_owned()
}
/// The same words for what we have seen. If a program was moved, only a library can say how often: ours lie where they want to.
fn in_its_words(image: &Image, seen: Seen, is_library: Kind) -> String {
    let moved = match (is_library, seen.moved) {
        (Kind::Program, _) => String::new(),
        (Kind::Library, Moved::Times(times)) => format!("moved {times} times, "),
        (Kind::Library, moved) => format!("{moved:?}, "),
    };
    let word = image.word.map(|_| seen.word);
    let word = word.map_or(String::new(), |word| {
        format!(", the last section's word: {word}")
    });
    format!(
        "{moved}{} of {} functions{word}",
        seen.functions, image.functions
    )
}
/// Windows has a number for it, and we have a name.
const REFUSED: &str = "refused";

/// Each file as a program. All of them lie where they want to here, so nobody looks at their relocations. On Windows they may lie anywhere.
#[test]
fn each_file_starts_or_is_refused_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        for (question, name) in images::ALL {
            let image = image(question, Kind::Program);
            let did = match Program::new(image.file())
                .and_then(|its| its.launch(&Parameters::default()))
            {
                Ok(what) => {
                    let end = run(&machine, what).end;
                    match Seen::from_exit_code(end.code) {
                        Some(seen) => {
                            assert_eq!(end.how, How::Exited, "{name}");
                            in_its_words(&image, seen, Kind::Program)
                        }
                        None => {
                            assert_eq!(end.how, How::Faulted, "{name}: {:#x}", end.code);
                            format!("it ends with {:#010x}", end.code)
                        }
                    }
                }
                Err(BadProgram::File(_) | BadProgram::Place) => REFUSED.to_owned(),
                Err(why) => panic!("{name}: {why}"),
            };
            let its = on_windows(name, "as a program");
            // How it was moved is said first, up to the comma.
            let its = match its.split_once(", ") {
                _ if its.starts_with("error ") => REFUSED,
                Some(("moved 1 times" | "moved 2 times" | "it lies where it wants to", rest)) => {
                    rest
                }
                _ => &its,
            };
            // There is no program yet whose loader could read behind the image. `docs/windows.md` says more.
            let has_no_end = [Question::NamesEndTheImage, Question::LibrariesEndTheImage];
            let wants = if has_no_end.contains(&question) {
                REFUSED
            } else {
                its
            };
            assert_eq!(did, wants, "{name}");
        }
        nothing_is_left(machine);
    })
}

/// Our programs lie where they want to. So this loads each file somewhere else and looks into it, as `image_rules.exe` does with a
/// library.
#[test]
fn each_library_is_as_on_windows() {
    const BASE: u64 = 0x5_4321_0000;
    for (question, name) in images::ALL {
        let image = image(question, Kind::Library);
        let functions = StubExportProvider::with_synthetic_fallback(images::LEAST_ADDRESS);
        let loader = PeLoader::new(functions).with_base(VirtualAddress::new(BASE));
        let did = match loader.load(image.file()) {
            Ok(plan) => {
                let room = usize::try_from(plan.total_virtual_size).expect("small");
                let mut memory = vec![0; room];
                plan.apply_to_buffer(image.file(), &mut memory)
                    .expect("it fits");
                let word = |at: images::Rva| -> u64 {
                    let its = Cursor::starting(&memory, at.0 as usize);
                    its.and_then(|mut at| at.take()).expect("eight bytes")
                };
                let slots = image.slots.iter().take(image.functions);
                let has = slots.filter(|at| word(**at) >= images::LEAST_ADDRESS);
                let seen = Seen {
                    moved: Moved::of(word(image.cell), image.cell, BASE),
                    functions: u32::try_from(has.count()).expect("few"),
                    word: image.word.is_some_and(|at| word(at) == images::WORD),
                };
                in_its_words(&image, seen, Kind::Library)
            }
            Err(_) => REFUSED.to_owned(),
        };
        let its = on_windows(name, "as a library");
        let its = if its.starts_with("error ") || its.starts_with("it ends with ") {
            // Where Windows' own reader fails, ours says no.
            REFUSED
        } else {
            &its
        };
        assert_eq!(did, its, "{name}");
    }
}

//! The small files that `other_files.exe` makes to ask real Windows, started here. That program makes folders, so it can't ask here yet. What is shown is that its files do what it says of them, and
//! that it ends well if it can't begin.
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
use carrick::{How, Output};
use carrick_conformance_nt::programs::OTHER_FILES;
use carrick_nt::{BadProgram, Folder, IfMissing, Parameters, Program};
use common::*;
use files::{AT_ITS_PLACE, CONSOLE, COUNTED, Does, LONG, Made, Room, X86_64, make, make_narrow};

fn file(made: Made) -> Room {
    let mut room = [0xaa; LONG];
    make(&made, &mut room);
    room
}
const AT: &str = r"C:\app\one.exe";
/// A program with its library beside it.
fn starts(program: Made, library: Option<Made>) -> Result<Program, BadProgram> {
    let mut files = Folder::default();
    files.file("app/one.exe", file(program)).expect("a name");
    if let Some(library) = library {
        files.file("app/found.dll", file(library)).expect("a name")
    }
    Program::from_files(AT, &files)
}
fn told(path: &str, line: &str) -> Parameters {
    Parameters {
        path: path.into(),
        command_line: line.into(),
        ..Parameters::default()
    }
}
fn ended(machine: &carrick::Machine, program: &Program, told: &Parameters) -> Output {
    run(machine, program.launch(told).expect("it can start"))
}

#[test]
fn each_small_file_does_what_its_maker_says() {
    alone(|| {
        let machine = machine(1);
        let plain = Made::new;
        let shared = Made {
            is_shared: true,
            ..plain(Does::Counts)
        };
        let says = Some(plain(Does::Says(0x21)));
        for (program, library, number) in [
            (plain(Does::Ends(0x11)), None, 0x11),
            (plain(Does::Asks), says, 0x21),
            (plain(Does::Asks), Some(plain(Does::SaysCount)), COUNTED),
            (plain(Does::Counts), None, COUNTED),
            (shared, None, COUNTED),
            // Ours lie where they want to.
            (plain(Does::Looks), None, AT_ITS_PLACE),
        ] {
            let program = starts(program, library).expect("a good file");
            let end = ended(&machine, &program, &told(AT, "one.exe")).end;
            assert_eq!((end.how, end.code), (How::Exited, number));
        }
        let refused = |program, library| starts(program, library).map(drop).expect_err("a mistake");
        let nobody = refused(plain(Does::AsksForNothing), says);
        assert!(
            matches!(&nobody, BadProgram::Missing { function, .. } if function == "nobody"),
            "{nobody}"
        );
        let arm = Made {
            cpu: 0xaa64,
            ..plain(Does::Looks)
        };
        assert!(matches!(refused(arm, None), BadProgram::File(_)));
        let mut narrow = [0; LONG];
        make_narrow(&mut narrow);
        let narrow = Program::new(&narrow).map(drop).expect_err("32 bits");
        assert!(matches!(narrow, BadProgram::File(_)), "{narrow}");
        assert_eq!((arm.subsystem, plain(Does::Looks).cpu), (CONSOLE, X86_64));
        nothing_is_left(machine);
    })
}

#[test]
fn the_program_says_what_is_missing_and_ends_with_9() {
    alone(|| {
        let machine = machine(1);
        for (file, line, says, code) in [
            // There is no folder for temporary files here.
            (
                "app/other_files.exe",
                "other_files.exe",
                "a folder is missing: error 3\r\n",
                9,
            ),
            // The same file is the copy that asks, if it has that name. With this letter it starts a program without a name and a line, and ends with the error: 87, as on Windows (`other_files.json`).
            ("app/caller/me.exe", "me.exe N", "", 87),
        ] {
            let mut files = Folder::default();
            files.file(file, OTHER_FILES.read()).expect("a name");
            let path = format!(r"C:\{}", file.replace('/', r"\"));
            // It also calls what ours don't have yet, but not before it has a folder.
            let its = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
            let its = ended(&machine, &its.expect("a good file"), &told(&path, line));
            assert_eq!(String::from_utf8_lossy(&its.stdout.bytes), says);
            assert_eq!((its.end.how, its.end.code), (How::Exited, code), "{line}");
        }
        nothing_is_left(machine);
    })
}

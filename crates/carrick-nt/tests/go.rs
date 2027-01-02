//! Programs that Go's own compiler has made, with Go's runtime and library in them, as anybody builds them: nothing in them knows of carrick.
//! `cargo xtask programs` makes them.
//!
//! `shelf_tests.exe` is what `go test -c` makes of a small library and its tests. They look after themselves, so there is no recording to compare
//! with: Go's own words are the answer, and the same tests pass on Linux.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::{How, Machine, Output};
use carrick_conformance_nt::programs::kept;
use carrick_nt::{Folder, Parameters, Program};
use common::*;

fn go(file: &str) -> Program {
    let file = kept(file);
    // Go's tests start themselves once more.
    let mut files = Folder::default();
    files.file("program.exe", &*file).expect("a name");
    Program::with_files(&file, &files).expect("it can start")
}
fn tested(machine: &Machine, tests: &Program, words: &str, wrong: &str) -> Output {
    let told = Parameters {
        command_line: format!("shelf_tests.exe {words}"),
        environment: vec![("SHELF_WRONG".into(), wrong.into())],
        ..Parameters::default()
    };
    run(machine, tests.launch(&told).expect("it starts"))
}
fn said(output: &Output) -> [String; 2] {
    [&output.stdout, &output.stderr].map(|its| String::from_utf8_lossy(&its.bytes).into_owned())
}

#[test]
fn a_go_program_prints_a_line() {
    alone(|| {
        let machine = machine(2);
        let program = go("go_prints_a_line.exe");
        let output = run(
            &machine,
            program.launch(&Parameters::default()).expect("it starts"),
        );
        assert_eq!(said(&output), ["a line from Go\r\n", ""]);
        assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// Goroutines, locks, timers, the environment, a panic that is taken, and the collector, on one CPU and on several. Go catches what an example prints
/// with a pipe, and reads it in another goroutine.
#[test]
fn a_go_librarys_own_tests_pass() {
    alone(|| {
        for cpus in [1, 2, 4] {
            let machine = machine_with(cpus, MEMORY);
            let output = tested(&machine, &go(TESTS), "", "");
            assert_eq!(said(&output), ["PASS\n", ""], "with {cpus} CPUs");
            assert_eq!((output.end.how, output.end.code), (How::Exited, 0));
            nothing_is_left(machine);
        }
    })
}
/// A person's own tests go wrong, too. Then they learn which one, why, and where.
#[test]
fn a_go_test_that_goes_wrong_says_why() {
    const ONLY: &str = "-test.run=TestWrong -test.timeout=200ms";
    alone(|| {
        let machine = machine_with(2, MEMORY);
        let tests = go(TESTS);
        for (how, code, words) in [
            (
                "fails",
                1,
                &["--- FAIL: TestWrong", "as asked", "FAIL\n"][..],
            ),
            (
                "panics",
                2,
                &[
                    "nil pointer dereference",
                    "0xc0000005",
                    "TestWrong",
                    "shelf_test.go:",
                ],
            ),
            (
                "hangs",
                2,
                &["test timed out after 200ms", "TestWrong", "goroutine 1 ["],
            ),
        ] {
            let output = tested(&machine, &tests, ONLY, how);
            let all = said(&output).concat();
            for word in words {
                assert!(all.contains(word), "{how}: no {word:?} in {all}");
            }
            assert_eq!(
                (output.end.how, output.end.code),
                (How::Exited, code),
                "{how}"
            );
        }
        nothing_is_left(machine);
    })
}
const TESTS: &str = "shelf_tests.exe";
/// What a small Go program needs, with room: Go asks for its heap in pieces of 4 MiB.
const MEMORY: u64 = 1 << 30;

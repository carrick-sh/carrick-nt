//! Our programs do on carrick what real Windows recorded. No file of Microsoft's has a part in that: `ntdll` and `kernel32` are ours.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use carrick::{How, Machine};
use carrick_conformance_nt::{
    comparator::{ExecutionObservation, ReceiptComparator},
    programs::{
        ECHO_CMDLINE_ENV, FAULTS, HELLO_CONSOLE, Kept, RETURNS, START_STATE, WIDE_EXIT,
        WRITE_EDGES, root,
    },
    receipt::OracleReceipt,
};
use carrick_nt::Program;
use common::*;

fn recorded(name: &str) -> OracleReceipt {
    let file = root().join("tests/oracle/receipts").join(name);
    OracleReceipt::from_file(file.with_extension("json")).expect("what Windows did")
}
/// Runs it as it was recorded, and compares its output, its error output and its exit code with that.
///
/// Whether it's also the same file, `carrick-conformance-nt` checks in `the_recorded_program_is_the_one_we_keep`.
fn as_on_windows(
    machine: &Machine,
    what: &Kept,
    program: Program,
    receipt: &OracleReceipt,
    how: How,
) {
    let what_it_is = program.try_into().expect("it can start");
    let output = run(machine, what_it_is);
    assert_eq!(output.end.how, how, "{}: {:?}", what.file, output.end);
    // The recording has a signed number, and the program 32 bits.
    let code = output.end.code.cast_signed();
    let did = ExecutionObservation::new(code, output.stdout.bytes, output.stderr.bytes);
    if let Err(why) = ReceiptComparator::assert_matches(receipt, &did) {
        panic!("{} isn't as on Windows: {why}", what.file)
    }
}

/// The result of the whole trial. It prints its line and ends with 0.
#[test]
fn hello_console_does_what_windows_recorded() {
    alone(|| {
        let machine = machine(2);
        let receipt = recorded("hello_console");
        let hello = Program {
            command_line: receipt.execution.command.join(" "),
            ..Program::new(HELLO_CONSOLE.read())
        };
        for _ in 0..20 {
            as_on_windows(
                &machine,
                &HELLO_CONSOLE,
                hello.clone(),
                &receipt,
                How::Exited,
            );
        }
        nothing_is_left(machine);
    })
}
/// It prints its command line, a character at a time, and a variable.
#[test]
fn echo_cmdline_env_does_what_windows_recorded() {
    alone(|| {
        let machine = machine(2);
        let receipt = recorded("echo_cmdline_env");
        // Docker gave the program its whole path, and this variable. The recording has both in the output only.
        let echo = Program {
            command_line: r"C:\app\echo_cmdline_env.exe arg1 arg2".into(),
            environment: vec![("CARRICK_TEST".into(), "differential_witness".into())],
            ..Program::new(ECHO_CMDLINE_ENV.read())
        };
        as_on_windows(&machine, &ECHO_CMDLINE_ENV, echo, &receipt, How::Exited);
        nothing_is_left(machine);
    })
}

/// A program that needs no words.
fn as_recorded(what: &'static Kept, how: How) {
    alone(move || {
        let name = what.file.trim_end_matches(".exe");
        let receipt = recorded(name);
        let machine = machine(1);
        let program = Program {
            command_line: receipt.execution.command.join(" "),
            ..Program::new(what.read())
        };
        as_on_windows(&machine, what, program, &receipt, how);
        nothing_is_left(machine);
    })
}
#[test]
fn a_program_starts_as_on_windows() {
    as_recorded(&START_STATE, How::Exited)
}
#[test]
fn an_exit_code_is_as_wide_as_on_windows() {
    as_recorded(&WIDE_EXIT, How::Exited)
}
/// On real Windows Server 2025, returning 7 from the entry point ended with 0 after up to two and a
/// half minutes (why is unproven; see `carrick_process_start` and the README). With one thread we
/// end immediately with 0 so this matches the recorded exit code without waiting minutes.
#[test]
fn an_entry_point_returns_as_on_windows() {
    as_recorded(&RETURNS, How::Exited)
}
#[test]
fn a_fault_ends_a_program_as_on_windows() {
    as_recorded(&FAULTS, How::Faulted)
}
#[test]
fn a_write_is_refused_as_on_windows() {
    as_recorded(&WRITE_EDGES, How::Exited)
}

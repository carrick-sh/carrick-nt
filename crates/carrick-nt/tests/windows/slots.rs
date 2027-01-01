//! Values of a thread in slots, and the functions that hear of their end, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Exceptions, GOES_ON_FOR_GOOD, as_recorded, as_recorded_with, but_for, differs,
    recorded, until_it_ends, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    Kept, LEFT_BEHIND, LEFT_TO_RUN, SLOT_ENDS, SLOT_EXITS, SLOT_FREES, SLOT_LEAVES, SLOT_OTHERS,
    SLOT_SETS, TLS_RULES,
};
use carrick_nt::{Folder, IfMissing, Parameters, Program};

/// What a thread's own data begins with, and what the program's functions hear of each thread and of the program's end.
#[test]
fn a_threads_own_data_has_the_rules_of_windows() {
    for word in ["tls_rules", "tls_rules-returns", "tls_rules-terminate"] {
        as_recorded_with(&TLS_RULES, word, How::Exited)
    }
}
/// What a program says until it calls this function, which nobody has written.
fn says_until(what: &'static Kept, first: &'static str) -> String {
    let path = format!(r"C:\{}", what.file);
    let mut files = Folder::default();
    files.file(what.file, what.read()).expect("a name");
    let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
    let program = program.expect("it can start");
    assert!(program.missing().iter().any(|its| its.function == first));
    let machine = machine(1);
    let told = Parameters {
        path,
        ..Parameters::default()
    };
    let its = run(&machine, program.launch(&told).expect("it can start"));
    let says = String::from_utf8(its.stdout.bytes).expect("a text");
    let why = String::from_utf8(its.stderr.bytes).expect("a text");
    let missing = format!("kernel32.dll: {first} was called").to_lowercase();
    assert!(why.to_lowercase().starts_with(&missing), "{why}");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0xc000_0139));
    nothing_is_left(machine);
    says
}
/// A program whose list names functions that nobody has written says what Windows says until it calls the first of them. This is the last line before that.
fn comes_as_far(what: &'static Kept, first: &'static str, last_line: &'static str) {
    comes_as_far_but_for(what, first, last_line, &[])
}
fn comes_as_far_but_for(
    what: &'static Kept,
    first: &'static str,
    last_line: &'static str,
    exceptions: Exceptions,
) {
    alone(move || {
        let theirs = recorded(what.file.trim_end_matches(".exe"));
        let theirs = theirs.execution.stdout_raw;
        let (until_then, _) = theirs.split_once(last_line).expect("Windows says so");
        let theirs = [until_then, last_line].concat();
        let theirs = but_for(theirs.as_bytes(), exceptions);
        let says = says_until(what, first);
        assert_eq!(says, String::from_utf8(theirs).expect("a text"));
    })
}
/// Who hears of the values in slots with a function, when, and in which order. The rest of the program needs `TerminateThread`, and nobody has written that.
#[test]
fn a_slot_tells_its_values_as_on_windows() {
    let last = "a thread is ended with TerminateThread\r\n";
    comes_as_far(&LEFT_BEHIND, "TerminateThread", last)
}
/// The only thread ends itself: who hears of it, and in which order. Then the program ends here, and on Windows it goes on (`docs/windows.md`).
#[test]
fn the_only_threads_end_is_told_as_on_windows() {
    alone(|| {
        let theirs = until_it_ends("left_to_run-returns", GOES_ON_FOR_GOOD);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&LEFT_TO_RUN, "returns"));
        assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
        assert_eq!((its.end.how, its.end.code), (How::Exited, 7));
        nothing_is_left(machine);
    })
}
/// Who waits for a slot's function, and who hears of a value that is set after it has run.
#[test]
fn a_value_that_is_set_late_is_told_to_nobody() {
    as_recorded(&SLOT_FREES, How::Exited)
}
/// Nobody waits for another slot's function, and exactly one tells each value.
#[test]
fn a_slot_goes_back_during_another_ones_function_as_on_windows() {
    as_recorded(&SLOT_OTHERS, How::Exited)
}
/// A slot's function ends its thread. It hears again what its slot says then, and nothing if that is 0. Whoever gives the slot back waits while it runs.
///
/// Once the thread is gone, nobody waits for it here. On Windows that never ends (`docs/windows.md`).
#[test]
fn a_function_that_ends_its_thread_hears_it_again_as_on_windows() {
    as_recorded_with(&SLOT_EXITS, "slot_exits-returns", How::Exited);
    const COMES_BACK: Exceptions = &[[
        "  FlsFree comes back: true\r\n  it says 1 error 777\r\n",
        "  FlsFree comes back: false\r\n",
    ]];
    for name in [
        "slot_exits-five",
        "slot_exits-zero",
        "slot_exits-twelve",
        "slot_exits-meanwhile",
    ] {
        differs(&SLOT_EXITS, name, ALL_OF_THEM, COMES_BACK)
    }
}
/// A slot's function ends the whole program. If the program is ending already, that is its end, with the code that it had first. Otherwise the function hears its value once more on the way out.
#[test]
fn a_slots_function_ends_the_program_as_on_windows() {
    as_recorded_with(&SLOT_ENDS, "slot_ends-main", How::Exited);
    as_recorded_with(&SLOT_ENDS, "slot_ends-other", How::Exited)
}
/// How a slot's function can be left, and who stands still for good: a function that gives its own slot back, and two with each other's slot. Two that give back one slot both wait for its function.
/// If the program ends meanwhile, whoever gives the slot back ends it right there.
///
/// On Windows the program starts itself with each word. Nobody has written that here, so it gets the word directly.
#[test]
fn a_slots_function_is_left_as_on_windows() {
    alone(|| {
        let machine = machine(3);
        for (word, code) in [("itself", 0), ("twice", 0), ("both", 0), ("over", 7)] {
            let ends = format!("it has ended with {code:#x}");
            let theirs = until_it_ends(&format!("slot_leaves-{word}"), &ends);
            let its = run(&machine, with_a_word(&SLOT_LEAVES, word));
            assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
            assert_eq!((its.end.how, its.end.code), (How::Exited, code));
        }
        nothing_is_left(machine);
    })
}
/// The function is left with an exception. Its slot goes on saying the value, however deep the thread is on its stack, and whoever gives the slot back waits. Then that thread ends. Windows says nothing any
/// more and never ends. Here the function hears the value again, and nobody takes its second exception.
#[test]
fn a_slot_keeps_a_value_that_an_exception_leaves_as_on_windows() {
    alone(|| {
        let theirs = until_it_ends("slot_leaves-caught", GOES_ON_FOR_GOOD);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&SLOT_LEAVES, "caught"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let once_more = "    the function hears 11, and raises an exception\r\n";
        assert_eq!(ours, theirs + once_more);
        assert_eq!((its.end.how, its.end.code), (How::Faulted, 0xe000_0001));
        nothing_is_left(machine);
    })
}
/// A thread sets a slot while another one gives it back. The slot's function hears of that too, on the thread that gives it back, and nobody finds it later.
#[test]
fn a_value_that_is_set_while_the_slot_goes_back_is_told_as_on_windows() {
    as_recorded(&SLOT_SETS, How::Exited)
}

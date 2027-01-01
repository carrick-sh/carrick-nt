//! A program or a thread ends, compared with what Windows recorded.
use crate::common::{ANSWERS, alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Exceptions, GOES_ON_FOR_GOOD, as_recorded_with, differs, node_pipes, recorded,
    until_it_ends, with_a_word,
};
use carrick::{How, LaunchSpec, Machine, Stdio};
use carrick_conformance_nt::programs::{
    CAUGHT_ENDS, END_ASKS, END_BREAKS, END_EDGES, ENDS_BELOW, HELLO_CONSOLE, LAST_WORDS,
    LEFT_BEHIND, LIST_FAILS, ONE_AT_A_TIME,
};
use std::io::Read;

/// On Windows `LoadLibraryW` waits for a library that isn't there. Ours has nothing to wait for, and says the same sooner.
const TURNS_DIFFER: Exceptions = &[[
    "LoadLibraryW for one that isn't: in time, it works true\r\n",
    "LoadLibraryW for one that isn't: too late, it works true\r\n",
]];
/// A function ends its own thread, and Windows never gives its lock on. Ours does, as with every mutex whose owner has ended. `docs/windows.md` says why.
const A_TURN_IS_GIVEN_ON: Exceptions = &[
    [
        "the function of the next thread that begins: in time\r\n",
        "the function of the next thread that begins: too late\r\n",
    ],
    [
        "and that thread ends: in time\r\n",
        "and that thread ends: too late\r\n",
    ],
    ["the program's end is heard\r\n", "it still waits\r\n"],
];
/// A function of the file hears that the program ends: all other threads have ended with the program's code, nobody can make a new one, and whoever
/// ends the program once more changes nothing.
#[test]
fn a_program_ends_as_on_windows() {
    for word in ["last_words", "last_words-makes", "last_words-twice"] {
        as_recorded_with(&LAST_WORDS, word, How::Exited)
    }
}
/// In such a function nobody gets a new thread, whoever has just begun to end keeps the program's code, and `TerminateProcess` has the last word.
///
/// An exception there that nobody handles ends the program at once, and with the code that it wanted. The recording has one such function, and no
/// filter.
#[test]
fn the_end_of_a_program_has_the_edges_of_windows() {
    for word in [
        "end_edges",
        "end_edges-makes",
        "end_edges-crashes",
        "end_edges-terminates",
    ] {
        as_recorded_with(&END_EDGES, word, How::Exited)
    }
}
/// A program breaks in a function that hears of its end. If it says so itself, that code counts. A bad read and a block that is given back twice
/// don't, and nobody asks its filter. After the block it goes on, and the next function hears of the end.
#[test]
fn a_program_breaks_on_its_way_out_as_on_windows() {
    for (word, how) in [
        ("end_breaks-crashes", How::Exited),
        ("end_breaks-heap", How::Exited),
        ("end_breaks-fastfail", How::Faulted),
        ("end_breaks-raise", How::Faulted),
    ] {
        as_recorded_with(&END_BREAKS, word, how)
    }
}
/// The same with what the heap's calls say then, and with who hears of a bad read: the first list and the frames, but no filter. If a frame takes it,
/// the program goes on, and the next function hears of the end.
#[test]
fn a_mistake_on_the_way_out_is_told_as_on_windows() {
    for word in ["end_asks-heap", "end_asks-crashes", "end_asks-caught"] {
        as_recorded_with(&END_ASKS, word, How::Exited)
    }
}
/// A function that hears of the end reads where nothing is, and none of its own frames takes that. So the program ends there, with its own code: the next
/// function hears nothing, and neither does a frame of the program's around `ExitProcess`, whatever it would do then.
#[test]
fn an_exception_on_the_way_out_stays_there_as_on_windows() {
    for word in [
        "caught_ends-filter",
        "caught_ends-heap",
        "caught_ends-again",
        "caught_ends-thread",
        "caught_ends-returns",
    ] {
        as_recorded_with(&CAUGHT_ENDS, word, How::Exited)
    }
}
/// The functions that hear of a program's threads run one at a time. Nobody else waits for them, and neither does a call of `CreateThread`.
///
/// It takes 20 seconds: whoever comes too late does so after three, in seven questions.
#[test]
fn one_thread_at_a_time_hears_as_on_windows() {
    differs(&ONE_AT_A_TIME, "one_at_a_time", ALL_OF_THEM, TURNS_DIFFER)
}
/// A frame around `ExitThread` hears nothing of an exception in the function that hears of the thread's end. The thread ends with its own code, and others still begin and end.
#[test]
fn an_exception_at_a_threads_end_goes_as_on_windows() {
    as_recorded_with(&ENDS_BELOW, "ends_below", How::Exited)
}
/// The first of two functions in the program's own list fails. The second hears nothing that time, everything else goes on, and nobody asks the program's filter.
#[test]
fn a_function_that_fails_ends_its_own_list_as_on_windows() {
    as_recorded_with(&LIST_FAILS, "list_fails", How::Exited)
}
/// `ExitProcess` waits for a function in another thread. That one may also end the program itself, and then its code counts.
#[test]
fn a_programs_end_waits_for_a_function_as_on_windows() {
    for word in ["one_at_a_time-exits", "one_at_a_time-itself"] {
        as_recorded_with(&ONE_AT_A_TIME, word, How::Exited)
    }
}
/// The function never comes to its end. To stand still is the answer, so each of these two takes the 30 seconds after which the program ends itself.
#[test]
fn a_programs_end_waits_for_good_as_on_windows() {
    as_recorded_with(&ONE_AT_A_TIME, "one_at_a_time-forever", How::Exited)
}
/// The same with a thread that is suspended in its function.
#[test]
fn a_programs_end_waits_for_a_suspended_thread_as_on_windows() {
    as_recorded_with(&ONE_AT_A_TIME, "one_at_a_time-suspended", How::Exited)
}
/// A difference on purpose: on Windows this program stands still for good, and here everybody gets their turn.
#[test]
fn a_function_that_ends_its_thread_gives_its_turn_on() {
    differs(
        &ONE_AT_A_TIME,
        "one_at_a_time-leaves",
        ALL_OF_THEM,
        A_TURN_IS_GIVEN_ON,
    )
}
/// Work that a gone thread has begun, and an address where nobody writes any more. The program waits for good, and whoever runs it can end it all the same.
#[test]
fn a_programs_end_waits_for_work_and_for_an_address_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        for word in ["once", "address"] {
            let theirs = until_it_ends(&format!("left_behind-{word}"), GOES_ON_FOR_GOOD);
            let what = LaunchSpec {
                stdout: Stdio::Piped,
                ..with_a_word(&LEFT_BEHIND, word)
            };
            let mut running = machine.run(what).expect("it starts");
            let mut says = running.take_stdout().expect("its output");
            let mut said = vec![0; theirs.len()];
            says.read_exact(&mut said).expect("its lines");
            assert_eq!(String::from_utf8(said).expect("a text"), theirs);
            // There is one CPU. While these run from their beginning to their end, it would come to its own end if it could.
            for _ in 0..5 {
                as_recorded_beside(&machine)
            }
            running.kill(ANSWERS.time()).expect("the machine is there");
            let end = running.wait().expect("the machine is there");
            assert_eq!(
                (word, end.how),
                (word, How::Killed),
                "it has ended by itself"
            );
            let mut more = Vec::new();
            says.read_to_end(&mut more).expect("nothing");
            assert_eq!(more, b"", "it went on");
        }
        nothing_is_left(machine);
    })
}
fn as_recorded_beside(machine: &Machine) {
    let its = run(machine, with_a_word(&HELLO_CONSOLE, ""));
    let theirs = recorded("hello_console").execution;
    assert_eq!(its.end.code, theirs.exit_code as u32);
}
/// Which flags are taken, what happens without a function, an item that ends its thread or its program, and a program that ends before its items. Then the state of what is no pipe, and a cancel of what is no thread, or of the thread itself.
#[test]
fn what_may_end_a_program_is_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "x", str::to_string);
        assert_eq!(theirs.lines().count(), 33, "nothing is compared");
        assert_eq!(ours, theirs, "items, no pipe, and no thread that waits");
        nothing_is_left(machine);
    })
}

//! Threads, and all that they wait for, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    Counts, Exceptions, as_recorded, as_recorded_with, between, child_ends, differs, node_pipes,
    recorded, spends_as_on_windows, until_it_ends, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    ADDRESS_RULES, ADDRESS_WAITS, COMPLETION_PORT, CONDITION_WAITS, LATE_WAKES, LEFT_BEHIND,
    MUTEX_EDGES, NODE_PIPES, RUST_NAMES, SECTION_WAITS, THREAD_RULES, THREAD_STOPS, TIMER_RULES,
    WAITS_CALLED,
};

/// Names that are long or odd, and a wait for all of several objects.
const MUTEXES_DIFFER: Exceptions = &[
    [
        "  with Global before it: there true error 0\r\n",
        "  with Global before it: there true error 183\r\n",
    ],
    [
        "  an event with this name: there false error 1\r\n",
        "  an event with this name: there false error 6\r\n",
    ],
    [
        "only Local: there true error 0\r\n",
        "only Local: there false error 6\r\n",
    ],
    [
        "a backslash first: there false error 3\r\n",
        "a backslash first: there false error 161\r\n",
    ],
    [
        "  of 260: there false error 206\r\n",
        "  of 260: there true error 0\r\n",
    ],
    [
        "  of 261: there false error 206\r\n",
        "  of 261: there true error 0\r\n",
    ],
    [
        "  of 1000: there false error 206\r\n",
        "  of 1000: there true error 0\r\n",
    ],
    [
        "  of 32700: there false error 206\r\n",
        "  of 32700: there true error 0\r\n",
    ],
    [
        "  of 32767: there false error 206\r\n",
        "  of 32767: there true error 0\r\n",
    ],
    [
        "  of 40000: there false error 206\r\n",
        "  of 40000: there true error 0\r\n",
    ],
    [
        "Local, a backslash and 259 letters: there false error 206\r\n",
        "Local, a backslash and 259 letters: there true error 0\r\n",
    ],
    [
        "  and 260: there false error 206\r\n",
        "  and 260: there true error 0\r\n",
    ],
    [
        "  of 260: there false error 206\r\n",
        "  of 260: there true error 0\r\n",
    ],
    [
        "  of 300: there false error 206\r\n",
        "  of 300: there true error 0\r\n",
    ],
    [
        "  both, and the event isn't ready: 0xffffffff error 1\r\n",
        "  both, and the event isn't ready: 0x102 error 777\r\n",
    ],
    [
        "  both, and the event is ready: 0xffffffff error 1\r\n",
        "  both, and the event is ready: 0x80 error 777\r\n",
    ],
    [
        "  both once more: 0xffffffff error 1\r\n",
        "  both once more: 0x0 error 777\r\n",
    ],
    [
        "  let it go: 0 error 288\r\n",
        "  let it go: 1 error 777\r\n",
    ],
    [
        "  and again: 0 error 288\r\n",
        "  and again: 1 error 777\r\n",
    ],
    [
        "  both of them: 0xffffffff error 1\r\n",
        "  both of them: 0x80 error 777\r\n",
    ],
    [
        "  both once more: 0xffffffff error 1\r\n",
        "  both once more: 0x0 error 777\r\n",
    ],
    [
        "  both, and only the second was left: 0xffffffff error 1\r\n",
        "  both, and only the second was left: 0x80 error 777\r\n",
    ],
    [
        "  both of them: 0xffffffff error 1\r\n",
        "  both of them: 0xffffffff error 87\r\n",
    ],
];
/// How a thread begins and ends, how long its stack is, and its slots for thread-local data.
#[test]
fn threads_have_the_rules_of_windows() {
    as_recorded(&THREAD_RULES, How::Exited)
}
/// The first thread ends alone, before another one, or while another one ends the process.
#[test]
fn the_last_thread_ends_a_program_as_on_windows() {
    for word in [
        "thread_rules-alone",
        "thread_rules-last",
        "thread_rules-other-exits",
    ] {
        as_recorded_with(&THREAD_RULES, word, How::Exited)
    }
}
/// When a timer comes, how often, and who takes it.
#[test]
fn timers_come_as_on_windows() {
    as_recorded(&TIMER_RULES, How::Exited)
}
/// Packets, their order, a time limit, and what each mistake is called.
#[test]
fn a_completion_port_has_the_rules_of_windows() {
    as_recorded(&COMPLETION_PORT, How::Exited)
}
/// Suspending a thread, a look at a part of its registers, and a change of some. Its run with `wait` isn't here, because it only hopes that a
/// thread is in its wait after 200 ms. `stops/tests.rs` in `carrick-guest-nt` makes sure of that.
#[test]
fn a_thread_is_stopped_and_moved_as_on_windows() {
    as_recorded(&THREAD_STOPS, How::Exited)
}
/// Which names a mutex can have, who gets it after its owner has gone, and how often it's let go.
///
/// Who comes first when several threads wait isn't compared: the program only sleeps for a while and hopes that they wait by then.
#[test]
fn a_mutex_has_the_edges_of_windows() {
    let counts: Counts = |line| {
        let hopes = [
            "three threads wait one after the other",
            "the first of three is suspended",
            "three wait and are suspended",
        ];
        !hopes.iter().any(|name| line.starts_with(name))
    };
    differs(&MUTEX_EDGES, "mutex_edges", counts, MUTEXES_DIFFER)
}
/// A thread sleeps until somebody says that a value has changed.
#[test]
fn threads_sleep_on_an_address_as_on_windows() {
    as_recorded(&ADDRESS_WAITS, How::Exited)
}
/// Most of its time is the program's own: it looks for a while whether somebody still sleeps.
#[test]
fn a_suspended_sleeper_keeps_its_place() {
    as_recorded(&ADDRESS_RULES, How::Exited)
}
/// Mutexes with and without a name, a thread's own registers, and a pipe that is read in pieces.
#[test]
fn mutexes_have_the_rules_of_windows() {
    as_recorded(&RUST_NAMES, How::Exited)
}
/// Three threads want it and get it in the order in which they came. The fields say so all the time.
#[test]
fn a_section_goes_from_one_to_the_next() {
    as_recorded(&SECTION_WAITS, How::Exited)
}
/// A thread that has gone still has the section. Whoever wants to enter it then would wait for good, so the program ends right there, with the code that it has.
#[test]
fn nobody_waits_for_a_section_at_the_end() {
    const NAME: &str = "section_waits-ends";
    let theirs = recorded(NAME).execution;
    assert!(theirs.stdout_raw.ends_with("  it enters\r\n"));
    assert_eq!(theirs.exit_code, 7);
    as_recorded_with(&SECTION_WAITS, NAME, How::Exited)
}
/// With a critical section, also one that the thread has entered twice, and with a small lock that it shares.
#[test]
fn a_thread_waits_for_a_condition_as_on_windows() {
    as_recorded(&CONDITION_WAITS, How::Exited)
}
/// A small lock of a thread that has gone, as the program ends. It's as with a critical section: the program ends right there, with the code that it has.
#[test]
fn nobody_waits_for_a_small_lock_at_the_end() {
    alone(|| {
        let theirs = until_it_ends("left_behind-lock", "it has ended with 0x7");
        let machine = machine(1);
        let its = run(&machine, with_a_word(&LEFT_BEHIND, "lock"));
        assert_eq!(String::from_utf8(its.stdout.bytes).expect("a text"), theirs);
        assert_eq!((its.end.how, its.end.code), (How::Exited, 7));
        nothing_is_left(machine);
    })
}
/// A thread that waits gets other registers. Its wait goes on, and says in `rax` how it ended.
#[test]
fn a_thread_that_waits_is_put_elsewhere() {
    const RCX_DIFFERS: Exceptions = &[[
        "in rcx it has what was set true, or where it is now false",
        "in rcx it has what was set false, or where it is now true",
    ]];
    spends_as_on_windows("node_spends-elsewhere", RCX_DIFFERS)
}
/// The work says itself how it ended, or an exception leaves it. And a condition for which somebody sleeps as the program ends.
#[test]
fn work_and_waits_end_as_on_windows() {
    as_recorded(&LATE_WAKES, How::Faulted);
    for name in ["late_wakes-failed", "late_wakes-denies"] {
        as_recorded_with(&LATE_WAKES, name, How::Faulted)
    }
    for name in ["late_wakes-leaves", "late_wakes-end"] {
        as_recorded_with(&LATE_WAKES, name, How::Exited)
    }
}
/// A function is called in the waiting thread, once or again and again, with a time and without. `child_ends.exe` ends here at its first question about a function that is called anywhere: we refuse
/// that. `waits_called.exe` asks what comes behind it, and has to write what Windows has written for the waiting thread.
#[test]
fn registered_waits_are_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = child_ends(&machine, "w", |text| {
            between(
                text,
                "called once, in the waiting thread",
                "called once, anywhere",
            )
        });
        assert_eq!(theirs.lines().count(), 17, "nothing is compared");
        assert_eq!(ours, theirs, "functions are called");

        let its = run(&machine, with_a_word(&WAITS_CALLED, ""));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = recorded("child_ends").decode_stdout();
        let theirs = String::from_utf8(theirs.expect("what Windows wrote")).expect("a text");
        let theirs = between(&theirs, "a child, as libuv", "UnregisterWait, anywhere");
        assert!(theirs.lines().count() > 35, "nothing is compared");
        assert_eq!(ours.replace("\r\n", "\n"), theirs, "waits are taken back");

        // A wrong handle, and none at all. Windows ends the program for the first two. Here every handle can be waited for, and a number that is none is an error.
        let [ours, theirs] = child_ends(&machine, "x", |text| {
            let its = text.lines().filter(|line| {
                line.contains("WaitForSingleObject for") || line.contains("of nothing")
            });
            its.flat_map(|line| [line, "\n"]).collect()
        });
        assert_eq!(theirs.lines().count(), 5, "nothing is compared");
        let theirs = theirs
            .replacen("it ends the program with 0xc000070a", "yes", 1)
            .replacen("it ends the program with 0xc000070a", "no, error 6", 1);
        assert_eq!(ours, theirs, "a wrong handle, or none");
        nothing_is_left(machine);
    })
}
/// The list waits at a copy of its own. A function can't wait for itself. There can be 448 waits, and the call that wants one more fails; afterwards there is room for as many again.
#[test]
fn registered_waits_keep_what_our_page_says() {
    alone(|| {
        let machine = machine(2);
        let its = run(&machine, with_a_word(&WAITS_CALLED, "m"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let full = "as many as there can be:\r\n  448, then no, error 1450; taken back 448\r\n";
        let expected = [
            "the program closes its handle, and something else gets the number:\r\n",
            "  the same number: yes, calls 0\r\n",
            "  then the first one is set: calls 1\r\n",
            "  taken back: yes, and once more: no, error 6\r\n",
            "a function takes its own wait back, and wants to wait for that:\r\n",
            "  no, error 997\r\n",
            "anywhere: no, error 1\r\n",
            full,
            full,
        ];
        assert_eq!(ours, expected.concat());
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// Each function has a thread of its own, so none waits for another. A person ran the part with 600 on Windows (`docs/oracle/RUNBOOK.md`), and these are its lines.
#[test]
fn functions_of_the_pool_run_beside_each_other() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "q", str::to_string);
        assert_eq!(theirs.lines().count(), 14, "nothing is compared");
        assert_eq!(ours, theirs, "functions of the pool");

        let its = run(&machine, with_a_word(&NODE_PIPES, "l"));
        let expected = [
            "600 that wait, for a long time:\r\n",
            "  queued 600, so many run at once 600, in so many threads 600\r\n",
            "  over 600, and each ran once yes\r\n",
        ];
        assert_eq!(its.stdout.bytes, expected.concat().as_bytes());
        nothing_is_left(machine);
    })
}

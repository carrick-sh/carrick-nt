//! Memory and heaps, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ABOUT_MEMORY_LIMITS, Exceptions, as_recorded, as_recorded_with, but_for,
    node_goes_on_as_on_windows, part_of, says_so_with, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    HEAP_RULES, LOCAL_BLOCKS, MEMORY_LIMITS, MEMORY_PAGES, NODE_PRINTS, WHAT_FOLLOWS,
};

/// Regions, their pages, what each protection allows, guard pages, and what `VirtualQuery` says of a stack and of a program's file.
#[test]
fn memory_has_the_rules_of_windows() {
    as_recorded(&MEMORY_PAGES, How::Exited)
}
/// How long a block is, where it lies, how it changes, and the last error after each call.
#[test]
fn a_heap_has_the_rules_of_windows() {
    as_recorded(&HEAP_RULES, How::Exited)
}
/// A block that is given back twice ends the program there too.
#[test]
fn a_broken_heap_ends_a_program_as_on_windows() {
    as_recorded_with(&WHAT_FOLLOWS, "what_follows-twice", How::Faulted)
}
/// Shared memory with a name is there on Windows. Nobody has written it here, and Node goes on without.
#[test]
fn nobody_gets_memory_with_a_name() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&NODE_PRINTS, "names"));
        let says = String::from_utf8(its.stdout.bytes).expect("a text");
        assert_eq!(says, "memory with a name: null true error 120\r\n");
        nothing_is_left(machine);
    })
}
/// The block for Go's list of attributes, with and without zeros.
#[test]
fn a_local_block_is_as_on_windows() {
    as_recorded(&LOCAL_BLOCKS, How::Exited)
}
/// A new region has a high place here, so 16 TiB from there go beyond the highest address. That is error 87 on Windows too (`memory_pages.json`).
const OURS_LIES_HIGHER: Exceptions = &[
    [
        "past the end: there false, error 87\r\n",
        "past the end: there false, error 487\r\n",
    ],
    [
        "commit 16 TiB from there: there false, error 87\r\n",
        "commit 16 TiB from there: there false, error 487\r\n",
    ],
];
/// Whoever commits more than the machine has hears that at once, and everything is as before.
#[test]
fn nobody_commits_more_than_there_is_as_on_windows() {
    alone(|| {
        let theirs = part_of("memory_limits", &ABOUT_MEMORY_LIMITS, "m");
        let theirs = but_for(theirs.as_bytes(), OURS_LIES_HIGHER);
        says_so_with(&MEMORY_LIMITS, "m", theirs)
    })
}
/// Nobody has shared memory here, and no name is looked at.
#[test]
fn nobody_has_shared_memory_as_on_windows() {
    node_goes_on_as_on_windows(
        "m",
        &[
            [
                "without letters: there false, error 2",
                "without letters: there false, error 6",
            ],
            [
                "no name: there false, error 2",
                "no name: there false, error 87",
            ],
            [
                "with a backslash: there false, error 2",
                "with a backslash: there false, error 3",
            ],
            [
                "has the name: there false, error 2",
                "has the name: there false, error 6",
            ],
        ],
    )
}

//! A program starts another one, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Exceptions, but_for, child_ends, differs, operations_go_on_as_on_windows,
    pipes_are_as_on_windows, recorded, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{CHILD_LISTS, CHILD_RULES};

/// A program starts itself with a code, hears of its end, opens it by its number, and says which handles go along. It ends where it wants a new program to have copies of its own three
/// standard handles (`docs/windows.md`). `children.rs` and `go.rs` have tests for what comes behind that.
#[test]
fn a_program_starts_itself_as_on_windows() {
    alone(|| {
        let theirs = recorded("child_rules").execution.stdout_raw;
        let (theirs, _) = theirs.split_once("it writes and ends").expect("so far");
        let theirs = but_for(
            theirs.as_bytes(),
            &[[
                "nothing: it doesn't start, error 1\r\na list with the marked one: it doesn't start, error 1\r\na list with both: it doesn't start, error 1\r\n",
                "nothing: marked and first false, marked false, not marked false\r\n  they are the same events: false false false\r\n  marked there too: false false false\r\na list with the marked one: marked and first true, marked false, not marked false\r\n  they are the same events: true false false\r\n  marked there too: true false false\r\na list with both: it doesn't start, error 87\r\n",
            ]],
        );
        let theirs = String::from_utf8(theirs).expect("a text");
        let machine = machine(1);
        let its = run(&machine, with_a_word(&CHILD_RULES, ""));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let last = "it can't start another one: error 1\r\n";
        assert_eq!(ours, format!("{theirs}{last}"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 1));
        nothing_is_left(machine);
    })
}
/// Odd lists of handles, and which standard handles a new program finds.
#[test]
fn a_new_program_gets_the_handles_that_windows_gives() {
    // Windows gives the new one copies of its caller's three. Nobody on our way asks for that.
    const COPIES_ARENT_MADE: Exceptions = &[
        [
            "nobody names them, and nothing goes along: it doesn't start, error 1",
            "nobody names them, and nothing goes along: it ends with 0x888",
        ],
        [
            "nobody names them, and there is a list: it doesn't start, error 1",
            "nobody names them, and there is a list: it ends with 0x888",
        ],
    ];
    differs(&CHILD_LISTS, "child_lists", ALL_OF_THEM, COPIES_ARENT_MADE)
}
/// A child reads and writes with a port. It ends with 9 here, because its write of 100,000 bytes doesn't wait, and it takes that for a mistake. All its bytes stay for the reader.
#[test]
fn a_child_goes_and_leaves_its_operations_as_on_windows() {
    operations_go_on_as_on_windows(
        "e",
        &[
            [
                "  it hears 1 byte: 0 error 232 count 0\r\n  it ended with 9\r\n  so many can be read: 1 error 777, 80000\r\n  a read: 1 error 777, then 1 error 0 count 80000, from `a` to `a`\r\n",
                "  it hears 1 byte: 1 error 777 count 1\r\n  it ended with 5\r\n  so many can be read: 0 error 109, 777\r\n  a read: 0 error 109\r\n",
            ],
            [
                "  it ended with 9\r\n  so many can be read: 1 error 777, 80000\r\n  a read: 1 error 777, then 1 error 0 count 80000, from `a` to `a`\r\n",
                "  it ended with 7\r\n  so many can be read: 0 error 109, 777\r\n  a read: 0 error 109\r\n",
            ],
        ],
    )
}
/// A child gets four pipes with a name, and hears of them in the block for its C library, as libuv does it. All of it goes both ways then, until the child has ended.
#[test]
fn a_child_has_its_pipes_as_on_windows() {
    pipes_are_as_on_windows("h", &[])
}
/// Who is in a job, who ends with it, with which code, and which limits there are. Windows started the program inside of a job, and nobody does that here.
#[test]
fn jobs_are_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let until_the_names = |text: &str| {
            let its = text.split("NeedCurrentDirectory").next();
            its.expect("at least nothing").to_string()
        };
        let [ours, theirs] = child_ends(&machine, "j", until_the_names);
        let at_first = |is| format!("this program is in somebody's job at its start: {is}\r\n");
        let ours = ours.strip_prefix(&at_first("no")).expect("nobody's");
        let theirs = theirs.strip_prefix(&at_first("yes")).expect("somebody's");
        assert!(theirs.lines().count() > 80, "nothing is compared");
        assert_eq!(ours, theirs, "what Windows says of jobs");

        // Each wrong handle, and none at all.
        let about_jobs = |text: &str| {
            let its = text
                .lines()
                .filter(|line| line.contains("JobObject for") || line.contains("ToJobObject with"));
            its.flat_map(|line| [line, "\n"]).collect()
        };
        let [ours, theirs] = child_ends(&machine, "x", about_jobs);
        assert_eq!(theirs.lines().count(), 6, "nothing is compared");
        assert_eq!(ours, theirs, "a wrong handle, or none");
        nothing_is_left(machine);
    })
}

//! Pipes with and without a name, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Exceptions, as_recorded, as_recorded_with, but_for, differs, node_pipes, part_of,
    pipes_are_as_on_windows, recorded, says_so_with, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    NAMED_PIPES_MORE, PIPE_RULES, PIPES_AND_WORDS, WRITE_TO_PIPES,
};

/// Two threads that never set their last error, after a read that is done.
const NEW_THREADS_DIFFER: Exceptions = &[
    [
        "  2 bytes come: count 2 error 0\r\n",
        "  2 bytes come: count 2 error 50\r\n",
    ],
    [
        "  2 bytes come: count 0 error 0\r\n",
        "  2 bytes come: count 0 error 50\r\n",
    ],
];
/// Whoever writes behind a suspended writer, three times.
const SUSPENDED_WRITERS_DIFFER: Exceptions = &[
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 20000 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 10000\r\n",
    ],
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 20000 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 10000\r\n",
    ],
    [
        "  all may be read: 10000 came, 10000 of the first writer's, and the writer changes 0 times\r\n    the second writer: it still waits\r\n",
        "  all may be read: 10050 came, 10000 of the first writer's, and the writer changes 1 times\r\n    the second writer: 1 error 777 count 50\r\n",
    ],
];
/// How a pipe fills up, when a write is over, who reads what, and what each end hears once the other one has gone.
#[test]
fn a_pipe_goes_as_on_windows() {
    as_recorded(&PIPE_RULES, How::Exited)
}
/// Whoever closes a handle waits for the read that came by it.
#[test]
fn a_close_waits_as_on_windows() {
    as_recorded_with(&PIPE_RULES, "pipe_rules-close", How::Exited)
}
/// While a writer is suspended, the next one waits until it goes on. On Windows that one gets through as soon as all bytes of the first are read.
/// In the end the same bytes have come.
#[test]
fn a_suspended_writer_keeps_its_place() {
    let name = "pipe_rules-suspended";
    differs(&PIPE_RULES, name, ALL_OF_THEM, SUSPENDED_WRITERS_DIFFER)
}
/// Reads of too much and too little, an end that everybody has closed, and what a pipe is called. And why a program can't go to a folder. The rest of this program is about folders and
/// words, and ours are other ones.
#[test]
fn a_pipe_is_read_as_on_windows() {
    alone(|| {
        let theirs = recorded("pipes_and_words").execution.stdout_raw;
        let machine = machine(1);
        let its = run(&machine, with_a_word(&PIPES_AND_WORDS, ""));
        assert_eq!(its.end.how, How::Exited);
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        nothing_is_left(machine);
        let about_pipes = |all: &str| {
            let (its, _) = all.split_once("  of NUL:").expect("it asks for NUL too");
            its.to_owned()
        };
        let theirs = but_for(about_pipes(&theirs).as_bytes(), NEW_THREADS_DIFFER);
        let theirs = String::from_utf8(theirs).expect("a text");
        assert_eq!(about_pipes(&ours), theirs);
        let theirs = recorded("pipes_and_words").execution.stdout_raw;
        for question in [
            "go to a folder that isn't there",
            "go to no name",
            "go to one with a bad name",
        ] {
            let of = |all: &str| {
                let mut its = all.lines().filter(|line| line.starts_with(question));
                its.next().expect("it asks that").to_owned()
            };
            assert_eq!(of(&ours), of(&theirs), "it isn't as on Windows");
        }
    })
}
/// A write to a pipe that nobody reads any more.
#[test]
fn a_write_to_a_pipe_goes_as_on_windows() {
    as_recorded(&WRITE_TO_PIPES, How::Exited)
}
const MORE_ABOUT_THEM: [(&str, &str); 5] = [
    ("a", "nobody has come"),
    ("g", "somebody has come and written 5 bytes"),
    ("t", "a pipe with a time of 3 seconds"),
    ("d", "a server that only reads"),
    ("n", "somebody waits for ever, the server goes"),
];
fn more_of_them_is_as_on_windows(letter: &'static str) {
    alone(move || {
        let theirs = part_of("named_pipes_more", &MORE_ABOUT_THEM, letter);
        says_so_with(&NAMED_PIPES_MORE, letter, theirs.into_bytes())
    })
}
/// Who may make how many pipes of one name.
#[test]
fn a_pipe_with_a_name_is_made_as_on_windows() {
    pipes_are_as_on_windows("m", &[])
}
/// Who may come to one, who waits for one, and what each side hears when the other goes.
#[test]
fn somebody_comes_to_a_pipe_as_on_windows() {
    pipes_are_as_on_windows("c", &[])
}
/// What the calls say of each side. A read that waits takes no room here.
#[test]
fn a_side_of_a_pipe_is_described_as_on_windows() {
    pipes_are_as_on_windows("s", &[["left 65536", "left 65526"]])
}
/// Which names a pipe can have. The list of all pipes can't be opened here (`docs/windows.md`).
#[test]
fn a_pipe_has_a_name_as_on_windows() {
    const NO: &str = "  it's opened: false error 1\r\n";
    const YES: &str = "  it's opened: true error 0\r\n";
    pipes_are_as_on_windows(
        "n",
        &[
            [
                "only `\\\\.\\pipe\\`: false error 123\r\n  it's opened: false error 1\r\n",
                "only `\\\\.\\pipe\\`: false error 123\r\n  it's opened: true error 0\r\n",
            ],
            [NO, YES],
            [
                "the folder `\\\\.\\pipe\\`: false error 1\r\nthe folder `\\\\.\\pipe`: false error 1\r\n",
                "the folder `\\\\.\\pipe\\`: true error 0\r\n  the first part of the list: 0x0\r\n  at its end: 0x80000006\r\n  my pipe is in it, with the attributes 0x80\r\nthe folder `\\\\.\\pipe`: true error 0\r\n  the first part of the list: 0xc000000d\r\n  at its end: 0xc000000d\r\n  my pipe isn't in it\r\n",
            ],
        ],
    )
}
/// How long somebody waits for a name who doesn't say it, and who hears what when servers come and go. It takes 13 seconds, because the program waits so long.
#[test]
fn somebody_waits_for_a_name_as_on_windows() {
    more_of_them_is_as_on_windows("t")
}
#[test]
fn a_wrong_direction_is_heard_first_as_on_windows() {
    more_of_them_is_as_on_windows("d")
}
#[test]
fn a_name_that_comes_again_is_another_one_as_on_windows() {
    more_of_them_is_as_on_windows("n")
}
/// Somebody has come and gone, or nobody has come yet.
#[test]
fn a_server_alone_hears_what_windows_says() {
    more_of_them_is_as_on_windows("a")
}
/// The other side has written, and goes.
#[test]
fn a_server_hears_that_the_other_has_gone_as_on_windows() {
    more_of_them_is_as_on_windows("g")
}
/// What our kernel answers about a side of a pipe. `docs/windows.md` has the rest: a server that only writes may ask too much here, an end of `CreatePipe` says only what may be done with it, and a
/// name stays when its server has gone.
fn what_we_say_of_a_side(text: &str) -> String {
    let (mut heading, mut who) = ("", "");
    let mut its = String::new();
    for line in text.lines() {
        if !line.starts_with(' ') {
            heading = line
        } else if line.contains(": the state: ") {
            who = line
        }
        let is_its_own = heading.ends_with("CreatePipe:");
        let only_writes = heading.starts_with("the child reads") && who.contains("our side");
        let says_all = !is_its_own && !only_writes;
        let counts = if let Some((_, sets)) = line.split_once("; it's set: ") {
            if says_all { line } else { sets }
        } else if let Some((rights, _)) = line.split_once("; the name: ") {
            if says_all && !who.contains("has gone") {
                line
            } else {
                rights
            }
        } else if says_all || !line.starts_with(' ') {
            line
        } else {
            continue;
        };
        its.extend([counts, "\n"])
    }
    its
}
/// The A form of the state says what the W form says, and libuv finds that a new pipe waits. It asks whatever pipe it's given for its rights.
#[test]
fn a_childs_pipes_are_described_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let [ours, theirs] = node_pipes(&machine, "s", what_we_say_of_a_side);
        let all = |what: &str| theirs.lines().filter(|line| line.contains(what)).count();
        let compared = [all("rights: "), all("; W: "), all("local: ")];
        assert_eq!(compared, [16, 7, 7], "nothing is compared");
        // The reader has gone, and five bytes are lost with it. Here they still count as unread.
        let [now, gone] = ["left 65536, state 4", "left 65531, state 4"];
        let (before, last) = theirs.rsplit_once(now).expect("the last one");
        let theirs = [before, gone, last].concat();
        assert_eq!(ours, theirs, "what a side says of itself");
        nothing_is_left(machine);
    })
}

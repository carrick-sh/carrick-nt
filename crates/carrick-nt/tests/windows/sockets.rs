//! Sockets, and the names and addresses of machines, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ABOUT_MEMORY_LIMITS, Exceptions, as_recorded, but_for, in_the_words_of_windows, part_of,
    recorded, says_all_of, says_so_with, spends_as_on_windows, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    ADAPTERS, HOST_NAMES, MEMORY_LIMITS, NODE_NAMES, SOCKET_OPTIONS, WINSOCK_START,
};

/// Which version of sockets a program gets, and what else it hears then.
#[test]
fn sockets_begin_as_on_windows() {
    as_recorded(&WINSOCK_START, How::Exited)
}
/// The machine's name in bytes, after `WSAStartup` and before it, and which addresses belong to `localhost` and to what is written as a number. And what it hears of a socket that it doesn't have.
#[test]
fn a_program_hears_what_the_machine_is_called() {
    alone(|| {
        let theirs = recorded("node_names").execution;
        let part = |begins: &str, ends: &str| {
            let all = &theirs.stdout_raw;
            let from = all.find(begins).expect(begins);
            let to = all[from..].find(ends).expect(ends);
            all.as_bytes()[from..from + to].to_vec()
        };
        let names = part(
            "WSAStartup: 0\r\nthe machine's name: ",
            "WSAStartup: 0\r\nGetComputerNameExW",
        );
        says_so_with(&NODE_NAMES, "n", names);
        const NULLS: &str = "WSAStartup: 0\r\nless than no room: ";
        let addresses = part("WSAStartup: 0\r\n127.0.0.1, any family", NULLS);
        says_so_with(&NODE_NAMES, "a", addresses);
        let none = part(
            "WSAStartup: 0\r\na socket of no family: ",
            "WSAStartup: 0\r\n127.0.0.1, any family",
        );
        says_so_with(&NODE_NAMES, "s", none);
        says_so_with(
            &NODE_NAMES,
            "b",
            part("before anybody has begun", "WSAStartup: 0\r\n"),
        );
        let run_part = |word| {
            let machine = machine(1);
            let its = run(&machine, with_a_word(&NODE_NAMES, word));
            nothing_is_left(machine);
            (
                String::from_utf8(its.stdout.bytes).expect("a text"),
                its.end,
            )
        };
        // The last question wants a list at no place, and that ends the program.
        let (ours, end) = run_part("0");
        let (_, nulls) = theirs.stdout_raw.split_once(NULLS).expect(NULLS);
        assert_eq!(ours, format!("{NULLS}{nulls}"), "it isn't as on Windows");
        assert_eq!(end.code, theirs.exit_code as u32, "how it ends");
    })
}
/// Names of nothing but blanks and points, and blanks behind a name.
#[test]
fn a_name_of_blanks_is_no_name_as_on_windows() {
    alone(|| {
        let theirs = part_of("memory_limits", &ABOUT_MEMORY_LIMITS, "n");
        says_so_with(&MEMORY_LIMITS, "n", theirs.into_bytes())
    })
}
/// The same in UTF-16.
#[test]
fn a_program_reads_the_machines_name_as_on_windows() {
    spends_as_on_windows("node_spends-host", &[])
}
/// The parts of [`HOST_NAMES`] in its order: the letter that asks for one alone, and how its first line begins.
const ABOUT_HOST_NAMES: [(&str, &str); 8] = [
    ("b", "before anybody has begun"),
    ("t", "127.1: "),
    ("n", "localhost, and its name"),
    ("w", "127.0.0.1, kind 0 protocol 0"),
    ("s", "service 0: "),
    ("r", "127.0.0.1, no flag"),
    ("l", "room for both and their zeros"),
    ("c", "no address, and its length is 0"),
];
fn names_are_as_on_windows(letters: &'static [&'static str]) {
    alone(move || {
        for letter in letters {
            let theirs = part_of("host_names", &ABOUT_HOST_NAMES, letter);
            says_so_with(&HOST_NAMES, letter, theirs.into_bytes())
        }
    })
}
/// How an address may be written, and what `localhost` and the machine's own name mean.
#[test]
fn a_program_finds_its_own_machine_as_on_windows() {
    names_are_as_on_windows(&["t", "n"])
}
/// Which wishes are refused, and which ports the services have.
#[test]
fn a_program_wishes_for_an_address_as_on_windows() {
    names_are_as_on_windows(&["w", "s"])
}
/// Which name and which service an address has, and how much room they need.
#[test]
fn an_address_has_a_name_as_on_windows() {
    names_are_as_on_windows(&["r", "l"])
}
/// Nobody ends for want of an address or of a place. The program asks each of these in a child, to which no handle goes along, and nobody has written that. So here each is asked by
/// a program of its own, which says it with its code.
#[test]
fn a_program_goes_on_without_an_address_or_a_place() {
    alone(|| {
        let theirs = part_of("host_names", &ABOUT_HOST_NAMES, "c");
        let machine = machine(1);
        for (line, word) in theirs.lines().zip(["0", "1", "2", "3", "4"]) {
            let (question, answer) = line.split_once(": ").expect("an answer");
            let answer = answer.strip_suffix(", the last error is the same true");
            let answer: u32 = answer.expect("the same error").parse().expect("a number");
            let end = run(&machine, with_a_word(&HOST_NAMES, word)).end;
            let expected = (How::Exited, 0x4000_0000 | answer);
            assert_eq!((end.how, end.code), expected, "{question}");
        }
        assert_eq!(theirs.lines().count(), 5, "nothing is compared");
        nothing_is_left(machine);
    })
}
/// Nobody finds a name before `WSAStartup`, nor after as many `WSACleanup`.
#[test]
fn a_name_is_found_between_beginning_and_end_as_on_windows() {
    names_are_as_on_windows(&["b"])
}
/// Which network adapters there are. On Windows there are some, and here there is none until a machine has a network: that's the difference on purpose, and
/// `docs/windows.md` names it. Every wrong question has the answer that it has on Windows.
#[test]
fn a_question_about_adapters_goes_as_on_windows() {
    const NO_ADAPTER: &str =
        ": 232 last error 0, the length is another one false, something is written false\r\n";
    /// How each good question ends on Windows, with room for the answer and without.
    const ANSWERS: [&str; 2] = [
        ": 0 last error 0, the length is another one false, something is written true\r\n",
        ": 111 last error 0, the length is another one true, something is written false\r\n",
    ];
    const LOOKS: &str = "  an adapter of type 24 is there: true\r\n";
    const NEITHER_ELSEWHERE: &str = "  another kind of adapter has one of them: false\r\n";
    /// What it finds in an answer, for both families and for each.
    const NOTHING_TO_LOOK_AT: Exceptions = &[
        [
            "  it needs more than 64 bytes: false\r\n",
            "  it needs more than 64 bytes: true\r\n",
        ],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: true, and ::1: true\r\n  one has both: true\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: true, and ::1: false\r\n  one has both: false\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
        ["", LOOKS],
        [
            "",
            "  it has 127.0.0.1: false, and ::1: true\r\n  one has both: false\r\n",
        ],
        ["", NEITHER_ELSEWHERE],
    ];
    alone(|| {
        let theirs = recorded("adapters").execution.stdout_raw;
        let mut theirs = but_for(theirs.as_bytes(), NOTHING_TO_LOOK_AT);
        for its in ANSWERS {
            theirs = in_the_words_of_windows(theirs, its, NO_ADAPTER)
        }
        says_all_of(&ADAPTERS, theirs)
    })
}
/// What a line of `socket_options` has if ours isn't Windows' own. `docs/windows.md` names each: IPv6 and datagrams, an option that we refuse, `FIONREAD`, and that nobody can listen.
const SOCKETS_DIFFER: [&str; 6] = [
    "false error 10047",
    "false error 10044",
    "-1 error 10042, length 0, nothing is written",
    "  FIONREAD: -1 error 10045, 777",
    "a socket is missing: error 10047",
    "a listener is missing: error 10045",
];
/// Which sockets there are, which wishes go together, which addresses `bind` takes, how much room `getsockname` needs, and `ioctlsocket`. And what options and levels say that nobody knows.
#[test]
fn a_socket_before_anybody_connects() {
    alone(|| {
        let theirs = recorded("socket_options").execution.stdout_raw;
        let from = theirs.find("an option that nobody knows\r\n");
        let to = theirs.find("who shares an address, ");
        let unknown = &theirs[from.expect("it was asked")..to.expect("it was asked")];
        says_so_with(&SOCKET_OPTIONS, "u", unknown.into());
        // How many lines are as on Windows. The others say so themselves.
        for (word, same) in [("k", 21), ("b", 11), ("a", 10), ("i", 6)] {
            let machine = machine(1);
            let its = run(&machine, with_a_word(&SOCKET_OPTIONS, word));
            let ours = String::from_utf8(its.stdout.bytes).expect("a text");
            let (good, others): (Vec<_>, Vec<_>) =
                (ours.lines()).partition(|ours| theirs.lines().any(|theirs| theirs == *ours));
            for line in others {
                let is_known = SOCKETS_DIFFER.iter().any(|its| line.contains(its));
                assert!(is_known, "it isn't as on Windows: {line}")
            }
            assert_eq!(
                good.len(),
                same,
                "how many lines of {word} are as on Windows"
            );
            nothing_is_left(machine);
        }
    })
}

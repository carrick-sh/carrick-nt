//! Small questions, and what they are answered: texts, keys, days and the machine, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ABOUT_NODE_AGAIN, ALL_OF_THEM, Counts, Exceptions, as_recorded, but_for, differs, in_part,
    node_goes_on_as_on_windows, of_processors, part_of, recorded, says_all_of,
    spends_as_on_windows, those_that_count, with_a_word, with_a_word_and,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    FIRST_CALLS, NODE_AGAIN, NODE_MORE, NODE_PRINTS, NODE_REGISTRY, NODE_SMALL, NODE_SPENDS,
    SMALL_ANSWERS, TEXT_FLAGS, TEXT_RULES, ZONES_AND_SIDS,
};
use carrick_nt::{Folder, IfMissing, Parameters, Program};

fn find(text: &[u8], what: &str) -> usize {
    let at = text
        .windows(what.len())
        .position(|its| its == what.as_bytes());
    at.expect(what)
}
/// Functions of `ntdll` that nobody has written, two that Windows has in both libraries, and sockets.
const STARTS_DIFFER: Exceptions = &[
    [
        "NtDeviceIoControlFile, no file: 0xc0000002 ",
        "NtDeviceIoControlFile, no file: 0xc0000008 ",
    ],
    [
        "NtQueryInformationProcess, no process, no class: 0xc0000002 ",
        "NtQueryInformationProcess, no process, no class: 0xc0000003 ",
    ],
    [
        "VerSetConditionMask: ntdll true kernel32 false the same place false\r\n",
        "VerSetConditionMask: ntdll true kernel32 true the same place true\r\n",
    ],
    [
        "RtlUnwindEx: ntdll false kernel32 true the same place false\r\n",
        "RtlUnwindEx: ntdll true kernel32 true the same place true\r\n",
    ],
];
/// What a Go program asks before its first line: its CPUs, its output, its handles and so on.
#[test]
fn small_questions_have_the_answers_of_windows() {
    as_recorded(&SMALL_ANSWERS, How::Exited)
}
/// Damaged texts in UTF-8 and UTF-16, too little room, other names of the code page, and places that aren't there.
#[test]
fn a_text_has_the_edges_of_windows() {
    as_recorded(&TEXT_RULES, How::Exited)
}
/// Which flags each code page takes, with a good and a damaged text. Nobody has written Western European (1252), so that part doesn't count (`docs/windows.md`).
#[test]
fn a_text_takes_the_flags_of_windows() {
    let counts: Counts = |line| !line.starts_with("code page 1252,");
    let nothing = Folder::default();
    in_part(&TEXT_FLAGS, "text_flags", How::Exited, &[], nothing, counts)
}
/// What libuv asks as it starts.
#[test]
fn libuv_starts_as_on_windows() {
    differs(&FIRST_CALLS, "first_calls", ALL_OF_THEM, STARTS_DIFFER)
}
/// What Node's program calls until it has printed an answer, but for a table of its own code: V8 never calls one of the functions that it asks for there (`RtlGrowFunctionTable`), and `own_code.exe` has the others.
///
/// Three things are others here, each with its reason in `docs/windows.md`.
#[test]
fn a_program_has_what_node_asks() {
    const NODE_DIFFERS: Exceptions = &[
        [
            "the user's language: 6 error 777 en-US0------\r\n",
            "the user's language: 6 error 0 en-US0------\r\n",
        ],
        // That's a question about a table too.
        [
            "",
            "  before there is a table: entry -1, from its beginning false\r\n",
        ],
        [
            "the key with the name of this Windows: 2 error 777, the place is as before false, null true\r\n",
            "the key with the name of this Windows: 0 error 777, the place is as before false, null false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  caches: some false, all processors have one false\r\n",
            "  caches: some true, all processors have one true\r\n",
        ],
    ];
    let counts: Counts = |line| {
        let of_a_table = ["entry ", "table"];
        !of_a_table.iter().any(|its| line.contains(its)) && !line.starts_with("the first one too")
    };
    alone(move || {
        let theirs = recorded("node_prints").execution.stdout_raw;
        let theirs = those_that_count(but_for(theirs.as_bytes(), NODE_DIFFERS), counts);
        let machine = machine(2);
        let its = run(&machine, with_a_word(&NODE_PRINTS, ""));
        let ours = those_that_count(its.stdout.bytes, counts);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(text(ours), text(theirs), "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// A list that threads share, days out of counts of time, the time of the process, and the processor.
#[test]
fn a_program_hears_what_day_it_is() {
    spends_as_on_windows("node_spends", &[])
}
/// On Windows the program first leaves its console with `FreeConsole`. Here no program ever has one, and none on our way calls that. So this
/// one calls `GetACP` in its place, which changes nothing. It ends at `GetConsoleTitleW`, which nobody has written either.
#[test]
fn a_console_that_isnt_there_takes_no_title() {
    alone(|| {
        let (leaves, does_nothing) = (b"FreeConsole\0", b"GetACP\0\0\0\0\0\0");
        let mut bytes = NODE_SPENDS.read();
        let at = |bytes: &[u8]| bytes.windows(leaves.len()).position(|its| its == leaves);
        let there = at(&bytes).expect("it imports that");
        bytes[there..][..leaves.len()].copy_from_slice(does_nothing);
        assert_eq!(at(&bytes), None, "it's there only once");
        let path = format!(r"C:\{}", NODE_SPENDS.file);
        let mut files = Folder::default();
        files.file(NODE_SPENDS.file, bytes).expect("a name");
        let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
        let program = program.expect("it can start");
        let receipt = recorded("node_spends-title");
        let told = Parameters {
            path,
            command_line: receipt.execution.command.join(" "),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("it can start"));
        let theirs = &receipt.execution.stdout_raw;
        let (until_then, _) = theirs.split_once("  it is:").expect("its last question");
        let its = String::from_utf8(its.stdout.bytes).expect("a text");
        assert_eq!(its, until_then, "it isn't as on Windows");
        nothing_is_left(machine);
    })
}
/// What time it is in zones of the program's own. Then the program wants the name of a group of users, and ends there: nobody has written `AllocateAndInitializeSid`.
#[test]
fn it_is_as_late_elsewhere_as_on_windows() {
    /// The first call of a program leaves another last error there, although it has worked. `docs/windows.md` has the difference.
    const THE_FIRST: Exceptions = &[[
        "2026-1-15 12:34:56.789 weekday 9: 1 error 777: 2026-1-15 18:4:56.789 weekday 4",
        "2026-1-15 12:34:56.789 weekday 9: 1 error 0: 2026-1-15 18:4:56.789 weekday 4",
    ]];
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&ZONES_AND_SIDS, ""));
        let theirs = recorded("zones_and_sids").execution.stdout_raw;
        let (until_then, _) = theirs.split_once("0 numbers:").expect("the first name");
        let until_then = but_for(until_then.as_bytes(), THE_FIRST);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(
            text(its.stdout.bytes),
            text(until_then),
            "it isn't as on Windows"
        );
        nothing_is_left(machine);
    })
}
/// Which text comes first, how long the machine has run, what time it is, and where a new program begins.
///
/// The program looks at all letters and names those that aren't as our rule says. Ours are, so it names none here, and what it names on Windows is the
/// difference on purpose. `docs/windows.md` has the reason.
#[test]
fn small_functions_answer_as_on_windows() {
    const LETTERS_DIFFER: Exceptions = &[
        [
            "1fb3 and 1fbc: 1 error 777, whatever the size of its letters: 1 ",
            "1fb3 and 1fbc: 1 error 777, whatever the size of its letters: 2 ",
        ],
        [
            "10d0 and 1c90: 1 error 777, whatever the size of its letters: 2 ",
            "10d0 and 1c90: 1 error 777, whatever the size of its letters: 1 ",
        ],
        [
            "ab70 and 13a0: 3 error 777, whatever the size of its letters: 2 ",
            "ab70 and 13a0: 3 error 777, whatever the size of its letters: 3 ",
        ],
    ];
    const BEFORE: &str = "letters that aren't as our rule says, and their neighbours\r\n";
    const BEHIND: &str = "  that's all of them\r\n";
    alone(|| {
        let theirs = recorded("node_small").execution.stdout_raw;
        let theirs = but_for(theirs.as_bytes(), LETTERS_DIFFER);
        let theirs = String::from_utf8(theirs).expect("a text");
        let (before, rest) = theirs.split_once(BEFORE).expect("it asks about letters");
        let (letters, behind) = rest.split_once(BEHIND).expect("and comes to their end");
        let of_letters =
            |line: &str| line.contains(": the same as ") || line.contains(" only itself");
        assert!(letters.lines().all(of_letters), "nothing else is left out");
        // The program makes its folder itself on Windows. Here it's there already.
        let mut files = Folder::default();
        for path in ["here.txt", "folder/inner/here.txt"] {
            let path = format!("temp/carrick_node_small/{path}");
            files.file(&path, b"".as_slice()).expect("a name");
        }
        let itself = files.file("program.exe", NODE_SMALL.read());
        itself.expect("a name");
        let program = Program::with_files(&NODE_SMALL.read(), &files).expect("a program");
        let told = Parameters {
            command_line: "node_small.exe".into(),
            environment: ["TEMP", "TMP"]
                .map(|name| (name.into(), r"C:\temp".into()))
                .into(),
            ..Parameters::default()
        };
        let machine = machine(1);
        let its = run(&machine, program.launch(&told).expect("a launch"));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = format!("{before}{BEFORE}{BEHIND}{behind}");
        assert_eq!(ours, theirs, "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// Keys that aren't there, days as counts of time, how long a thread has had a CPU, and how urgent a program is.
///
/// It works for as long as its own times need to grow, and sleeps for half a second.
#[test]
fn keys_days_and_urgency_are_as_on_windows() {
    /// Windows has this key, in large letters and in small ones. Our registry has only processors: that's the difference on purpose, and `docs/windows.md` names it.
    const NO_REGISTRY: Exceptions = &[
        [
            "the key that every Windows has, A: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "the key that every Windows has, A: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "the key that every Windows has, W: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "the key that every Windows has, W: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  in small letters, A: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "  in small letters, A: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
        [
            "  in small letters, W: 2 error 777, the place is as before false, null true, its parent false\r\n",
            "  in small letters, W: 0 error 777, the place is as before false, null false, its parent false\r\n  closed: 0 error 777\r\n",
        ],
    ];
    // The recording closes the four keys that are only on Windows. Here there is nothing to close.
    alone(|| {
        let theirs = recorded("node_registry").execution.stdout_raw;
        says_all_of(&NODE_REGISTRY, but_for(theirs.as_bytes(), NO_REGISTRY))
    })
}
/// The parts of `node_more`, in its order: the letter that asks for one alone, and how its first line begins.
const NODE_ASKS_NEXT: [(&str, &str); 10] = [
    ("k", "a key's name of 254 letters"),
    ("p", "itself with right 0x1000"),
    ("v", "what the file lies on"),
    ("t", "its own thread gets 2"),
    ("r", "0 random bytes"),
    ("s", "a file with a short name"),
    ("c", "crypt32.dll is there"),
    ("d", "dbghelp.dll is there"),
    ("m", "how much room the list of libraries needs"),
    ("0", "a short name of nothing"),
];
/// A longer name for a key than any has, which right asks for a class, how large a volume is, how urgent a thread is, random bytes, short names, stores of certificates, names of addresses, and
/// which libraries a program has.
#[test]
fn what_node_asks_next_is_as_on_windows() {
    /// Windows lets a thread work in the background, and says no if it does that already, or doesn't. Here nobody can: that's the difference on purpose, and
    /// `docs/windows.md` names it.
    const NO_BACKGROUND: Exceptions = &[
        [
            "  the background begins, 65536: 0 error 87, then it is -15 error 777\r\n",
            "  the background begins, 65536: 1 error 777, then it is -4 error 777\r\n",
        ],
        [
            "  and once more, 65536: 0 error 87, then it is -15 error 777\r\n",
            "  and once more, 65536: 0 error 400, then it is -4 error 777\r\n",
        ],
        [
            "  the background ends, 131072: 0 error 87, then it is -15 error 777\r\n",
            "  the background ends, 131072: 1 error 777, then it is -15 error 777\r\n",
        ],
        [
            "  and once more, 131072: 0 error 87, then it is -15 error 777\r\n",
            "  and once more, 131072: 0 error 401, then it is -15 error 777\r\n",
        ],
    ];
    /// It makes a folder and takes it away again. Here somebody gives it along, and nobody can take it away.
    const IT_STAYS: Exceptions = &[[
        "its folder is gone again: false\r\n",
        "its folder is gone again: true\r\n",
    ]];
    /// Windows puts another library before this one, which we don't have.
    const NOBODY_IS_BETWEEN: Exceptions = &[[
        "kernel32.dll the third true,",
        "kernel32.dll the third false,",
    ]];
    /// Nobody has written this one, and Node calls it only for a name that isn't empty. So the program calls another one instead, and what comes of that isn't compared.
    const PLAIN: (&[u8], &[u8]) = (
        b"UnDecorateSymbolName\0",
        b"SymFromAddr\0\0\0\0\0\0\0\0\0\0",
    );
    alone(|| {
        let theirs = recorded("node_more").execution.stdout_raw;
        let mut rest = theirs.as_str();
        for (nth, (letter, begins)) in NODE_ASKS_NEXT.into_iter().enumerate() {
            assert!(rest.starts_with(begins), "{letter} begins somewhere else");
            let next = NODE_ASKS_NEXT.get(nth + 1);
            let len = next.map_or(rest.len(), |(_, next)| {
                rest.find(&format!("\n{next}")).expect(next) + 1
            });
            let (its, others) = rest.split_at(len);
            rest = others;
            let exceptions = match letter {
                "t" => NO_BACKGROUND,
                "v" | "s" => IT_STAYS,
                "m" => NOBODY_IS_BETWEEN,
                _ => &[],
            };
            let mut files = Folder::default();
            for name in [
                "short.txt",
                "A longer name.text",
                "One longer folder/A longer name.text",
            ] {
                let path = format!("temp/nodemore/{name}");
                files.file(&path, b"".as_slice()).expect("a name");
            }
            let mut program = NODE_MORE.read();
            let mut its = but_for(its.as_bytes(), exceptions);
            let is_about_names = letter == "d";
            if is_about_names {
                let (name, other) = PLAIN;
                let at = program.windows(name.len()).position(|its| its == name);
                program[at.expect("it looks for that")..][..name.len()].copy_from_slice(other);
                its.truncate(find(&its, PLAIN_NAMES));
            }
            let machine = machine(1);
            let ours = run(
                &machine,
                with_a_word_and(NODE_MORE.file, program, letter, files),
            );
            let mut said = ours.stdout.bytes;
            if is_about_names {
                said.truncate(find(&said, PLAIN_NAMES))
            }
            let text = |its| String::from_utf8(its).expect("a text");
            assert_eq!(text(said), text(its), "it isn't as on Windows");
            assert_eq!((ours.end.how, ours.end.code), (How::Exited, 0));
            nothing_is_left(machine);
        }
    })
}
/// Where the questions about names begin that a compiler has written differently.
const PLAIN_NAMES: &str = "a plain name: ";
/// A record for each processor. How long each has worked nobody counts here: that's the difference on purpose, and `docs/windows.md` names it.
#[test]
fn a_program_hears_of_each_processor() {
    const NOBODY_COUNTS: Exceptions = &[[
        "  each has worked in the kernel false,",
        "  each has worked in the kernel true,",
    ]];
    let ends = Some("the key SOFTWARE");
    of_processors("t", "the record is", ends, NOBODY_COUNTS)
}
/// Each processor has a key, and nothing else has one. Our machine doesn't say what its processors are called, so that name has no letters: `docs/windows.md` names both.
#[test]
fn a_program_asks_a_processors_key() {
    const ONLY_PROCESSORS: Exceptions = &[
        ["the key SOFTWARE: 2\r\n", "the key SOFTWARE: 0\r\n"],
        ["  closed: 6\r\n", "  closed: 0\r\n"],
        // Two letters are room enough for none and its zero.
        [
            "    room for two letters: 0 last error 777, kind 1, its length is as before false, is 4 false, is even true, is more than the room false; written nothing false, no more than the length true, a zero is the last of it true\r\n",
            "    room for two letters: 234 last error 777, kind 1, its length is as before false, is 4 false, is even true, is more than the room true; written nothing true, no more than the length true, a zero is the last of it false\r\n",
        ],
        [
            "  and it's still there: 2\r\n  closed: 6\r\n",
            "  and it's still there: 0\r\n  closed: 0\r\n",
        ],
    ];
    let ends = Some("the program itself");
    of_processors("r", "the key SOFTWARE", ends, ONLY_PROCESSORS)
}
/// `docs/windows.md` has each difference: a program that has ended, whoever starts the first one, and what `NtQueryInformationProcess` says of another program.
#[test]
fn a_program_is_found_by_its_number_as_on_windows() {
    node_goes_on_as_on_windows(
        "p",
        &[
            [
                "at 0x103, a number true, a maker false",
                "at 0x103, a number true, a maker true",
            ],
            ["nobody knows: 0xc0000002", "nobody knows: 0xc0000003"],
            [
                "may ask: 0xc0000002, its number false, its maker false",
                "may ask: 0x0, its number true, its maker true",
            ],
            [
                "a little: 0xc0000002, its number false, its maker false",
                "a little: 0x0, its number true, its maker true",
            ],
            ["only wait: 0xc0000002", "only wait: 0xc0000022"],
            [
                "after its end: no, error 87, for Node 0\r\n",
                "after its end: yes, error 777, its code is 5, a wait says 0, for Node 1\r\n  end it by its number: 0 error 5\r\n",
            ],
            ["the same as before: false", "the same as before: true"],
            [
                "after its end: no, error 87, for Node 0\r\n",
                "after its end: yes, error 777, its code is 7, a wait says 0, for Node 1\r\n  end it by its number: 0 error 5\r\n",
            ],
            [
                "of itself 0xc0000002, and stands at 0",
                "of itself 0x0, and stands at 7",
            ],
        ],
    )
}
/// The words are our own, so how many there are doesn't count, nor what they end with before the point. These questions don't count either: words that nobody has written here,
/// room that is exactly right for Windows' words, and the second question about another language.
#[test]
fn the_words_for_an_error_come_in_bytes_as_on_windows() {
    alone(|| {
        let counts = |line: &&str| {
            let without = [
                "in English, error 1813:",
                "with room for ",
                "the words for error 193 ",
                "in a language that nobody has, error 9999:",
                "in a block, in German,",
            ];
            !without.iter().any(|its| line.starts_with(its))
        };
        // Each number that says how long the words are, and the letter before their point.
        let without_lengths = |line: &str| {
            let (question, answer) = line.split_once(": ").expect("an answer");
            let mut words: Vec<_> = answer.split(' ').collect();
            for nth in 0..words.len() {
                let is_a_length = words.get(nth + 1) == Some(&"bytes,")
                    || nth > 0 && (words[nth - 1] == "zero" || words[nth - 1] == "W:")
                    || words[nth].starts_with('[') && line.starts_with("on one line");
                if is_a_length {
                    words[nth] = "?"
                }
            }
            format!("{question}: {}", words.join(" "))
        };
        // From here on the program brings the text itself, and nobody has written that.
        let of = |all: &str| {
            let (its, _) = all.split_once("a number put in:").expect("its own texts");
            its.lines()
                .filter(counts)
                .map(without_lengths)
                .collect::<Vec<_>>()
        };
        let machine = machine(2);
        let its = run(&machine, with_a_word(&NODE_AGAIN, "w"));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = part_of("node_again", &ABOUT_NODE_AGAIN, "w");
        assert_eq!(of(&ours), of(&theirs), "it isn't as on Windows");
    })
}

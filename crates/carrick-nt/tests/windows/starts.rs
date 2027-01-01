//! A program starts, and finds its words, its libraries and its own file, compared with what Windows recorded.
use crate::common::{alone, machine, nothing_is_left, run};
use crate::{
    ALL_OF_THEM, Counts, Exceptions, as_on_windows, as_recorded, as_recorded_in, between, but_for,
    child_ends, differs, in_part, of_processors, reads_as_on_windows, recorded, with_a_word,
};
use carrick::How;
use carrick_conformance_nt::programs::{
    ECHO_CMDLINE_ENV, ENVIRONMENT_RULES, HELLO_CONSOLE, LIBRARY_NAMES, MORE_ANSWERS, NODE_PRINTS,
    PIPE_HANDLES, RETURNS, RUNTIME_CALLS, RUST_ASKS, START_INFO, START_STATE, WIDE_EXIT,
};
use carrick_nt::{Folder, Parameters, Program};

/// The result of the whole trial. It prints its line and ends with 0.
#[test]
fn hello_console_does_what_windows_recorded() {
    alone(|| {
        let machine = machine(2);
        let receipt = recorded("hello_console");
        let hello = Program::new(&HELLO_CONSOLE.read()).expect("it can start");
        let told = Parameters {
            command_line: receipt.execution.command.join(" "),
            ..Parameters::default()
        };
        for _ in 0..20 {
            as_on_windows(
                &machine,
                &HELLO_CONSOLE,
                (&hello, &told),
                &receipt,
                How::Exited,
                ALL_OF_THEM,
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
        let echo = Program::new(&ECHO_CMDLINE_ENV.read()).expect("it can start");
        let told = Parameters {
            command_line: r"C:\app\echo_cmdline_env.exe arg1 arg2".into(),
            environment: vec![("CARRICK_TEST".into(), "differential_witness".into())],
            ..Parameters::default()
        };
        as_on_windows(
            &machine,
            &ECHO_CMDLINE_ENV,
            (&echo, &told),
            &receipt,
            How::Exited,
            ALL_OF_THEM,
        );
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
/// Returning 7 from the entry point gives 0 on real Windows Server 2025, after up to two and a half minutes. Here it's 7, and at once. The README
/// has more about that.
#[test]
fn an_entry_point_returns_as_on_windows() {
    as_recorded(&RETURNS, How::Exited)
}
/// What a Go program asks beside all that: its whole environment, a line for a console, the flags for reports, what the CPU can do, a thread's
/// priority, which Windows it is, and libraries by their paths.
#[test]
fn a_go_program_has_the_answers_of_windows() {
    as_recorded_in(
        &MORE_ANSWERS,
        "more_answers",
        How::Exited,
        // The recording says only that there are some, and that each is found by its name.
        &[("ONE", "1"), ("TWO", "a=b")],
    )
}
/// Which names an environment can have, how a program asks for one with too little room, and in which order they are. Its last question is about
/// no name at all, and that ends it.
#[test]
fn an_environment_has_the_rules_of_windows() {
    as_recorded(&ENVIRONMENT_RULES, How::Faulted)
}
/// How a program finds libraries and functions, what each mistake is called, and random bytes.
#[test]
fn libraries_have_the_names_of_windows() {
    as_recorded(&LIBRARY_NAMES, How::Exited)
}
/// What a program with Rust's standard library asks beside all that: texts in UTF-8, the error for each status, and small things.
///
/// Its questions about the libraries of C, which we don't have yet, don't count, and neither does what our `kernelbase` lacks.
#[test]
fn a_rust_program_has_the_answers_of_windows() {
    let counts: Counts = |line| {
        let libraries = [
            "api-ms-win-crt-",
            "vcruntime140.dll:",
            "ucrtbase.dll:",
            "HeapAlloc:",
            "Sleep:",
        ];
        !libraries.iter().any(|name| line.starts_with(name))
    };
    let nothing = Folder::default();
    in_part(&RUST_ASKS, "rust_asks", How::Exited, &[], nothing, counts)
}
/// What the start of Node's program calls, in one program: three ways to make a section, slots with a function, the command line, code pages, a list, hidden pointers, small locks, conditions,
/// work that is done once, numbers for networks, and which library is where.
///
/// On Windows 3 slots are gone already when the program asks how many there are, and each thread has set a value somewhere. We think that its libraries do both. Ours need no slots.
#[test]
fn the_start_of_a_program_goes_as_on_windows() {
    const DIFFER: Exceptions = &[
        ["  its value: 0 error 87", "  its value: 0 error 0"],
        [
            "  so many more: 4078 error 8",
            "  so many more: 4075 error 8",
        ],
        [
            "  another thread's value: 0 error 87",
            "  another thread's value: 0 error 0",
        ],
    ];
    differs(&RUNTIME_CALLS, "runtime_calls", ALL_OF_THEM, DIFFER)
}
/// What libuv asks of a file, a folder, `NUL` and no file at all: the device below it, all that is known of it, and its volume.
#[test]
fn a_handle_says_what_libuv_asks() {
    /// Nobody can write to our files, a file takes as much room as it's long, and the volume says neither when it was made nor that files have numbers of their own.
    const SIZE: [&str; 2] = [
        "attributes 0x1 length 12 on the disk 12 ",
        "attributes 0x20 length 12 on the disk 16 ",
    ];
    const VOLUME: [&str; 2] = [
        "its volume has a time false, the same number true, a name of 0 bytes, and its files have numbers of their own 0\r\n",
        "its volume has a time true, the same number true, a name of 0 bytes, and its files have numbers of their own 1\r\n",
    ];
    const FILES_DIFFER: Exceptions = &[
        SIZE,
        VOLUME,
        [
            "with room for the name: 0xc0000002, it begins with 0x2d2d, the block counts it false\r\n  its last letter is 0x2d2d\r\n",
            "with room for the name: 0x0, it begins with 0x5c, the block counts it true\r\n  its last letter is 0x74\r\n",
        ],
        SIZE,
        VOLUME,
        SIZE,
        VOLUME,
        VOLUME,
        [
            "kernel32 says nothing of it: error 6\r\n",
            "kernel32 says nothing of it: error 1\r\n",
        ],
        // This process has no handle that can be asked, so it's as if there were none.
        ["its device: 0xc0000008 ", "its device: 0xc0000024 "],
        ["all of it: 0xc0000008 ", "all of it: 0xc0000024 "],
        ["its volume: 0xc0000008 ", "its volume: 0xc0000024 "],
    ];
    reads_as_on_windows("", ALL_OF_THEM, FILES_DIFFER)
}
/// How much memory a program has, and what it has read and written, as libuv asks.
#[test]
fn a_program_hears_what_it_uses() {
    // Our kernel has no two pools, and a newer structure with two more numbers isn't written.
    const MEMORY_DIFFERS: Exceptions = &[
        ["the kernel's own false false", "the kernel's own true true"],
        ["the kernel's own false false", "the kernel's own true true"],
        ["its length 80", "its length 96"],
        ["the kernel's own false false", "the kernel's own true true"],
    ];
    reads_as_on_windows("memory", ALL_OF_THEM, MEMORY_DIFFERS)
}
/// The time zone and the country, as ICU asks for a date.
#[test]
fn a_program_hears_where_it_is() {
    /// A machine of ours is on UTC, its zone has no summer, and it knows no country by its number.
    const ZONE_DIFFERS: Exceptions = &[
        ["the time zone: 0 ", "the time zone: 1 "],
        [
            "  0 minutes, `UTC`, 0 minutes more, ends [0, 0, 0, 0, 0, 0, 0, 0]\r\n  in summer `UTC`, 0 minutes more, begins [0, 0, 0, 0, 0, 0, 0, 0]\r\n  its key `UTC`",
            "  480 minutes, `Pacific Standard Time`, 0 minutes more, ends [0, 11, 0, 1, 2, 0, 0, 0]\r\n  in summer `Pacific Daylight Time`, -60 minutes more, begins [0, 3, 0, 2, 2, 0, 0, 0]\r\n  its key `Pacific Standard Time`",
        ],
        [": 0 error 87 `--------`\r\n", ": 3 error 777 `US`\r\n"],
    ];
    reads_as_on_windows("zone", ALL_OF_THEM, ZONE_DIFFERS)
}
/// It uses both kinds of provider after it has given them back.
#[test]
fn a_provider_that_is_gone_is_nobodys() {
    alone(|| {
        let machine = machine(1);
        let its = run(&machine, with_a_word(&NODE_PRINTS, "gone"));
        let theirs = recorded("node_prints-gone").execution;
        assert_eq!(
            String::from_utf8(its.stdout.bytes).expect("a text"),
            theirs.stdout_raw
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// A handle's mark, before and after somebody changes it, and that of a copy.
#[test]
fn which_handles_are_marked_is_as_on_windows() {
    as_recorded(&PIPE_HANDLES, How::Exited)
}
/// Where Windows' own libraries lie. In the image of the recording some are in a folder of their own, and each path is written as somebody has asked for it. Here all are in one folder that has
/// one name: that's the difference on purpose, and `docs/windows.md` names it.
#[test]
fn a_library_has_a_path() {
    const ONE_FOLDER: Exceptions = &[
        [
            r"ntdll.dll: 29 error 0, [C:\Windows\System32\",
            r"ntdll.dll: 29 error 0, [C:\Windows\SYSTEM32\",
        ],
        [
            r"kernel32.dll: 32 error 0, [C:\Windows\System32\",
            r"kernel32.dll: 43 error 0, [C:\Windows\SYSTEM32\forwarders\",
        ],
        [
            r"advapi32.dll: 32 error 0, [C:\Windows\System32\",
            r"advapi32.dll: 43 error 0, [C:\Windows\SYSTEM32\forwarders\",
        ],
        [
            r"asked for: 29 error 0, [C:\Windows\System32\winmm.dll?",
            r"asked for: 40 error 0, [C:\Windows\SYSTEM32\forwarders\WINMM.DLL?",
        ],
        [
            r"29 error 0, [C:\Windows\System32\",
            r"29 error 0, [C:\Windows\SYSTEM32\",
        ],
        [
            r"29 error 122, [C:\Windows\System32\",
            r"29 error 122, [C:\Windows\SYSTEM32\",
        ],
    ];
    of_processors("p", "the program itself", None, ONE_FOLDER)
}
/// What a new program finds of its `STARTUPINFOW`: a block of any length, every number and every flag as its maker has given them, and its own file as the title.
///
/// Where a block lies is no promise: on Windows it's right behind something else, and here at a multiple of 8. So nobody compares that. What else differs is in `docs/windows.md`.
#[test]
fn a_new_program_finds_its_start_information_as_on_windows() {
    const HAS_ITS_OWN: &str = "the one that was given no, the program's file yes\r\n";
    alone(|| {
        let theirs = recorded("start_info").execution.stdout_raw;
        let (before, word) = theirs
            .split_once("a word in lpReserved:\r\n")
            .expect("the last question");
        assert!(word.contains("the one that was given yes"), "{word}");
        let theirs = format!("{before}a word in lpReserved:\r\n  it doesn't start, error 1\r\n");
        let theirs = but_for(
            theirs.as_bytes(),
            &[
                [
                    "no handle goes along:\r\n  it doesn't start, error 1\r\n",
                    "no handle goes along:\r\n  it ends with 0x2801\r\n",
                ],
                ["\r\na title:\r\n", "\r\na title:\r\n"],
                [
                    HAS_ITS_OWN,
                    "the one that was given yes, the program's file no\r\n",
                ],
            ],
        );
        let machine = machine(1);
        let its = run(&machine, with_a_word(&START_INFO, ""));
        let but_the_place = |all: Vec<u8>| {
            let all = String::from_utf8(all).expect("a text");
            all.replace("at a multiple of 8 yes", "somewhere")
                .replace("at a multiple of 8 no", "somewhere")
        };
        assert_eq!(but_the_place(its.stdout.bytes), but_the_place(theirs));
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
#[test]
fn a_programs_file_is_found_and_named_as_on_windows() {
    alone(|| {
        let machine = machine(1);
        let the_question = |text: &str| {
            let its = text
                .lines()
                .skip_while(|line| !line.starts_with("NeedCurrentDirectory"));
            let its = its.take_while(|line| !line.starts_with("the name of"));
            its.flat_map(|line| [line, "\n"]).collect()
        };
        let [ours, theirs] = child_ends(&machine, "n", the_question);
        assert_eq!(theirs.lines().count(), 24, "nothing is compared");
        assert_eq!(ours, theirs, "where a program is looked for");

        let [ours, theirs] = child_ends(&machine, "n", |text| {
            between(text, "the name of", "called once")
        });
        assert_eq!(theirs.lines().count(), 6, "nothing is compared");
        assert_eq!(ours, theirs, "what a program's file is called");
        let [ours, theirs] = child_ends(&machine, "x", |text| {
            let its = text.lines().filter(|line| line.contains("BaseNameW for"));
            its.flat_map(|line| [line, "\n"]).collect()
        });
        assert_eq!(theirs.lines().count(), 2, "nothing is compared");
        assert_eq!(ours, theirs, "no room, and nobody");
        nothing_is_left(machine);
    })
}

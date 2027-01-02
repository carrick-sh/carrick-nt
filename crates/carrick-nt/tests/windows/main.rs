//! Our programs do on carrick what real Windows recorded. No file of Microsoft's has a part in that: `ntdll` and `kernel32` are ours.
//!
//! Here is how a program is run and compared. The tests are in a module for each area, and each has imports of its own.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod answers;
mod children;
#[path = "../common/mod.rs"]
mod common;
mod ends;
mod exceptions;
mod files;
mod memory;
mod operations;
mod pipes;
mod slots;
mod sockets;
mod starts;
mod threads;
use carrick::{How, LaunchSpec, Machine};
use carrick_conformance_nt::comparator::{ExecutionObservation, ReceiptComparator};
use carrick_conformance_nt::programs::{
    CHILD_ENDS, Kept, NAMED_PIPES, NODE_AGAIN, NODE_CPUS, NODE_PIPES, NODE_READS, NODE_SPENDS,
    PIPE_OPERATIONS, root,
};
use carrick_conformance_nt::receipt::OracleReceipt;
use carrick_nt::{Folder, IfMissing, Parameters, Program};
use common::{alone, machine, nothing_is_left, run};

fn recorded(name: &str) -> OracleReceipt {
    let file = root().join("tests/oracle/receipts").join(name);
    OracleReceipt::from_file(file.with_extension("json")).expect("what Windows did")
}
/// Lines that `docs/windows.md` names: what our kernel says, and what Windows recorded.
const DIFFERENT_ON_PURPOSE: &[[&str; 2]] = &[
    // Windows' own libraries have left something there, before the thread's first step.
    [
        "  it begins with the last error 0x0\r\n",
        "  it begins with the last error 0x32\r\n",
    ],
    // Null is no handle here either. For Windows it may be the console of whoever started the program.
    [
        "the console mode of null: 0 error 6 mode 0xa1\r\n",
        "the console mode of null: 1 error 212 mode 0x7\r\n",
    ],
    // Our kernel doesn't give a program the debug registers.
    [
        "  told after: dr0 is ours: false dr6 0x0 dr7 0x0\r\n",
        "  told after: dr0 is ours: true dr6 0xffff0ff0 dr7 0x401\r\n",
    ],
    // The CPU has nothing in these registers here.
    [
        "the data segments: ds 0x0 es 0x0 fs 0x0 gs 0x0\r\n",
        "the data segments: ds 0x2b es 0x2b fs 0x53 gs 0x2b\r\n",
    ],
    [
        "  segments: cs 0x33 ss 0x2b ds 0x0 gs 0x0\r\n",
        "  segments: cs 0x33 ss 0x2b ds 0x2b gs 0x2b\r\n",
    ],
    // All of a stack is there from the beginning.
    [
        "  its lowest page: state 0x1000 protect 0x4\r\n",
        "  its lowest page: state 0x2000 protect 0x0\r\n",
    ],
    // `kernel32` jumps to a function of `ntdll` that has another name.
    [
        "a function that lives in ntdll: two addresses\r\n",
        "a function that lives in ntdll: the same address\r\n",
    ],
    // These libraries and functions aren't written yet.
    [
        "powrprof.dll: is there: false, error 0x7e\r\n",
        "powrprof.dll: is there: true, error 0x0\r\n",
    ],
    // Windows loads the library for the first call. Ours is there, and leaves the last error alone.
    [
        "version 2.2: 0 error 777, version 0x0202 highest 0x0202\r\n",
        "version 2.2: 0 error 0, version 0x0202 highest 0x0202\r\n",
    ],
    [
        "no place for the answer: 10014 error 777\r\n",
        "no place for the answer: 10014 error 0\r\n",
    ],
    [
        "NtCreateWaitCompletionPacket: found: false\r\nNtAssociateWaitCompletionPacket: found: false\r\n",
        "NtCreateWaitCompletionPacket: found: true\r\nNtAssociateWaitCompletionPacket: found: true\r\n",
    ],
    [
        "NtCancelWaitCompletionPacket: found: false\r\n",
        "NtCancelWaitCompletionPacket: found: true\r\n",
    ],
    // All of our libraries are there from the beginning.
    [
        "bcryptprimitives.dll by its whole path: is there: true error 777\r\n",
        "bcryptprimitives.dll by its whole path: is there: false error 126\r\n",
    ],
    // Nobody can make, change or delete a file. So each has the mark of one that is only for reading, and no other.
    [
        "make a file: there false, error 80\r\nread what is open for writing: 0 error 6 ",
        "make a file: there true, error 0\r\nread what is open for writing: 0 error 5 ",
    ],
    [
        "  its attributes: 0x1 error 777, and with more 1 error 777 attributes 0x1 length 12\r\n",
        "  its attributes: 0x20 error 777, and with more 1 error 777 attributes 0x20 length 12\r\n",
    ],
    [
        "  all of it: 1 error 777 attributes 0x1 length 12 ",
        "  all of it: 1 error 777 attributes 0x20 length 12 ",
    ],
    [
        "  basic: 1 attributes 0x1, ",
        "  basic: 1 attributes 0x20, ",
    ],
    [
        "  tag: 1 attributes 0x1 tag 0x0\r\n",
        "  tag: 1 attributes 0x20 tag 0x0\r\n",
    ],
    ["the folder goes: 0\r\n", "the folder goes: 1\r\n"],
    // The drive is a folder like others.
    [
        "the drive: 0x10 error 777, and with more 1 error 777 attributes 0x10 length 0\r\n",
        "the drive: 0x16 error 777, and with more 1 error 777 attributes 0x16 length 4096\r\n",
    ],
];
/// Our line, and the recorded one, in the order in which the program writes them. `docs/windows.md` has the reason for each.
type Exceptions = &'static [[&'static str; 2]];
/// What Windows wrote, with these lines as we write them. Each must be there, and behind the one before it.
fn but_for(theirs: &[u8], exceptions: Exceptions) -> Vec<u8> {
    let mut rest = std::str::from_utf8(theirs).expect("a text");
    let mut all = String::new();
    for [ours, its] in exceptions {
        let (before, after) = rest.split_once(its).expect(its);
        all.push_str(before);
        all.push_str(ours);
        rest = after
    }
    all.push_str(rest);
    all.into_bytes()
}
/// Our code, and the recorded one, which `docs/windows.md` names. Here the last thread is always the program's.
const ENDS_DIFFERENTLY: &[(&str, [i32; 2])] = &[
    ("one_at_a_time-leaves", [5, 9]),
    ("returns", [7, 0]),
    ("thread_rules-alone", [3, 0]),
    ("thread_rules-last", [5, 0]),
];
/// Only this very line changes. If ours says something else one day, the comparison fails.
fn in_the_words_of_windows(output: Vec<u8>, ours: &str, theirs: &str) -> Vec<u8> {
    match String::from_utf8(output) {
        Ok(text) => text.replace(ours, theirs).into_bytes(),
        Err(why) => why.into_bytes(),
    }
}
/// Which of a program's questions count, by the line with which each begins. The lines that belong to it begin with two spaces.
type Counts = fn(&str) -> bool;
const ALL_OF_THEM: Counts = |_| true;
fn those_that_count(output: Vec<u8>, counts: Counts) -> Vec<u8> {
    let mut it_does = true;
    let lines = output.split_inclusive(|byte| *byte == b'\n');
    let some = lines.filter(|line| {
        if !line.starts_with(b"  ") {
            it_does = counts(&String::from_utf8_lossy(line))
        }
        it_does
    });
    some.flatten().copied().collect()
}
/// Runs it as it was recorded, and compares its output, its error output and its exit code with that.
///
/// Whether it's also the same file, `carrick-conformance-nt` checks in `the_recorded_program_is_the_one_we_keep`.
fn as_on_windows(
    machine: &Machine,
    what: &Kept,
    (program, told): (&Program, &Parameters),
    receipt: &OracleReceipt,
    how: How,
    counts: Counts,
) {
    let what_it_is = program.launch(told).expect("it can start");
    let output = run(machine, what_it_is);
    assert_eq!(output.end.how, how, "{}: {:?}", what.file, output.end);
    // The recording has a signed number, and the program 32 bits.
    let code = output.end.code.cast_signed();
    let mut stdout = output.stdout.bytes;
    for [ours, theirs] in DIFFERENT_ON_PURPOSE {
        stdout = in_the_words_of_windows(stdout, ours, theirs)
    }
    let its = receipt.decode_stdout().expect("what Windows wrote");
    let theirs = those_that_count(its.clone(), counts);
    assert_eq!(its.is_empty(), theirs.is_empty(), "nothing is compared");
    let mut receipt = receipt.clone();
    receipt.writes(&theirs);
    let ours = those_that_count(stdout, counts);
    let did = ExecutionObservation::new(code, ours, output.stderr.bytes);
    if let Err(why) = ReceiptComparator::assert_matches(&receipt, &did) {
        panic!("{} isn't as on Windows: {why}", what.file)
    }
}
/// A program that needs no words.
fn as_recorded(what: &'static Kept, how: How) {
    as_recorded_with(what, what.file.trim_end_matches(".exe"), how)
}
fn as_recorded_with(what: &'static Kept, name: &'static str, how: How) {
    as_recorded_in(what, name, how, &[])
}
/// With these variables.
fn as_recorded_in(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
) {
    as_recorded_among(what, name, how, variables, Folder::default())
}
/// And with these files.
fn as_recorded_among(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
) {
    in_part(what, name, how, variables, files, ALL_OF_THEM)
}
/// And only some of its questions.
fn in_part(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
    counts: Counts,
) {
    in_part_but_for(what, name, how, variables, files, counts, &[])
}
/// And these lines are others here.
fn in_part_but_for(
    what: &'static Kept,
    name: &'static str,
    how: How,
    variables: &'static [(&str, &str)],
    files: Folder,
    counts: Counts,
    exceptions: Exceptions,
) {
    in_part_on(1, what, (name, how), (variables, files), counts, exceptions)
}
/// On a machine with so many CPUs.
fn in_part_on(
    cpus: u32,
    what: &'static Kept,
    (name, how): (&'static str, How),
    (variables, mut files): (&'static [(&str, &str)], Folder),
    counts: Counts,
    exceptions: Exceptions,
) {
    alone(move || {
        let mut receipt = recorded(name);
        let its = receipt.decode_stdout().expect("what Windows wrote");
        receipt.writes(&but_for(&its, exceptions));
        for &(other, [ours, theirs]) in ENDS_DIFFERENTLY {
            if name == other {
                assert_eq!(receipt.execution.exit_code, theirs);
                receipt.execution.exit_code = ours;
            }
        }
        let machine = machine(cpus);
        // Some start themselves once more.
        let itself = files.file(&format!("app/{}", what.file), what.read());
        itself.expect("nobody else is called so");
        let program = Program::with_files(&what.read(), &files).expect("it can start");
        let told = Parameters {
            path: format!(r"C:\app\{}", what.file),
            command_line: receipt.execution.command.join(" "),
            environment: variables
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            ..Parameters::default()
        };
        as_on_windows(&machine, what, (&program, &told), &receipt, how, counts);
        nothing_is_left(machine);
    })
}
/// It has no files and no variables, and ends by itself.
fn differs(what: &'static Kept, name: &'static str, counts: Counts, exceptions: Exceptions) {
    let files = Folder::default();
    in_part_but_for(what, name, How::Exited, &[], files, counts, exceptions)
}
/// What `left_behind.exe` or `left_to_run.exe` writes on Windows with a word, up to its end. The recording is of a program that starts it and says at last how that went, and nobody has written `CreateProcessW`.
fn until_it_ends(name: &str, how_it_went: &str) -> String {
    let theirs = recorded(name).execution.stdout_raw;
    let Some((until_then, "\r\n")) = theirs.rsplit_once(how_it_went) else {
        panic!("Windows doesn't say {how_it_went}")
    };
    until_then.to_string()
}
const GOES_ON_FOR_GOOD: &str = "it still goes on after ten seconds, and is ended from outside";
fn with_a_word(what: &'static Kept, word: &str) -> LaunchSpec {
    with_a_word_and(what.file, what.read(), word, Folder::default())
}
/// The same for a file with this name, beside these others. What is in `temp` lies in its folder for temporary files.
fn with_a_word_and(name: &str, file: Vec<u8>, word: &str, mut files: Folder) -> LaunchSpec {
    let path = format!(r"C:\{name}");
    files.file(name, file).expect("a name");
    let program = Program::from_files_if_missing(&path, &files, IfMissing::EndsWhenCalled);
    let program = program.expect("it can start");
    let told = Parameters {
        path,
        command_line: format!("{name} {word}"),
        environment: ["TEMP", "TMP"]
            .map(|name| (name.into(), r"C:\temp".into()))
            .into(),
        ..Parameters::default()
    };
    program.launch(&told).expect("it can start")
}
/// The program's question about a console's title needs two functions that nobody has here. With another word it never calls them.
fn spends_as_on_windows(name: &'static str, exceptions: Exceptions) {
    alone(move || {
        let mut files = Folder::default();
        // It makes this one itself on Windows, and only if it's asked about paths.
        let path = "temp/carrick_node_spends/Some Folder/A File.txt";
        files.file(path, b"".as_slice()).expect("a name");
        let receipt = recorded(name);
        let word = receipt.execution.command[1..].join(" ");
        let what = with_a_word_and(NODE_SPENDS.file, NODE_SPENDS.read(), &word, files);
        let machine = machine(1);
        let its = run(&machine, what);
        let theirs = but_for(receipt.execution.stdout_raw.as_bytes(), exceptions);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(
            text(its.stdout.bytes),
            text(theirs),
            "it isn't as on Windows"
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// `node_reads.exe` makes its files itself on Windows. Here they are there already.
fn reads_as_on_windows(word: &'static str, counts: Counts, exceptions: Exceptions) {
    alone(move || {
        let recording = match word {
            "" => "node_reads".into(),
            word => format!("node_reads-{word}"),
        };
        let theirs = recorded(&recording).execution.stdout_raw;
        let theirs = those_that_count(but_for(theirs.as_bytes(), exceptions), counts);
        let mut files = Folder::default();
        let folder = r"temp\carrick_node_reads";
        let some: [(_, &[u8]); 4] = [
            ("hello.txt", b"twelve bytes"),
            (r"folder\a.txt", b"one"),
            (r"folder\Bee.txt", b""),
            (r"folder\some longer name.md", b"0123456789"),
        ];
        for (name, bytes) in some {
            let path = format!(r"{folder}\{name}");
            files.file(&path, bytes).expect("a name")
        }
        let empty = format!(r"{folder}\folder\empty");
        files.folder(&empty).expect("a name");
        let machine = machine(1);
        let program = Program::with_files(&NODE_READS.read(), &files).expect("it can start");
        let told = Parameters {
            command_line: format!("node_reads.exe {word}"),
            environment: [("TMP".into(), r"C:\temp".into())].into(),
            ..Parameters::default()
        };
        let its = run(&machine, program.launch(&told).expect("it can start"));
        let ours = those_that_count(its.stdout.bytes, counts);
        let text = |its| String::from_utf8(its).expect("a text");
        assert_eq!(text(ours), text(theirs), "it isn't as on Windows");
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// The parts of [`MEMORY_LIMITS`] in its order: the letter that asks for one alone, and how its first line begins. **Nobody compares the last one:** a limit of a job on memory isn't written, and a program
/// hears that.
const ABOUT_MEMORY_LIMITS: [(&str, &str); 3] = [
    ("m", "reserve 16 TiB"),
    ("n", "the name \"\""),
    ("j", "a job with 256 MiB for each program"),
];
/// What `node_cpus` says of one part: the letter that asks for it alone, and how the first line of the next part begins, but for the last one.
fn of_processors(letter: &'static str, begins: &str, ends: Option<&str>, exceptions: Exceptions) {
    let theirs = recorded("node_cpus").execution.stdout_raw;
    let from = theirs.find(begins).expect(begins);
    let to = ends.map_or(theirs.len(), |ends| theirs.find(ends).expect(ends));
    let theirs = but_for(&theirs.as_bytes()[from..to], exceptions);
    // The program wants to see more than one processor.
    alone(|| says_so_on(2, &NODE_CPUS, letter, theirs))
}
/// A program that names functions which we don't have, and calls none of them. It writes this, and ends with 0.
fn says_all_of(what: &'static Kept, theirs: Vec<u8>) {
    says_so_with(what, "", theirs)
}
/// The same with a word for the program.
fn says_so_with(what: &'static Kept, word: &str, theirs: Vec<u8>) {
    says_so_on(1, what, word, theirs)
}
/// The same on a machine with so many processors.
fn says_so_on(cpus: u32, what: &'static Kept, word: &str, theirs: Vec<u8>) {
    let machine = machine(cpus);
    let its = run(&machine, with_a_word(what, word));
    let text = |its| String::from_utf8(its).expect("a text");
    let (ours, theirs) = (text(its.stdout.bytes), text(theirs));
    assert_eq!(ours, theirs, "it isn't as on Windows");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
    nothing_is_left(machine);
}
/// The parts of `named_pipes` in its order: the letter that asks for one alone, and how its first line begins.
const ABOUT_NAMED_PIPES: [(&str, &str); 6] = [
    ("m", "a pipe for a child, the only one of its name"),
    ("c", "nobody has made it"),
    ("w", "the server waits, and nobody has come"),
    ("s", "a server, and nobody has come"),
    ("n", "the same name in other letters"),
    ("h", "a child starts"),
];
/// The same for `pipe_operations`.
const ABOUT_OPERATIONS: [(&str, &str); 7] = [
    ("r", "5 bytes are written, and they fit in"),
    ("w", "a write of 65536 bytes"),
    ("c", "nothing waits, and all are cancelled"),
    (
        "g",
        "a read waits: 0 error 997 count 0\r\n  and one of 0 bytes",
    ),
    ("p", "a handle a second time"),
    ("e", "a child reads and writes 100000, part 1"),
    ("f", "nothing is there, and it's flushed"),
];
/// Packets that are there together have no order that somebody promises. So their lines are put in order on both sides, and nothing else is moved.
fn with_packets_in_order(text: &str) -> String {
    const A_PACKET: &str = "    the record of number ";
    let mut lines: Vec<_> = text.split_inclusive('\n').collect();
    for together in lines.chunk_by_mut(|a, b| a.starts_with(A_PACKET) && b.starts_with(A_PACKET)) {
        together.sort_unstable()
    }
    lines.concat()
}
/// **Who was faster doesn't count.** `pipe_operations` counts a thousand reads that end beside it, and doesn't wait for them. On Windows all were over by then, and here it may be fewer. So of that
/// line only this is held: no fewer have the byte of their place than are over. It's no more than that, because three of them want a 0, which was there before. `reads_in_line` waits for the
/// end, and looks at each read that is over.
fn with_all_reads_over(ours: &str) -> String {
    const ALL: &str = "1000, and have the byte of their place 1000\r\n";
    let Some((before, line)) = ours.split_once("    so many reads are over ") else {
        return ours.into();
    };
    let (line, behind) = line.split_once("\r\n").expect("a whole line");
    let (over, right) = (line.split_once(", and have the byte of their place ")).expect("both");
    let [over, right] = [over, right].map(|its| its.parse::<u32>().expect("a number"));
    assert!(
        over <= right && right <= 1000,
        "more are over than have their byte: {line}"
    );
    format!("{before}    so many reads are over {ALL}{behind}")
}
fn operations_go_on_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("pipe_operations", &ABOUT_OPERATIONS, letter);
        let theirs = but_for(with_packets_in_order(&theirs).as_bytes(), exceptions);
        let machine = machine(1);
        let its = run(&machine, with_a_word(&PIPE_OPERATIONS, letter));
        let ours = String::from_utf8(its.stdout.bytes).expect("a text");
        let theirs = String::from_utf8(theirs).expect("a text");
        assert_eq!(
            with_all_reads_over(&with_packets_in_order(&ours)),
            theirs,
            "it isn't as on Windows"
        );
        assert_eq!((its.end.how, its.end.code), (How::Exited, 0));
        nothing_is_left(machine);
    })
}
/// One part of a recording: from its first line up to that of the next part.
fn part_of(name: &str, parts: &[(&str, &str)], letter: &str) -> String {
    let theirs = recorded(name).execution.stdout_raw;
    let nth = parts.iter().position(|(its, _)| *its == letter);
    let nth = nth.expect("a letter");
    // Each part begins behind the one before it.
    let begins = |upto: usize| {
        (parts[1..=upto].iter()).fold(0, |from, (_, begins)| {
            let at = theirs[from..].find(&format!("\n{begins}"));
            from + at.expect(begins) + 1
        })
    };
    let end = if nth + 1 < parts.len() {
        begins(nth + 1)
    } else {
        theirs.len()
    };
    theirs[begins(nth)..end].to_string()
}
fn pipes_are_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("named_pipes", &ABOUT_NAMED_PIPES, letter);
        says_so_with(&NAMED_PIPES, letter, but_for(theirs.as_bytes(), exceptions))
    })
}
/// The part of `child_ends.exe` with this letter, as far as `which` takes it. It also starts itself.
fn child_ends(machine: &Machine, letter: &str, which: fn(&str) -> String) -> [String; 2] {
    let its = run(machine, with_a_word(&CHILD_ENDS, letter));
    let ours = String::from_utf8(its.stdout.bytes).expect("a text");
    let theirs = recorded("child_ends").decode_stdout();
    let theirs = String::from_utf8(theirs.expect("what Windows wrote")).expect("a text");
    [ours, theirs].map(|text| which(&text))
}
/// The lines from the one that begins with `from` up to the one that begins with `to`.
fn between(text: &str, from: &str, to: &str) -> String {
    let its = text.lines().skip_while(|line| !line.starts_with(from));
    let its = its.take_while(|line| !line.starts_with(to));
    its.flat_map(|line| [line, "\n"]).collect()
}
/// The parts of `node_pipes` in its order. The one with `b` isn't compared: a question doesn't stand behind a read here (`docs/windows.md`).
const ABOUT_NODES_PIPES: [(&str, &str); 6] = [
    ("q", "an item, no flag"),
    ("c", "a read of 0 bytes, a child's side"),
    ("f", "a flush, a child's side"),
    ("s", "the child reads, and nobody has come"),
    ("b", "beside a read of 0 bytes"),
    ("x", "each by a program of its own"),
];
/// One part of `node_pipes.exe`, what Windows says there, and only the lines that `which` takes.
fn node_pipes(machine: &Machine, letter: &str, which: fn(&str) -> String) -> [String; 2] {
    let its = run(machine, with_a_word(&NODE_PIPES, letter));
    let ours = String::from_utf8(its.stdout.bytes).expect("a text");
    assert_eq!((its.end.how, its.end.code), (How::Exited, 0), "{ours}");
    let theirs = part_of("node_pipes", &ABOUT_NODES_PIPES, letter);
    [ours, theirs].map(|text| which(&text))
}
/// What each part of [`NODE_AGAIN`] is about, and how it begins.
const ABOUT_NODE_AGAIN: [(&str, &str); 4] = [
    ("c", "code page 0, and"),
    ("w", "in English, error 0"),
    ("p", "itself by its number"),
    ("m", "a name that nobody has"),
];
fn node_goes_on_as_on_windows(letter: &'static str, exceptions: Exceptions) {
    alone(move || {
        let theirs = part_of("node_again", &ABOUT_NODE_AGAIN, letter);
        says_so_with(&NODE_AGAIN, letter, but_for(theirs.as_bytes(), exceptions))
    })
}

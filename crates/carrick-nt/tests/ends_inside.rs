//! Who still hears of anything if a function that hears of a thread or of the program ends one of them, or fails: the questions of `ends_inside.exe` and of
//! `fails_inside.exe`, with the same small files, against what real Windows said.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
mod told;
use carrick::Machine;
use carrick_conformance_nt::{programs::root, receipt::OracleReceipt};
use carrick_nt::{Folder, Parameters, Program};
use common::*;
use told::{
    Code, Damage,
    Ends::{self, TheProgram, TheThread},
    Made, OFFERS, PROGRAM,
    Plan::{self, FailsOnce, Nothing, Returns, When},
    Whose::{self, EntryPoint, Function},
};

/// One line, as a file here writes it: `a entry 0 third 1 00000008`.
struct Heard<'a> {
    letter: &'a str,
    what: &'a str,
    reason: &'a str,
    third: &'a str,
    thread: &'a str,
}
impl Heard<'_> {
    fn of(line: &str) -> Heard<'_> {
        assert_eq!(line.len(), 26, "{line}");
        Heard {
            letter: &line[..1],
            what: &line[2..7],
            reason: &line[8..9],
            third: &line[16..17],
            thread: &line[18..],
        }
    }
    /// As `ends_inside.exe` writes it.
    fn says(&self, who: &str) -> String {
        match self.what {
            "ends " => {
                let is_over = self.third == "0";
                format!("  the program: ends, and its thread is over: {is_over}\r\n")
            }
            "begin" | "runs " => format!("  the program: {}\r\n", self.what),
            _ => {
                let (letter, what, reason, third) =
                    (self.letter, self.what, self.reason, self.third);
                format!("  {letter} {what} {reason} third {third}{who}\r\n")
            }
        }
    }
}
/// How it ended, and what it wrote. Here a program has no threads but its own.
fn ends(machine: &Machine, question: &str, all: &[Made]) -> (u32, String) {
    let mut files = Folder::default();
    for its in all {
        let path = format!("app/{}", its.name);
        files.file(&path, its.file()).expect("a name")
    }
    const AT: &str = r"C:\app\p.exe";
    let program = Program::from_files(AT, &files).unwrap_or_else(|why| panic!("{question}: {why}"));
    let told = Parameters {
        path: AT.into(),
        ..Parameters::default()
    };
    let its = run(machine, program.launch(&told).expect("it can start"));
    let text = String::from_utf8(its.stdout.bytes).expect("letters");
    (its.end.code, text)
}
fn made(name: &str, letter: char, names: &[&str], plan: Plan) -> Made {
    Made {
        code: Code::EndsInside,
        name: name.into(),
        letter,
        names: names.iter().map(|its| ((*its).into(), OFFERS)).collect(),
        plan,
        has_tls: true,
        damage: Damage::None,
    }
}
const A: &str = "carrick_a.dll";
const B: &str = "carrick_b.dll";
fn a(plan: Plan) -> Made {
    made(A, 'a', &[], plan)
}
fn b(plan: Plan) -> Made {
    made(B, 'b', &[], plan)
}
const PROGRAM_ENDS: u32 = 0;
const PROGRAM_BEGINS: u32 = 1;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;
type Question = (&'static str, Vec<Made>);
/// This word has no recording: Windows has two answers (`docs/windows.md`). This is the one if the program's own thread is the last.
const RETURNS: &str = "returns";
const IF_IT_ENDS: [&str; 2] = [
    "the program returns, and its library has only an entry point\r
  a entry 1 third 1, the first thread\r
  p tls   1 third 0, the first thread\r
  the program: begin\r
  a entry 3 third 0, the first thread\r
  p tls   3 third 0, the first thread\r
  a entry 0 third 1, the first thread\r
  a wait 0x0, and it ends with 8\r
",
    "the program returns, and its library has a list too\r
  a tls   1 third 0, the first thread\r
  a entry 1 third 1, the first thread\r
  p tls   1 third 0, the first thread\r
  the program: begin\r
  a tls   3 third 0, the first thread\r
  a entry 3 third 0, the first thread\r
  p tls   3 third 0, the first thread\r
  a entry 0 third 1, the first thread\r
  a wait 0x0, and it ends with 8\r
",
];
/// Each word of `ends_inside.exe`, with its questions in the order of the program.
fn questions() -> [(&'static str, Vec<Question>); 4] {
    let with_one = |plan| made(PROGRAM, 'p', &[A], plan);
    let with_two = |plan| made(PROGRAM, 'p', &[A, B], plan);
    let only_an_entry = Made {
        has_tls: false,
        ..a(Nothing)
    };
    let ends = |whose: Whose, what: Ends| When(PROGRAM_BEGINS, whose, what);
    let leaves = |reason: u32, whose: Whose| When(reason, whose, TheThread);
    [
        (
            RETURNS,
            vec![
                (
                    "the program returns, and its library has only an entry point",
                    vec![with_one(Returns), only_an_entry],
                ),
                (
                    "the program returns, and its library has a list too",
                    vec![with_one(Returns), a(Nothing)],
                ),
            ],
        ),
        (
            "ends_inside.json",
            vec![
                (
                    "the first library's function ends the program as it starts",
                    vec![with_two(Nothing), a(ends(Function, TheProgram)), b(Nothing)],
                ),
                (
                    "the first library's entry point",
                    vec![
                        with_two(Nothing),
                        a(ends(EntryPoint, TheProgram)),
                        b(Nothing),
                    ],
                ),
                (
                    "the second library's function",
                    vec![with_two(Nothing), a(Nothing), b(ends(Function, TheProgram))],
                ),
                (
                    "the second library's entry point",
                    vec![
                        with_two(Nothing),
                        a(Nothing),
                        b(ends(EntryPoint, TheProgram)),
                    ],
                ),
                (
                    "the program's own function",
                    vec![with_two(ends(Function, TheProgram)), a(Nothing), b(Nothing)],
                ),
            ],
        ),
        (
            "ends_inside-begins.json",
            vec![
                (
                    "the library's function ends a thread as it begins",
                    vec![with_one(Nothing), a(leaves(THREAD_BEGINS, Function))],
                ),
                (
                    "the library's entry point",
                    vec![with_one(Nothing), a(leaves(THREAD_BEGINS, EntryPoint))],
                ),
                (
                    "the program's own function",
                    vec![with_one(leaves(THREAD_BEGINS, Function)), a(Nothing)],
                ),
            ],
        ),
        (
            "ends_inside-ends.json",
            vec![
                (
                    "the library's function ends a thread as it ends",
                    vec![with_one(Nothing), a(leaves(THREAD_ENDS, Function))],
                ),
                (
                    "the library's entry point",
                    vec![with_one(Nothing), a(leaves(THREAD_ENDS, EntryPoint))],
                ),
                (
                    "the program's own function",
                    vec![with_one(leaves(THREAD_ENDS, Function)), a(Nothing)],
                ),
            ],
        ),
    ]
}
/// The recording, question by question. Each begins with a line without spaces before it.
fn on_windows(name: &str) -> Vec<String> {
    let file = root().join("tests/oracle/receipts").join(name);
    let its = OracleReceipt::from_file(file).expect("a recording");
    let mut all: Vec<String> = Vec::new();
    for line in its.execution.stdout_raw.split_inclusive('\n') {
        match all.last_mut() {
            Some(last) if line.starts_with("  ") => *last += line,
            _ => all.push(line.into()),
        }
    }
    all
}
/// Asks all of them here, and compares each with the recording.
fn compares(name: &str, ours: &[String]) {
    println!("{}", ours.concat());
    let mut wrong = String::new();
    let windows = if name == RETURNS {
        IF_IT_ENDS.map(String::from).into()
    } else {
        on_windows(name)
    };
    assert_eq!(ours.len(), windows.len(), "it asked something else");
    for (ours, windows) in ours.iter().zip(&windows) {
        if ours != windows {
            wrong += &format!("ours:\n{ours}windows:\n{windows}")
        }
    }
    assert!(wrong.is_empty(), "Windows says something else\n{wrong}");
}
/// The one difference is on purpose (`docs/windows.md`): on Windows a function that ends its own thread keeps the turn for good, and the program stands still at its end. Here the thread's
/// end gives it on. So the program's end is told, and it ends.
const STANDS_STILL: &str = "  a wait 0x102, and it ends with 259\r\n";
const GOES_ON: &str = "  a tls   0 third 0, the first thread\r
  a entry 0 third 1, the first thread\r
  p tls   0 third 0, the first thread\r
  a wait 0x0, and it ends with 7\r
";
#[test]
fn whoever_ends_something_inside_a_function_does_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let ask = |(question, all): &Question| {
            let (code, text) = ends(&machine, question, all);
            format!(
                "{question}\r\n{}  a wait 0x0, and it ends with {code}\r\n",
                tells(&text)
            )
        };
        let ours = questions().map(|(name, all)| {
            let gives_on = ["ends_inside-begins.json", "ends_inside-ends.json"].contains(&name);
            let said = all
                .iter()
                .map(ask)
                .map(|its| match its.strip_suffix(GOES_ON) {
                    Some(before) if gives_on => format!("{before}{STANDS_STILL}"),
                    Some(_) | None => its,
                });
            (name, said.collect::<Vec<_>>())
        });
        nothing_is_left(machine);
        for (name, ours) in ours {
            compares(name, &ours)
        }
    })
}

/// The lines as both programs write them. In `fails_inside.exe` several files hear of a thread's beginning in no fixed order, so those lines come by letter.
fn tells(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(Heard::of).collect();
    let first = lines.first().map_or("", |line| line.thread);
    let made: Vec<_> = lines.iter().filter(|line| line.what == "makes").collect();
    let who = |line: &Heard| match made.iter().position(|its| its.thread == line.thread) {
        _ if line.thread == first => ", the first thread",
        Some(0) => ", its thread",
        Some(_) => ", its second one",
        None => ", another thread",
    };
    let mut said = String::new();
    let mut begins: Vec<&Heard> = Vec::new();
    for line in &lines {
        if line.reason == "2" {
            begins.push(line);
            continue;
        }
        begins.sort_by_key(|its| its.letter);
        said.extend(begins.drain(..).map(|its| its.says(who(its))));
        if line.what != "makes" {
            said += &line.says(who(line))
        }
    }
    begins.sort_by_key(|its| its.letter);
    said.extend(begins.drain(..).map(|its| its.says(who(its))));
    said
}
#[test]
fn whoever_fails_inside_a_function_does_as_on_windows() {
    let ask = |machine: &Machine, question: &str, first: Plan, second: Plan| {
        let file = |its: Made| Made {
            code: Code::FailsInside,
            ..its
        };
        let program = made(PROGRAM, 'p', &[A, B], Nothing);
        let all = [program, a(first), b(second)].map(file);
        let (code, text) = ends(machine, question, &all);
        // Which of them have heard before is luck there.
        let said = if matches!(first, FailsOnce(THREAD_BEGINS, _)) {
            String::new()
        } else {
            tells(&text)
        };
        format!("{question}\r\n{said}  a wait 0x0, and it ends with {code:#x}\r\n")
    };
    let questions = [
        ("nobody fails", Nothing, Nothing),
        (
            "the second library's function fails as a thread ends",
            Nothing,
            FailsOnce(THREAD_ENDS, Function),
        ),
        (
            "its entry point",
            Nothing,
            FailsOnce(THREAD_ENDS, EntryPoint),
        ),
        (
            "the first library's function fails as a thread begins",
            FailsOnce(THREAD_BEGINS, Function),
            Nothing,
        ),
        (
            "the first library's function fails as the program starts",
            FailsOnce(PROGRAM_BEGINS, Function),
            Nothing,
        ),
        (
            "the second library's function fails as the program ends",
            Nothing,
            FailsOnce(PROGRAM_ENDS, Function),
        ),
    ];
    alone(move || {
        let machine = machine(2);
        let ours =
            questions.map(|(question, first, second)| ask(&machine, question, first, second));
        nothing_is_left(machine);
        compares("fails_inside.json", &ours)
    })
}

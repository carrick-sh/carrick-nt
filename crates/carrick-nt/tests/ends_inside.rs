//! Who still hears of anything if a function that hears of a thread or of the program ends one of them: the questions of `ends_inside.exe`, with the same small files,
//! against what real Windows said.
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
    Plan::{self, Nothing, Returns, When},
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
/// A question's lines, as that program writes them. Here a program has no threads but its own two.
fn answers(machine: &Machine, question: &str, all: &[Made]) -> String {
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
    let lines: Vec<_> = text.lines().map(Heard::of).collect();
    // The first thread writes before there is another.
    let first = lines.first().map_or("", |line| line.thread);
    let returns = matches!(all[0].plan, Returns);
    let mut said = format!("{question}\r\n");
    for line in &lines {
        let is_the_end = line.reason == "0" && line.what != "begin";
        said += &match line.what {
            "makes" => String::new(),
            _ if returns && is_the_end => line.says(""),
            _ if line.thread == first => line.says(", the first thread"),
            _ => line.says(", its thread"),
        }
    }
    said + &if returns {
        "  a wait 0x0\r\n".to_owned()
    } else {
        format!("  a wait 0x0, and it ends with {}\r\n", its.end.code)
    }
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
const PROGRAM_BEGINS: u32 = 1;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;
/// All of them, in the order of the recording.
fn questions() -> Vec<(&'static str, Vec<Made>)> {
    let with_one = |plan| made(PROGRAM, 'p', &[A], plan);
    let with_two = |plan| made(PROGRAM, 'p', &[A, B], plan);
    let only_an_entry = Made {
        has_tls: false,
        ..a(Nothing)
    };
    let ends = |whose: Whose, what: Ends| When(PROGRAM_BEGINS, whose, what);
    let leaves = |reason: u32, whose: Whose| When(reason, whose, TheThread);
    vec![
        (
            "the program returns, and its library has only an entry point",
            vec![with_one(Returns), only_an_entry],
        ),
        (
            "the program returns, and its library has a list too",
            vec![with_one(Returns), a(Nothing)],
        ),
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
    ]
}
/// The recording, question by question. Each begins with a line without spaces before it.
fn on_windows() -> Vec<String> {
    let file = root().join("tests/oracle/receipts/ends_inside.json");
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
#[test]
fn whoever_ends_something_inside_a_function_does_as_on_windows() {
    alone(|| {
        let machine = machine(2);
        let ours: Vec<_> = questions()
            .iter()
            .map(|(question, all)| answers(&machine, question, all))
            .collect();
        nothing_is_left(machine);
        println!("{}", ours.concat());
        let mut wrong = String::new();
        let windows = on_windows();
        assert_eq!(ours.len(), windows.len(), "it asked something else");
        for (ours, windows) in ours.iter().zip(&windows) {
            if ours != windows {
                wrong += &format!("ours:\n{ours}windows:\n{windows}")
            }
        }
        assert!(wrong.is_empty(), "Windows says something else\n{wrong}");
    })
}

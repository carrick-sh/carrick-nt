//! What a program's libraries hear, and when: the questions of `entry_points.exe`, with the same small files, against what real Windows said.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[macro_use]
mod ours;
mod small;
mod told;
use carrick::Machine;
use carrick_conformance_nt::{
    programs::{STARTS_ONE, root},
    receipt::OracleReceipt,
};
use carrick_nt::{Folder, Parameters, Program};
use common::*;
use std::fmt::Write;
use told::{Code, Damage, Made, OFFERS, PROGRAM, Plan};

/// One line, as a file here writes it.
struct Heard<'a> {
    letter: char,
    /// `entry`, `tls`, or a word of the program's own.
    what: &'a str,
    /// The reason, or 0 for the program's own words.
    reason: char,
    third: char,
    thread: &'a str,
}
impl Heard<'_> {
    fn is_the_programs(&self) -> bool {
        matches!(self.what, "begin" | "runs " | "ends ")
    }
    fn says(&self, who: &str) -> String {
        if self.is_the_programs() {
            return format!("  the program: {}\r\n", self.what);
        }
        let Heard {
            letter,
            what,
            reason,
            third,
            ..
        } = self;
        format!("  {letter} {what} {reason} third {third}{who}\r\n")
    }
}
fn heard(text: &str) -> Vec<Heard<'_>> {
    text.lines()
        .map(|line| {
            assert_eq!(line.len(), 26, "{line}");
            Heard {
                letter: line.as_bytes()[0].into(),
                what: &line[2..7],
                reason: line.as_bytes()[8].into(),
                third: line.as_bytes()[16].into(),
                thread: &line[18..],
            }
        })
        .collect()
}
/// How much of a program's lines is an answer, as in `entry_points.exe`.
#[derive(Clone, Copy)]
enum Tells {
    All,
    OnlyTheCode,
    TheEnd,
}
/// Who starts the program: the machine, or another program. Then the host hasn't looked at its files, and the new program hears by itself what is wrong with them.
#[derive(Clone, Copy, PartialEq)]
enum By {
    TheMachine,
    Another,
}
/// A question's lines, as that program writes them. Here a program has no threads but its own two.
fn answers(machine: &Machine, by: By, question: &str, tells: Tells, all: &[Made]) -> String {
    let mut files = Folder::default();
    for its in all {
        let path = format!("app/{}", its.name);
        files.file(&path, its.file()).expect("a name")
    }
    const AT: &str = r"C:\app\p.exe";
    const STARTER: &str = r"C:\starts\s.exe";
    let (at, line) = match by {
        By::TheMachine => (AT, String::new()),
        By::Another => {
            files
                .file("starts/s.exe", STARTS_ONE.read())
                .expect("a name");
            (STARTER, format!("s.exe {AT}"))
        }
    };
    let program = Program::from_files(at, &files).unwrap_or_else(|why| panic!("{question}: {why}"));
    let told = Parameters {
        path: at.into(),
        command_line: line,
        ..Parameters::default()
    };
    let its = run(machine, program.launch(&told).expect("it can start"));
    let text = String::from_utf8(its.stdout.bytes).expect("letters");
    let all = heard(&text);
    // The first thread writes before there is another.
    let first = all.first().map_or("", |line| line.thread);
    let mut said = format!("{question}\r\n");
    let mut has_begun = false;
    for line in &all {
        let who = |line: &Heard<'_>| {
            if line.thread == first {
                ", the first thread"
            } else {
                ", its thread"
            }
        };
        match tells {
            Tells::OnlyTheCode => {}
            Tells::TheEnd => {
                if line.reason == '0' && !line.is_the_programs() {
                    said += &line.says("")
                }
            }
            Tells::All if line.reason != '2' => said += &line.says(who(line)),
            // Windows has no fixed order here, so its recording has them sorted.
            Tells::All => {
                if !has_begun {
                    has_begun = true;
                    let mut its: Vec<_> = all.iter().filter(|line| line.reason == '2').collect();
                    its.sort_by_key(|line| line.letter);
                    its.iter().for_each(|line| said += &line.says(who(line)))
                }
            }
        }
    }
    let code = its.end.code;
    let ends = match (tells, code) {
        (Tells::TheEnd, 8) => writeln!(
            said,
            "  a wait 0x0, and it ends with the number of its last thread\r"
        ),
        _ => writeln!(said, "  a wait 0x0, and it ends with {code:#x}\r"),
    };
    ends.expect("a text");
    said
}
/// What Windows said to this question: its line, and those behind it that begin with two spaces.
fn on_windows(question: &str) -> String {
    let file = root().join("tests/oracle/receipts/entry_points.json");
    let its = OracleReceipt::from_file(file).expect("a recording");
    let all = its.execution.stdout_raw;
    let begins = format!("{question}\r\n");
    let mut lines = all.split_inclusive('\n').skip_while(|line| *line != begins);
    let mut said = lines.next().expect("this question").to_owned();
    said.extend(lines.take_while(|line| line.starts_with("  ")));
    said
}
fn library(name: &str, letter: char, names: &[&str]) -> Made {
    Made {
        code: Code::EntryPoints,
        name: name.into(),
        letter,
        names: names.iter().map(|its| ((*its).into(), OFFERS)).collect(),
        plan: Plan::Nothing,
        has_tls: false,
        damage: Damage::None,
    }
}
const A: &str = "carrick_a.dll";
const B: &str = "carrick_b.dll";
const C: &str = "carrick_c.dll";
fn a(names: &[&str]) -> Made {
    library(A, 'a', names)
}
fn b(names: &[&str]) -> Made {
    library(B, 'b', names)
}
fn c() -> Made {
    library(C, 'c', &[])
}
fn p(names: &[&str]) -> Made {
    library(PROGRAM, 'p', names)
}
fn with(plan: Plan, its: Made) -> Made {
    Made { plan, ..its }
}
fn tls(its: Made) -> Made {
    Made {
        has_tls: true,
        ..its
    }
}
type Question = (&'static str, Tells, Vec<Made>);
/// All of them that a program can start with here. The others are about files that Windows doesn't take either, or about `LoadLibrary`.
fn questions() -> Vec<Question> {
    use Plan::{Fails, No, Nothing, Returns};
    use Tells::{All, OnlyTheCode, TheEnd};
    let two = |first, second| vec![p(&[A, B]), with(first, a(&[])), with(second, b(&[]))];
    vec![
        (
            "two, and both name a third",
            All,
            vec![p(&[A, B]), a(&[C]), b(&[C]), c()],
        ),
        (
            "the same in the other order",
            All,
            vec![p(&[B, A]), a(&[C]), b(&[C]), c()],
        ),
        (
            "the program names the third itself",
            All,
            vec![p(&[C, A, B]), a(&[C]), b(&[C]), c()],
        ),
        (
            "one names the next",
            All,
            vec![p(&[A]), a(&[B]), b(&[C]), c()],
        ),
        ("two name each other", All, vec![p(&[A]), a(&[B]), b(&[A])]),
        (
            "the same, and the program names both",
            All,
            vec![p(&[B, A]), a(&[B]), b(&[A])],
        ),
        (
            "the program returns",
            TheEnd,
            vec![with(Returns, p(&[A, B])), a(&[]), b(&[])],
        ),
        ("one with a .tls list", All, vec![p(&[A]), tls(a(&[]))]),
        (
            "two, and only the second has one",
            All,
            vec![p(&[A, B]), a(&[]), tls(b(&[]))],
        ),
        (
            "the program and both have one",
            All,
            vec![tls(p(&[A, B])), tls(a(&[])), tls(b(&[]))],
        ),
        ("the first one says no", All, two(No(1), Nothing)),
        ("the second one says no", All, two(Nothing, No(1))),
        ("one says no to a thread", All, two(No(2), Nothing)),
        ("one says no to a thread's end", All, two(No(3), Nothing)),
        ("one says no to the end", All, two(No(0), No(0))),
        (
            "the first one fails as it starts",
            All,
            two(Fails(1), Nothing),
        ),
        (
            "the second one fails as it starts",
            All,
            two(Nothing, Fails(1)),
        ),
        (
            "one fails as a thread begins",
            OnlyTheCode,
            two(Fails(2), Nothing),
        ),
        ("one fails at the end", All, two(Nothing, Fails(0))),
        (
            "one by two names",
            All,
            vec![p(&["CARRICK_A.DLL", B]), a(&[]), b(&[A])],
        ),
        (
            "a name without its end",
            All,
            vec![p(&["carrick_a"]), a(&[])],
        ),
        (
            "it isn't marked as a library",
            All,
            vec![
                p(&[A]),
                Made {
                    damage: Damage::NoLibrary,
                    ..a(&[])
                },
            ],
        ),
    ]
}
fn all_hear_it(by: By, questions: Vec<Question>) {
    alone(move || {
        let machine = machine(2);
        let mut wrong = String::new();
        for (question, tells, all) in questions {
            let (ours, windows) = (
                answers(&machine, by, question, tells, &all),
                on_windows(question),
            );
            if ours != windows {
                wrong += &format!("ours:\n{ours}windows:\n{windows}")
            }
        }
        assert!(wrong.is_empty(), "Windows says something else\n{wrong}");
        nothing_is_left(machine);
    })
}
#[test]
fn libraries_hear_what_they_hear_on_windows() {
    all_hear_it(By::TheMachine, questions())
}
/// The new program reads its own file and its libraries'. They hear the same, in the same order, and the thread's own data is there.
#[test]
fn they_hear_the_same_if_another_program_has_started_theirs() {
    all_hear_it(By::Another, questions())
}
/// What is wrong with a library is how the new program ends, with the numbers of Windows.
#[test]
fn a_bad_library_ends_the_new_program_as_on_windows() {
    let one = |damage| vec![p(&[A]), Made { damage, ..a(&[]) }];
    let lacks = |name: &str| (name.into(), "nobody");
    let mut misses = p(&[]);
    misses.names.push(lacks(A));
    let questions = vec![
        ("a library isn't there", vec![p(&[A])]),
        ("a function isn't there", vec![misses, a(&[])]),
        ("an empty file", one(Damage::Empty)),
        ("a text", one(Damage::Text)),
        ("only its heads", one(Damage::Cut)),
        ("it's for another CPU", one(Damage::OtherMachine)),
    ];
    let code = |(question, all)| (question, Tells::OnlyTheCode, all);
    all_hear_it(By::Another, questions.into_iter().map(code).collect());
    // Windows was asked these two with the same words, "one that a library names isn't there".
    let mut misses = a(&[]);
    misses.names.push(lacks(B));
    for (all, code) in [
        (vec![p(&[A]), a(&[B])], "0xc0000135"),
        (vec![p(&[A]), misses, b(&[])], "0xc0000139"),
    ] {
        alone(move || {
            let machine = machine(2);
            let its = answers(&machine, By::Another, "", Tells::OnlyTheCode, &all);
            assert!(its.contains(code), "{its}, and not {code}");
            nothing_is_left(machine);
        })
    }
}
/// On Windows such a program starts and ends at once with a code that says what is wrong. Here whoever starts it hears that before, and which file it is.
#[test]
fn a_damaged_library_is_named() {
    for damage in [
        Damage::Empty,
        Damage::Text,
        Damage::Cut,
        Damage::OtherMachine,
    ] {
        let mut files = Folder::default();
        for its in [p(&[A]), Made { damage, ..a(&[]) }] {
            let path = format!("app/{}", its.name);
            files.file(&path, its.file()).expect("a name")
        }
        let why = Program::from_files(r"C:\app\p.exe", &files).map(drop);
        let why = why.expect_err("a damaged file was taken").to_string();
        assert!(why.starts_with("carrick_a.dll can't be used: "), "{why}");
    }
}

// It makes a handle of its own first thread, and a second thread that is suspended. It lets that one go, and returns 1. The second one waits for the end of the first, and
// returns 7. The addresses of the functions are at the beginning of its section, in the order of `LAST`.
code!(
    last_one_was_suspended,
    "sub rsp, 72",
    // All of it is in the first page of its section.
    "lea rbx, [rip + 3f]",
    "and rbx, -0x1000",
    "mov rcx, -1",
    "mov rdx, -2",
    "mov r8, -1",
    "lea r9, [rsp + 56]",
    "mov qword ptr [rsp + 32], 0",
    "mov qword ptr [rsp + 40], 0",
    "mov qword ptr [rsp + 48], 2",
    "call qword ptr [rbx]",
    "mov rax, [rsp + 56]",
    "mov [rip + 3f], rax",
    "xor ecx, ecx",
    "xor edx, edx",
    "lea r8, [rip + 2f]",
    "mov r9, rbx",
    "mov qword ptr [rsp + 32], 4",
    "mov qword ptr [rsp + 40], 0",
    "call qword ptr [rbx + 8]",
    "mov rcx, rax",
    "call qword ptr [rbx + 16]",
    "mov eax, 1",
    "add rsp, 72",
    "ret",
    "2: sub rsp, 40",
    "mov rax, rcx",
    "mov rcx, [rip + 3f]",
    "mov edx, -1",
    "call qword ptr [rax + 24]",
    "mov eax, 7",
    "add rsp, 40",
    "ret",
    ".balign 8",
    "3: .quad 0",
);
const LAST: [small::Wants; 4] = [
    small::Wants::Name("DuplicateHandle"),
    small::Wants::Name("CreateThread"),
    small::Wants::Name("ResumeThread"),
    small::Wants::Name("WaitForSingleObject"),
];
/// A thread counts from the moment in which it's made. So the first one isn't the last here, and the program goes on.
#[test]
fn a_thread_that_has_not_begun_is_not_forgotten() {
    alone(|| {
        let machine = machine(1);
        let does = [small::Does::Raw(last_one_was_suspended())];
        let its = small::program(&[("kernel32.dll", &LAST), (A, &[small::SAYS])], &does);
        let mut files = Folder::default();
        files.file("app/p.exe", its.file()).expect("a name");
        files
            .file("app/carrick_a.dll", a(&[]).file())
            .expect("a name");
        const AT: &str = r"C:\app\p.exe";
        let program = Program::from_files(AT, &files).expect("it can start");
        let told = Parameters {
            path: AT.into(),
            ..Parameters::default()
        };
        let what = program.launch(&told).expect("it can start");
        let its = run(&machine, what);
        assert_eq!(
            (its.end.how, its.end.code),
            (carrick::How::Exited, 7),
            "the first one wasn't the last"
        );
        let text = String::from_utf8(its.stdout.bytes).expect("letters");
        let mut heard: Vec<_> = heard(&text).iter().map(|line| line.reason).collect();
        assert_eq!(heard.last(), Some(&'0'), "the end comes last: {text}");
        // Whether the first thread ends before the second one begins is luck.
        heard.sort_unstable();
        assert_eq!(heard, ['0', '1', '2', '3', '3'], "{text}");
        nothing_is_left(machine);
    })
}

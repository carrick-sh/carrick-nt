use super::*;
use crate::small::{Does, ENTERS, LEAVES, LIBRARY, Offers, SAYS, Small, Wants, library, program};
use crate::{IfMissing, MissingFunction, Parameters, Program};
use carrick_pe_loader::{
    Limit,
    gaps::{Gaps, Libraries},
    needs::Installed,
};

const RETURNS: &[Does] = &[ENTERS, LEAVES];
const AT: &str = r"C:\app\p.exe";
/// Files below `C:\`.
fn drive(all: &[(&str, Vec<u8>)]) -> Folder {
    let mut its = Folder::default();
    for (path, file) in all {
        its.file(path, file.clone()).expect("a name")
    }
    its
}
/// It names these, and wants `says` of each.
fn wants(names: &[&'static str]) -> Small<'static> {
    let wants: Vec<(&str, &[Wants])> = names.iter().map(|name| (*name, &[SAYS][..])).collect();
    program(&wants, RETURNS)
}
fn starts(all: &[(&str, Vec<u8>)]) -> Result<(), BadProgram> {
    Program::from_files(AT, &drive(all)).map(drop)
}
fn paths(all: &[(&str, Vec<u8>)]) -> Result<Vec<String>, BadProgram> {
    let files = drive(all);
    let its = Installed::of(AT, &files)?.needs(&mut Gaps::default(), MORE_AT)?;
    Ok(its.all.into_iter().map(|its| its.path).collect())
}
/// `carrick_a.dll`, with something wrong in it.
fn in_a(why: BadProgram) -> Result<(), BadProgram> {
    Err(why.of_library("carrick_a.dll"))
}
fn missing(library: &str, function: &str) -> BadProgram {
    BadProgram::Missing {
        library: library.into(),
        function: function.into(),
    }
}

#[test]
fn a_library_is_looked_for_in_this_order() {
    let some = || library(&[], RETURNS).file();
    let both = [
        ("app/p.exe", wants(&["Carrick_A.dll"]).file()),
        ("app/carrick_a.DLL", some()),
        ("Windows/System32/carrick_a.dll", some()),
        ("carrick_a.dll", some()),
    ];
    let found = paths(&both).expect("it's there");
    assert_eq!(
        found,
        [r"C:\app\carrick_a.DLL"],
        "the program's own comes first"
    );
    let found = paths(&[both[0].clone(), both[2].clone(), both[3].clone()]);
    assert_eq!(found, Ok(vec![r"C:\Windows\System32\carrick_a.dll".into()]));
    // Nobody looks in other folders.
    let none = starts(&[both[0].clone(), both[3].clone()]);
    assert_eq!(none, Err(missing("Carrick_A.dll", "says")));
}
/// Whatever is in the folders, a program gets our libraries. Nothing in this one's file is good for anything.
#[test]
fn no_file_takes_the_place_of_ours() {
    for (name, function) in [
        ("kernel32.dll", "WriteFile"),
        ("KERNEL32.dll", "WriteFile"),
        ("ntdll.dll", "NtWriteFile"),
        ("api-ms-win-core-synch-l1-2-0.dll", "WaitOnAddress"),
    ] {
        let wants = [Wants::Name(function)];
        let own = program(&[(name, &wants)], RETURNS).file();
        let beside = format!("app/{name}");
        let system = format!("Windows/System32/{name}");
        let all = [
            ("app/p.exe", own),
            (&*beside, b"no library".to_vec()),
            (&*system, b"no library".to_vec()),
        ];
        assert_eq!(starts(&all), Ok(()), "a file is taken for our {name}");
    }
    // A set that we don't have is no file either.
    let set = "api-ms-win-nobody-l1-1-0.dll";
    let all = [
        ("app/p.exe", wants(&[set]).file()),
        (
            "app/api-ms-win-nobody-l1-1-0.dll",
            library(&[], RETURNS).file(),
        ),
    ];
    assert_eq!(starts(&all), Err(missing(set, "says")));
}
/// Windows takes its own `ucrtbase.dll`, also for the sets of functions that are parts of it, and any other library from the program's folder first. A name without an
/// ending means a `.dll` (`entry_points.json`: "our own ucrtbase.dll", "our own vcruntime140.dll", "a name without its end").
#[test]
fn some_names_mean_another_file() {
    let some = || library(&[], RETURNS).file();
    let has = |name: &'static str, all: &[&str]| {
        let mut files = vec![("app/p.exe", wants(&[name]).file())];
        files.extend(all.iter().map(|path| (*path, some())));
        assert_eq!(
            starts(&files),
            paths(&files).map(drop),
            "its function isn't found"
        );
        paths(&files)
    };
    let (beside, system) = ("app/ucrtbase.dll", "Windows/System32/ucrtbase.dll");
    for name in [
        "ucrtbase.dll",
        "UCRTBASE",
        "api-ms-win-crt-runtime-l1-1-0.dll",
        "API-MS-WIN-CRT-heap-l1-1-0.dll",
    ] {
        let its = vec![r"C:\Windows\System32\ucrtbase.dll".to_owned()];
        assert_eq!(
            has(name, &[beside, system]),
            Ok(its),
            "{name} is another one"
        );
        let why = has(name, &[beside]).expect_err("the one beside the program counts");
        assert!(
            matches!(&why, BadProgram::NotInTheSystem { library } if library.eq_ignore_ascii_case("ucrtbase.dll")),
            "{why}"
        );
    }
    let its = vec![r"C:\app\vcruntime140.dll".to_owned()];
    let both = ["app/vcruntime140.dll", "Windows/System32/vcruntime140.dll"];
    assert_eq!(has("vcruntime140.dll", &both), Ok(its));
    let its = vec![r"C:\app\carrick_a.dll".to_owned()];
    assert_eq!(has("carrick_a", &["app/carrick_a.dll"]), Ok(its));
    // One set and the library itself are one file.
    let all = [
        (
            "app/p.exe",
            wants(&[
                "api-ms-win-crt-heap-l1-1-0.dll",
                "ucrtbase.dll",
                "carrick_a.dll",
            ])
            .file(),
        ),
        (
            "app/carrick_a.dll",
            Small {
                offers: Offers::Elsewhere("says", "api-ms-win-crt-math-l1-1-0.says"),
                ..library(&[], RETURNS)
            }
            .file(),
        ),
        (system, some()),
    ];
    assert_eq!(paths(&all).map(|its| its.len()), Ok(2), "it's there twice");
    assert_eq!(starts(&all), Ok(()), "a function is sent on to a set of it");
}
#[test]
fn what_is_missing_has_a_name() {
    let own = ("app/p.exe", wants(&["carrick_a.dll"]).file());
    let a =
        |wants: &[(&'static str, &[Wants])]| ("app/carrick_a.dll", library(wants, RETURNS).file());
    let why = starts(&[own.clone(), a(&[("carrick_b.dll", &[SAYS])])]);
    assert_eq!(why, in_a(missing("carrick_b.dll", "says")));
    assert_eq!(
        why.expect_err("it can't start").to_string(),
        "carrick_a.dll can't be used: it needs `says` from carrick_b.dll, and we have no such function"
    );
    // One that is named and not used.
    let why = starts(&[own.clone(), a(&[("carrick_b.dll", &[])])]);
    assert_eq!(why, in_a(missing("carrick_b.dll", "anything")));
    // The library is there, and the function isn't.
    let b = ("app/carrick_b.dll", library(&[], RETURNS).file());
    let nothing = [Wants::Name("nothing")];
    let why = starts(&[own.clone(), a(&[("carrick_b.dll", &nothing)]), b]);
    assert_eq!(why, in_a(missing("carrick_b.dll", "nothing")));
    // The function should be in a library that nobody has.
    let elsewhere = Small {
        offers: Offers::Elsewhere("says", "carrick_c.runs"),
        ..library(&[], RETURNS)
    };
    let why = starts(&[own.clone(), ("app/carrick_a.dll", elsewhere.file())]);
    let nobody = BadProgram::SentOnToNobody {
        library: "carrick_c.dll".into(),
        function: "runs".into(),
    };
    assert_eq!(why, Err(nobody));
    // A name that says where to look, or has no end, or letters that nobody has asked about.
    for name in [r"app\carrick_a.dll", "", "carrick_\u{e4}.dll"] {
        let own = program(&[(name, &[SAYS])], RETURNS).file();
        let why = starts(&[("app/p.exe", own), a(&[])]);
        assert_eq!(why, Err(missing(name, "says")));
    }
}
#[test]
fn a_program_lies_among_its_files() {
    let files = drive(&[("app/p.exe", wants(&[]).file()), ("app/more/x", vec![1])]);
    for path in [AT, r"c:\APP\P.EXE"] {
        assert!(Program::from_files(path, &files).is_ok(), "{path}");
    }
    for path in [
        "",
        "p.exe",
        r"C:\p.exe",
        r"C:\app",
        r"C:\app\more",
        r"D:\app\p.exe",
        r"C:\app\p.exe\",
        r"C:/app/p.exe",
    ] {
        let why = Program::from_files(path, &files).map(drop);
        assert_eq!(why, Err(BadProgram::NoFile { path: path.into() }));
    }
    let program = Program::from_files(AT, &files).expect("it's there");
    let told = |path: &str| Parameters {
        path: path.into(),
        ..Parameters::default()
    };
    assert!(program.launch(&told(r"C:\App\p.exe")).is_ok());
    let why = program.launch(&Parameters::default()).map(drop);
    assert_eq!(why, Err(BadProgram::Elsewhere), "it's told another path");
}
#[test]
fn a_circle_has_an_end() {
    let of = |name: &'static str| library(&[(name, &[SAYS])], RETURNS).file();
    let all = [
        (
            "app/p.exe",
            wants(&["carrick_a.dll", "CARRICK_A.DLL"]).file(),
        ),
        ("app/carrick_a.dll", of("carrick_b.dll")),
        ("app/carrick_b.dll", of("carrick_a.dll")),
    ];
    // Whoever is reached first begins last.
    let each = [r"C:\app\carrick_b.dll", r"C:\app\carrick_a.dll"].map(String::from);
    let why = "each is there once, and in its order";
    assert_eq!(paths(&all), Ok(each.to_vec()), "{why}");
    assert_eq!(starts(&all), Ok(()));
}
#[test]
fn all_files_have_one_limit() {
    let names: Vec<String> = (0..257).map(|nth| format!("l{nth}.dll")).collect();
    let starts = |count: usize| {
        let wants: Vec<(&str, &[Wants])> = names[..count]
            .iter()
            .map(|name| (&**name, &[][..]))
            .collect();
        let mut files = drive(&[("app/p.exe", program(&wants, RETURNS).file())]);
        for name in &names {
            let file = library(&[], RETURNS).file();
            files.file(&format!("app/{name}"), file).expect("a name");
        }
        Program::from_files(AT, &files).map(drop)
    };
    assert_eq!(starts(256), Ok(()));
    let too_much = |what| Err(BadProgram::TooMuch(what));
    assert_eq!(
        starts(257),
        too_much(Limit::Libraries),
        "one library too many"
    );

    // Two of the three are within each limit, and three aren't.
    let all = |each: &Small<'_>, count: usize| {
        let names = ["carrick_a.dll", "carrick_b.dll", "carrick_c.dll"];
        let mut files = drive(&[("app/p.exe", wants(&names[..count]).file())]);
        for name in names {
            files
                .file(&format!("app/{name}"), each.file())
                .expect("a name");
        }
        Program::from_files(AT, &files).map(drop)
    };
    let long = Small {
        len: 48 << 20,
        ..library(&[], RETURNS)
    };
    assert_eq!(all(&long, 2), Ok(()));
    let third = |what| Err(BadProgram::TooMuch(what).of_library("carrick_c.dll"));
    assert_eq!(all(&long, 3), third(Limit::Bytes), "too many bytes");
    // The same in the file alone, behind all that the heads name.
    let names = ["carrick_a.dll", "carrick_b.dll", "carrick_c.dll"];
    let mut files = drive(&[("app/p.exe", wants(&names).file())]);
    for name in names {
        let mut file = library(&[], RETURNS).file();
        file.resize(48 << 20, 0);
        files.file(&format!("app/{name}"), file).expect("a name");
    }
    let why = Program::from_files(AT, &files).map(drop);
    assert_eq!(why, third(Limit::Bytes), "too long on the drive");
    // No library has too many exports by itself.
    let many = Small {
        more_names: 50_000,
        ..library(&[], RETURNS)
    };
    assert_eq!(all(&many, 2), Ok(()));
    assert_eq!(all(&many, 3), third(Limit::Exports), "too many exports");
    let many = vec![Wants::Name("WriteFile"); 1500];
    let many = library(&[("kernel32.dll", &many)], RETURNS);
    assert_eq!(all(&many, 2), Ok(()));
    assert_eq!(all(&many, 3), third(Limit::Imports), "too many imports");
    let text = [
        Limit::Libraries,
        Limit::Bytes,
        Limit::Imports,
        Limit::Exports,
    ];
    let text = text.map(|its| its.to_string());
    let says = [
        "256 libraries",
        "128 MiB",
        "4096 imports",
        "131072 functions and names that its libraries export (its own don't count)",
    ];
    assert_eq!(text, says);
}
/// Whatever would have to be done for a library and isn't, the program doesn't start, and the error says what it is.
#[test]
fn nothing_is_left_out_without_a_word() {
    let of = |a: Small<'_>| {
        let own = wants(&["carrick_a.dll"]).file();
        starts(&[("app/p.exe", own), ("app/carrick_a.dll", a.file())])
    };
    let good = || library(&[], RETURNS);
    assert_eq!(of(good()), Ok(()));
    let stays = Small {
        characteristics: LIBRARY | 1,
        ..good()
    };
    assert_eq!(of(stays), in_a(BadProgram::Fixed), "it can't lie elsewhere");
    let says_nothing = Small {
        says_what_moves: false,
        ..good()
    };
    let why = of(says_nothing);
    assert_eq!(
        why,
        in_a(BadProgram::Fixed),
        "nobody knows what to change in it"
    );
    assert_eq!(
        why.expect_err("it can't start").to_string(),
        "carrick_a.dll can't be used: it can only lie at its own place, and nobody gives it that: its file says so, or has no list of what changes elsewhere"
    );
    let shared = Small {
        section: good().section | 0x1000_0000,
        ..good()
    };
    assert_eq!(
        of(shared),
        in_a(BadProgram::SharedData),
        "everybody has its own"
    );
}
/// The numbers of a library's functions are its file's own, and those of ours aren't Windows'. So nobody comes to one of ours by a number, not even by way of
/// somebody else's library.
#[test]
fn a_number_is_good_in_its_own_file() {
    let with = |number, a: Small<'_>| {
        let own = program(&[("carrick_a.dll", &[Wants::Number(number)])], RETURNS).file();
        starts(&[("app/p.exe", own), ("app/carrick_a.dll", a.file())])
    };
    assert_eq!(with(7, library(&[], RETURNS)), Ok(()));
    assert_eq!(
        with(8, library(&[], RETURNS)),
        Err(missing("carrick_a.dll", "#8"))
    );
    let to = |name| Small {
        offers: Offers::Elsewhere("says", name),
        ..library(&[], RETURNS)
    };
    assert_eq!(with(7, to("kernel32.WriteFile")), Ok(()));
    let why = BadProgram::ByNumber {
        library: "kernel32.dll".into(),
        number: 1,
    };
    assert_eq!(
        with(7, to("kernel32.#1")),
        Err(why),
        "a wrong function of ours"
    );
}
/// A library says that its function is one of another library's. Whoever wants it gets that one, or hears why not.
#[test]
fn a_function_can_be_sent_on() {
    let own = || ("app/p.exe", wants(&["carrick_a.dll"]).file());
    let to = |name, wants: &[(&'static str, &[Wants])]| {
        let its = Small {
            offers: Offers::Elsewhere("says", name),
            ..library(wants, RETURNS)
        };
        its.file()
    };
    let one = |name| starts(&[own(), ("app/carrick_a.dll", to(name, &[]))]);
    assert_eq!(one("KERNEL32.WriteFile"), Ok(()));
    assert_eq!(
        one("api-ms-win-core-synch-l1-2-0.WaitOnAddress"),
        Ok(()),
        "to a set of ours"
    );
    let nobody = BadProgram::SentOnToNobody {
        library: "carrick_b.dll".into(),
        function: "says".into(),
    };
    let text = nobody.to_string();
    assert_eq!(
        one("carrick_b.says"),
        Err(nobody),
        "to one that nobody names"
    );
    assert_eq!(
        text,
        "a function that it needs is sent on to `says` of carrick_b.dll, and no list of imports names that library"
    );
    // The last point divides: `a.b.says` is `says` in the file `a.b` (`late_ends.json`).
    for (b, name) in [
        ("carrick.b", "carrick.b.says"),
        ("carrick_b.dll", "carrick_b.dll.says"),
        ("carrick.b", "carrick.b.#7"),
    ] {
        let a = to(name, &[(b, &[])]);
        let path = format!("app/{b}");
        let all = [
            own(),
            ("app/carrick_a.dll", a),
            (path.as_str(), library(&[], RETURNS).file()),
        ];
        assert_eq!(starts(&all), Ok(()), "a point in the library's name");
    }
    // The other one is there, and hasn't got it, or offers nothing at all.
    let nothing = Small {
        offers: Offers::Nothing,
        ..library(&[], RETURNS)
    };
    for b in [library(&[], RETURNS), nothing] {
        let all = [
            own(),
            (
                "app/carrick_a.dll",
                to("carrick_b.runs", &[("carrick_b.dll", &[])]),
            ),
            ("app/carrick_b.dll", b.file()),
        ];
        assert_eq!(starts(&all), Err(missing("carrick_b.dll", "runs")));
    }
    let circle = BadProgram::SentOnWithoutEnd {
        library: "carrick_a.dll".into(),
    };
    let text = circle.to_string();
    assert_eq!(one("carrick_a.says"), Err(circle), "to itself");
    assert_eq!(
        text,
        "a function that it needs is sent on from library to library without an end, and carrick_a.dll would be next"
    );
}
/// Windows starts a program that has a list of delayed imports, whatever that names (`late_delayed.json`).
#[test]
fn a_program_starts_with_delayed_imports() {
    let own = Small {
        has_delayed: true,
        ..wants(&["carrick_a.dll"])
    };
    let a = Small {
        has_delayed: true,
        ..library(&[], RETURNS)
    };
    let both = [("app/p.exe", own.file()), ("app/carrick_a.dll", a.file())];
    assert_eq!(starts(&both), Ok(()));
}
#[test]
fn a_library_can_name_the_program() {
    let own = ("app/p.exe", wants(&["carrick_a.dll"]).file());
    let a = library(&[("P.exe", &[SAYS])], RETURNS).file();
    let why = starts(&[own, ("app/carrick_a.dll", a)]);
    assert_eq!(
        why,
        in_a(BadProgram::NamesTheProgram),
        "it lies there twice"
    );
}
/// Somebody else has made the file. Whatever is in it, there is an answer, and the same one twice.
#[test]
fn any_changed_byte_of_a_library_has_an_answer() {
    let own = wants(&["carrick_a.dll"]).file();
    let mut a = library(&[("carrick_a.dll", &[SAYS])], RETURNS).file();
    let mut refused = 0;
    for at in 0..a.len() {
        let was = a[at];
        for now in [was ^ 0x80, was ^ 1, 0xff] {
            a[at] = now;
            let files = drive(&[("app/p.exe", own.clone()), ("app/carrick_a.dll", a.clone())]);
            let answer = || {
                let its = Installed::of(AT, &files)?;
                let more = its.needs(&mut Gaps::default(), MORE_AT)?.all;
                let mut libraries = Libraries::default();
                more.iter().try_for_each(|its| libraries.found(its))?;
                crate::layout::looks_at_each(&more, &libraries)
            };
            let first: Result<(), BadProgram> = answer();
            assert_eq!(answer(), first, "byte {at:#x} is {now:#x}");
            refused += usize::from(first.is_err());
        }
        a[at] = was
    }
    assert!(refused > 100, "only {refused} changes matter");
}
/// If whoever starts it says so, a program starts without functions and libraries that nobody has, and there is a list of them. By itself nothing starts so.
#[test]
fn a_program_can_start_without_some_functions() {
    let names =
        |all: &'static [&'static str]| -> Vec<_> { all.iter().copied().map(Wants::Name).collect() };
    let (ours, theirs) = (
        names(&["Nobodys", "WriteFile", "NobodysToo"]),
        names(&["says", "runs"]),
    );
    let own: [(&str, &[Wants]); 6] = [
        ("KERNEL32.dll", &ours),
        ("carrick_a.dll", &theirs),
        (
            "nobodys.dll",
            &[Wants::Number(7), Wants::Name("RegOpenKeyExW")],
        ),
        // `connect`, which our library doesn't have.
        ("WS2_32.dll", &[Wants::Number(4)]),
        // Once more, in other letters.
        ("NoBodys.dll", &[Wants::Name("RegOpenKeyExW")]),
        ("api-ms-win-nobody-l1-1-0.dll", &[SAYS]),
    ];
    // It sends its function on to a library that nobody has, and names it.
    let a = Small {
        offers: Offers::Elsewhere("says", "elsewhere.Says"),
        ..library(&[("elsewhere.dll", &[]), ("kernel32.dll", &ours)], RETURNS)
    };
    let files = drive(&[
        ("app/p.exe", program(&own, RETURNS).file()),
        ("app/carrick_a.dll", a.file()),
    ]);
    let why = Program::from_files(AT, &files).map(drop);
    assert_eq!(
        why,
        Err(missing("nobodys.dll", "#7")),
        "nobody has asked for that"
    );
    let its = Program::from_files_if_missing(AT, &files, IfMissing::EndsWhenCalled);
    let its = its.expect("it can start");
    let list: Vec<_> = its
        .missing()
        .iter()
        .map(MissingFunction::to_string)
        .collect();
    let all = [
        "KERNEL32.dll: Nobodys",
        "KERNEL32.dll: NobodysToo",
        "elsewhere.dll: Says",
        "carrick_a.dll: runs",
        "nobodys.dll: #7",
        "nobodys.dll: RegOpenKeyExW",
        "WS2_32.dll: connect",
        "api-ms-win-nobody-l1-1-0.dll: says",
    ];
    assert_eq!(list, all, "one isn't on the list");
    // One that has all of it has no list.
    let files = drive(&[("app/p.exe", wants(&[]).file())]);
    let its = Program::from_files_if_missing(AT, &files, IfMissing::EndsWhenCalled);
    assert_eq!(its.expect("it can start").missing(), []);
}
/// A file can name one library in several ways, and still lacks a function only once. Two libraries that lack the same name are two.
#[test]
fn each_function_is_there_once() {
    let lacks = |library| (library, &[Wants::Name("Nobodys")][..]);
    let own = [
        "KERNEL32.dll",
        "kernel32",
        "gdi32.dll",
        "GDI32",
        "api-ms-win-crt-heap-l1-1-0.dll",
        "ucrtbase.dll",
        "api-ms-win-crt-math-l1-1-0.dll",
        "api-ms-win-core-synch-l1-2-0.dll",
        "kernelbase.dll",
    ];
    let own = program(&own.map(lacks), RETURNS).file();
    let files = drive(&[("app/p.exe", own)]);
    let its = Program::from_files_if_missing(AT, &files, IfMissing::EndsWhenCalled);
    let its = its.expect("it can start");
    let list: Vec<_> = its.missing().iter().map(|its| &*its.library).collect();
    let all = [
        "KERNEL32.dll",
        "gdi32.dll",
        "api-ms-win-crt-heap-l1-1-0.dll",
        "api-ms-win-core-synch-l1-2-0.dll",
    ];
    assert_eq!(list, all, "it isn't there once");
}
/// Whatever else is wrong stops the start as before, and so does a number in a library of ours: nobody knows which function it is.
#[test]
fn only_what_is_missing_can_be_missing() {
    let with = |own: &[(&str, &[Wants])], more: &[(&str, Vec<u8>)]| {
        let own = program(own, RETURNS).file();
        let all: Vec<_> = [("app/p.exe", own)]
            .into_iter()
            .chain(more.iter().cloned())
            .collect();
        Program::from_files_if_missing(AT, &drive(&all), IfMissing::EndsWhenCalled).map(drop)
    };
    let number: [(&str, &[Wants]); 1] = [("ws2_32.dll", &[Wants::Number(125)])];
    let why = BadProgram::ByNumber {
        library: "ws2_32.dll".into(),
        number: 125,
    };
    assert_eq!(with(&number, &[]), Err(why), "nobody knows this number");
    let a: [(&str, &[Wants]); 1] = [("carrick_a.dll", &[SAYS])];
    let text = with(&a, &[("app/carrick_a.dll", b"no library".to_vec())]);
    assert!(matches!(text, Err(BadProgram::Library { .. })), "{text:?}");
    // One that isn't there is one of 256, too.
    let names: Vec<String> = (0..257).map(|nth| format!("carrick_{nth}.dll")).collect();
    let many: Vec<(&str, &[Wants])> = names.iter().map(|name| (&**name, &[][..])).collect();
    assert_eq!(with(&many[..256], &[]), Ok(()));
    assert_eq!(with(&many, &[]), Err(BadProgram::TooMuch(Limit::Libraries)));
}
/// Somebody else has written the names. A terminal may do something about some bytes, and none of them comes out.
#[test]
fn a_name_is_only_a_name() {
    let its = MissingFunction {
        library: "a\u{1b}[2J.dll".into(),
        function: "b\r\nc\u{202e}".into(),
    };
    let text = its.to_string();
    let is_text = text.bytes().all(|byte| (b' '..=b'~').contains(&byte));
    assert!(is_text, "it isn't only text: {text:?}");
    assert_eq!(text, r"a\u{1b}[2J.dll: b\r\nc\u{202e}");
}

//! Libraries and functions by their names. `library_names.exe` compares the same with real Windows.
use carrick_nt_abi::{Numbers, Win32Error, exports::ExportDirectory};
use carrick_nt_user::{
    Called, Finds, Found, Image, Library, Rva, fits, in_folder, is_a_set, its_ending,
    may_lie_beside, means,
};
use carrick_wire::bytes_of;

/// Where its list of functions lies, and how long that is.
const EXPORTS: Rva = Rva(0x40);
const LEN: u32 = 0x100;
/// A function, by its name, and where it is.
const RUNS: (&str, Rva) = ("Runs", Rva(0x10));
/// This one lives in another library: its place is a text in the list itself.
const ELSEWHERE: (&str, Rva) = ("Elsewhere", Rva(0x110));
const OURS: (&str, Rva) = ("carrick_runs", Rva(0x20));
/// Its number is behind the last function.
const NONE: &str = "Number 4";

/// `Some.dll` with these functions. The names are in the list's own order, and it isn't that of the functions.
fn some_library() -> Vec<u8> {
    let mut all = vec![0; 0x200];
    let mut put = |at: Rva, what: &[u8]| {
        let at = at.0 as usize;
        all[at..at + what.len()].copy_from_slice(what)
    };
    let (functions, names, numbers) = (Rva(0x70), Rva(0x90), Rva(0xa0));
    put(
        EXPORTS,
        bytes_of(&ExportDirectory {
            characteristics: 0,
            time_date_stamp: 0,
            major_version: 0,
            minor_version: 0,
            name: Rva(0xb0),
            ordinal_base: 5,
            num_functions: 4,
            num_names: 4,
            functions,
            names,
            ordinals: numbers,
        }),
    );
    put(Rva(0xb0), b"Some.dll");
    put(ELSEWHERE.1, b"OTHER.Runs");
    // The first function has no name and no place. What follows the last one is no function.
    let places = [Rva(0), ELSEWHERE.1, OURS.1, RUNS.1, Rva(0x30)];
    put(
        functions,
        places.map(|at| bytes_of(&at).to_vec()).concat().as_slice(),
    );
    let all_names = [(NONE, 4u16), (ELSEWHERE.0, 1), (RUNS.0, 3), (OURS.0, 2)];
    for (nth, (name, number)) in (0..).zip(all_names) {
        let at = Rva(0xc0 + 16 * nth);
        put(at, name.as_bytes());
        put(Rva(names.0 + 4 * nth), bytes_of(&at));
        put(Rva(numbers.0 + 2 * nth), bytes_of(&number));
    }
    all
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn a_library_has_two_names() {
    let path = wide(r"C:\app.d\Some.dll");
    for name in [
        "Some.dll",
        "some.dll",
        "SOME.DLL",
        "some",
        "Some",
        r"C:\app.d\Some.dll",
        r"c:\APP.d\some",
    ] {
        assert!(means(&wide(name), &path), "it's called {name}, too");
    }
    for name in [
        r"C:\Some.dll",
        r"app.d\some.dll",
        r"\some.dll",
        r"C:\app.d\",
    ] {
        let is = means(&wide(name), &path);
        assert!(!is, "it isn't in this folder: {name}");
    }
    for name in [
        "",
        "some.",
        "some.dl",
        "some.dll2",
        "som",
        ".dll",
        "some.dll.dll",
        "C:/app.d/some.dll",
        "s\u{f8}me",
    ] {
        assert!(!means(&wide(name), &path), "it isn't called {name}");
    }
    // The program itself has no path here.
    for name in ["", ".dll", "some"] {
        assert!(!means(&wide(name), &[]), "{name} is the program");
    }
    // Letters of other alphabets are large and small too.
    assert!(means(&wide("\u{e4}.x"), &wide("C:\\\u{c4}.X")));
    // A file that offers nothing.
    let all = some_library();
    let none = Library::new(
        Image::in_memory(&all),
        Rva(0x1000),
        LEN,
        Numbers::OF_ITS_FILE,
    );
    assert_eq!(none.function(Called::Name(b"Runs")), None);
}
/// `rust_asks.exe` has asked real Windows about most of these.
#[test]
fn a_set_has_a_number() {
    for name in [
        "api-ms-win-core-synch-l1-2-0.dll",
        "api-ms-win-core-synch-l1-2-0",
        "API-MS-WIN-CORE-SYNCH-L1-2-0.DLL",
        "api-ms-win-core-synch-l1-2-99.dll",
        "api-ms-win-core-file-l1-1-0.dll",
        "api-ms-win-core-heap-l1-1-0.dll",
    ] {
        assert!(is_a_set(&wide(name)), "{name} is no set");
    }
    for name in [
        "",
        ".dll",
        "kernelbase.dll",
        "api-ms-win-core-synch-l1-2-",
        "api-ms-win-core-synch-l1-2-.dll",
        "api-ms-win-core-synch-l1-2.dll",
        "api-ms-win-core-synch-l1-2-x.dll",
        "api-ms-win-core-synch-l1-2-0.",
        "api-ms-win-core-synch-l1-2-0.dll.dll",
        "api-ms-win-core-synch-l1-99-0.dll",
        "api-ms-win-core-synch-l99-1-0.dll",
        "api-ms-win-core-nobody-l1-1-0.dll",
        "ext-ms-win-nobody-l1-1-0.dll",
        "api-ms-win-crt-runtime-l1-1-0.dll",
    ] {
        assert!(!is_a_set(&wide(name)), "{name} is a set");
    }
}
fn its(all: &[u8]) -> Library<'_> {
    Library::new(Image::in_memory(all), EXPORTS, LEN, Numbers::OF_ITS_FILE)
}
#[test]
fn a_function_has_its_exact_name() {
    let all = some_library();
    let asks = |name: &'static str| its(&all).function(Called::Name(name.as_bytes()));
    assert_eq!(asks("Runs"), Some(Found::Here(RUNS.1)));
    for name in ["runs", "Run", "Runs2", "", "Missing"] {
        assert_eq!(asks(name), None, "{name}");
    }
    assert_eq!(asks(OURS.0), None, "it's only for ourselves");
    let elsewhere = Found::Elsewhere {
        library: b"OTHER",
        wanted: Called::Name(b"Runs"),
    };
    assert_eq!(asks(ELSEWHERE.0), Some(elsewhere), "a text is no function");
    assert_eq!(asks(NONE), None, "there is no such number");
}
/// `late_ends.json`: `a.b.says` is `says` in the file `a.b`.
#[test]
fn the_last_point_divides() {
    for (text, library) in [
        ("a.b.Runs", "a.b"),
        ("a.Runs", "a"),
        ("a.b.c.Runs", "a.b.c"),
    ] {
        let all = sends_to(text);
        let found = its(&all).function(Called::Name(ELSEWHERE.0.as_bytes()));
        let elsewhere = Found::Elsewhere {
            library: library.as_bytes(),
            wanted: Called::Name(b"Runs"),
        };
        assert_eq!(found, Some(elsewhere), "it stands before the last point")
    }
}
/// The first one has the number that the library says, and that is 5 here.
#[test]
fn a_function_has_a_number() {
    let all = some_library();
    let asks = |number| its(&all).function(Called::Number(number));
    assert_eq!(
        asks(8),
        Some(Found::Here(RUNS.1)),
        "the number is the library's own"
    );
    // The first one has no place, and there are four.
    for number in [0, 3, 4, 5, 9, u16::MAX] {
        assert_eq!(asks(number), None, "nothing has the number {number}");
    }
    let ours = Library::new(Image::in_memory(&all), EXPORTS, LEN, Numbers::OURS);
    assert_eq!(ours.function(Called::Number(8)), None, "it isn't Windows'");
}
/// `Some.dll`, which sends whoever wants `Elsewhere` to this place.
fn sends_to(text: &str) -> Vec<u8> {
    let mut all = some_library();
    let at = ELSEWHERE.1.0 as usize;
    all[at..at + text.len()].copy_from_slice(text.as_bytes());
    all[at + text.len()] = 0;
    all
}
#[test]
fn a_program_is_sent_on() {
    const ELSE: Called = Called::Name(ELSEWHERE.0.as_bytes());
    // Each one sends it to the next one, whose name is a letter. The last one has it.
    let follows = |last: u8, text: &str| {
        let all: Vec<_> = (b'b'..=last)
            .map(|next| sends_to(&format!("{}.Elsewhere", char::from(next))))
            .chain([sends_to(text)])
            .collect();
        its(&all[0]).follows(b'a', ELSE, |name| {
            let [name] = name else { return None };
            Some((*name, its(all.get(usize::from(name.checked_sub(b'a')?))?)))
        })
    };
    assert_eq!(follows(b'a', "a.Runs"), Ok((b'a', RUNS.1)));
    assert_eq!(follows(b'a', "a.#8"), Ok((b'a', RUNS.1)), "by a number");
    assert_eq!(
        follows(b'p', "a.Runs"),
        Ok((b'a', RUNS.1)),
        "it's sent on 16 times"
    );
    assert_eq!(
        follows(b'q', "a.Runs"),
        Err(Win32Error::PROC_NOT_FOUND),
        "and no more"
    );
    assert_eq!(follows(b'c', "b.Runs"), Ok((b'b', RUNS.1)));
    let circle = follows(b'a', "a.Elsewhere");
    assert_eq!(circle, Err(Win32Error::PROC_NOT_FOUND), "in a circle");
    let nobody = follows(b'a', "z.Runs");
    assert_eq!(nobody, Err(Win32Error::MOD_NOT_FOUND), "to nobody");
    for text in ["a.Missing", "a.carrick_runs", "aRuns", "a.", "a.#", "a.#x"] {
        let its = follows(b'a', text);
        assert_eq!(its, Err(Win32Error::PROC_NOT_FOUND), "{text}");
    }
    assert_eq!(follows(b'a', "a.#4"), Err(Win32Error::INVALID_ORDINAL));
}
/// A program that ends because of a function names the one that nobody has, and not the one that sends to it.
#[test]
fn the_last_one_that_was_asked_lacks_it() {
    let last = |text: &str, wanted: Called<'_>| {
        let (one, other) = (sends_to("b.Elsewhere"), sends_to(text));
        let its = its(&one).looks((), wanted, |name| (name == b"b").then(|| ((), its(&other))));
        let no = its.expect_err("nobody has it");
        let said = no.sent_to.map(|(library, wanted)| {
            let library = String::from_utf8_lossy(library).into_owned();
            match wanted {
                Called::Name(name) => (library, String::from_utf8_lossy(name).into_owned()),
                Called::Number(number) => (library, format!("#{number}")),
            }
        });
        (no.why, said)
    };
    let to = |library: &str, function: &str| Some((library.into(), function.into()));
    let wanted = Called::Name(ELSEWHERE.0.as_bytes());
    let (no_function, no_library) = (Win32Error::PROC_NOT_FOUND, Win32Error::MOD_NOT_FOUND);
    for (text, wanted, right) in [
        ("b.Missing", wanted, (no_function, to("b", "Missing"))),
        ("b.#4", wanted, (Win32Error::INVALID_ORDINAL, to("b", "#4"))),
        ("z.Runs", wanted, (no_library, to("z", "Runs"))),
        ("b.Runs", Called::Name(b"Missing"), (no_function, None)),
    ] {
        assert_eq!(last(text, wanted), right, "the one that was asked last");
    }
}
/// Whatever stands there, it's looked through once and never read outside of it.
#[test]
fn any_changed_byte_has_an_answer() {
    let mut all = some_library();
    for at in 0..all.len() {
        let was = all[at];
        for bit in 0..8 {
            all[at] = was ^ (1 << bit);
            for wanted in [
                Called::Name(b"Runs"),
                Called::Name(b"Missing"),
                Called::Name(b"Elsewhere"),
                Called::Number(6),
                Called::Number(8),
            ] {
                let its = its(&all);
                let same = |_: &[u8]| Some(((), its));
                let (Ok(_) | Err(_)) = its.follows((), wanted, same);
            }
        }
        all[at] = was;
    }
}
/// The numbers are those of `library_names.json`: 19 letters need room for 20.
#[test]
fn a_text_needs_room_for_its_zero() {
    let answers = [0, 19, 20, 260].map(|room| fits(19, room));
    assert_eq!(answers, [Err(20), Err(20), Ok(19), Ok(19)], "with its zero");
}

#[test]
fn a_path_names_a_file_in_a_folder() {
    let folder = br"C:\Windows\system32";
    let of = |path: &str| {
        let path = wide(path);
        in_folder(&path, folder).map(String::from_utf16_lossy)
    };
    assert_eq!(
        of(r"C:\Windows\system32\some.dll").as_deref(),
        Some("some.dll")
    );
    assert_eq!(of(r"c:\WINDOWS\System32\Some").as_deref(), Some("Some"));
    assert_eq!(of(r"C:\Windows\system32xsome.dll"), None, "another folder");
    for no in [
        "",
        "some.dll",
        r"C:\Windows\system32",
        r"D:\Windows\system32\some.dll",
    ] {
        assert_eq!(of(no), None, "{no}");
    }
}

/// `GetModuleHandleExW` (`runtime_calls.json`).
#[test]
fn a_library_is_looked_for_as_on_windows() {
    for flags in [0, 1, 2] {
        assert_eq!(Finds::of(flags), Ok(Finds::AName));
        assert_eq!(Finds::of(flags | 4), Ok(Finds::AnAddress))
    }
    for flags in [3, 7, 8] {
        let refused = Err(Win32Error::INVALID_PARAMETER);
        assert_eq!(Finds::of(flags), refused, "nobody can mean that")
    }
}
/// The same rule as for a file's list of imports.
#[test]
fn a_library_for_c_is_windows_own() {
    let wide = |name: &str| name.encode_utf16().collect::<Vec<_>>();
    for name in ["ucrtbase.dll", "UCRTBASE.DLL", "UcrtBase"] {
        let may = may_lie_beside(&wide(name));
        assert!(!may, "only Windows' own folder has it: {name}")
    }
    for name in ["ucrtbase2.dll", "addon.node", "a"] {
        assert!(may_lie_beside(&wide(name)), "{name}")
    }
    let ending = |name: &str| its_ending(&wide(name));
    assert_eq!(ending("addon.node"), b"", "its name is whole");
    assert_eq!(ending("a"), b".dll")
}
/// `GetModuleHandleExW` (`late_libraries.json`): without a flag it counts like a load, and a pin is for good.
#[test]
fn a_look_does_not_count() {
    for by_address in [0, 4] {
        assert_eq!(Finds::counts(by_address), 1);
        assert_eq!(Finds::counts(1 | by_address), 2);
        assert_eq!(Finds::counts(2 | by_address), 0, "it only looks");
    }
}

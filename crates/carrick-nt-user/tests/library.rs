//! Libraries and functions by their names. `library_names.exe` compares the same with real Windows.
use carrick_nt_abi::{Win32Error, exports::ExportDirectory};
use carrick_nt_user::{Finds, Image, Library, Rva, fits, in_folder, is_a_set, means};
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
    let none = Library::new(Image::in_memory(&all), Rva(0x1000), LEN);
    assert_eq!(none.function(b"Runs"), None);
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
#[test]
fn a_function_has_its_exact_name() {
    let all = some_library();
    let its = Library::new(Image::in_memory(&all), EXPORTS, LEN);
    assert_eq!(its.function(b"Runs"), Some(RUNS.1));
    for name in ["runs", "Run", "Runs2", "", "Missing"] {
        assert_eq!(its.function(name.as_bytes()), None, "{name}");
    }
    assert_eq!(
        its.function(OURS.0.as_bytes()),
        None,
        "it's only for ourselves"
    );
    assert_eq!(
        its.function(ELSEWHERE.0.as_bytes()),
        None,
        "a text is no function"
    );
    assert_eq!(
        its.function(NONE.as_bytes()),
        None,
        "there is no such number"
    );
}
/// Whatever stands there, it's looked through once and never read outside of it.
#[test]
fn any_changed_byte_has_an_answer() {
    let mut all = some_library();
    for at in 0..all.len() {
        let was = all[at];
        for bit in 0..8 {
            all[at] = was ^ (1 << bit);
            let its = Library::new(Image::in_memory(&all), EXPORTS, LEN);
            for name in ["Runs", "Missing"] {
                its.function(name.as_bytes());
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

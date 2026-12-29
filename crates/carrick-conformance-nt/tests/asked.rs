//! Nothing in our libraries is a guess: real Windows has been asked about each function that they offer.
use carrick_conformance_nt::{
    asked::{asks_about, offered, unasked, Function},
    programs::{root, C_LIBRARY, HELLO_CONSOLE, KERNEL32, NTDLL},
    CensusReport,
};
use std::{collections::BTreeSet, fs};

#[test]
fn every_export_has_its_question() {
    let left = unasked().expect("our files can be read");
    let left: Vec<_> = left
        .iter()
        .map(|one| format!("{} in {}", one.name, one.library))
        .collect();
    assert_eq!(
        left, [""; 0],
        "nobody has asked Windows about these. Record a program that calls them, or don't export them"
    );
}
/// Otherwise the test above could pass because it sees nothing.
#[test]
fn it_sees_what_is_there() {
    let function = |library: &str, name: &str| Function {
        library: library.into(),
        name: name.into(),
    };
    let [ntdll, kernel32] = [NTDLL, KERNEL32].map(|one| offered(&one).expect("it can be read"));
    assert!(ntdll.contains(&function("ntdll.dll", "NtWriteFile")));
    assert!(ntdll.contains(&function("ntdll.dll", "carrick_process_start")));
    assert!(kernel32.contains(&function("kernel32.dll", "WriteFile")));
    let asked = asks_about(&HELLO_CONSOLE).expect("it can be read");
    let asked: Vec<_> = asked.into_iter().collect();
    let names = ["ExitProcess", "GetStdHandle", "WriteFile"];
    assert_eq!(asked, names.map(|name| function("kernel32.dll", name)));
}
/// `docs/census/import-census.json` has four ordinary programs of Rust's, and `c_library` asks about all that they name. The compiler knows some of these
/// functions, and leaves out a call that changes nothing.
#[test]
fn c_library_asks_about_all_that_rust_programs_name() {
    let census = fs::read(root().join("docs/census/import-census.json")).expect("the census");
    let census: CensusReport = serde_json::from_slice(&census).expect("the census");
    let its = census.ranked_imports.into_iter().filter(|one| {
        let is_rusts = one.programs.iter().any(|name| name.starts_with("rust_"));
        is_rusts && one.module_or_contract.starts_with("api-ms-win-crt-")
    });
    let named: BTreeSet<_> = its.map(|one| one.symbol).collect();
    assert!(!named.is_empty(), "the census names nothing");
    let asked = asks_about(&C_LIBRARY).expect("it can be read").into_iter();
    let asked = asked.filter(|one| one.library.starts_with("api-ms-win-crt-"));
    assert_eq!(asked.map(|one| one.name).collect::<BTreeSet<_>>(), named);
}

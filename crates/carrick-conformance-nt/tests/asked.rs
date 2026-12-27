//! Nothing in our libraries is a guess: real Windows has been asked about each function that they offer.
use carrick_conformance_nt::{
    asked::{asks_about, offered, unasked, Function},
    programs::{HELLO_CONSOLE, KERNEL32, NTDLL},
};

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

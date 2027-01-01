//! The kept programs are what their sources make, and each has its hash in Git.
use carrick_built_files::Said;
use carrick_nt_programs::{KERNEL32, Sources, TEXT_FLAGS, every_file, folder, root};
use std::{fs::TryLockError, process::Command};

/// Each program has its hash in Git, and no library has one. All of them are there.
#[test]
fn each_program_has_its_hash() {
    let sums = folder().sums().expect("the hashes");
    let programs = every_file().filter(|one| one.said() == Said::InGit);
    let mut names: Vec<_> = programs.map(|one| one.file).collect();
    names.sort();
    assert_eq!(sums.names().collect::<Vec<_>>(), names);
    // Reading one compares it with its hash.
    every_file().for_each(|one| drop(one.read()));
}

/// Git has the hashes and no built file, also none that a merge has brought back. `git add` leaves them out by itself.
#[test]
fn git_has_no_built_file() {
    let git = |words: &[&str]| {
        let mut git = Command::new("git");
        let ran = git.current_dir(root()).args(words).output().expect("git");
        let said = String::from_utf8(ran.stdout).expect("names");
        said.lines().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(git(&["ls-files", "--", "*.exe", "*.dll"]), [""; 0]);
    let programs = every_file().filter(|one| one.said() == Said::InGit);
    let sums = programs.map(|one| format!("programs/sums/{}.sha256", one.file));
    let mut kept: Vec<_> = sums.chain(["programs/LICENSE-go".into()]).collect();
    kept.sort();
    assert_eq!(git(&["ls-files", "programs"]), kept);
    let of_the_build = ["programs/SHA256SUMS", "programs/ntdll.dll.sources"];
    let ours = every_file().map(|one| format!("programs/{}", one.file));
    let ours: Vec<_> = ours.chain(of_the_build.map(Into::into)).collect();
    let mut words = vec!["check-ignore", "--no-index"];
    words.extend(ours.iter().map(String::as_str));
    assert_eq!(git(&words), ours, "`.gitignore` leaves some of them in");
}

/// Another build of the same source gives the same file, to the last byte. The folder doesn't count, nor how long its name is. Somebody else's is
/// always another one.
///
/// One program and one library are enough here, but not any two: if the folder gets into the name of a part, only some files come out otherwise. These
/// two do, and `hello_console.exe` doesn't. `cargo xtask programs --check` builds all of them, and so does one job of each run on GitHub.
#[test]
fn another_folder_makes_the_same_files() {
    let sources = Sources::copied_to("a-folder-with-another-name").expect("a copy");
    let mut other = vec![TEXT_FLAGS, KERNEL32];
    other.retain(|one| one.build_from(&sources).expect("it builds") != one.read());
    let other: Vec<_> = other.iter().map(|one| one.file).collect();
    assert_eq!(other, [""; 0], "another folder makes others of these");
}

/// Whoever has a copy keeps it until they are done, also from another test run.
#[test]
fn a_copy_has_one_user() {
    const NAME: &str = "a-copy-for-one";
    let sources = Sources::copied_to(NAME).expect("a copy");
    let other = Sources::lock_of(NAME).expect("its lock");
    let is_held = matches!(other.try_lock(), Err(TryLockError::WouldBlock));
    assert!(is_held, "somebody else could take it away");
    drop(sources);
    other.lock().expect("nobody has it any more");
}

/// Without Go's archive and without the internet, the error says what is missing and not only that something can't be reached.
#[test]
fn go_is_named_if_it_cant_be_fetched() {
    let sources = Sources::copied_to("no-internet").expect("a copy");
    let ran = Command::new("sh")
        .arg(sources.folder().join("scripts/build-go-programs.sh"))
        .arg(sources.folder())
        .arg("go_prints_a_line")
        // Nobody listens there.
        .env("https_proxy", "http://127.0.0.1:1")
        .env_remove("no_proxy")
        .env_remove("NO_PROXY")
        .output()
        .expect("a shell");
    assert!(!ran.status.success(), "it can't have worked");
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(
        said.contains("go1.") && said.contains("isn't here"),
        "{said}"
    );
}

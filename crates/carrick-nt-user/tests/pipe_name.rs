//! What a program calls a pipe. All of it is in `named_pipes.json`, but for our own limit and where it says so.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{PipeName, WholePath, is_same_name};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
fn its(name: PipeName<'_>) -> String {
    let mut room = [0; PipeName::LONGEST];
    let all = name.written(&mut room);
    assert_eq!(all.len(), name.count(), "how long it is");
    String::from_utf16_lossy(all)
}
fn made(said: &str) -> Result<String, Win32Error> {
    let said = units(said);
    // The program's folder has nothing to do with it.
    let here = units("a folder");
    let path = WholePath::of(&said, &here).expect("something was said");
    PipeName::to_make(path).map(its)
}
fn opened(said: &str) -> Option<Result<String, Win32Error>> {
    let said = units(said);
    let path = WholePath::of(&said, &[]).expect("something was said");
    PipeName::to_open(path).map(|name| name.map(its))
}

#[test]
fn a_pipe_has_many_names() {
    for (said, name, why) in [
        (r"\\.\pipe\a pipe", "a pipe", "as the page has it"),
        (r"\\?\pipe\a pipe", "a pipe", "the other beginning"),
        (r"\\.\PIPE\a pipe", "a pipe", "in large letters"),
        ("//./pipe/a pipe", "a pipe", "with other slashes"),
        (r"\\.\pipe/a pipe", "a pipe", "with one other slash"),
        (r"\\.\pipe\\a pipe", "a pipe", "with one more"),
        (r"\\.\pipe\a pipe.", "a pipe", "a point goes"),
        (r"\\.\pipe\a\b", r"a\b", "a backslash is a letter"),
        (r"\\?\pipe\a\b", r"a\b", "here too"),
        (r"\\.\pipe\a/b", r"a\b", "a slash becomes one"),
        ("\\\\.\\pipe\\\u{e4}", "\u{e4}", "a letter that isn't ASCII"),
        // As Node calls them. A file can't have the second one's name.
        (r"\\?\pipe\uv\7-1", r"uv\7-1", "a child's"),
        (r"\\.\pipe\a?b*c:d", "a?b*c:d", "any letters"),
        // Windows says so on its page about names: nothing behind `\\?\` is changed.
        (r"\\?\pipe\a/b.", "a/b.", "as it is"),
    ] {
        assert_eq!(made(said), Ok(name.to_owned()), "{why}: {said}");
        assert_eq!(opened(said), Some(Ok(name.to_owned())), "{why}: {said}");
    }
    let same = |one: &str, other: &str| is_same_name(units(one), units(other));
    assert!(same("a pipe \u{e4}", "A Pipe \u{c4}"), "it's one name");
}
#[test]
fn a_name_is_no_pipes() {
    let nothing = Win32Error::FILE_NOT_FOUND;
    let (no_name, unwritten) = (Win32Error::INVALID_NAME, Win32Error::INVALID_FUNCTION);
    // The third is what `CreateFileW` says, or `None` if it looks for a file.
    for (said, to_make, to_open, why) in [
        ("a pipe", no_name, None, "a file"),
        (r"\tmp\a", no_name, None, "a file"),
        (r"C:\a", no_name, None, "a file"),
        (r"\\.\a", nothing, None, "another device"),
        (r"\\.\pipes\a", nothing, None, "another device"),
        (r"\\.\pipe\", no_name, Some(unwritten), "the list of all"),
        (
            r"\\.\pipe",
            Win32Error::ACCESS_DENIED,
            Some(unwritten),
            "the device",
        ),
        // What Windows says to whoever makes these two isn't in the record.
        (r"\\.\pipe\a\", no_name, Some(no_name), "a folder"),
        (
            r"\\?\pipe/a",
            nothing,
            Some(nothing),
            "pipe/ is no beginning",
        ),
    ] {
        assert_eq!(made(said), Err(to_make), "{why}: {said}");
        assert_eq!(opened(said), to_open.map(Err), "{why}: {said}");
    }
}
#[test]
fn a_pipes_name_has_an_end() {
    let too_long = Win32Error::PATH_NOT_FOUND;
    // So many letters in all.
    let of = |beginning: &str, count: usize| {
        let name = "n".repeat(count - beginning.len());
        (format!("{beginning}{name}"), name)
    };
    for (beginning, longest, refused) in [
        (r"\\.\pipe\", [255, 256, 257, 259], [260, 265, 300]),
        // Windows takes many more. The number is ours.
        (r"\\?\pipe\", [257, 265, 300, 512], [513, 600, 30_000]),
    ] {
        for count in longest {
            let (said, name) = of(beginning, count);
            assert_eq!(made(&said), Ok(name.clone()), "{count} letters");
            assert_eq!(opened(&said), Some(Ok(name)), "{count} letters");
        }
        for count in refused {
            let (said, _) = of(beginning, count);
            assert_eq!(made(&said).err(), Some(too_long), "one letter too many");
            assert_eq!(opened(&said), Some(Err(too_long)), "one letter too many");
        }
    }
    // It counts once it's tidied.
    let slashes = "/".repeat(300);
    assert_eq!(made(&format!("//./pipe{slashes}a")), Ok("a".to_owned()));
}
#[test]
fn only_one_beginning_can_be_waited_for() {
    let waits = |said: &str| {
        let said = units(said);
        let path = WholePath::of(&said, &[]).expect("something was said");
        PipeName::to_make(path).map(PipeName::may_be_waited_for)
    };
    assert_eq!(waits(r"\\.\pipe\a"), Ok(Ok(())));
    let refused = Ok(Err(Win32Error::BAD_PATHNAME));
    assert_eq!(waits(r"\\?\pipe\a"), refused, "Windows doesn't know it");
}

//! What a program hears about an error, and about its folder.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{FOLDER, Message, goes_to};

/// `FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_ARGUMENT_ARRAY | FORMAT_MESSAGE_IGNORE_INSERTS`, as Go passes them.
const LIKE_GO: u32 = 0x3200;
const ENGLISH: u32 = 0x409;
const GERMAN: u32 = 0x407;
const NOBODYS: u32 = 0x3ff;

fn text(how: u32, code: u32, language: u32) -> Result<String, u32> {
    let message = Message::of(how, code, language).map_err(Win32Error::as_u32)?;
    let letters: Vec<_> = message.letters().collect();
    assert_eq!(letters.len(), message.count());
    Ok(String::from_utf16(&letters).expect("letters"))
}
/// Each error that our libraries know, by its name in their source, so that nobody forgets a new one.
#[test]
fn every_error_of_ours_has_words() {
    let source = include_str!("../../carrick-nt-abi/src/error.rs");
    let names = source.lines().filter_map(|line| {
        let (name, its) = line
            .trim()
            .strip_prefix("pub const ")?
            .split_once(": Self = Self(")?;
        Some((name, its.trim_end_matches(");")))
    });
    let mut all = Vec::new();
    for (name, number) in names {
        let code = number.parse().unwrap_or(Win32Error::GUARD_PAGE.as_u32());
        let its = text(LIKE_GO, code, ENGLISH);
        let its = its.unwrap_or_else(|why| panic!("{name}: no words, error {why}"));
        assert!(
            its.is_ascii() && its.ends_with(".\r\n") && !its.contains('%'),
            "{name}: {its:?}"
        );
        assert!(!all.contains(&its), "{name} has the words of another one");
        all.push(its);
    }
    assert!(all.len() > 20, "the source looks different");
}
/// The numbers are Windows' (`pipes_and_words.json`), and the sentences are ours.
#[test]
fn an_error_has_words_of_ours() {
    let ours = text(LIKE_GO, 2, ENGLISH).expect("some words");
    assert_eq!(text(LIKE_GO, 2, 0).as_ref(), Ok(&ours), "in any language");
    assert_eq!(
        text(LIKE_GO, 0x8007_0002, 0),
        Ok(ours.clone()),
        "as an HRESULT"
    );
    let on_one_line = ours.replace("\r\n", " ");
    assert_eq!(text(LIKE_GO | 0xff, 2, 0), Ok(on_one_line), "on one line");
    for (how, code, language, error) in [
        (LIKE_GO, 9999, ENGLISH, 317),
        (LIKE_GO, 9999, 0, 317),
        (LIKE_GO, 0xc000_0005, ENGLISH, 317),
        (LIKE_GO, 2, GERMAN, 15100),
        (LIKE_GO, 9999, GERMAN, 15105),
        (LIKE_GO, 2, NOBODYS, 87),
        (LIKE_GO, 9999, NOBODYS, 87),
        (0x200, 2, ENGLISH, 87),
        // Nobody has written these: a string of the program's, a library's words, memory of its own, and short lines.
        (0x400, 2, ENGLISH, 1),
        (0x1a00, 2, ENGLISH, 1),
        (0x1300, 2, ENGLISH, 1),
        (LIKE_GO | 40, 2, ENGLISH, 1),
    ] {
        assert_eq!(
            text(how, code, language),
            Err(error),
            "{how:#x} {code} {language:#x}"
        );
    }
}
#[test]
fn only_one_folder_is_there() {
    let to = |path: &str| {
        let path: Vec<_> = path.encode_utf16().collect();
        goes_to(&path).map_err(Win32Error::as_u32)
    };
    assert_eq!(to(FOLDER), Ok(()));
    assert_eq!(to(r"c:\"), Ok(()));
    for bad in ["", r"C:\a|b", "a\nb"] {
        assert_eq!(to(bad), Err(123), "no folder can be called {bad:?}");
    }
    for other in [r"C:\no such folder", r"D:\", "é"] {
        assert_eq!(to(other), Err(2), "{other:?} isn't there");
    }
}

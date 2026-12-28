//! Which names are the same, and which fit a pattern (`file_rules.json`).
use carrick_nt_user::{fits_pattern, is_same_name};

/// `file_rules.json`: which file a program finds under another name.
#[test]
fn windows_says_which_names_are_the_same() {
    let same = |one: &str, other: &str| is_same_name(one.encode_utf16(), other.encode_utf16());
    for (one, other) in [
        ("hello.txt", "Hello.TXT"),
        ("\u{e4}", "\u{c4}"),
        ("\u{3c3}", "\u{3a3}"),
        ("", ""),
    ] {
        assert!(same(one, other), "{one} and {other} are one name");
        assert!(same(other, one), "{other} and {one} are one name");
    }
    for (one, other) in [
        ("\u{3a3}", "\u{3c2}"),
        ("\u{3c3}", "\u{3c2}"),
        ("\u{131}", "I"),
        ("\u{131}", "i"),
        ("k", "\u{212a}"),
        ("\u{10428}", "\u{10400}"),
        // Ours: the large form of this letter has two.
        ("\u{df}", "SS"),
        ("a", "ab"),
        ("ab", "a"),
        ("[", "{"),
    ] {
        assert!(!same(one, other), "{one} and {other} are two names");
        assert!(!same(other, one), "{other} and {one} are two names");
    }
    // Half of a letter is only itself.
    assert!(is_same_name([0xd801], [0xd801]), "they are one name");
    assert!(!is_same_name([0xd801], [0xd800]), "they are two names");
}

#[test]
fn a_pattern_fits_or_not() {
    let fits = |name: &str, pattern: &str| {
        let [name, pattern] = [name, pattern].map(|text| text.encode_utf16().collect::<Vec<_>>());
        fits_pattern(&name, &pattern)
    };
    for (name, pattern) in [
        ("hello.txt", "*"),
        ("hello.txt", "*.*"),
        ("hello", "*.*"),
        ("hello.txt", "hello.*"),
        ("hello.txt", "HELLO.TXT"),
        ("A0", "a?"),
        ("a.b.txt", "*.txt"),
        ("aab", "*ab"),
        ("abcbd", "a*b?"),
        ("a", "a**"),
    ] {
        assert!(fits(name, pattern), "{name} fits {pattern}");
    }
    for (name, pattern) in [
        ("a10", "A?"),
        ("a", "a?"),
        ("hello", "hello.txt"),
        ("hello.txt", "hello"),
        ("abc", "*b"),
        ("abc", ""),
    ] {
        assert!(!fits(name, pattern), "{name} doesn't fit {pattern}");
    }
}

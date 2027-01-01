//! Which names are the same, and which fit a pattern (`file_rules.json`).
use carrick_nt_user::{first_letter, fits_pattern, is_same_name, large_name};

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

/// All letters of a name as a folder has it.
fn letters(mut name: &[u8]) -> Vec<u32> {
    let mut all = Vec::new();
    while !name.is_empty() {
        let (is, long) = first_letter(name);
        all.push(is);
        name = &name[long..]
    }
    all
}
/// Whoever keeps names by their letters gives the same answer as whoever compares two of them.
#[test]
fn a_folder_knows_the_same_names() {
    for letter in '\0'..=char::MAX {
        let (is, long) = first_letter(letter.to_string().as_bytes());
        assert_eq!(long, letter.len_utf8(), "the length of {letter:?}");
        let mut units = [0; 2];
        let same = match letter.encode_utf16(&mut units) {
            [unit] => large_name([*unit]).map(u32::from).collect(),
            _ => vec![u32::from(letter)],
        };
        assert_eq!([is], same[..], "{letter:?}")
    }
    for (one, other) in [
        ("hello.\u{e4}", "HELLO.\u{c4}"),
        ("\u{10428}a", "\u{10428}A"),
    ] {
        let [one, other] = [one, other].map(|its| letters(its.as_bytes()));
        assert_eq!(one, other, "they are one name")
    }
}
/// No byte that is no text is the same as a letter, or as another such byte.
#[test]
fn a_bad_byte_is_no_letter() {
    let last = u32::from(char::MAX);
    for byte in 0x80..=0xff {
        // Alone, before a letter, and where a letter was cut off.
        for name in [&[byte][..], &[byte, b'a'], &[byte, 0xff, 0xff, 0xff]] {
            let (is, long) = first_letter(name);
            assert!(is > last, "{name:x?} begins with a letter: {is:x}");
            assert_eq!(long, 1, "{name:x?}");
            assert_eq!(is & 0xff, u32::from(byte), "{name:x?} is another byte")
        }
    }
    let cut = letters(&"\u{20ac}".as_bytes()[..2]);
    assert_eq!(
        cut.len(),
        2,
        "each byte of a part of a letter is for itself: {cut:x?}"
    );
    // Half of a letter of two units, as some programs write it.
    assert_eq!(letters(&[0xed, 0xa0, 0x81]).len(), 3, "it's no text")
}

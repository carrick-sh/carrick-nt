//! The words of an environment. `environment_rules.exe` compares what a program sees of them with real Windows.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{Which, Words};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
/// The list after that, with a `|` for each zero.
fn after(all: &str, name: &str, value: Option<&str>) -> Result<Option<String>, Win32Error> {
    let (all, name) = (units(all), units(name));
    let value = value.map(units);
    let new = Words::of(&all).with(&name, value.as_deref())?;
    Ok(new.map(|new| {
        let its: Vec<_> = new.units().collect();
        String::from_utf16_lossy(&its).replace('\0', "|")
    }))
}
fn sets(all: &str, name: &str, value: Option<&str>) -> String {
    let its = after(all, name, value).expect("a name that can be");
    its.expect("something changes")
}

#[test]
fn a_value_is_found_by_its_name() {
    let all = units("=C:=C:\\\0EMPTY=\0FOO=Bar=Baz\0Path=C:\\bin\0\0GONE=x\0\0");
    let of = |name| {
        let its = Words::of(&all).value(&units(name));
        its.map(String::from_utf16_lossy)
    };
    for (name, value) in [
        ("pAtH", Some("C:\\bin")),
        ("foo", Some("Bar=Baz")),
        ("=C:", Some("C:\\")),
        ("EMPTY", Some("")),
        ("", None),
        ("PAT", None),
        ("FOO=Bar", None),
        ("GONE", None),
    ] {
        assert_eq!(of(name).as_deref(), value, "the value of {name:?}");
    }
    assert_eq!(Words::of(&[0, 0]).value(&units("FOO")), None);
}
#[test]
fn a_new_word_has_its_place() {
    let all = "B=1\0d=2\0\0";
    for (name, whole) in [
        ("A", "A=v|B=1|d=2||"),
        ("=C:", "=C:=v|B=1|d=2||"),
        ("c", "B=1|c=v|d=2||"),
        ("D ", "B=1|d=2|D =v||"),
        ("ä", "B=1|d=2|ä=v||"),
    ] {
        assert_eq!(sets(all, name, Some("v")), whole, "a new word in its place");
    }
    assert_eq!(sets("\0", "A", Some("v")), "A=v||");
}
#[test]
fn a_name_keeps_its_first_letters() {
    let all = "B=1\0Path=2\0Z=3\0\0";
    let its = sets(all, "PATH", Some("v=w"));
    assert_eq!(its, "B=1|Path=v=w|Z=3||", "as it was written first");
    assert_eq!(sets(all, "z", Some("")), "B=1|Path=2|Z=||");
}
#[test]
fn a_word_is_taken_away() {
    assert_eq!(sets("B=1\0Path=2\0Z=3\0\0", "PATH", None), "B=1|Z=3||");
    assert_eq!(sets("B=1\0\0", "b", None), "||", "an empty list has two");
    assert_eq!(after("B=1\0\0", "A", None), Ok(None), "it isn't there");
}
#[test]
fn a_name_may_only_begin_with_equals() {
    for name in ["=C:", "="] {
        let its = after("\0", name, Some("v"));
        assert_eq!(its, Ok(Some(format!("{name}=v||"))), "Windows has it");
    }
    for name in ["", "A=B", "A="] {
        for value in [Some("v"), None] {
            let its = after("\0", name, value);
            assert_eq!(its, Err(Win32Error::INVALID_PARAMETER), "{name:?}");
        }
    }
}
#[test]
fn all_words_are_copied() {
    for all in ["A=1\0B=2\0\0", "\0\0"] {
        let all = units(all);
        assert_eq!(Words::of(&all).units().collect::<Vec<_>>(), all);
    }
}
#[test]
fn a_list_lies_where_a_program_can_have_one() {
    let highest = 0x7fff_ffff_fff0;
    for at in [16, 0x1_0000, highest] {
        assert_eq!(Which::at(at).map(Which::address), Some(at));
    }
    for at in [0, 8, highest + 16, u64::MAX - 15] {
        assert_eq!(Which::at(at), None, "{at:#x}");
    }
}

//! The words of an environment. `environment_rules.exe` compares what a program sees of them with real Windows.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{InBlock, Lists, Newest, Shared64, Which, Words};
use std::cell::{Cell, OnceCell};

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
fn a_list_has_room_for_all_of_it() {
    // An empty list, then all lengths up to the next multiple of 16 bytes, and a few long ones.
    for len in (2..=10u64).chain([11, 100, 4_097, 40_000]) {
        let list = || InBlock((0..len).map(|_| 7u16));
        let places: Vec<_> = list().each().map(|(at, _)| at).collect();
        assert_eq!(places.first(), Some(&16), "its own word has its place");
        assert!(places.windows(2).all(|two| two[1] == two[0] + 2));
        let ends = places.last().expect("it isn't empty") + 2;
        assert_eq!(list().bytes(), ends, "the block is too short");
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

/// A secret can be in there. So only the names are ever printed.
#[test]
fn nobody_prints_a_value() {
    let all = units("KEY=secret\0PATH=here\0\0");
    let all = Words::of(&all);
    let (name, value) = (units("NEW"), units("hidden"));
    let changed = all.with(&name, Some(&value)).expect("a good name");
    let said = format!("{all:?} {changed:?}");
    for name in ["KEY", "PATH", "NEW"] {
        assert!(said.contains(name), "no {name} in {said}");
    }
    for value in ["secret", "here", "hidden", "115", "104"] {
        assert!(!said.contains(value), "{value} is in {said}");
    }
}

/// The lists of a program, and what another thread does while one is made.
struct Program {
    newest: Newest<Shared64>,
    lists: [OnceCell<List>; 8],
    first: Vec<u16>,
    meanwhile: Cell<Option<(&'static str, &'static str)>>,
    is_full: Cell<bool>,
}
struct List {
    words: Vec<u16>,
    left: Shared64,
    is_gone: Cell<bool>,
}
impl Program {
    fn new() -> Program {
        Program {
            newest: Newest::new(Shared64::new(0)),
            lists: Default::default(),
            first: units("FIRST=1\0\0"),
            meanwhile: Cell::new(None),
            is_full: Cell::new(false),
        }
    }
    fn list(&self, which: Which) -> Option<&List> {
        let nth = usize::try_from(which.address() / 16).expect("a number");
        Some(self.lists[nth.checked_sub(1)?].get().expect("a list"))
    }
    fn sets(&self, name: &str, value: &str) -> Result<(), Win32Error> {
        let (name, value) = (units(name), units(value));
        self.newest.sets(self, &name, Some(&value))
    }
    fn value(&self, name: &str) -> Option<String> {
        let name = units(name);
        let its = |all: Words<'_>| all.value(&name).map(String::from_utf16_lossy);
        self.newest.reads(self, its)
    }
    /// Which of the lists that somebody has made are still there.
    fn there(&self) -> Vec<usize> {
        let all = self.lists.iter().enumerate();
        all.filter(|(_, one)| one.get().is_some_and(|its| !its.is_gone.get()))
            .map(|(nth, _)| nth + 1)
            .collect()
    }
}
impl Lists<Shared64> for Program {
    fn words(&self, which: Which) -> Words<'_> {
        Words::of(match self.list(which) {
            None => &self.first,
            Some(its) => {
                assert!(!its.is_gone.get(), "a list is read after it has gone");
                &its.words
            }
        })
    }
    fn left(&self, which: Which) -> Option<&Shared64> {
        self.list(which).map(|its| &its.left)
    }
    fn makes(&self, words: impl Iterator<Item = u16> + Clone) -> Result<Which, Win32Error> {
        if let Some((name, value)) = self.meanwhile.take() {
            self.sets(name, value).expect("the other thread is faster")
        }
        if self.is_full.get() {
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        }
        let free = self.lists.iter().position(|one| one.get().is_none());
        let nth = free.expect("few lists");
        let new = self.lists[nth].set(List {
            words: words.collect(),
            left: Shared64::new(0),
            is_gone: Cell::new(false),
        });
        assert!(new.is_ok(), "it was free");
        Ok(Which::at(16 * (nth as u64 + 1)).expect("a place"))
    }
    fn gives_back(&self, which: Which) {
        let its = self.list(which).expect("the first one never goes");
        assert!(!its.is_gone.replace(true), "it goes twice");
    }
}
/// The other thread comes while this one has the words, and that's no matter of luck: whoever reads calls it.
#[test]
fn a_word_is_set_while_somebody_reads() {
    let program = Program::new();
    program.sets("A", "one").expect("there is room");
    assert_eq!(program.there(), [1]);
    program.newest.reads(&program, |words| {
        program.sets("A", "two").expect("there is room");
        assert_eq!(program.there(), [1, 2], "it goes while somebody reads it");
        assert_eq!(program.value("A").as_deref(), Some("two"));
        let its = words.value(&units("A")).map(String::from_utf16_lossy);
        assert_eq!(its.as_deref(), Some("one"), "the words have changed");
    });
    assert_eq!(program.there(), [2], "it stays after its last reader");
    program.sets("A", "three").expect("there is room");
    assert_eq!(program.there(), [3], "nobody reads the one before");
}
/// Another thread sets a word after this one has read the list, and before its own is ready. So this one begins again.
#[test]
fn two_set_a_word_at_the_same_time() {
    let program = Program::new();
    program.sets("A", "one").expect("there is room");
    program.meanwhile.set(Some(("B", "theirs")));
    program.sets("A", "ours").expect("there is room");
    let both = ["A", "B", "FIRST"].map(|name| program.value(name));
    assert_eq!(
        both,
        ["ours", "theirs", "1"].map(|its| Some(its.to_string()))
    );
    // Its first try was number 3, because the other thread's was ready before that.
    assert_eq!(program.there(), [4], "a list that nobody has seen stays");
}
/// Neither no memory, nor a name that can't be, nor one that isn't there leaves a list with a reader for ever.
#[test]
fn what_fails_leaves_nothing_behind() {
    let program = Program::new();
    program.sets("A", "one").expect("there is room");
    program.is_full.set(true);
    assert_eq!(program.sets("A", "two"), Err(Win32Error::NOT_ENOUGH_MEMORY));
    program.is_full.set(false);
    assert_eq!(program.sets("A=B", "x"), Err(Win32Error::INVALID_PARAMETER));
    let none = program.newest.sets(&program, &units("NOBODY"), None);
    assert_eq!(none, Ok(()));
    assert_eq!(program.value("A").as_deref(), Some("one"));
    program.sets("A", "three").expect("there is room");
    assert_eq!(program.there(), [2], "somebody still counts as a reader");
}

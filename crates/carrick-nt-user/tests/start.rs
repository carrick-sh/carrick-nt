//! What a program hears that starts another one, as in `start_rules.json` and `child_rules.json`.
use carrick_nt_abi::{GuestVa, NtHandle, Win32Error};
use carrick_nt_user::{
    Attribute, AttributesHead, HandlesAt, Inherits, LONGEST_ENVIRONMENT, Line, Standard,
    StartFlags, StartupInfo, environment_len,
};
use carrick_wire::{Cursor, bytes_of};

const HANDLES: u64 = 0x2_0002;
const AT: GuestVa = GuestVa(0x5000);
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn a_program_without_a_line_gets_its_name() {
    let line = |line: &str| -> String {
        let (line, name) = (units(line), units("other.exe"));
        let its = Line::of(&line, &name).expect("a line");
        let all: Vec<_> = its.units().collect();
        assert_eq!(all.len(), its.count());
        String::from_utf16(&all).expect("letters")
    };
    assert_eq!(line(""), "\"other.exe\"");
    assert_eq!(line(r#" else  "a b" \ c "#), r#" else  "a b" \ c "#);
}
#[test]
fn a_line_may_be_so_long_and_no_longer() {
    let long = vec![u16::from(b'x'); 32_767];
    let of = |len: usize| Line::of(&long[..len], &[]).map(|its| its.count());
    assert_eq!(of(32_766), Ok(32_766));
    assert_eq!(
        of(32_767),
        Err(Win32Error::FILENAME_EXCED_RANGE),
        "one more"
    );
    let of = |len: usize| Line::of(&[], &long[..len]).map(|its| its.count());
    assert_eq!(of(32_764), Ok(32_766), "a name in quotes");
    assert_eq!(of(32_765), Err(Win32Error::FILENAME_EXCED_RANGE));
}
#[test]
fn an_environment_is_taken_as_it_is_given() {
    let wrong = Err(Win32Error::INVALID_PARAMETER);
    let whole = Ok(usize::MAX);
    for (all, len) in [
        // Out of order, a name twice, a folder of a drive, an empty value, and two signs.
        ("b=1\0A=2\0a1=3\0_=4\0C=5\0\0", whole),
        ("a=1\0A=2\0b=3\0a=4\0\0", whole),
        ("a=1\0=C:=C:\\somewhere\0\0", whole),
        ("a=\0b==c=\0\0", whole),
        ("\0", Ok(0)),
        ("a=1\0b\0\0", wrong),
        ("=1\0\0", wrong),
        ("=\0\0", wrong),
        // The memory is at its end.
        ("a=1\0", wrong),
        ("", wrong),
    ] {
        let len = len.map(|len| units(all).len().min(len));
        // Behind the last zero there may be no memory.
        let mut asked = 0;
        let its = units(all).into_iter().inspect(|_| asked += 1);
        assert_eq!(environment_len(its), len, "{all:?}");
        if let Ok(len) = len {
            assert_eq!(asked, len.max(1), "{all:?}: it looks behind the end");
        }
    }
}
#[test]
fn an_environment_has_an_end() {
    let all = |values: usize| {
        let value = std::iter::repeat_n(u16::from(b'x'), values);
        units("a=").into_iter().chain(value).chain([0, 0])
    };
    let most = LONGEST_ENVIRONMENT;
    assert_eq!(environment_len(all(most - 4)), Ok(most));
    let none = Err(Win32Error::NOT_ENOUGH_MEMORY);
    assert_eq!(environment_len(all(most - 3)), none);
    let mut asked = 0;
    let endless = std::iter::repeat_n(1, usize::MAX).inspect(|_| asked += 1);
    assert_eq!(environment_len(endless), none);
    assert!(asked <= most + 1, "it goes on after the limit");
}

fn info() -> StartupInfo {
    StartupInfo {
        cb: 112,
        flags: 0x100,
        input: NtHandle::from_raw(12),
        output: NtHandle::from_raw(16),
        error: NtHandle::from_raw(20),
        ..StartupInfo::default()
    }
}
const GO: u32 = 0x8_0400;
#[test]
fn a_program_is_told_three_handles() {
    let flags = StartFlags::of(GO).expect("Go's flags");
    assert!(flags.has_attributes() && flags.environment_is_wide());
    let own = Standard {
        input: NtHandle::from_raw(4),
        ..Standard::default()
    };
    let its = info();
    let told = Standard {
        input: its.input,
        output: its.output,
        error: its.error,
    };
    assert_eq!(its.standard(flags, Inherits::Marked, own), Ok(Some(told)));
    let nothing = its.standard(flags, Inherits::Nothing, own);
    assert_eq!(nothing, Ok(Some(Standard::default())), "nothing goes along");
    let says_nothing = StartupInfo { flags: 0, ..its };
    let has_list = StartupInfo {
        attributes: AT,
        ..says_nothing
    };
    let says = |its: StartupInfo, goes| its.standard(flags, goes, own);
    assert_eq!(says(says_nothing, Inherits::Marked), Ok(Some(own)));
    // On Windows it then has three handles with numbers of their own (`child_lists.json`).
    let nobody_does = "it is told of handles that it doesn't have";
    assert_eq!(
        says(says_nothing, Inherits::Nothing),
        Ok(None),
        "{nobody_does}"
    );
    assert_eq!(says(has_list, Inherits::Marked), Ok(None), "{nobody_does}");
}
/// A program must hear that nobody has done what it asked for.
#[test]
fn what_nobody_has_written_is_refused() {
    let no = Err(Win32Error::INVALID_FUNCTION);
    // For a debugger, in another console, out of its maker's job.
    for flag in [1, 0x10, 0x100_0000] {
        assert_eq!(StartFlags::of(GO | flag).map(|_| ()), no, "{flag:#x}");
    }
    let flags = StartFlags::of(GO).expect("Go's flags");
    let own = Standard::default();
    let its = info();
    let has_a_word = StartupInfo {
        reserved: AT,
        ..its
    };
    let is = has_a_word.standard(flags, Inherits::Marked, own);
    assert_eq!(is.map(|_| ()), no, "a reserved word");
    for (cb, flags) in [(104, GO), (0, GO), (112, 0x400), (120, GO)] {
        let flags = StartFlags::of(flags).expect("flags");
        let is = StartupInfo { cb, ..its }.standard(flags, Inherits::Marked, own);
        assert_eq!(is.map(|_| ()), Err(Win32Error::INVALID_PARAMETER), "{cb}");
    }
    let short = StartupInfo { cb: 104, ..its };
    let flags = StartFlags::of(0x400).expect("flags");
    assert!(
        short.standard(flags, Inherits::Marked, own).is_ok(),
        "no list"
    );
}
/// What libuv says for each child (`src/win/process.c`, MIT licence).
#[test]
fn a_child_of_libuvs_can_start() {
    // In the background, and one without a window. The second one doesn't come suspended.
    let flags = StartFlags::of(0x40c | 0x200).expect("a detached child");
    assert!(flags.comes_suspended());
    let flags = StartFlags::of(0x800_0400).expect("flags");
    assert!(!flags.comes_suspended());
    let own = Standard::default();
    // And whatever else somebody says (`start_info.json`).
    for more in [0, 0x1e, 0x4000_0000] {
        let its = StartupInfo {
            cb: 104,
            flags: 0x101 | more,
            show: 10,
            reserved_len: 40,
            reserved_2: AT,
            ..info()
        };
        let told = its.standard(flags, Inherits::Marked, own);
        let told = told.expect("nothing is refused").expect("it names them");
        assert_eq!(told.output, its.output);
        let like = its.starts_like();
        assert_eq!(
            (like.flags, like.show),
            (0x101 | more, 10),
            "a flag is lost"
        );
        assert!(
            like.block.is_null() && like.block_len == 0,
            "only the new program's own place counts"
        );
    }
}
/// Microsoft's pages have the fields one by one, and these are the places that follow for a program with 64 bits.
#[test]
fn the_startup_information_lies_as_on_windows() {
    let its = StartupInfo {
        show: 0x1111,
        reserved_2: GuestVa(0x2222),
        attributes: GuestVa(0x3333),
        ..info()
    };
    let bytes = bytes_of(&its);
    assert_eq!(bytes.len(), 112);
    let word = |at: usize| -> u64 { Cursor::new(&bytes[at..]).take().expect("a word") };
    let all = [60, 64, 72, 80, 88, 96, 104].map(word);
    assert_eq!(all[0] & 0xffff_ffff, 0x100);
    assert_eq!(all[1] & 0xffff, 0x1111);
    assert_eq!(all[2..], [0x2222, 12, 16, 20, 0x3333]);
}

#[test]
fn a_list_of_attributes_is_as_long_as_on_windows() {
    let all = [0, 1, 2, 3].map(AttributesHead::len);
    assert_eq!(all, [24, 48, 72, 96].map(Some));
}
#[test]
fn a_list_takes_the_handles_once() {
    let mut head = AttributesHead::new(2);
    let mut list = [Attribute::default(); 2];
    assert_eq!(head.handles(&list), None, "nobody has said anything");
    for (which, len, why) in [
        (HANDLES, 0, Win32Error::BAD_LENGTH),
        (HANDLES, 4, Win32Error::BAD_LENGTH),
        (0x1234, 8, Win32Error::NOT_SUPPORTED),
        // Another one's parent.
        (0x2_0000, 8, Win32Error::NOT_SUPPORTED),
    ] {
        let is = head.takes(&list, which, AT, len).map(|_| ());
        assert_eq!(is, Err(why), "{which:#x} {len}");
    }
    let (place, its) = head.takes(&list, HANDLES, AT, 24).expect("it has room");
    list[place] = its;
    let there = HandlesAt { at: AT, count: 3 };
    assert_eq!(head.handles(&list), Some(there));
    let again = head.takes(&list, HANDLES, AT, 8).map(|_| ());
    assert_eq!(again, Err(Win32Error::GEN_FAILURE), "the same once more");
    let mut none = AttributesHead::new(0);
    assert!(none.takes(&[], HANDLES, AT, 8).is_err(), "it has no room");
}

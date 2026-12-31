//! Which of two texts comes first (`CompareStringOrdinal`). Until Windows has been asked, the answers are those of Microsoft's page.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{
    Compare,
    Stands::{self, Before, Behind, Beside},
};

/// The lengths say how many units count. As in `kernel32`, somebody reads no further than that, or than the first zero for -1, and that zero comes along.
fn compared(one: (&str, i32), other: (&str, i32), any_size: i32) -> Result<Stands, Win32Error> {
    let its = Compare::of(one.1, other.1, any_size)?;
    let units = |(text, len): (&str, i32)| -> Vec<u16> {
        let mut all = text.encode_utf16();
        match usize::try_from(len) {
            Ok(most) => all.take(most).collect(),
            Err(_) => {
                let before: Vec<_> = all.by_ref().take_while(|unit| *unit != 0).collect();
                [&before[..], &[0]].concat()
            }
        }
    };
    Ok(its.texts(units(one).into_iter(), units(other).into_iter()))
}
/// Both are as long as they are.
fn beside(one: &str, other: &str, any_size: i32) -> Stands {
    let len = |text: &str| text.encode_utf16().count() as i32;
    let its = compared((one, len(one)), (other, len(other)), any_size);
    its.expect("these can be compared")
}
/// The second answer is the one without regard to large and small letters.
#[test]
fn a_text_stands_where_its_numbers_say() {
    for (one, other, exact, any_size) in [
        ("abc", "abc", Beside, Beside),
        ("abc", "abd", Before, Before),
        ("ab", "abc", Before, Before),
        ("", "", Beside, Beside),
        ("", "a", Before, Before),
        ("abc", "ABC", Behind, Beside),
        ("a", "B", Behind, Before),
        // The large letters count then, and `_` is behind them.
        ("_", "a", Before, Behind),
        ("\u{e4}", "\u{c4}", Behind, Beside),
        ("\u{df}", "ss", Behind, Behind),
        // By the numbers of the letters it's the other way round.
        ("\u{ff21}", "\u{10400}", Behind, Behind),
    ] {
        for (any_size, expected) in [(0, exact), (1, any_size)] {
            let is = beside(one, other, any_size);
            assert_eq!(is, expected, "{one:?} and {other:?}, {any_size}");
            let turned = match expected {
                Before => Behind,
                Beside => Beside,
                Behind => Before,
            };
            let is = beside(other, one, any_size);
            assert_eq!(is, turned, "{other:?} and {one:?}, {any_size}");
        }
    }
    assert_eq!([Before, Beside, Behind].map(Stands::as_i32), [1, 2, 3]);
}
#[test]
fn a_text_ends_where_it_says() {
    let is = |one, other| compared(one, other, 0).expect("these can be compared");
    let up_to_the_zero = is(("ab\0c", -1), ("ab\0d", -1));
    assert_eq!(up_to_the_zero, Beside, "both end at the zero");
    let two = is(("abx", 2), ("ab\0", -1));
    assert_eq!(two, Beside, "the zero is no letter of it");
    let inside = is(("ab\0c", 4), ("ab\0d", 4));
    assert_eq!(inside, Before, "it goes on behind the zero");
    let with_it = is(("ab\0", 3), ("ab\0", -1));
    assert_eq!(with_it, Behind, "it goes on behind the zero");
    assert_eq!(is(("ab", 0), ("cd", 0)), Beside, "nothing of each");
}
#[test]
fn a_wrong_number_compares_nothing() {
    let wrong = Err(Win32Error::INVALID_PARAMETER);
    for len in [-2, i32::MIN] {
        for (one, other) in [(len, 1), (1, len)] {
            let is = compared(("a", one), ("a", other), 0);
            assert_eq!(is, wrong, "a length of {len}");
        }
    }
    for yes in [2, -1, i32::MIN] {
        let is = compared(("a", 1), ("a", 1), yes);
        assert_eq!(is, wrong, "a yes that is no 1");
    }
}

//! Texts in UTF-8 and in UTF-16. The lines are those of `rust_asks.json`, and
//! Rust's own library knows which letters are good.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{CODE_PAGE, Into, Length, Rewrite};

const NOTHING: u16 = 0x2d;
/// `ERROR_NO_UNICODE_TRANSLATION`.
const DAMAGED: Result<i32, u32> = Err(1113);

fn wide(how: u32, text: &[u8], room: i32) -> (Result<i32, u32>, Vec<u16>) {
    let mut to = vec![NOTHING; 8];
    let turn = Rewrite::of(Into::Wide, CODE_PAGE, how, text.len() as i32, room);
    let done = turn.and_then(|turn| turn.widens(text.iter().copied(), |at, unit| to[at] = unit));
    (done.map_err(Win32Error::as_u32), to)
}
fn narrow(how: u32, text: &[u16], room: i32) -> (Result<i32, u32>, Vec<u8>) {
    let mut to = vec![NOTHING as u8; 12];
    let turn = Rewrite::of(Into::Narrow, CODE_PAGE, how, text.len() as i32, room);
    let done =
        turn.and_then(|turn| turn.narrows(text.iter().copied(), |at, byte| to[at] = byte, |_| ()));
    (done.map_err(Win32Error::as_u32), to)
}
#[test]
fn a_letter_comes_whole_or_not_at_all() {
    let text = [0x61, 0xe9, 0x20ac, 0xd83e, 0xdd80];
    let (done, to) = narrow(0x80, &text, 7);
    assert_eq!(done, Err(122));
    assert_eq!(
        to[..7],
        *b"a\xc3\xa9\xe2\x82\xac-",
        "half a letter has come"
    );
}
/// `node_again.json`: a program hears it if the text ends, also with an error, and nothing if the room ends before.
#[test]
fn a_program_hears_of_a_replaced_letter() {
    let says = |how, text: &[u16], room| {
        let mut was = None;
        let turn = Rewrite::of(Into::Narrow, 0, how, text.len() as i32, room);
        let turn = turn.expect("a good question");
        let done = turn.narrows(text.iter().copied(), |_, _| (), |its| was = Some(its));
        (done.map_err(Win32Error::as_u32), was)
    };
    let (good, half) = ([0x61, 0xe9, 0x62], [0x61, 0xd800, 0x62]);
    assert_eq!(says(0x400, &good, 6), (Ok(4), Some(false)), "a good text");
    assert_eq!(
        says(0x400, &half, 6),
        (Ok(5), Some(true)),
        "it was replaced"
    );
    assert_eq!(says(0x400, &half, 0), (Ok(5), Some(true)), "only the room");
    assert_eq!(says(0x80, &half, 6), (Err(1113), Some(true)), "an error");
    assert_eq!(says(0x400, &good, 2), (Err(122), None), "too little room");
}
#[test]
fn half_of_a_pair_may_come() {
    let (done, to) = wide(8, "aé€🦀".as_bytes(), 4);
    assert_eq!(done, Err(122));
    let becomes = [0x61, 0xe9, 0x20ac, 0xd83e, NOTHING];
    assert_eq!(to[..5], becomes, "the first half is missing");
}
#[test]
fn a_question_for_the_room_writes_nothing() {
    let (done, to) = wide(8, "aé€🦀".as_bytes(), 0);
    assert_eq!(done, Ok(5));
    assert_eq!(to, [NOTHING; 8], "it has written");
    let (done, to) = narrow(0x80, &[0x61, 0xe9, 0x20ac, 0xd83e, 0xdd80], 0);
    assert_eq!(done, Ok(10));
    assert_eq!(to, [NOTHING as u8; 12], "it has written");
}
/// Three bytes for each unit are more than 2^31 then. Nobody has asked Windows.
#[test]
fn a_count_is_never_negative() {
    let ask = |len| {
        let turn = Rewrite::of(Into::Narrow, CODE_PAGE, 0, len, 0).expect("a good question");
        let text = core::iter::repeat_n(0x20ac, len as usize);
        turn.narrows(text, |_, _| (), |_| ())
            .map_err(Win32Error::as_u32)
    };
    let long = ask(0x2aaa_aaab);
    assert_eq!(long, Err(87), "a count that no program understands");
}
#[test]
fn a_damaged_letter_is_as_long_as_on_windows() {
    for (text, becomes) in [
        (&b"a\xffb"[..], &[0x61, 0xfffd, 0x62][..]),
        (b"a\xe2\x82b", &[0x61, 0xfffd, 0x62]),
        (b"a\xed\xa0\x80b", &[0x61, 0xfffd, 0xfffd, 0x62]),
        (b"a\xc0\x80b", &[0x61, 0xfffd, 0xfffd, 0x62]),
        (b"a\xf4\x90\x80\x80b", &[0x61, 0xfffd, 0xfffd, 0xfffd, 0x62]),
    ] {
        let (done, to) = wide(0, text, 8);
        assert_eq!(
            &to[..becomes.len()],
            becomes,
            "{text:x?} becomes something else"
        );
        assert_eq!(done, Ok(becomes.len() as i32), "{text:x?}");
        let (done, same) = wide(8, text, 8);
        assert_eq!(
            (done, same),
            (DAMAGED, to),
            "a damaged text passes: {text:x?}"
        );
    }
}
#[test]
fn a_wrong_number_has_its_error() {
    let of = |page, how, len, room| {
        let turn = Rewrite::of(Into::Wide, page, how, len, room);
        turn.map(|turn| turn.length).map_err(Win32Error::as_u32)
    };
    assert_eq!(of(CODE_PAGE, 8, -2, 1), Ok(Length::ToItsZero));
    assert_eq!(of(0, 0, 3, 0), Ok(Length::Units(3)));
    assert_eq!(of(CODE_PAGE, 0, 0, 1), Err(87));
    assert_eq!(of(CODE_PAGE, 0, 1, -1), Err(87));
    assert_eq!(of(9_999, 0, 1, 1), Err(87));
    assert_eq!(of(CODE_PAGE, 0x4000, 1, 1), Err(1004));
    assert_eq!(of(CODE_PAGE, 0x4000, 0, 1), Err(87));
}
/// `text_flags.json`: a flag for other code pages changes nothing, alone and beside the strict one.
#[test]
fn only_the_strict_flag_counts() {
    let ends = |count: Result<i32, Win32Error>| count.map_err(Win32Error::as_u32);
    for other in 0..8 {
        for (strict, expected) in [(0, Ok(3)), (8, Err(1113))] {
            let how = other | strict;
            let turn = Rewrite::of(Into::Wide, 0, how, 3, 8).expect("a good question");
            let its = turn.widens(b"a\xc3b".iter().copied(), |_, _| ());
            assert_eq!(
                ends(its),
                expected,
                "a damaged text, and the flags {how:#x}"
            );
        }
    }
    for other in [0, 0x200, 0x210, 0x220, 0x240, 0x400] {
        for (strict, expected) in [(0, Ok(5)), (0x80, Err(1113))] {
            let how = other | strict;
            let turn = Rewrite::of(Into::Narrow, 0, how, 3, 8).expect("a good question");
            let its = turn.narrows([0x61, 0xd800, 0x62].into_iter(), |_, _| (), |_| ());
            assert_eq!(
                ends(its),
                expected,
                "half of a pair, and the flags {how:#x}"
            );
        }
    }
}
/// Every text of one to four bytes from both sides of each border.
#[test]
fn rust_knows_the_same_letters() {
    const BORDERS: [u8; 24] = [
        0, 0x41, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xc1, 0xc2, 0xdf, 0xe0, 0xe1,
        0xec, 0xed, 0xee, 0xef, 0xf0, 0xf1, 0xf4, 0xf5, 0xff,
    ];
    let mut good = 0;
    for nth in 0..BORDERS.len().pow(4) {
        let all = [1, 24, 24 * 24, 24 * 24 * 24].map(|step| BORDERS[nth / step % 24]);
        for text in (1..=4).map(|len| &all[..len]) {
            let ask = Rewrite::of(Into::Wide, 0, 8, 1, 8).expect("a good question");
            let (mut to, mut len) = ([0; 8], 0);
            let done = ask.widens(text.iter().copied(), |at, unit| {
                to[at] = unit;
                len = at + 1
            });
            let to = &to[..len];
            let Ok(same) = core::str::from_utf8(text) else {
                assert_eq!(done.map_err(Win32Error::as_u32), DAMAGED, "{text:x?}");
                continue;
            };
            good += 1;
            assert!(
                same.encode_utf16().eq(to.iter().copied()),
                "{text:x?}: {to:x?}"
            );
            let ask = Rewrite::of(Into::Narrow, 0, 0x80, 1, 8).expect("a good question");
            let mut back = [0; 8];
            let done = ask.narrows(to.iter().copied(), |at, byte| back[at] = byte, |_| ());
            assert_eq!(done, Ok(text.len() as i32));
            assert_eq!(&back[..text.len()], text);
        }
    }
    assert!(good > 0, "none was good");
}

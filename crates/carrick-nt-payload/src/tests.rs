use super::*;
extern crate std;
use std::{vec, vec::Vec};

fn va(at: u64) -> UserVa {
    UserVa::new(at).expect("in a program's half")
}
fn pages(at: u64, pages: usize) -> VaRange {
    VaRange {
        start: va(at),
        pages: Pages(pages),
    }
}
const START: Start = {
    let at = UserVa::LOWEST;
    Start {
        pc: at,
        sp: at,
        entry: at,
        thread: at,
        exceptions: at,
    }
};
const READ: Rights = Rights {
    write: false,
    execute: false,
};
const WRITE: Rights = Rights {
    write: true,
    ..READ
};
const EXECUTE: Rights = Rights {
    execute: true,
    ..READ
};
const BOTH: Rights = Rights {
    write: true,
    execute: true,
};
/// The launch's own bytes, for as many parts as have some.
const OWN: [u8; 7] = *b"abcdefg";
fn written(start: Start, parts: &[Part]) -> Option<Vec<u8>> {
    let own = parts.iter().filter(|part| part.lie == Lie::InTheLaunch);
    let own: u64 = own.map(|part| part.bytes.len()).sum();
    written_with(start, parts, &OWN[..index(own)])
}
fn written_with(start: Start, parts: &[Part], own: &[u8]) -> Option<Vec<u8>> {
    let len = Image::len(parts, own).expect("a length");
    let mut all = vec![0; len];
    let done = Image::write(start, parts, own, &mut all)?;
    assert_eq!(done, len, "`len` has said something else");
    Some(all)
}
fn bytes(from: u64, len: usize) -> Stretch {
    Stretch::new(from, len as u64).expect("a place in a file")
}
fn five() -> [Part; 5] {
    let [first, second, third, fourth, last] = all_from_the_file();
    let own = |bytes, its| Part {
        bytes,
        lie: Lie::InTheLaunch,
        ..its
    };
    let (fourth, last) = (own(bytes(0, 3), fourth), own(bytes(3, 4), last));
    [first, second, third, fourth, last]
}
fn all_from_the_file() -> [Part; 5] {
    let part = |pages, rights, bytes| Part {
        pages,
        rights,
        begins: Some(Region::Own),
        bytes,
        lie: Lie::InTheFile,
    };
    let of_a_file = |begins, its| Part { begins, ..its };
    [
        of_a_file(
            Some(Region::File),
            part(pages(0x1_0000, 1), Some(EXECUTE), bytes(0, 2)),
        ),
        of_a_file(None, part(pages(0x1_1000, 3), None, Stretch::NOTHING)),
        of_a_file(
            None,
            part(pages(0x1_4000, 2), Some(WRITE), bytes(2, PAGE + 1)),
        ),
        of_a_file(
            Some(Region::Thread),
            part(pages(0x2_0000, 1), Some(READ), bytes(9, PAGE)),
        ),
        part(
            pages(UserVa::END - PAGE as u64, 1),
            Some(BOTH),
            Stretch::NOTHING,
        ),
    ]
}

#[test]
fn what_is_written_is_read_back() {
    let start = Start {
        pc: va(0x1_0000),
        sp: va(0x1_5fd8),
        entry: va(0x1_0001),
        thread: va(0x2_0000),
        exceptions: va(0x1_0002),
    };
    let all = written(start, &five()).expect("an image");
    let image = Image::read(&all).expect("an image");
    assert_eq!(image.start(), start);
    let parts: Vec<_> = image.parts().collect();
    assert_eq!(parts, five());
    let brought = parts.iter().map(|part| image.brought(part));
    let own = [None, None, None, Some(&b"abc"[..]), Some(&b"defg"[..])];
    assert!(brought.eq(own), "a part has other bytes");
}
/// Every byte that a launch has brought belongs to one part.
#[test]
fn the_launchs_bytes_have_one_part_each() {
    let [.., fourth, last] = five();
    assert!(written(START, &[fourth, last]).is_some());
    for (from, len) in [(0, 4), (2, 4), (4, 4), (3, 3), (3, 5)] {
        let last = Part {
            bytes: bytes(from, len),
            ..last
        };
        let its = written_with(START, &[fourth, last], &OWN);
        assert!(its.is_none(), "{len} from {from} on: some have two or none");
    }
}
#[test]
fn any_cut_is_no_image() {
    let mut all = written(START, &five()).expect("an image");
    for len in 0..all.len() {
        assert!(Image::read(&all[..len]).is_none(), "cut to {len} bytes");
    }
    all.push(0);
    assert!(Image::read(&all).is_none(), "with a byte left over");
}
/// Whatever comes, the kernel goes on: it's an image that keeps the rules, or none.
#[test]
fn any_changed_byte_is_refused_or_keeps_the_rules() {
    let good = written(START, &five()).expect("an image");
    for at in 0..good.len() {
        for value in [0, 1, 0x10, 0x7f, 0x80, 0xff] {
            let mut all = good.clone();
            all[at] = value;
            let Some(image) = Image::read(&all) else {
                continue;
            };
            let mut free = UserVa::LOWEST.get();
            for part in image.parts() {
                let Part {
                    pages,
                    rights,
                    begins,
                    bytes,
                    ..
                } = part;
                assert!(begins.is_some() || pages.start.get() == free);
                assert!(pages.start.get() >= free && pages.pages.0 > 0);
                assert!(pages.end() <= UserVa::END);
                assert!(bytes.len() <= pages.pages.bytes());
                assert!(bytes.from().checked_add(bytes.len()).is_some());
                assert!(rights.is_some() || bytes.is_empty());
                let brought = image.brought(&part).map(|its| its.len() as u64);
                assert_eq!(
                    brought,
                    (part.lie == Lie::InTheLaunch).then_some(bytes.len())
                );
                free = pages.end();
            }
        }
    }
}
#[test]
fn parts_come_one_behind_the_other() {
    let [first, second, ..] = five();
    // Each is a region of its own, so only their order counts.
    let second = Part {
        begins: Some(Region::Own),
        ..second
    };
    let inside = Part {
        pages: pages(0x1_2000, 1),
        ..first
    };
    let refused = |parts: &[Part]| written(START, parts).is_none();
    assert!(!refused(&[first, second]));
    assert!(
        refused(&[second, inside]),
        "a part begins inside of another"
    );
    assert!(refused(&[second, first]), "they fall");
    assert!(refused(&[first, first]), "the same twice");
}
#[test]
fn a_region_goes_on_right_behind() {
    let [first, second, third, ..] = five();
    let image = |parts: &[Part]| written(START, parts).is_some();
    assert!(image(&[first, second, third]));
    assert!(!image(&[first, third]), "a region goes on somewhere else");
    assert!(!image(&[second]), "a region goes on, and none has begun");
}
#[test]
fn a_part_that_makes_no_sense_is_refused() {
    let [good, ..] = five();
    let refused = |part: Part| written(START, &[part]).is_none();
    assert!(!refused(good));
    let below = pages(0xf000, 1);
    assert!(refused(Part {
        pages: below,
        ..good
    }));
    let odd = pages(0x1_0800, 1);
    assert!(refused(Part { pages: odd, ..good }));
    let empty = pages(0x1_0000, 0);
    assert!(refused(Part {
        pages: empty,
        bytes: Stretch::NOTHING,
        ..good
    }));
    let over = pages(UserVa::END - PAGE as u64, 2);
    assert!(refused(Part {
        pages: over,
        ..good
    }));
    let more = bytes(0, PAGE + 1);
    assert!(refused(Part {
        bytes: more,
        ..good
    }));
    let last = u64::MAX - 1;
    assert!(Stretch::new(last, 1).is_some());
    assert!(
        Stretch::new(last, 2).is_none(),
        "its bytes end behind every number"
    );
    let nobodys = None;
    assert!(refused(Part {
        rights: nobodys,
        ..good
    }));
}
#[test]
fn a_file_has_all_bytes_or_not() {
    let all = written(START, &all_from_the_file()).expect("an image");
    let image = Image::read(&all).expect("an image");
    let len = 9 + PAGE as u64;
    assert!(image.is_in(FileLen(len)));
    assert!(!image.is_in(FileLen(len - 1)), "the last byte isn't there");
    assert!(!image.is_in(FileLen(0)));
}
#[test]
fn a_stretch_goes_in_steps() {
    let (first, rest) = bytes(5, 10).split(4);
    assert_eq!((first, rest), (bytes(5, 4), bytes(9, 6)));
    assert_eq!(rest.split(6), (rest, bytes(15, 0)));
    assert_eq!(rest.split(7), (rest, bytes(15, 0)));
}
/// So many parts of a page each, side by side.
fn row(count: u64) -> Vec<Part> {
    let [first, ..] = all_from_the_file();
    let one = |nth: u64| Part {
        pages: pages(0x1_0000 + nth * PAGE as u64, 1),
        bytes: Stretch::NOTHING,
        ..first
    };
    (0..count).map(one).collect()
}
#[test]
fn a_list_has_a_limit() {
    let most = written(START, &row(Image::MOST_PARTS)).expect("an image");
    assert!(Image::read(&most).is_some());
    let more = written(START, &row(Image::MOST_PARTS + 1));
    assert!(more.is_none(), "one part too many");
}
/// Whoever reads some at a time comes to the same end.
#[test]
fn a_list_can_be_read_in_portions() {
    let all = written(START, &row(100)).expect("an image");
    let mut reading = Reading::new(&all).expect("a head");
    assert_eq!(reading.goes_on(64), Some(false), "there are 36 more");
    assert!(reading.ends().is_none(), "nobody has seen the last ones");
    assert_eq!(reading.goes_on(64), Some(true));
    let image = reading.ends().expect("an image");
    let whole = Image::read(&all).expect("an image");
    assert!(image.parts().eq(whole.parts()));
}
/// The same numbers each time, so whatever fails once fails always.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}
/// What an image promises to the kernel, asked in another way than the reader does.
fn keeps_the_rules(image: &Image<'_>, whole: &[u8]) {
    let parts: Vec<_> = image.parts().collect();
    assert!(parts.len() as u64 <= Image::MOST_PARTS);
    let mut free = UserVa::LOWEST.get();
    let mut brought = 0;
    for part in &parts {
        let (from, len) = (part.pages.start.get(), part.pages.pages.bytes());
        assert!(from >= free && from.is_multiple_of(PAGE as u64) && len > 0);
        free = from.checked_add(len).expect("an end");
        assert!(free <= UserVa::END && part.bytes.len() <= len);
        assert!(part.rights.is_some() || part.bytes.is_empty());
        assert!(part.bytes.from().checked_add(part.bytes.len()).is_some());
        brought += image.brought(part).map_or(0, <[u8]>::len);
    }
    let listed = Image::len(&parts, &[]).expect("a length");
    assert_eq!(listed + brought, whole.len(), "some bytes are nobody's");
}
/// A program may write anything there. It's an image that keeps the rules, or none, and the same answer comes twice and in portions.
#[test]
fn whatever_a_program_writes_has_one_answer() {
    let mut dice = Dice(0x5eed_1234_5678_9abc);
    let good = written(START, &five()).expect("an image");
    let long = written(START, &row(100)).expect("an image");
    let words = [
        0,
        1,
        7,
        0xfff,
        0x1000,
        0x1_0000,
        UserVa::END,
        u64::MAX,
        1 << 63,
    ];
    let mut images = 0;
    for nth in 0..60_000 {
        let mut all = if nth % 2 == 0 {
            good.clone()
        } else {
            long.clone()
        };
        if nth % 10 == 0 {
            // Nothing of it was ever an image.
            all.truncate(dice.below(all.len()));
            all.iter_mut().for_each(|byte| *byte = dice.next() as u8);
        }
        for _ in 0..dice.below(4) {
            if all.len() < 16 {
                break;
            }
            match dice.below(4) {
                0 => {
                    let at = dice.below(all.len());
                    all[at] = dice.next() as u8
                }
                1 => {
                    let at = dice.below(all.len() / 8) * 8;
                    let word = words[dice.below(words.len())];
                    Writer::new(&mut all[at..]).put(&word).expect("room")
                }
                2 => all.truncate(dice.below(all.len())),
                _ => {
                    let from = dice.below(all.len() - 8);
                    let len = dice.below(all.len() - from).min(64);
                    let to = dice.below(all.len() - len);
                    all.copy_within(from..from + len, to)
                }
            }
        }
        let once = Image::read(&all);
        let mut reading = Reading::new(&all);
        let portion = 1 + dice.next() % 40;
        let in_portions = loop {
            let Some(mut its) = reading else { break None };
            match its.goes_on(portion) {
                None => break None,
                Some(true) => break its.ends(),
                Some(false) => reading = Some(its),
            }
        };
        assert_eq!(once.is_some(), in_portions.is_some(), "another answer");
        assert_eq!(once.is_some(), Image::read(&all).is_some());
        if let Some(image) = once {
            images += 1;
            keeps_the_rules(&image, &all)
        }
    }
    assert!(
        (10_000..50_000).contains(&images),
        "too few of one kind: {images}"
    );
}
/// A list and what one program is told make a launch, wherever the new part lies.
#[test]
fn a_list_gets_one_more_part() {
    let list = written(START, &all_from_the_file()).expect("an image");
    let list = Image::read(&list).expect("an image");
    let with = |of: &Image<'_>, at| {
        let mut all = vec![0; of.len_with(b"told").expect("a length")];
        let its = (pages(at, 1), WRITE, Region::Own);
        let done = of.write_with(its, b"told", &mut all)?;
        assert_eq!(done, all.len(), "`len_with` has said something else");
        Some(all)
    };
    for (at, nth) in [
        (UserVa::LOWEST.get() - PAGE as u64, None),
        (0x1_f000, Some(3)),
        (0x3_0000, Some(4)),
    ] {
        let all = with(&list, at);
        assert_eq!(all.is_some(), nth.is_some(), "a part at {at:#x}");
        let (Some(all), Some(nth)) = (all, nth) else {
            continue;
        };
        let image = Image::read(&all).expect("an image");
        let mut parts: Vec<_> = image.parts().collect();
        assert_eq!(image.brought(&parts[nth]), Some(&b"told"[..]));
        parts.remove(nth);
        assert_eq!(parts, all_from_the_file(), "the others are as before");
        assert!(with(&image, 0x4_0000).is_none(), "it has bytes of its own");
    }
    assert!(with(&list, 0x1_1000).is_none(), "somebody has this page");
}

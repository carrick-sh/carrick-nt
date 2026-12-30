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
fn six() -> [Part; 6] {
    let [first, second, third, fourth, nobodys, last] = all_from_the_file();
    let own = |bytes, its| Part {
        bytes,
        lie: Lie::InTheLaunch,
        ..its
    };
    let (fourth, last) = (own(bytes(0, 3), fourth), own(bytes(3, 4), last));
    [first, second, third, fourth, nobodys, last]
}
fn all_from_the_file() -> [Part; 6] {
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
        of_a_file(
            Some(Region::Nobody),
            part(pages(0x3_0000, 2), None, Stretch::NOTHING),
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
    let all = written(start, &six()).expect("an image");
    let image = Image::read(&all).expect("an image");
    assert_eq!(image.start(), start);
    let parts: Vec<_> = image.parts().collect();
    assert_eq!(parts, six());
    let brought = parts.iter().map(|part| image.brought(part));
    let (fourth, last) = (Some(&b"abc"[..]), Some(&b"defg"[..]));
    let own = [None, None, None, fourth, None, last];
    assert!(brought.eq(own), "a part has other bytes");
}
/// Every byte that a launch has brought belongs to one part.
#[test]
fn the_launchs_bytes_have_one_part_each() {
    let [.., fourth, _, last] = six();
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
    let mut all = written(START, &six()).expect("an image");
    for len in 0..all.len() {
        assert!(Image::read(&all[..len]).is_none(), "cut to {len} bytes");
    }
    all.push(0);
    assert!(Image::read(&all).is_none(), "with a byte left over");
}
/// Whatever comes, the kernel goes on: it's an image that keeps the rules, or none.
#[test]
fn any_changed_byte_is_refused_or_keeps_the_rules() {
    let good = written(START, &six()).expect("an image");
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
    let [first, second, ..] = six();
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
fn nothing_lies_on_the_clock() {
    let [first, ..] = six();
    let refused = |at, len| {
        let pages = pages(at, len);
        written(START, &[Part { pages, ..first }]).is_none()
    };
    let len = first.pages.pages.0;
    let before = CLOCK - (len * PAGE) as u64;
    assert!(!refused(before, len), "right before it");
    assert!(!refused(CLOCK + PAGE as u64, len), "right behind it");
    assert!(refused(CLOCK, len), "a part lies on the clock");
    assert!(refused(before, len + 1), "a part ends on the clock");
}
#[test]
fn a_region_goes_on_right_behind() {
    let [first, second, third, ..] = six();
    let image = |parts: &[Part]| written(START, parts).is_some();
    assert!(image(&[first, second, third]));
    assert!(!image(&[first, third]), "a region goes on somewhere else");
    assert!(!image(&[second]), "a region goes on, and none has begun");
}
#[test]
fn a_part_that_makes_no_sense_is_refused() {
    let [good, ..] = six();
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

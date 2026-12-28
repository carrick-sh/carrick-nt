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
fn written(start: Start, parts: &[Part<'_>]) -> Option<Vec<u8>> {
    let len = Image::len(parts).expect("a length");
    let mut all = vec![0; len];
    let done = Image::write(start, parts, &mut all)?;
    assert_eq!(done, len, "`len` has said something else");
    Some(all)
}
fn five() -> [Part<'static>; 5] {
    let part = |pages, rights, bytes| Part {
        pages,
        rights,
        begins: Some(Region::Own),
        bytes,
    };
    let of_a_file = |begins, its| Part { begins, ..its };
    [
        of_a_file(
            Some(Region::File),
            part(pages(0x1_0000, 1), Some(EXECUTE), &[0x90, 0xf4]),
        ),
        of_a_file(None, part(pages(0x1_1000, 3), None, &[])),
        of_a_file(None, part(pages(0x1_4000, 2), Some(WRITE), &[7; PAGE + 1])),
        of_a_file(
            Some(Region::Thread),
            part(pages(0x2_0000, 1), Some(READ), &[1; PAGE]),
        ),
        part(pages(UserVa::END - PAGE as u64, 1), Some(BOTH), &[]),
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
                } = part;
                assert!(begins.is_some() || pages.start.get() == free);
                assert!(pages.start.get() >= free && pages.pages.0 > 0);
                assert!(pages.end() <= UserVa::END);
                assert!(bytes.len() as u64 <= pages.pages.bytes());
                assert!(rights.is_some() || bytes.is_empty());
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
    let refused = |parts: &[Part<'_>]| written(START, parts).is_none();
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
    let image = |parts: &[Part<'_>]| written(START, parts).is_some();
    assert!(image(&[first, second, third]));
    assert!(!image(&[first, third]), "a region goes on somewhere else");
    assert!(!image(&[second]), "a region goes on, and none has begun");
}
#[test]
fn a_part_that_makes_no_sense_is_refused() {
    let [good, ..] = five();
    let refused = |part: Part<'_>| written(START, &[part]).is_none();
    assert!(!refused(good));
    let below = pages(0xf000, 1);
    assert!(refused(Part {
        pages: below,
        ..good
    }));
    let odd = pages(0x1_0800, 1);
    assert!(refused(Part { pages: odd, ..good }));
    let empty = pages(0x1_0000, 0);
    let bytes = &[][..];
    assert!(refused(Part {
        pages: empty,
        bytes,
        ..good
    }));
    let over = pages(UserVa::END - PAGE as u64, 2);
    assert!(refused(Part {
        pages: over,
        ..good
    }));
    let more = &[0; PAGE + 1][..];
    assert!(refused(Part {
        bytes: more,
        ..good
    }));
    let nobodys = None;
    assert!(refused(Part {
        rights: nobodys,
        ..good
    }));
}

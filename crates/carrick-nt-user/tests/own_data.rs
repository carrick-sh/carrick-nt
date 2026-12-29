//! The data that each thread has of its own.
use carrick_nt_user::AboveStack;

const STEP: u64 = 64 << 10;
#[test]
fn a_threads_data_fits_above_its_stack() {
    for len in [
        0,
        1,
        15,
        16,
        17,
        48,
        STEP - 17,
        STEP - 16,
        STEP - 15,
        STEP,
        1 << 24,
    ] {
        let mut all = AboveStack::default();
        assert_eq!(all.takes(len, 0), Some(0));
        let room = all.room().expect("there is room");
        let list = room.list;
        assert!(list >= len, "over the data's end: {list:#x} of {len:#x}");
        assert!(list - len < 16, "{len:#x}: it wastes room");
        assert_eq!((list % 16, room.takes % STEP, room.files), (0, 0, 1));
        assert!(list + 16 <= room.takes, "{len:#x}: our words don't fit");
        assert!(room.takes - list - 16 < STEP, "{len:#x}: it takes too much");
    }
    for len in [u64::MAX, u64::MAX - 40] {
        let mut all = AboveStack::default();
        assert_eq!(all.takes(len, 0).and_then(|_| all.room()), None);
    }
    let nothing = AboveStack::default().room().expect("there is room");
    assert_eq!((nothing.list, nothing.files, nothing.takes), (0, 0, STEP));
}
#[test]
fn each_file_has_its_own_part_of_it() {
    // How long it is, what it says of its place, and which multiple that means.
    let files = [
        (1, 0, 16),
        (40, 1 << 20, 16),
        (8, 7 << 20, 64),
        (0, 0, 16),
        (100, 14 << 20, 8192),
        // Nobody has said what this means, and it must not be less than it can be.
        (3, 15 << 20, 8192),
        (24, !(0xf << 20), 16),
    ];
    let mut all = AboveStack::default();
    let mut end = 0;
    for (len, says, step) in files {
        let at = all.takes(len, says).expect("there is room");
        assert!(at >= end, "one lies in the other: {at:#x} before {end:#x}");
        assert_eq!(at % step, 0, "it asked for another place: {says:#x}");
        end = at + len;
    }
    let room = all.room().expect("there is room");
    assert!(room.list >= end);
    assert_eq!(room.files, files.len() as u64);
    assert!(room.list + 8 * (room.files + 1) <= room.takes);
}

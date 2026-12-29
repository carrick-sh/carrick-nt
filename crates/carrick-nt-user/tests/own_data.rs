//! The data that each thread has of its own.
use carrick_nt_user::{AboveStack, Hears, IfItFails, Reason, if_it_fails, turns};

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
/// Three files, and the last one is the program's own. `entry_points.json` has these orders, letter by letter ("the program and both have one").
#[test]
fn an_end_is_told_the_other_way_round() {
    let said = |why, files: &str| {
        let libraries = files.trim_end_matches('p').len();
        let turns = turns(why, libraries, files.len());
        let said = turns.map(|(nth, hears)| match hears {
            Hears::Functions => files[nth..=nth].to_owned(),
            Hears::EntryPoint => files[nth..=nth].to_uppercase(),
        });
        said.collect::<String>()
    };
    for why in [Reason::ProcessBegins, Reason::ThreadBegins] {
        assert_eq!(said(why, "abp"), "aAbBpP");
        assert_eq!(said(why, "ab"), "aAbB");
    }
    for why in [Reason::ThreadEnds, Reason::ProcessEnds] {
        assert_eq!(said(why, "ab"), "bBaA", "it's told as a beginning");
        assert_eq!(said(why, "abp"), "bBaApP", "the program hears in between");
        assert_eq!(said(why, "p"), "pP");
    }
}
/// Whoever ends a program sees the code of its end. So an exception on the way out never comes to a frame that thinks it's still running, and one in a library's
/// entry point is what the program ends with.
#[test]
fn an_exception_at_the_end_stays_there() {
    let at_the_end = |hears| if_it_fails(Reason::ProcessEnds, hears);
    assert_eq!(
        at_the_end(Hears::Functions),
        IfItFails::Stays,
        "a frame further up could take it"
    );
    assert_eq!(
        at_the_end(Hears::EntryPoint),
        IfItFails::Counts,
        "whoever started it hears of a good end"
    );
    assert_eq!(
        if_it_fails(Reason::ProcessBegins, Hears::EntryPoint),
        IfItFails::CantBegin
    );
    for (why, hears) in [
        (Reason::ProcessBegins, Hears::Functions),
        (Reason::ThreadBegins, Hears::Functions),
        (Reason::ThreadBegins, Hears::EntryPoint),
    ] {
        assert_eq!(if_it_fails(why, hears), IfItFails::GoesUp);
    }
}
/// Otherwise a frame of the program could take it, and the thread would go on behind its own end.
#[test]
fn an_exception_at_an_end_stays_there() {
    for hears in [Hears::Functions, Hears::EntryPoint] {
        assert_eq!(
            if_it_fails(Reason::ThreadEnds, hears),
            IfItFails::Stays,
            "a frame around `ExitThread` could take it"
        );
    }
}

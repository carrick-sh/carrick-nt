//! The data that each thread has of its own.
use carrick_nt_abi::GuestVa;
use carrick_nt_user::{
    AboveStack, Ends, Hears, IfItFails, ItsStack, LateData, Reason, Whose, if_it_fails, third,
    turns, turns_at_the_end,
};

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
        assert_eq!((room.takes % STEP, room.files), (0, 1));
        assert!(room.takes >= len, "{len:#x}: it doesn't fit");
        assert!(room.takes - len < STEP, "{len:#x}: it takes too much");
    }
    for len in [u64::MAX, u64::MAX - 40] {
        let mut all = AboveStack::default();
        assert_eq!(all.takes(len, 0).and_then(|_| all.room()), None);
    }
    let nothing = AboveStack::default().room().expect("there is room");
    assert_eq!((nothing.files, nothing.takes), (0, 0));
}
/// "The stack size is rounded up" ("Thread Stack Size"), and the data lies above it.
#[test]
fn a_program_says_how_long_its_stack_is() {
    const LONGEST: u64 = 128 << 20;
    for (wants, gets) in [
        (0, STEP),
        (1, STEP),
        (0x1_0000, 0x1_0000),
        (0x10_0000, 0x10_0000),
        (0x20_0001, 0x21_0000),
        (LONGEST, LONGEST),
    ] {
        let its = ItsStack::new(wants, 0, LONGEST);
        let len = its.map(|its| (its.len, its.with_data));
        assert_eq!(len, Some((gets, gets)), "a stack of {wants:#x}");
    }
    let its = ItsStack::new(0x10_0000, STEP, LONGEST).expect("it fits");
    assert_eq!(its.len, 0x10_0000, "the program sees another stack");
    let all = 0x10_0000 + STEP;
    assert_eq!(its.with_data, all, "the stack pays for the data");
    for (wants, above) in [
        (LONGEST + 1, 0),
        (LONGEST, STEP),
        (STEP, LONGEST),
        (u64::MAX, 0),
        (STEP, u64::MAX),
    ] {
        let its = ItsStack::new(wants, above, LONGEST);
        assert_eq!(its, None, "{wants:#x} and {above:#x} are too much");
    }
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
    assert_eq!(room.files, files.len() as u64);
    assert!(room.takes >= end);
}
/// For a library that comes late. A block of the heap begins at a multiple of 16.
#[test]
fn late_data_lies_in_its_block() {
    for (len, says, step) in [
        (0, 0, 16),
        (1, 1 << 20, 16),
        (40, 7 << 20, 64),
        (100, 14 << 20, 8192),
        (128 << 20, 15 << 20, 8192),
    ] {
        let its = LateData::new(len, says).expect("it isn't too long");
        let (len_again, says_again) = its.words();
        assert_eq!(LateData::new(len_again, says_again), Some(its), "{says:#x}");
        for block in [0x1_0000, 0x1_0010, 0x1_1ff0, 0x1_2000] {
            let at = its.begins(GuestVa(block)).expect("a place").as_u64();
            assert_eq!(at % step, 0, "it asked for another place: {says:#x}");
            assert!(at >= block + 8, "it lies before its block");
            let end = block + its.room();
            assert!(at + len <= end, "it goes past its block: {len:#x}");
        }
    }
    assert_eq!(LateData::new((128 << 20) + 1, 0), None);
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
/// A letter for each of them, large for an entry point. The last file is the program's own.
fn letters(turns: impl Iterator<Item = (usize, Hears)>, files: &str) -> String {
    let said = turns.map(|(nth, hears)| match hears {
        Hears::Functions => files[nth..=nth].to_owned(),
        Hears::EntryPoint => files[nth..=nth].to_uppercase(),
    });
    said.collect()
}
/// `ends_inside.json`: somebody ends the program as it starts.
#[test]
fn who_has_begun_hears_of_the_end() {
    for (begun, who) in [(0, "pP"), (1, "aApP"), (2, "bBaApP")] {
        let said = letters(turns_at_the_end(Ends::IsAsked, begun, 2, 3), "abp");
        assert_eq!(said, who, "it hasn't begun");
    }
}
/// `tls_rules-returns.json`, and `docs/windows.md` for the libraries. An entry point of the program's own file is none of a library: our loader never writes one down.
#[test]
fn only_entry_points_hear_that_nobody_is_left() {
    let said = |begun| letters(turns_at_the_end(Ends::HasNobodyLeft, begun, 2, 2), "ab");
    assert_eq!(said(2), "BA", "a list hears of it too");
    assert_eq!(said(1), "A");
}
/// `late_libraries.json` and `entry_points.json`: a library sees whether the whole program begins or ends, or only the library comes or goes.
#[test]
fn a_library_hears_whose_end_it_is() {
    let says = |why, whose| third(why, Hears::EntryPoint, whose);
    let (its_own, the_programs) = (Whose::ItsOwn, Whose::ThePrograms);
    assert_eq!(
        says(Reason::ProcessEnds, the_programs),
        1,
        "the program ends"
    );
    assert_eq!(says(Reason::ProcessBegins, the_programs), 1, "it begins");
    for why in [Reason::ProcessEnds, Reason::ProcessBegins] {
        assert_eq!(says(why, its_own), 0, "it comes or goes alone");
        assert_eq!(third(why, Hears::Functions, the_programs), 0, "a list");
    }
    for why in [Reason::ThreadBegins, Reason::ThreadEnds] {
        assert_eq!(says(why, the_programs), 0, "it's only a thread")
    }
}
/// Whoever ends a program sees the code of its end. So an exception on the way out never comes to a frame that thinks it's still running, and one in a library's
/// entry point is what the program ends with.
#[test]
fn an_exception_at_the_end_stays_there() {
    assert_eq!(
        if_it_fails(Reason::ProcessEnds, Hears::Functions),
        IfItFails::SkipsItsList,
        "a frame further up could take it"
    );
    for why in [Reason::ProcessEnds, Reason::ThreadEnds] {
        assert_eq!(
            if_it_fails(why, Hears::EntryPoint),
            IfItFails::Counts,
            "whoever started it hears of a good end"
        );
    }
}
/// Otherwise a frame of the program could take it, and the thread would go on behind its own end.
#[test]
fn an_exception_at_an_end_stays_there() {
    assert_eq!(
        if_it_fails(Reason::ThreadEnds, Hears::Functions),
        IfItFails::SkipsItsList,
        "a frame around `ExitThread` could take it"
    );
}
#[test]
fn a_list_that_fails_stops_nobody_else() {
    for why in [Reason::ProcessBegins, Reason::ThreadBegins] {
        assert_eq!(
            if_it_fails(why, Hears::Functions),
            IfItFails::SkipsItsList,
            "the program goes on without it"
        );
    }
    let entry = |why| if_it_fails(why, Hears::EntryPoint);
    assert_eq!(entry(Reason::ProcessBegins), IfItFails::CantBegin);
    assert_eq!(entry(Reason::ThreadBegins), IfItFails::GoesUp);
}

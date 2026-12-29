//! The data that each thread has of its own.
use carrick_nt_user::{IfItFails, Reason, if_it_fails, room, words_behind};

#[test]
fn a_threads_data_fits_above_its_stack() {
    const STEP: u64 = 64 << 10;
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
        let words = words_behind(len).expect("there is such a place");
        assert!(words >= len, "over the data's end: {words:#x} of {len:#x}");
        assert!(words - len < 16, "{len:#x}: it wastes room");
        assert_eq!(words % 16, 0, "{len:#x}");
        let room = room(len).expect("there is room");
        assert_eq!(room % STEP, 0, "{len:#x}");
        assert!(words + 16 <= room, "{len:#x}: our words don't fit");
        assert!(room - words - 16 < STEP, "{len:#x}: it takes too much");
    }
    assert_eq!(room(u64::MAX), None);
    assert_eq!(room(u64::MAX - 40), None);
}
/// Otherwise a frame of the program could take it, and the thread or the program would go on behind its own end.
#[test]
fn an_exception_at_an_end_stays_there() {
    assert_eq!(
        if_it_fails(Reason::ThreadEnds),
        IfItFails::Stays,
        "a frame around `ExitThread` could take it"
    );
    assert_eq!(if_it_fails(Reason::ProcessEnds), IfItFails::Stays);
    for why in [Reason::ProcessBegins, Reason::ThreadBegins] {
        assert_eq!(if_it_fails(why), IfItFails::GoesUp, "{why:?}")
    }
}

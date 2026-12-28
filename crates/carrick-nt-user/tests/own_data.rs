//! The data that each thread has of its own, and who hears of a thread's end.
use carrick_nt_user::{Ending, Ends, room, words_behind};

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
#[test]
fn one_thread_ends_the_program() {
    let ending = Ending::new();
    assert_eq!(ending.instead(8), None, "nobody ends the program yet");
    assert_eq!(ending.begins(8, 5), Ends::Calls);
    assert_eq!(
        ending.begins(8, 7),
        Ends::AtOnce,
        "a function of its own says it"
    );
    assert_eq!(ending.instead(12), None, "it doesn't end the program");
    assert_eq!(
        ending.instead(8),
        Some(5),
        "it leaves, and nobody ends the program"
    );
    // One of the functions has made another thread, and that one ends the program too. Nobody has asked Windows yet whether they hear of that.
    assert_eq!(ending.begins(12, 6), Ends::AtOnce);
}

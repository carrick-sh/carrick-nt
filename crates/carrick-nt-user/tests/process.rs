//! What a program can set for all of itself. `small_answers.exe` compares the same with real Windows.
use carrick_nt_user::{ControlHandlers, ErrorMode};

/// The numbers are those of `small_answers.json`.
#[test]
fn one_bit_of_the_error_mode_stays() {
    let mode = ErrorMode::new();
    assert_eq!([mode.sets(0x8003), mode.now()], [0, 0x8003]);
    assert_eq!([mode.sets(4), mode.now()], [0x8003, 4]);
    assert_eq!([mode.sets(0), mode.now()], [4, 4], "this bit stays");
    assert_eq!([mode.sets(0x10), mode.now()], [4, 0x14]);
}
#[test]
fn a_control_handler_is_taken_out_once_for_each_time_that_it_was_added() {
    let all = ControlHandlers::new();
    assert!(!all.remove(7), "it isn't there");
    assert!(all.add(7) && all.add(7) && all.add(8));
    assert!(all.remove(7) && all.remove(7));
    assert!(!all.remove(7), "it isn't there");
    assert!(all.remove(8));
    assert!(!all.remove(0), "nobody is no handler");
}
#[test]
fn control_handlers_have_a_limit() {
    let all = ControlHandlers::new();
    assert!((0..ControlHandlers::MOST).all(|_| all.add(7)));
    assert!(!all.add(7));
    assert!(all.remove(7) && all.add(8));
}

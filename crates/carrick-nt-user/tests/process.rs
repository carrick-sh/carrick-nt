//! What a program can set for all of itself. `small_answers.exe` compares the same with real Windows.
use carrick_nt_user::{ControlHandlers, CpuSays, ErrorMode, Reports, can};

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
/// `PF_AVX_INSTRUCTIONS_AVAILABLE`, and the same for AVX2 and AVX-512.
#[test]
fn a_register_counts_if_somebody_keeps_it() {
    const LONGER: [u32; 3] = [39, 40, 41];
    let all = CpuSays {
        one: [u32::MAX; 2],
        seven: u32::MAX,
        kept: 0b1110_0111,
    };
    let which = |says| LONGER.map(|feature| can(feature, says));
    assert_eq!(which(all), [true; 3]);
    let none = CpuSays { kept: 0b11, ..all };
    assert_eq!(which(none), [false; 3], "the kernel doesn't keep it");
    let some = CpuSays { kept: 0b111, ..all };
    assert_eq!(
        which(some),
        [true, true, false],
        "the kernel doesn't keep it"
    );
    // The others don't need that, and none is there if the CPU says nothing.
    for feature in [2, 3, 6, 8, 10, 13, 14, 17, 36, 37, 38] {
        assert!(can(feature, none), "{feature}");
        assert!(!can(feature, CpuSays::default()), "{feature}");
    }
    assert!(!can(200, all) && !can(u32::MAX, all));
}
/// `more_answers.json`.
#[test]
fn reports_begin_without_flags() {
    let all = Reports::new();
    assert_eq!(all.now(), None, "nobody has set any");
    for its in [1, u32::MAX, 0] {
        all.sets(its);
        assert_eq!(all.now(), Some(its));
    }
}

//! What a program can set for all of itself. `small_answers.exe` compares the same with real Windows.
use carrick_nt_user::{ControlHandlers, CpuSays, ErrorMode, Reports, can, guarantee};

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
        seven: [u32::MAX; 2],
        seven_more: u32::MAX,
        extended: [u32::MAX; 2],
        mxcsr: u32::MAX,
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
    for feature in [
        2, 3, 6, 7, 8, 10, 11, 12, 13, 14, 17, 22, 28, 32, 33, 35, 36, 37, 38, 42, 60, 61, 89,
    ] {
        assert!(can(feature, none), "{feature}");
        assert!(!can(feature, CpuSays::default()), "{feature}");
    }
    assert!(!can(200, all) && !can(u32::MAX, all));
}
/// The rows of Microsoft's page that are about x86-64, and where the CPU's manual has each of them. The two without a place are there always.
#[test]
fn each_feature_has_its_bit() {
    let with = |change: fn(&mut CpuSays, u32)| {
        move |nth: u32| {
            let mut says = CpuSays::default();
            change(&mut says, 1 << nth);
            says
        }
    };
    let one = with(|says, bit| says.one[0] = bit);
    let one_edx = with(|says, bit| says.one[1] = bit);
    let seven = with(|says, bit| says.seven[0] = bit);
    let seven_ecx = with(|says, bit| says.seven[1] = bit);
    let extended = with(|says, bit| says.extended[0] = bit);
    let extended_edx = with(|says, bit| says.extended[1] = bit);
    let apx = CpuSays {
        seven_more: 1 << 21,
        kept: 1 << 19,
        ..CpuSays::default()
    };
    let rows = [
        (7, extended_edx(31)),
        (11, with(|says, bit| says.mxcsr = bit)(6)),
        (12, extended_edx(20)),
        (22, seven(0)),
        (28, one(30)),
        (32, extended_edx(27)),
        (33, seven_ecx(22)),
        (35, extended(29)),
        (42, seven(9)),
        (60, seven(8)),
        (61, seven_ecx(28)),
        (89, seven_ecx(5)),
        (90, apx),
        (2, one_edx(8)),
        (10, one_edx(26)),
    ];
    const ALWAYS: [u32; 2] = [9, 23];
    for feature in ALWAYS {
        assert!(
            can(feature, CpuSays::default()),
            "{feature} is always there"
        )
    }
    for (feature, says) in rows {
        let there: Vec<_> = (0..=100).filter(|nth| can(*nth, says)).collect();
        let mut wanted = [&ALWAYS[..], &[feature]].concat();
        wanted.sort();
        assert_eq!(there, wanted, "the bit of {feature}");
    }
    let nobody_keeps = CpuSays { kept: 0, ..apx };
    assert!(!can(90, nobody_keeps), "the kernel doesn't keep it");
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

/// The numbers of `rust_asks.json`.
#[test]
fn a_thread_keeps_what_it_was_promised() {
    const STACK: u64 = 1 << 20;
    assert_eq!(guarantee(0, 0, STACK), Some(0));
    assert_eq!(guarantee(0, 0x5000, STACK), Some(0x5000));
    assert_eq!(
        guarantee(0x5000, 1, STACK),
        Some(0x5000),
        "it was promised more"
    );
    assert_eq!(guarantee(0x5000, 0x4000_0000, STACK), None);
    assert_eq!(guarantee(0, u32::MAX, u64::MAX), None);
}

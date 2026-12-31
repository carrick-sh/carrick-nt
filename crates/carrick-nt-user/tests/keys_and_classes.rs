//! What a program hears of a registry that isn't there, a day as a count of time, and how urgent a program and a thread are (`node_registry.json`,
//! `node_more.json`).
use carrick_nt_abi::{SystemTime, Win32Error};
use carrick_nt_user::{
    KeyName, Letters, Opens, PriorityClass, ThreadPriority, file_time, opens_key, system_time,
};

const BOTH: [Letters; 2] = [Letters::Narrow, Letters::Wide];
fn refused(error: Win32Error) -> Opens {
    Opens {
        error,
        place: Some(0),
    }
}
#[test]
fn no_key_is_there() {
    // `HKEY_LOCAL_MACHINE`, as Rust's headers have it and as C's do.
    for parent in [0x8000_0002, 0xffff_ffff_8000_0002] {
        for letters in BOTH {
            let opens = |name| opens_key(parent, name, letters);
            let itself = Opens {
                error: Win32Error::NONE,
                place: Some(parent),
            };
            assert_eq!(opens(KeyName::Nothing), itself, "the parent itself");
            for (name, error) in [
                (KeyName::Some, Win32Error::FILE_NOT_FOUND),
                (KeyName::BeginsWithABackslash, Win32Error::BAD_PATHNAME),
                (KeyName::TooLong, Win32Error::INVALID_PARAMETER),
            ] {
                assert_eq!(opens(name), refused(error), "{parent:#x} {name:?}")
            }
        }
    }
    for none in [4, 0x8000_0007, 0x8000_0010, 0x1_8000_0002] {
        for name in [KeyName::Some, KeyName::Nothing] {
            let its = opens_key(none, name, Letters::Wide);
            assert_eq!(its, refused(Win32Error::INVALID_HANDLE), "no parent")
        }
    }
}
/// A program that looks only at the place finds there what it has put there itself.
#[test]
fn some_places_are_left_alone() {
    for (parent, error) in [
        (0, Win32Error::INVALID_HANDLE),
        (u64::MAX, Win32Error::INVALID_HANDLE),
        (0x8000_0005, Win32Error::FILE_NOT_FOUND),
    ] {
        let [narrow, wide] = BOTH.map(|letters| opens_key(parent, KeyName::Some, letters));
        assert_eq!(wide, refused(error), "{parent:#x} in UTF-16");
        assert_eq!(narrow, Opens { error, place: None }, "it's left alone")
    }
}
#[test]
fn a_keys_name_is_read_only_so_far() {
    let of = |text: &str| KeyName::of(text.encode_utf16());
    assert_eq!(of(""), KeyName::Nothing);
    assert_eq!(of("SOFTWARE\\\\Nobody\\"), KeyName::Some);
    assert_eq!(of("\\SOFTWARE"), KeyName::BeginsWithABackslash);
    for (letters, expected) in [
        (1, KeyName::Some),
        (255, KeyName::Some),
        (256, KeyName::Some),
        (257, KeyName::TooLong),
        (300, KeyName::TooLong),
    ] {
        assert_eq!(of(&"n".repeat(letters)), expected, "{letters} letters")
    }
    let mut read = 0;
    let without_an_end = (0..100_000).map(|_| {
        read += 1;
        u16::from(b'n')
    });
    assert_eq!(KeyName::of(without_an_end), KeyName::TooLong);
    assert_eq!(read, 257, "so many letters were read")
}

const A_DAY: SystemTime = SystemTime {
    year: 2000,
    month: 2,
    weekday: 2,
    day: 29,
    hour: 12,
    minute: 34,
    second: 56,
    millisecond: 789,
};
#[test]
fn a_day_is_a_count_of_time() {
    for weekday in [2, 5, 7, u16::MAX] {
        let its = SystemTime { weekday, ..A_DAY };
        assert_eq!(file_time(&its), Some(125_963_012_967_890_000), "{weekday}")
    }
    let last = SystemTime {
        year: 30827,
        month: 12,
        weekday: 5,
        day: 31,
        hour: 23,
        minute: 59,
        second: 59,
        millisecond: 999,
    };
    assert_eq!(file_time(&last), Some(9_223_149_887_999_990_000));
    // Up to there, every count comes back from its day: about one in each month, each at another hour.
    let mut since = 0;
    while since <= 9_223_149_887_999_990_000 {
        let its = system_time(since).expect("it's early enough");
        assert_eq!(file_time(&its), Some(since), "{its:?}");
        since += (29 * 86_400_000 + 3_723_004) * 10_000
    }
}
#[test]
fn a_day_that_never_was_has_no_count() {
    let with = |change: fn(&mut SystemTime)| {
        let mut its = A_DAY;
        change(&mut its);
        file_time(&its)
    };
    let days: [fn(&mut SystemTime); 5] = [
        |its| its.day = 30,
        |its| its.day = 0,
        |its| its.day = u16::MAX,
        |its| its.year = 2001,
        |its| its.year = 1900,
    ];
    for (nth, day) in days.into_iter().enumerate() {
        assert_eq!(with(day), None, "a day that never was, {nth}")
    }
    for month in [0, 13, u16::MAX] {
        let its = SystemTime { month, ..A_DAY };
        assert_eq!(file_time(&its), None, "the month {month}")
    }
    let hours: [fn(&mut SystemTime); 5] = [
        |its| its.hour = 24,
        |its| its.minute = 60,
        |its| its.second = 60,
        |its| its.millisecond = 1000,
        |its| its.millisecond = u16::MAX,
    ];
    for (nth, hour) in hours.into_iter().enumerate() {
        assert_eq!(with(hour), None, "an hour that never was, {nth}")
    }
    for year in [0, 1600, 30828, u16::MAX] {
        let its = SystemTime {
            year,
            day: 1,
            ..A_DAY
        };
        assert_eq!(file_time(&its), None, "the year {year}")
    }
}

const CLASSES: [(u32, PriorityClass); 5] = [
    (0x40, PriorityClass::Idle),
    (0x4000, PriorityClass::BelowNormal),
    (0x20, PriorityClass::Normal),
    (0x8000, PriorityClass::AboveNormal),
    (0x80, PriorityClass::High),
];
#[test]
fn a_number_is_a_class() {
    for (number, class) in CLASSES {
        assert_eq!(PriorityClass::of(number), Some(class));
        assert_eq!(class.number(), number)
    }
    for (says, class, what) in [
        (0x4020, PriorityClass::BelowNormal, "two at once"),
        (0x21, PriorityClass::Normal, "one and another bit"),
        (0x100, PriorityClass::High, "real time without the right"),
    ] {
        assert_eq!(PriorityClass::of(says), Some(class), "{what}")
    }
    for none in [0, 1, 0x10, 0x8000_0000] {
        assert_eq!(PriorityClass::of(none), None, "{none:#x}")
    }
}
#[test]
fn only_a_patient_program_hands_its_class_on() {
    let new = PriorityClass::of_a_new_program;
    assert_eq!(new(None), PriorityClass::Normal);
    for (_, its) in &CLASSES[..3] {
        assert_eq!(new(Some(*its)), *its, "its maker's")
    }
    for (_, its) in &CLASSES[3..] {
        assert_eq!(new(Some(*its)), PriorityClass::Normal, "as others")
    }
}
#[test]
fn a_number_is_a_threads_priority() {
    let of = |says| ThreadPriority::of(says).map(ThreadPriority::number);
    for its in [2, 1, 0, -1, -2, 15, -15] {
        assert_eq!(of(its), Some(its))
    }
    assert_eq!([of(16), of(-16)], [Some(15), Some(-15)], "one step beyond");
    for none in [3, -3, 7, -7, 14, -14, 17, -17, 100, i32::MAX, i32::MIN] {
        assert_eq!(of(none), None, "{none}")
    }
}

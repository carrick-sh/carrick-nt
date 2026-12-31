//! What a program hears of a registry that isn't there, a day as a count of time, and how urgent a program and a thread are (`node_registry.json`,
//! `node_more.json`).
use carrick_nt_abi::{NtHandle, SystemTime, Win32Error};
use carrick_nt_user::{
    KeyName, Letters, Opens, PriorityClass, ProcessorKey, ProcessorValue, Provides, ThreadPriority,
    ValueSays, WantsValue, file_time, finds_key, key_behind, name_of, opens_key, speed_of,
    system_time, tells_value,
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

const MACHINE: u64 = 0x8000_0002;
const ONLY_ASKS: u32 = 1;
const ONLY_LISTS: u32 = 8;
fn named(name: &str) -> KeyName {
    KeyName::of(name.encode_utf16())
}
fn key(rights: u32) -> ProcessorKey {
    let its = finds_key(MACHINE, KeyName::Processor(1), rights, 2);
    its.expect("it's there").expect("it may be opened")
}
#[test]
fn a_processor_has_a_key() {
    let of = |end: &str| format!(r"HARDWARE\DESCRIPTION\System\CentralProcessor{end}");
    for (end, nth) in [(r"\0", 0), (r"\7", 7), (r"\63", 63)] {
        assert_eq!(named(&of(end)), KeyName::Processor(nth));
        assert_eq!(named(&of(end).to_lowercase()), KeyName::Processor(nth))
    }
    for end in [
        "",
        r"\",
        r"\01",
        r"\00",
        r"\x",
        r"\1x",
        r"\1\",
        r"\ 1",
        r"\-1",
        r"\4294967296",
        "/1",
    ] {
        assert_eq!(named(&of(end)), KeyName::Some, "another name: {end}")
    }
    let long = of(&format!(r"\{}", "1".repeat(300)));
    assert_eq!(named(&long), KeyName::TooLong);
    let finds = |parent, nth, rights| finds_key(parent, KeyName::Processor(nth), rights, 2);
    for parent in [MACHINE, 0xffff_ffff_8000_0002] {
        for nth in [0, 1] {
            let its = finds(parent, nth, ONLY_ASKS);
            assert!(matches!(its, Some(Ok(_))), "{parent:#x} {nth}: {its:?}")
        }
    }
    assert_eq!(finds(MACHINE, 2, ONLY_ASKS), None, "nobody's processor");
    assert_eq!(finds(0x8000_0001, 0, ONLY_ASKS), None, "another parent");
    let other = finds_key(MACHINE, KeyName::Some, ONLY_ASKS, 2);
    assert_eq!(other, None, "another key");
    let denied = Some(Err(Win32Error::ACCESS_DENIED));
    for rights in [2, 0x2_0006 | 1, 0x4000_0000, 0x1000_0000] {
        assert_eq!(
            finds(MACHINE, 0, rights),
            denied,
            "{rights:#x} to change it"
        )
    }
}
/// A handle that comes back is the same key again, and no other number is one.
#[test]
fn a_key_comes_back_as_it_was() {
    let handle = NtHandle::from_raw(0xfc);
    for rights in [ONLY_ASKS, ONLY_LISTS] {
        let its = Provides::Key(key(rights)).marks(handle);
        assert_eq!(key_behind(its), Some((key(rights), handle)), "{its:#x}");
        assert_eq!(key_behind(its | 1 << 47), None, "no such processor");
        assert_eq!(key_behind(its & !u64::from(u32::MAX)), None, "no handle")
    }
    let events = Provides::Events.marks(handle);
    for none in [0, 0xfc, events, u64::MAX, MACHINE] {
        assert_eq!(key_behind(none), None, "{none:#x} is no key")
    }
}
#[test]
fn a_value_goes_out_whole_or_not_at_all() {
    const ITS: Option<(u32, u32)> = Some((4, 4));
    let says = |error, kind, len, writes| ValueSays {
        error,
        kind,
        len,
        writes,
    };
    let asks = |to| tells_value(Some(key(ONLY_ASKS)), ITS, to);
    let all = |writes| says(Win32Error::NONE, Some(4), Some(4), writes);
    assert_eq!(asks(WantsValue::Into(4)), all(true));
    assert_eq!(asks(WantsValue::Into(512)), all(true));
    assert_eq!(asks(WantsValue::Nothing), all(false));
    let more = says(Win32Error::MORE_DATA, Some(4), Some(4), false);
    for room in [3, 0] {
        assert_eq!(asks(WantsValue::Into(room)), more, "a byte too little")
    }
    let nowhere = says(Win32Error::INVALID_PARAMETER, None, None, false);
    let its = asks(WantsValue::WithoutARoom);
    assert_eq!(its, nowhere, "nobody knows how long the place is");
    let none = says(Win32Error::FILE_NOT_FOUND, Some(0), None, false);
    let room = WantsValue::Into(512);
    assert_eq!(tells_value(Some(key(ONLY_ASKS)), None, room), none);
    assert_eq!(tells_value(None, ITS, room), none, "a parent has none");
    let denied = says(Win32Error::ACCESS_DENIED, Some(0), None, false);
    assert_eq!(tells_value(Some(key(ONLY_LISTS)), ITS, room), denied);
}
#[test]
fn a_processor_says_how_fast_it_is() {
    let of = |name: &str| ProcessorValue::named(name.encode_utf16());
    assert_eq!(of("~mhz"), Some(ProcessorValue::Speed));
    assert_eq!(of("PROCESSORNAMESTRING"), Some(ProcessorValue::Name));
    assert_eq!([of(""), of("MHz"), of("~MHz ")], [None; 3]);
    const NONE: [u32; 4] = [0; 4];
    // As our machine shows it: so many kHz, times 1000.
    let counter = [1, 2_803_198, 1000, 0];
    assert_eq!(speed_of(counter, NONE), 2803, "the counter alone");
    assert_eq!(speed_of(counter, [0xab00_0898, 0, 0, 0]), 2200);
    assert_eq!(speed_of(NONE, NONE), 0, "nobody says it");
    assert_eq!(speed_of([1, u32::MAX, u32::MAX, 0], NONE), u32::MAX);
}
#[test]
fn a_processor_is_called_what_it_says() {
    let says = |text: &str| {
        let mut bytes = [0; 48];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        let mut words = bytes
            .chunks_exact(4)
            .map(|its| u32::from_le_bytes(its.try_into().expect("four")));
        let all = [[(); 4]; 3].map(|its| its.map(|()| words.next().expect("twelve")));
        String::from_utf16(&name_of(&all).collect::<Vec<_>>()).expect("a text")
    };
    let long = "n".repeat(48);
    for text in ["", "A Processor  ", &long] {
        assert_eq!(says(text), text)
    }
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

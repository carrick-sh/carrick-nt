//! What a program hears of its machine (`node_prints.json`).
use carrick_nt_abi::{MemoryStatus, ProcessUse, SystemTime, Win32Error};
use carrick_nt_user::{
    Speaks, has_room, language, letters_of_place, memory_counters, memory_status, milliseconds,
    opens_key, pipe_becomes, place_of_user, processors, system_time,
};

#[test]
fn a_program_hears_how_much_memory_there_is() {
    let its = memory_status(4 << 30, 3 << 30, 0x1234);
    assert_eq!(its.load, 25, "a quarter is in use");
    let expected = MemoryStatus {
        len: 64,
        load: 25,
        memory: 4 << 30,
        free_memory: 3 << 30,
        commits: 4 << 30,
        free_commits: 3 << 30,
        addresses: 0x7fff_fffe_0000,
        free_addresses: 0x1234,
        extended: 0,
    };
    assert_eq!(its, expected);
    assert_eq!(memory_status(1 << 30, 0, 0).load, 100);
    assert_eq!(memory_status(0, 0, 0).load, 0);
}
/// Each has its own core, and they share all the rest.
#[test]
fn each_processor_is_a_core() {
    for all in [1, 0b1111, u64::MAX] {
        let of = |relation| {
            let these = processors(all).filter(move |its| its.relation == relation);
            these.map(|its| its.processors).collect::<Vec<_>>()
        };
        let cores = of(0);
        assert_eq!(cores.len(), all.count_ones() as usize, "cores");
        assert_eq!(cores.iter().fold(0, |all, one| all | one), all, "cores");
        assert_eq!((of(1), of(3)), (vec![all], vec![all]));
        assert_eq!(processors(all).count(), cores.len() + 2, "others");
    }
}
#[test]
fn everybody_speaks_one_language() {
    const NAME: u32 = 0x5c;
    let named = |name: &str| {
        let name: Vec<u16> = name.encode_utf16().collect();
        language(Speaks::Named(&name), NAME)
    };
    let english = Ok("en-US");
    assert_eq!(language(Speaks::TheUser, NAME), english);
    for name in ["!x-sys-default-locale", "en-US", "en-us"] {
        assert_eq!(named(name), english, "{name}")
    }
    assert_eq!(named(""), Ok(""));
    for name in ["de-DE", "en", "?"] {
        assert_eq!(named(name), Err(Win32Error::INVALID_PARAMETER), "{name}")
    }
    let nobodys = language(Speaks::TheUser, 0xffff);
    assert_eq!(nobodys, Err(Win32Error::INVALID_FLAGS));
    for (room, expected) in [
        (-1, Err(Win32Error::INVALID_PARAMETER)),
        (0, Ok(6)),
        (3, Err(Win32Error::INSUFFICIENT_BUFFER)),
        (5, Err(Win32Error::INSUFFICIENT_BUFFER)),
        (6, Ok(6)),
        (12, Ok(6)),
    ] {
        assert_eq!(has_room("en-US", room), expected, "room for {room}")
    }
    assert_eq!(has_room("", 1), Ok(1));
}
#[test]
fn no_key_is_there() {
    // `HKEY_LOCAL_MACHINE`, as Rust's headers have it and as C's do.
    for parent in [0x8000_0002, 0xffff_ffff_8000_0002] {
        assert_eq!(opens_key(parent), Win32Error::FILE_NOT_FOUND, "{parent:#x}")
    }
    for none in [0, 4, 0x8000_0007, 0x1_8000_0002, u64::MAX] {
        assert_eq!(opens_key(none), Win32Error::INVALID_HANDLE, "no parent")
    }
}
#[test]
fn a_pipe_stays_as_it_is() {
    const WRITES: u32 = 0x12_0116;
    const READS: u32 = 0x12_0089;
    assert_eq!(pipe_becomes(0, WRITES), Ok(()));
    let only_reads = Err(Win32Error::ACCESS_DENIED);
    assert_eq!(
        pipe_becomes(0, READS),
        only_reads,
        "the end that only reads"
    );
    for mode in [2, 3, 4, u32::MAX] {
        let refused = Err(Win32Error::INVALID_PARAMETER);
        assert_eq!(pipe_becomes(mode, WRITES), refused, "{mode:#x}")
    }
    let not_written = Err(Win32Error::INVALID_FUNCTION);
    assert_eq!(pipe_becomes(1, WRITES), not_written);
}

#[test]
fn a_program_hears_what_it_has_of_the_memory() {
    let used = ProcessUse {
        there: 3 << 12,
        most_there: 9 << 12,
        holds: 5 << 12,
        brought: 1 << 40,
        ..ProcessUse::default()
    };
    let its = memory_counters(&used);
    assert_eq!(its.its.there, 3 << 12, "what is there");
    assert_eq!(its.its.most_there, 9 << 12, "what was there at most");
    assert_eq!([its.its.taken, its.own], [5 << 12; 2], "what it has taken");
    assert_eq!(its.its.faults, u32::MAX, "a count that is too large");
}
/// Windows has the world for whoever hasn't said a country (`node_reads-zone.json`).
#[test]
fn nobody_has_said_where_the_user_is() {
    const TWO_LETTERS: u32 = 4;
    let here = place_of_user(16).expect("a nation is a kind of place");
    assert_eq!(place_of_user(99), None, "no kind of place");
    assert_eq!(letters_of_place(here, TWO_LETTERS), Ok("XX"));
    let another = letters_of_place(99_999, TWO_LETTERS);
    assert_eq!(
        another,
        Err(Win32Error::INVALID_PARAMETER),
        "another country"
    );
    let name = letters_of_place(here, 8);
    assert_eq!(name, Err(Win32Error::INVALID_FLAGS), "another question");
}
#[test]
fn a_machine_has_run_for_milliseconds() {
    const SECOND: u64 = 10_000_000;
    for (run, expected, what) in [
        (0, 0, "nothing yet"),
        (9_999, 0, "nearly a millisecond"),
        (10_000, 1, "a millisecond"),
        (SECOND, 1000, "a second"),
        // A count of 32 bits would have begun again.
        (50 * 86_400 * SECOND, 4_320_000_000, "50 days"),
    ] {
        assert_eq!(milliseconds(run), expected, "{what}");
    }
}
/// Each day of 800 years, beside a calendar that goes on day by day.
#[test]
fn a_count_of_time_is_a_day() {
    const DAY: u64 = 864_000_000_000;
    let (mut year, mut month, mut day) = (1601, 1, 1);
    for nth in 0..292_194u64 {
        let its = system_time(nth * DAY + DAY - 1).expect("it's early enough");
        let expected = SystemTime {
            year,
            month,
            weekday: ((nth + 1) % 7) as u16,
            day,
            hour: 23,
            minute: 59,
            second: 59,
            millisecond: 999,
        };
        let when = if year % 400 != 0 && year % 100 == 0 && month == 3 {
            "after a February without a leap day"
        } else {
            "one day"
        };
        assert_eq!(its, expected, "{when}");
        let is_long = year % 4 == 0 && year % 100 != 0 || year % 400 == 0;
        let len = match month {
            2 if is_long => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        day += 1;
        if day > len {
            (day, month) = (1, month + 1)
        }
        if month > 12 {
            (month, year) = (1, year + 1)
        }
    }
    assert_eq!((year, month, day), (2401, 1, 1), "800 years");
    assert_eq!(system_time(1 << 63), None, "its uppermost bit");
}

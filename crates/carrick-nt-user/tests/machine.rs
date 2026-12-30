//! What a program hears of its machine (`node_prints.json`).
use carrick_nt_abi::{MemoryStatus, Win32Error};
use carrick_nt_user::{
    Speaks, has_room, language, memory_status, opens_key, pipe_becomes, processors,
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

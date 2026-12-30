//! What a program hears of its machine: how much memory there is, which processors belong together, which language is spoken, and which keys the registry has (`node_prints.json`).
use crate::is_same_name;
use carrick_nt_abi::{
    MemoryCounters, MemoryStatus, MoreMemoryCounters, ProcessUse, ProcessorInformation, SystemInfo,
    Win32Error,
};
use carrick_wire::wrong;

/// `GlobalMemoryStatusEx`. We have no file for pages, so no more can be committed than there is memory.
///
/// Bare: counts of bytes: the machine's memory, how much of it is free, and how many of the program's addresses are.
pub fn memory_status(memory: u64, free: u64, free_addresses: u64) -> MemoryStatus {
    let used = memory.saturating_sub(free);
    let load = used.saturating_mul(100).checked_div(memory).unwrap_or(0);
    let load = if wrong!(TheLoadIsWhatIsFree) {
        100u64.saturating_sub(load)
    } else {
        load
    };
    MemoryStatus {
        len: MemoryStatus::LEN,
        load: u32::try_from(load).unwrap_or(100),
        memory,
        free_memory: free,
        commits: memory,
        free_commits: free,
        addresses: SystemInfo::ADDRESSES,
        free_addresses,
        extended: 0,
    }
}

/// `GetLogicalProcessorInformation`: each processor is a core of its own, and all are in one node and in one package. Nothing is said of caches: nobody on our way asks, and the machine doesn't know
/// which ones the host has.
///
/// Bare: the machine's processors, a bit for each.
pub fn processors(all: u64) -> impl Iterator<Item = ProcessorInformation> + Clone {
    /// `RelationProcessorCore`, `RelationNumaNode` and `RelationProcessorPackage`.
    const CORE: u32 = 0;
    const NODE: u32 = 1;
    const PACKAGE: u32 = 3;
    let its = |processors, relation| ProcessorInformation {
        processors,
        relation,
        unused: 0,
        more: [0; 2],
    };
    let each = (0..u64::BITS).filter_map(move |nth| {
        let one = 1u64.checked_shl(nth)?;
        (all & one != 0 && !(wrong!(TheFirstProcessorIsNoCore) && nth == 0)).then_some(one)
    });
    let cores = each.map(move |one| its(one, CORE));
    cores.chain([its(all, NODE), its(all, PACKAGE)])
}

/// Whom a program means with a name in `GetLocaleInfoEx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaks<'w> {
    /// `LOCALE_NAME_USER_DEFAULT`: whoever uses the program.
    TheUser,
    /// Bare: a name in UTF-16, without its zero.
    Named(&'w [u16]),
}
/// `LOCALE_SNAME`: what the language is called. **Everybody speaks English here, as in the Windows of our recordings,** and no other language has a name.
///
/// Bare: a kind of question, as a program says it, and a text in ASCII.
pub fn language(of: Speaks<'_>, kind: u32) -> Result<&'static str, Win32Error> {
    const NAME: u32 = 0x5c;
    const ENGLISH: &str = "en-US";
    const THE_MACHINE: &str = "!x-sys-default-locale";
    if kind != NAME {
        return Err(Win32Error::INVALID_FLAGS);
    }
    let is =
        |its: &[u16], name: &str| is_same_name(its.iter().copied(), name.bytes().map(u16::from));
    match of {
        Speaks::TheUser => Ok(ENGLISH),
        // `LOCALE_NAME_INVARIANT`: nobody's own.
        Speaks::Named([]) => Ok(""),
        Speaks::Named(its) if is(its, ENGLISH) || is(its, THE_MACHINE) => Ok(ENGLISH),
        Speaks::Named(_) if wrong!(EverybodySpeaksEnglish) => Ok(ENGLISH),
        Speaks::Named(_) => Err(Win32Error::INVALID_PARAMETER),
    }
}
/// Whether there is room for a text and its zero. A program with no room at all wants to know how much it needs. It's how many units the text has, with its zero.
///
/// Bare: counts of units.
pub fn has_room(text: &str, room: i32) -> Result<i32, Win32Error> {
    let needs = i32::try_from(text.len()).map_or(i32::MAX, |its| its.saturating_add(1));
    match room {
        ..0 => Err(Win32Error::INVALID_PARAMETER),
        0 => Ok(needs),
        _ if room < needs && !wrong!(ALongNameGoesOut) => Err(Win32Error::INSUFFICIENT_BUFFER),
        _ => Ok(needs),
    }
}

/// `RegOpenKeyExW`. **There is no registry here,** so no key is ever there. The seven that every Windows begins with are parents that a program can name, and nothing is below them.
///
/// Bare: a handle, as the program says it.
pub fn opens_key(parent: u64) -> Win32Error {
    /// `HKEY_CLASSES_ROOT` and those behind it. winreg.h makes each out of a number of 32 bits with a sign, so a program may have ones in the upper half.
    const FIRST: u32 = 0x8000_0000;
    let is_one = |nth: u32| {
        let its = FIRST.saturating_add(nth);
        [u64::from(its), u64::from(its) | u64::from(u32::MAX) << 32].contains(&parent)
    };
    if (0..7).any(is_one) || wrong!(EverythingIsAParent) {
        Win32Error::FILE_NOT_FOUND
    } else {
        Win32Error::INVALID_HANDLE
    }
}

/// `SetNamedPipeHandleState`: whether a pipe can be so. Ours all are as they begin: a program gets bytes, and waits for them.
///
/// Bare: bits, as a program says them, and what its handle may do (`FileAccessInformation`).
pub fn pipe_becomes(mode: u32, rights: u32) -> Result<(), Win32Error> {
    /// `FILE_WRITE_ATTRIBUTES`.
    const CHANGES: u32 = 0x100;
    /// `PIPE_NOWAIT`.
    const NEVER_WAITS: u32 = 1;
    if rights & CHANGES == 0 && !wrong!(EveryEndMayChangeItsPipe) {
        return Err(Win32Error::ACCESS_DENIED);
    }
    match mode {
        0 => Ok(()),
        // Nobody has written it.
        NEVER_WAITS => Err(Win32Error::INVALID_FUNCTION),
        // `PIPE_READMODE_MESSAGE` is only for a pipe that was made for messages. No other bit has a meaning.
        _ => Err(Win32Error::INVALID_PARAMETER),
    }
}

/// `GetProcessMemoryInfo`: what a program has of the memory. The kernel's own two pools have no counterpart here, so they say 0, and nobody knows the most that a program has taken: that says what it has now.
pub fn memory_counters(used: &ProcessUse) -> MoreMemoryCounters {
    let its = MemoryCounters {
        len: 0,
        faults: u32::try_from(used.brought).unwrap_or(u32::MAX),
        most_there: used.most_there,
        there: if wrong!(AllThatWasThereIsThere) {
            used.most_there
        } else {
            used.there
        },
        most_paged: 0,
        paged: 0,
        most_unpaged: 0,
        unpaged: 0,
        taken: used.holds,
        most_taken: used.holds,
    };
    MoreMemoryCounters {
        its,
        own: used.holds,
    }
}

/// `GetUserGeoID`: where the user is. Nobody has said it, and Windows calls that the whole world until somebody does (`node_reads-zone.json`). `None` if it's no kind of place.
///
/// Bare: a kind of place, as a program says it, and the place's number.
pub fn place_of_user(kind: u32) -> Option<i32> {
    /// `GEOCLASS_NATION`, `GEOCLASS_REGION` and `GEOCLASS_ALL`.
    const KINDS: [u32; 3] = [16, 14, 0];
    KINDS.contains(&kind).then_some(THE_WORLD)
}
const THE_WORLD: i32 = 39070;
/// `GetGeoInfoW` with `GEO_ISO2`: the two letters of a place. Ours has no list of all countries, and knows only the one that it gives itself.
///
/// Bare: a place, and a kind of question, as a program says them. A text in ASCII.
pub fn letters_of_place(place: i32, kind: u32) -> Result<&'static str, Win32Error> {
    const TWO_LETTERS: u32 = 4;
    if kind != TWO_LETTERS {
        return Err(Win32Error::INVALID_FLAGS);
    }
    if place == THE_WORLD || wrong!(EveryPlaceIsTheWorld) {
        Ok("XX")
    } else {
        Err(Win32Error::INVALID_PARAMETER)
    }
}

//! The registry, which has a key for each processor and nothing else: what a program hears that looks for a key, or for a value of one.
//!
//! The seven keys that every Windows begins with are parents that a program can name. All of it is as in `node_registry.json` and `node_cpus.json`.
use crate::is_same_name;
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// How the program has written the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Letters {
    /// In bytes: `RegOpenKeyExA`.
    Narrow,
    /// In UTF-16: `RegOpenKeyExW`.
    Wide,
}
/// What is known of a key's name. Whatever else is in it makes no difference where no key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyName {
    /// It's empty, or there is none. That means the parent.
    Nothing,
    /// It begins with a backslash.
    BeginsWithABackslash,
    /// It has more letters than any key's.
    TooLong,
    /// `HARDWARE\DESCRIPTION\System\CentralProcessor\` and a number.
    ///
    /// Bare: the number of a processor, which needn't be there.
    Processor(u32),
    /// Any other.
    Some,
}
impl KeyName {
    /// Windows takes 256 letters and refuses 257 (`node_more.json`).
    const MOST: usize = 256;
    /// From all of its letters, without the zero. Nobody reads more of them than one too many.
    ///
    /// Bare: a letter in either form. Only a backslash means something.
    pub fn of(letters: impl Iterator<Item = u16>) -> KeyName {
        const PROCESSOR: &[u8] = br"HARDWARE\DESCRIPTION\System\CentralProcessor\";
        let most = if wrong!(ANameIsReadToItsEnd) {
            usize::MAX
        } else {
            Self::MOST.saturating_add(1)
        };
        let mut before = PROCESSOR.iter();
        let (mut count, mut first) = (0usize, None);
        let (mut is_processors, mut number) = (true, None);
        for letter in letters.take(most) {
            count = count.saturating_add(1);
            first = first.or(Some(letter));
            let ascii = u8::try_from(letter).unwrap_or(0);
            is_processors &= match (before.next(), number) {
                (Some(its), _) => ascii.eq_ignore_ascii_case(its),
                // "007" is another name than "7".
                (None, Some(0)) if !wrong!(ZerosBeforeANumberDontCount) => false,
                (None, before) => {
                    let digit = char::from(ascii).to_digit(10);
                    let tens = before.unwrap_or(0u32).checked_mul(10);
                    number = tens
                        .zip(digit)
                        .and_then(|(tens, one)| tens.checked_add(one));
                    number.is_some()
                }
            }
        }
        match (first, number) {
            (None, _) => KeyName::Nothing,
            _ if count > Self::MOST => KeyName::TooLong,
            (Some(first), _) if first == u16::from(b'\\') => KeyName::BeginsWithABackslash,
            (_, Some(its)) if is_processors => KeyName::Processor(its),
            _ => KeyName::Some,
        }
    }
}
/// The key of one processor that a program has opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessorKey {
    /// All processors are alike here, so nobody looks at that.
    ///
    /// Bare: which processor it is, from 0 to 63.
    nth: u8,
    /// Whether it was opened to ask for its values.
    asks: bool,
}
impl ProcessorKey {
    /// More processors no machine has.
    const MOST: u8 = 64;
    /// Bare: it goes into the number that the program has for the key.
    pub(crate) const fn word(self) -> u64 {
        (self.nth as u64) << 1 | self.asks as u64
    }
    pub(crate) fn of(word: u64) -> Option<ProcessorKey> {
        let nth = u8::try_from(word >> 1).ok()?;
        (nth < Self::MOST).then_some(ProcessorKey {
            nth,
            asks: word & 1 != 0,
        })
    }
}
/// `RegOpenKeyExW` for the key of a processor. `None` if the program looks for another key: then [`opens_key`] has the answer.
///
/// **Nobody may change anything here.** Whoever opens a key for that hears that it isn't allowed. Windows wasn't asked about that.
///
/// Bare: a handle and rights, as the program says them ("Registry Key Security and Access Rights"), and how many processors there are.
pub fn finds_key(
    parent: u64,
    name: KeyName,
    rights: u32,
    processors: u32,
) -> Option<Result<ProcessorKey, Win32Error>> {
    /// `KEY_QUERY_VALUE`, and all that brings it along: `MAXIMUM_ALLOWED`, `GENERIC_EXECUTE` and `GENERIC_READ`.
    const ASKS: u32 = 0x1 | 0x0200_0000 | 0x2000_0000 | 0x8000_0000;
    /// `KEY_SET_VALUE`, `KEY_CREATE_SUB_KEY`, `KEY_CREATE_LINK`, `DELETE`, `WRITE_DAC`, `WRITE_OWNER`, `GENERIC_ALL` and `GENERIC_WRITE`.
    const CHANGES: u32 =
        0x2 | 0x4 | 0x20 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
    let KeyName::Processor(nth) = name else {
        return None;
    };
    let is_there = nth < processors || wrong!(EveryNumberIsAProcessor);
    if !is_parent(parent, THE_MACHINE) || !is_there {
        return None;
    }
    if rights & CHANGES != 0 && !wrong!(EverybodyMayChangeAKey) {
        return Some(Err(Win32Error::ACCESS_DENIED));
    }
    let nth = u8::try_from(nth).ok()?;
    let asks = rights & ASKS != 0 || wrong!(EveryKeyMayBeAsked);
    Some(Ok(ProcessorKey { nth, asks }))
}
/// How a parent stands among the seven: `HKEY_CLASSES_ROOT` is 0.
const PARENTS: u32 = 7;
/// `HKEY_LOCAL_MACHINE`.
const THE_MACHINE: u32 = 2;
/// Whether that is this one of the seven. winreg.h makes each out of a number of 32 bits with a sign, so a program may have ones in the upper half.
///
/// Bare: a handle, as the program says it.
fn is_parent(its: u64, nth: u32) -> bool {
    const FIRST: u32 = 0x8000_0000;
    let one = FIRST.saturating_add(nth);
    [u64::from(one), u64::from(one) | u64::from(u32::MAX) << 32].contains(&its)
}
/// Whether a program names a key that is always there. It can close one, and that changes nothing.
///
/// Bare: a handle, as the program says it.
pub fn is_a_parent(its: u64) -> bool {
    (0..PARENTS).any(|nth| is_parent(its, nth)) || wrong!(EverythingIsAParent)
}
/// What a program hears, and what becomes of the place for the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opens {
    /// What the call says.
    pub error: Win32Error,
    /// `None` leaves it as it was.
    ///
    /// Bare: a handle, as the program reads it.
    pub place: Option<u64>,
}
/// `RegOpenKeyExA` and `RegOpenKeyExW`, once there is a place for the key. A wrong parent is named before a wrong name.
///
/// Bare: a handle, as the program says it.
pub fn opens_key(parent: u64, name: KeyName, letters: Letters) -> Opens {
    /// `HKEY_CURRENT_CONFIG`.
    const HARDWARE_NOW: u32 = 5;
    let error = match name {
        _ if !is_a_parent(parent) => Win32Error::INVALID_HANDLE,
        KeyName::Nothing if !wrong!(TheParentIsntThere) => {
            return Opens {
                error: Win32Error::NONE,
                place: Some(parent),
            };
        }
        KeyName::BeginsWithABackslash => Win32Error::BAD_PATHNAME,
        KeyName::TooLong => Win32Error::INVALID_PARAMETER,
        KeyName::Nothing | KeyName::Some | KeyName::Processor(_) => Win32Error::FILE_NOT_FOUND,
    };
    // Windows does so with a name in bytes, and nobody knows why.
    let is_left = letters == Letters::Narrow
        && (parent == 0 || parent == u64::MAX || is_parent(parent, HARDWARE_NOW))
        && !wrong!(NoPlaceIsLeftAlone);
    Opens {
        error,
        place: (!is_left).then_some(0),
    }
}

/// What a processor's key says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessorValue {
    /// `~MHz`.
    Speed,
    /// `ProcessorNameString`.
    Name,
}
impl ProcessorValue {
    /// Bare: a name of a value in UTF-16, without its zero. `None` if there is no such one.
    pub fn named(name: impl Iterator<Item = u16> + Clone) -> Option<ProcessorValue> {
        let is = |its: &str| is_same_name(name.clone(), its.bytes().map(u16::from));
        if is("~MHz") {
            Some(ProcessorValue::Speed)
        } else if is("ProcessorNameString") {
            Some(ProcessorValue::Name)
        } else {
            None
        }
    }
    /// `REG_DWORD` and `REG_SZ`.
    ///
    /// Bare: a kind, as the program hears it.
    pub fn kind(self) -> u32 {
        match self {
            ProcessorValue::Speed => 4,
            ProcessorValue::Name => 1,
        }
    }
}
/// What `RegQueryValueExW` says, and which of its places get something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueSays {
    /// What the call says.
    pub error: Win32Error,
    /// What goes to the place for the kind. `None` leaves it as it was.
    ///
    /// Bare: a kind, or 0 if there is no value.
    pub kind: Option<u32>,
    /// How long the value is. `None` leaves the length as it was.
    ///
    /// Bare: a count of bytes.
    pub len: Option<u32>,
    /// Whether the value itself is written. It never is in part.
    pub writes: bool,
}
/// Where the program wants the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    /// It asks only how long the value is, or whether it's there.
    Nothing,
    /// It has a place, and doesn't say how long that is.
    WithoutARoom,
    /// Bare: the room there, in bytes.
    Into(u32),
}
/// `RegQueryValueExW` for a key that is there. `key` is `None` for one of the seven parents, which have no values here.
///
/// Bare: `its` has the value's kind, and its length in bytes.
pub fn tells_value(key: Option<ProcessorKey>, its: Option<(u32, u32)>, to: Wants) -> ValueSays {
    let no = |error, kind| ValueSays {
        error,
        kind,
        len: None,
        writes: false,
    };
    if to == Wants::WithoutARoom && !wrong!(APlaceNeedsNoLength) {
        return no(Win32Error::INVALID_PARAMETER, None);
    }
    if key.is_some_and(|key| !key.asks) {
        return no(Win32Error::ACCESS_DENIED, Some(0));
    }
    let Some((kind, len)) = its.filter(|_| key.is_some()) else {
        return no(Win32Error::FILE_NOT_FOUND, Some(0));
    };
    let is_cut = matches!(to, Wants::Into(room) if room < len) && !wrong!(ALongValueGoesOut);
    ValueSays {
        error: if is_cut {
            Win32Error::MORE_DATA
        } else {
            Win32Error::NONE
        },
        kind: Some(kind),
        len: Some(len),
        writes: to != Wants::Nothing && !is_cut,
    }
}

/// How fast a processor is, in millions a second: as `CPUID` says it, or else how fast the counter goes that a program can read. 0 if the machine shows neither.
///
/// Citations:
/// - Intel 64 and IA-32 Architectures Software Developer's Manual, CPUID with EAX = 15H and 16H
///
/// Bare: the four registers of each answer, from EAX to EDX.
pub fn speed_of([below, above, counts, _]: [u32; 4], [base, ..]: [u32; 4]) -> u32 {
    let base = base & 0xffff;
    if base != 0 {
        return base;
    }
    // "TSC frequency": ECX times EBX, divided by EAX, in Hz.
    let each = u128::from(counts).saturating_mul(above.into());
    let hertz = each.checked_div(below.into()).unwrap_or(0);
    let millions = if wrong!(ASpeedIsInThousands) {
        hertz / 1000
    } else {
        hertz / 1_000_000
    };
    u32::try_from(millions).unwrap_or(u32::MAX)
}
/// What a processor is called: the letters that `CPUID` says, up to their zero. The machine may show none.
///
/// Citations:
/// - Intel 64 and IA-32 Architectures Software Developer's Manual, CPUID with EAX = 80000002H to 80000004H
///
/// Bare: the four registers of each of the three answers.
pub fn name_of(answers: &[[u32; 4]; 3]) -> impl Iterator<Item = u16> + Clone {
    let bytes = answers.iter().flatten().flat_map(|its| its.to_le_bytes());
    bytes.take_while(|byte| *byte != 0).map(u16::from)
}

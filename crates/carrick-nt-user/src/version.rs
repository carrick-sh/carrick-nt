//! Which Windows this is, for a program that compares it with the one that it wants (`version_plain.json`, `version_manifest.json`).
use carrick_nt_abi::{VersionInformation, VersionWanted, Win32Error};
use carrick_wire::wrong;
use core::cmp::Ordering;

/// `VER_MINORVERSION` and the others. A word says which of them count.
const MINOR: u32 = 0x1;
const MAJOR: u32 = 0x2;
const BUILD: u32 = 0x4;
const PACK: u32 = 0x20;
/// How many bits of a mask are for one field. The field with bit 0 has the lowest ones.
const EACH: u32 = 3;
/// Every mask that a condition has been put into has this.
const HAS_ONE: u64 = 1 << 63;

/// `VER_EQUAL` and the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Equal,
    Greater,
    AtLeast,
    Less,
    AtMost,
}
impl How {
    /// `None` for 0, which stands where nobody has put a condition, and for those that compare no numbers.
    fn of(mask: u64, field: u32) -> Option<How> {
        let places = field.trailing_zeros().checked_mul(EACH)?;
        match mask.checked_shr(places)? & 7 {
            1 => Some(How::Equal),
            2 => Some(How::Greater),
            3 => Some(How::AtLeast),
            4 => Some(How::Less),
            5 => Some(How::AtMost),
            _ => None,
        }
    }
    fn holds(self, ours: Ordering) -> bool {
        match self {
            How::Equal => ours.is_eq(),
            How::Greater => ours.is_gt(),
            How::AtLeast => ours.is_ge(),
            How::Less => ours.is_lt(),
            How::AtMost => ours.is_le(),
        }
    }
}
/// `VerSetConditionMask`: the same mask, with one more condition. What was there for the field stays too. If a program names two fields at once, it's for the higher one.
///
/// Bare: bits, as the program puts them together.
pub fn adds_condition(mask: u64, fields: u32, how: u8) -> u64 {
    let Some(highest) = (fields & 0xff).checked_ilog2() else {
        return mask;
    };
    let field = if wrong!(TheLowerFieldCounts) {
        fields.trailing_zeros()
    } else {
        highest
    };
    let its = u64::from(how) & 7;
    mask | HAS_ONE | its << field.saturating_mul(EACH)
}
/// `VerifyVersionInfoW`: whether this Windows is as the program wants it. The error is what the program hears.
///
/// The fields for the version and the service pack are compared one after the other, as a number with points in it: the first one that differs decides. **If none
/// differs, the answer is yes, also for "greater" and "less".** That's what Windows says for two fields, and nobody knows why.
///
/// What no recording has says that nobody has written it: other fields, the build with another condition or together with others, different conditions at once, and
/// "greater" or "less" for any fields but the major version with the minor one.
///
/// Bare: bits, as the program puts them together.
pub fn is_wanted(wanted: &VersionWanted, fields: u32, mask: u64) -> Result<(), Win32Error> {
    const NOT_WRITTEN: Win32Error = Win32Error::CALL_NOT_IMPLEMENTED;
    let ours = VersionInformation::OURS;
    let VersionWanted {
        version,
        pack_major,
        ..
    } = wanted;
    let all = [
        (MAJOR, ours.major, version.major),
        (MINOR, ours.minor, version.minor),
        (PACK, 0, u32::from(*pack_major)),
        (BUILD, ours.build, version.build),
    ];
    let mut asked = all.iter().filter(|(field, ..)| fields & field != 0);
    let known = all.iter().fold(0, |all, (field, ..)| all | field);
    if fields == 0 {
        return Err(Win32Error::BAD_ARGUMENTS);
    }
    if fields & !known != 0 || (fields & BUILD != 0 && fields != BUILD) {
        return Err(NOT_WRITTEN);
    }
    let mut conditions = asked.clone().map(|(field, ..)| How::of(mask, *field));
    let Some(how) = conditions.next().flatten() else {
        // Without a condition no version is right.
        let has_none = mask & !HAS_ONE == 0 && fields.is_power_of_two();
        return Err(if has_none {
            Win32Error::OLD_WIN_VERSION
        } else {
            NOT_WRITTEN
        });
    };
    let is_recorded = match how {
        How::AtLeast => true,
        How::Equal | How::AtMost => fields != BUILD,
        How::Greater | How::Less => fields == MAJOR | MINOR || wrong!(GreaterIsAskedOfAll),
    };
    if conditions.any(|other| other != Some(how)) || !is_recorded {
        return Err(NOT_WRITTEN);
    }
    let differs = |(_, ours, wanted): &&(u32, u32, u32)| ours != wanted;
    let holds = match asked.find(differs) {
        Some((_, ours, wanted)) => how.holds(ours.cmp(wanted)),
        None if wrong!(TheSameIsNeverGreater) => how.holds(Ordering::Equal),
        None => true,
    };
    if holds || wrong!(EveryVersionIsRight) {
        Ok(())
    } else {
        Err(Win32Error::OLD_WIN_VERSION)
    }
}

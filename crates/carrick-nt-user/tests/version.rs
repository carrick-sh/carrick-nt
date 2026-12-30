//! `version_plain.json` and `version_manifest.json`, line by line.
use carrick_nt_abi::{VersionInformation, VersionWanted, Win32Error};
use carrick_nt_user::{adds_condition, is_wanted};

const MINOR: u32 = 0x1;
const MAJOR: u32 = 0x2;
const BUILD: u32 = 0x4;
const PLATFORM: u32 = 0x8;
const PACK: u32 = 0x20;
const EQUAL: u8 = 1;
const GREATER: u8 = 2;
const AT_LEAST: u8 = 3;
const LESS: u8 = 4;
const AT_MOST: u8 = 5;
const RECORDED: [&str; 2] = [
    include_str!("../../../tests/oracle/receipts/version_plain.json"),
    include_str!("../../../tests/oracle/receipts/version_manifest.json"),
];
fn recorded(line: &str) {
    for its in RECORDED {
        assert!(
            its.contains(&format!("{line}\\r\\n")),
            "Windows doesn't say `{line}`"
        )
    }
}
fn wanted(version: [u32; 3]) -> VersionWanted {
    let [major, minor, build] = version;
    VersionWanted {
        version: VersionInformation {
            major,
            minor,
            build,
            ..VersionInformation::OURS
        },
        pack_major: 0,
        pack_minor: 0,
        suites: 0,
        product: 0,
        reserved: 0,
    }
}
fn asks(version: [u32; 3], fields: u32, how: u8) -> Result<(), Win32Error> {
    let mask = [MAJOR, MINOR, PACK, BUILD, PLATFORM]
        .into_iter()
        .filter(|field| fields & field != 0);
    let mask = mask.fold(0, |mask, field| adds_condition(mask, field, how));
    is_wanted(&wanted(version), fields, mask)
}
fn is(question: &str, version: [u32; 3], fields: u32, how: u8) {
    let [major, minor, build] = version;
    let (done, error) = match asks(version, fields, how) {
        Ok(()) => (1, 777),
        Err(why) => (0, why.as_u32()),
    };
    recorded(&format!(
        "{question} {major}.{minor}.{build}: {done} error {error}"
    ))
}
#[test]
fn a_version_is_compared_as_on_windows() {
    for (text, first, field, how) in [
        ("nothing, major at least", 0, MAJOR, AT_LEAST),
        ("nothing, minor equal", 0, MINOR, EQUAL),
        ("nothing, service pack at least", 0, PACK, AT_LEAST),
        ("nothing, build greater", 0, BUILD, GREATER),
        (
            "major at least, minor at least",
            adds_condition(0, MAJOR, AT_LEAST),
            MINOR,
            AT_LEAST,
        ),
        (
            "major at least, major less",
            adds_condition(0, MAJOR, AT_LEAST),
            MAJOR,
            LESS,
        ),
        ("nothing, major and minor equal", 0, MAJOR | MINOR, EQUAL),
        ("nothing, no field", 0, 0, EQUAL),
        ("nothing, major with 0", 0, MAJOR, 0),
        ("nothing, major with 9", 0, MAJOR, 9),
    ] {
        recorded(&format!(
            "mask of {text}: {:#x}",
            adds_condition(first, field, how)
        ))
    }
    let whole = MAJOR | MINOR | PACK;
    for version in [
        [10, 0, 0],
        [10, 1, 0],
        [11, 0, 0],
        [6, 3, 0],
        [6, 2, 0],
        [6, 1, 0],
        [5, 1, 0],
    ] {
        is("at least", version, whole, AT_LEAST)
    }
    for version in [[10, 0, 0], [6, 2, 0]] {
        for (question, how) in [
            ("equal", EQUAL),
            ("greater", GREATER),
            ("less", LESS),
            ("at most", AT_MOST),
        ] {
            is(question, version, MAJOR | MINOR, how)
        }
    }
    is("only the minor one, at least", [0, 1, 0], MINOR, AT_LEAST);
    is("a build of at least", [0, 0, 17763], BUILD, AT_LEAST);
    is("a build of at least", [0, 0, 99999], BUILD, AT_LEAST);
    is("no field", [10, 0, 0], 0, AT_LEAST);
    let none = is_wanted(&wanted([0; 3]), MAJOR, 0);
    assert_eq!(none, Err(Win32Error::OLD_WIN_VERSION));
    recorded("a field without a condition: 0 error 1150");
}
/// This Windows has no service pack. Nobody has asked real Windows for one, and Microsoft's page says how fields are compared.
#[test]
fn a_service_pack_counts_after_the_version() {
    let fields = MAJOR | MINOR | PACK;
    let mask = [MAJOR, MINOR, PACK]
        .into_iter()
        .fold(0, |mask, field| adds_condition(mask, field, AT_LEAST));
    let with_pack = |version| VersionWanted {
        pack_major: 1,
        ..wanted(version)
    };
    let too_old = Err(Win32Error::OLD_WIN_VERSION);
    assert_eq!(is_wanted(&with_pack([10, 0, 0]), fields, mask), too_old);
    assert_eq!(is_wanted(&with_pack([6, 1, 0]), fields, mask), Ok(()));
}
/// What no recording has. A program hears that nobody has written it, and no yes or no.
#[test]
fn what_nobody_has_asked_is_refused() {
    let no = Err(Win32Error::CALL_NOT_IMPLEMENTED);
    let ours = [10, 0, 26100];
    assert_eq!(asks(ours, PLATFORM, EQUAL), no);
    assert_eq!(asks(ours, MAJOR | BUILD, AT_LEAST), no);
    assert_eq!(asks(ours, BUILD, EQUAL), no);
    // "Greater" and "less" have a recording for the major version with the minor one, and for nothing else.
    for how in [GREATER, LESS] {
        for fields in [
            MAJOR,
            MINOR,
            PACK,
            BUILD,
            MAJOR | PACK,
            MINOR | PACK,
            MAJOR | MINOR | PACK,
        ] {
            for version in [ours, [6, 2, 0], [11, 1, 0]] {
                let said = asks(version, fields, how);
                assert_eq!(said, no, "nobody has asked Windows: {fields:#x} {how}")
            }
        }
    }
    for how in [EQUAL, AT_LEAST] {
        assert_eq!(asks(ours, MAJOR | PLATFORM, how), no);
    }
    let two = adds_condition(adds_condition(0, MAJOR, AT_LEAST), MINOR, EQUAL);
    assert_eq!(is_wanted(&wanted(ours), MAJOR | MINOR, two), no);
    // A condition for the other field says nothing of this one.
    let other = adds_condition(0, MAJOR, AT_LEAST);
    assert_eq!(is_wanted(&wanted(ours), MINOR, other), no);
}

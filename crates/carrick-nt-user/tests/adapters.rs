//! Which network adapters there are (`GetAdaptersAddresses`). Until Windows has been asked, the errors are those of Microsoft's page.
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::adapters;

const LEN: GuestVa = GuestVa::new(0x1_0000);
const NONE: Win32Error = Win32Error::NO_DATA;
const WRONG: Win32Error = Win32Error::INVALID_PARAMETER;

#[test]
fn nobody_finds_an_adapter() {
    for family in [0, 2, 23] {
        // None, as c-ares has it, those of libuv, two others, and all that there are.
        for flags in [0, 0xe, 0x10, 0x80, 0x7ff] {
            let is = adapters(family, flags, GuestVa::NULL, LEN);
            assert_eq!(is, NONE, "family {family}, flags {flags:#x}");
        }
    }
}
#[test]
fn a_wrong_question_about_adapters_is_refused() {
    let null = GuestVa::NULL;
    for family in [1, 3, 24, 0x1_0002, u32::MAX] {
        assert_eq!(adapters(family, 0, null, LEN), WRONG, "a wrong family");
    }
    for flags in [0x800, 0x8000_0000, u32::MAX] {
        assert_eq!(
            adapters(0, flags, null, LEN),
            WRONG,
            "a flag that no page has"
        );
    }
    assert_eq!(
        adapters(0, 0, LEN, LEN),
        WRONG,
        "something in the reserved place"
    );
    assert_eq!(adapters(0, 0, null, null), WRONG, "no place for the length");
}

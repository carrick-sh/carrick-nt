//! Which network adapters there are (`GetAdaptersAddresses`). `adapters.json` has what Windows says.
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_nt_user::{adapters, last_error_after};

const LEN: GuestVa = GuestVa::new(0x1_0000);
const NONE: Win32Error = Win32Error::NO_DATA;
const WRONG: Win32Error = Win32Error::INVALID_PARAMETER;

#[test]
fn nobody_finds_an_adapter() {
    for family in [0, 2, 23] {
        assert_eq!(adapters(family, LEN), NONE, "family {family}");
    }
}
#[test]
fn a_wrong_question_about_adapters_is_refused() {
    for family in [1, 3, 24, 0x1_0002, u32::MAX] {
        assert_eq!(adapters(family, LEN), WRONG, "a wrong family");
    }
    let null = GuestVa::NULL;
    assert_eq!(adapters(0, null), WRONG, "no place for the length");
}
#[test]
fn only_a_good_question_takes_the_last_error_away() {
    let none = Some(Win32Error::NONE);
    assert_eq!(last_error_after(NONE), none, "the older error is gone");
    assert_eq!(last_error_after(WRONG), None, "it stays");
}

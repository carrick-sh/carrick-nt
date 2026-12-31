//! Who asks for names of addresses. The numbers are those of `node_more.json`.
use carrick_nt_abi::{NtHandle, Win32Error};
use carrick_nt_user::Symbols;

const BEFORE: Win32Error = Win32Error::INVALID_HANDLE;
const NOBODY_KNOWS: Win32Error = Win32Error::MOD_NOT_FOUND;

#[test]
fn each_beginning_has_its_own_end() {
    let all = Symbols::new();
    let (own, other) = (NtHandle::CURRENT_PROCESS, NtHandle::NULL);
    assert_eq!(all.no_name(own), BEFORE, "before the beginning");
    assert_eq!(all.ends(own), Err(BEFORE), "an end before the beginning");
    assert_eq!(all.begins(own), Ok(Win32Error::ENVVAR_NOT_FOUND));
    assert_eq!(all.begins(own), Ok(Win32Error::INVALID_HANDLE), "once more");
    assert_eq!(all.no_name(own), NOBODY_KNOWS);
    assert_eq!(all.no_name(other), BEFORE, "somebody else hasn't begun");
    assert_eq!(all.begins(other), Ok(Win32Error::ENVVAR_NOT_FOUND));
    assert_eq!(all.ends(own), Ok(()));
    assert_eq!(all.no_name(own), NOBODY_KNOWS, "one of two is left");
    assert_eq!(all.ends(own), Ok(()));
    assert_eq!(all.no_name(own), BEFORE, "after the last end");
    assert_eq!(all.ends(own), Err(BEFORE), "one end too many");
    assert_eq!(all.no_name(other), NOBODY_KNOWS, "the other one goes on");
}
#[test]
fn beginnings_have_a_limit() {
    let all = Symbols::new();
    let own = NtHandle::CURRENT_PROCESS;
    assert!((0..Symbols::MOST).all(|_| all.begins(own).is_ok()));
    let full = Err(Win32Error::NOT_ENOUGH_MEMORY);
    assert_eq!(all.begins(NtHandle::from_raw(4)), full, "one too many");
    assert_eq!(all.ends(own), Ok(()));
    assert!(all.begins(NtHandle::from_raw(4)).is_ok(), "a place is free");
}
/// No number makes a free place look taken, or a taken one free.
#[test]
fn any_number_may_ask() {
    let all = Symbols::new();
    for nth in 0..=u64::from(u16::MAX) {
        for number in [
            nth,
            nth << 16,
            nth << 32,
            nth << 48,
            !nth,
            nth ^ 0x5359_4d53,
        ] {
            let who = NtHandle::from_raw(number);
            let has_begun = all.begins(who).is_ok();
            assert_eq!(all.ends(who).is_ok(), has_begun, "{number:#x}");
            assert_eq!(all.no_name(who), BEFORE, "{number:#x}");
        }
    }
}
#[test]
fn an_option_stays() {
    let all = Symbols::new();
    assert_eq!(all.options(), 2);
    assert_eq!([all.sets_options(0x16), all.options()], [0x16; 2]);
}

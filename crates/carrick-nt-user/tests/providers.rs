//! `node_prints.json`: providers of random bytes and of events.
use IsNamed::{No, Yes};
use carrick_nt_abi::{NtHandle, Win32Error};
use carrick_nt_user::{IsNamed, Provides, is_a_provider, is_given_back, takes_information};

const RSA_FULL: u32 = 1;
const INTEL: u32 = 22;
const NO_KEYS: u32 = 0xf000_0000;
const SILENT: u32 = 0x40;

#[test]
fn only_one_kind_provides() {
    for flags in [NO_KEYS, NO_KEYS | SILENT] {
        assert_eq!(is_a_provider(No, No, RSA_FULL, flags), Ok(()), "{flags:#x}")
    }
    let nobodys = Err(Win32Error::NO_SUCH_PROVIDER_TYPE);
    assert_eq!(is_a_provider(No, No, 99, NO_KEYS), nobodys);
    assert_eq!(is_a_provider(No, No, 0, NO_KEYS), nobodys);
    let old = is_a_provider(Yes, No, INTEL, NO_KEYS | SILENT);
    assert_eq!(old, Err(Win32Error::NO_SUCH_PROVIDER));
    // Nobody has asked Windows about these.
    let not_written = Err(Win32Error::CALL_NOT_IMPLEMENTED);
    let keys = is_a_provider(No, Yes, RSA_FULL, NO_KEYS);
    assert_eq!(keys, not_written, "somebody would look for keys");
    assert_eq!(is_a_provider(No, No, RSA_FULL, 0), not_written);
    assert_eq!(is_a_provider(No, No, RSA_FULL, NO_KEYS | 8), not_written);
    assert_eq!(is_a_provider(Yes, No, RSA_FULL, NO_KEYS), not_written);
    assert_eq!(is_a_provider(No, No, 24, NO_KEYS), not_written);
    assert_eq!(is_given_back(0), Ok(()));
    let flagged = Err(Win32Error::BAD_PROVIDER_FLAGS);
    assert_eq!(is_given_back(1), flagged, "a flag as it's given back");
}
#[test]
fn a_handle_is_only_for_its_own_calls() {
    let (bytes, events) = (Provides::RandomBytes, Provides::Events);
    for raw in [4, 8, 0xffff_fffc] {
        let handle = NtHandle::from_raw(raw);
        for its in [bytes, events] {
            assert_eq!(its.handle(its.marks(handle)), Some(handle));
            assert_ne!(its.marks(handle), raw, "every call for handles takes it");
            assert_eq!(its.handle(raw), None, "a handle without a mark")
        }
        let other = bytes.handle(events.marks(handle));
        assert_eq!(other, None, "one of events has random bytes")
    }
    for its in [0, bytes.marks(NtHandle::NULL), u64::MAX] {
        assert_eq!(bytes.handle(its), None, "{its:#x}")
    }
}
#[test]
fn events_have_only_a_name() {
    assert_eq!(takes_information(2), Ok(()));
    for class in [0, 1, 3, 99] {
        let refused = Err(Win32Error::NOT_SUPPORTED);
        assert_eq!(takes_information(class), refused, "class {class}")
    }
}

//! Which widths a thread can watch. `address_waits.exe` has asked real Windows.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::Width;

#[test]
fn only_some_widths_can_be_watched() {
    for len in [1, 2, 4] {
        assert_eq!(Width::of(len).map(|its| usize::from(its.bytes())), Ok(len));
    }
    let not_written = Err(Win32Error::INVALID_FUNCTION);
    assert_eq!(Width::of(8), not_written, "8 bytes");
    for len in [0, 3, 5, 16, usize::MAX] {
        let refused = Err(Win32Error::INVALID_PARAMETER);
        assert_eq!(Width::of(len), refused, "{len} bytes");
    }
}

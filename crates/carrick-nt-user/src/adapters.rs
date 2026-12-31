//! Which network adapters a machine has (`GetAdaptersAddresses`). Ours has no network yet, so it has none, not even the one on which a program reaches its own
//! machine: that one comes with the sockets.
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_wire::wrong;

/// `AF_UNSPEC`, `AF_INET` and `AF_INET6`.
const FAMILIES: [u32; 3] = [0, 2, 23];

/// What the call gives back. It's always an error: either something is wrong with the call, or "No addresses were found for the requested parameters."
///
/// Windows looks neither at the flags nor at the reserved place, whatever a program puts there (`adapters.json`).
///
/// Bare: a family of addresses, as a program passes it.
pub fn adapters(family: u32, len: GuestVa) -> Win32Error {
    let knows_the_family = FAMILIES.contains(&family) || wrong!(EveryFamilyHasAdapters);
    let has_a_length = len != GuestVa::NULL || wrong!(ALengthCanBeNowhere);
    if knows_the_family && has_a_length {
        Win32Error::NO_DATA
    } else {
        Win32Error::INVALID_PARAMETER
    }
}
/// What the thread's last error is after that. `None` if it stays: only a good question takes it away, whatever comes back (`adapters.json`).
pub fn last_error_after(says: Win32Error) -> Option<Win32Error> {
    let is_good = says != Win32Error::INVALID_PARAMETER;
    (is_good && !wrong!(AGoodQuestionLeavesTheLastError)).then_some(Win32Error::NONE)
}

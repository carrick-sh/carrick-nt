//! Which network adapters a machine has (`GetAdaptersAddresses`). Ours has no network yet, so it has none, not even the one on which a program reaches its own
//! machine: that one comes with the sockets.
use carrick_nt_abi::{GuestVa, Win32Error};
use carrick_wire::wrong;

/// `AF_UNSPEC`, `AF_INET` and `AF_INET6`.
const FAMILIES: [u32; 3] = [0, 2, 23];
/// All flags that Microsoft's page names, from `GAA_FLAG_SKIP_UNICAST` to `GAA_FLAG_INCLUDE_TUNNEL_BINDINGORDER`. One of them has no use yet.
const FLAGS: u32 = 0x7ff;

/// What the call gives back. It's always an error: either something is wrong with the call, or "No addresses were found for the requested parameters."
///
/// Bare: a family of addresses and flags, as a program passes them.
pub fn adapters(family: u32, flags: u32, reserved: GuestVa, len: GuestVa) -> Win32Error {
    let knows_the_family = FAMILIES.contains(&family) || wrong!(EveryFamilyHasAdapters);
    let knows_the_flags = flags & !FLAGS == 0 || wrong!(EveryFlagOfAnAdapterIsKnown);
    let nothing_reserved = reserved == GuestVa::NULL || wrong!(NobodyLooksAtWhatIsReserved);
    let has_a_length = len != GuestVa::NULL || wrong!(ALengthCanBeNowhere);
    if knows_the_family && knows_the_flags && nothing_reserved && has_a_length {
        Win32Error::NO_DATA
    } else {
        Win32Error::INVALID_PARAMETER
    }
}

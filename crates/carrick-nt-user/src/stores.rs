//! Which stores of certificates a program finds (`CertOpenStore`). **Nobody has any certificates here,** so a store is either empty or not there.
use carrick_nt_abi::Win32Error;
use carrick_wire::wrong;

/// What a program wants a store to be made of. Microsoft's page has a list of these numbers.
///
/// Bare: a number, or the address of a name. No name lies so low.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreProvider(pub u64);
impl StoreProvider {
    /// `CERT_STORE_PROV_MEMORY`: a new one that nobody else sees.
    const MEMORY: StoreProvider = StoreProvider(2);
    /// `CERT_STORE_PROV_SYSTEM_W`: one that Windows keeps under a name.
    pub const SYSTEM: StoreProvider = StoreProvider(10);
}
/// Whether there is such a store. If so, this says what the thread's last error is afterwards, or that it stays (`node_more.json`).
///
/// The machine has one store, `ROOT`, and it's empty. No other name is known. A program can't make one: whoever doesn't say that it has to be there already hears that nobody has written that.
///
/// Bare: flags, as a program says them, and a name in UTF-16.
pub fn opens_store(
    provider: StoreProvider,
    flags: u32,
    name: Option<&[u16]>,
) -> Result<Option<Win32Error>, Win32Error> {
    /// `CERT_STORE_OPEN_EXISTING_FLAG`.
    const IS_THERE: u32 = 0x4000;
    /// Where Windows keeps it: `CERT_SYSTEM_STORE_LOCATION_MASK`.
    const PLACE: u32 = 0xff_0000;
    /// `CERT_SYSTEM_STORE_CURRENT_USER`, `_LOCAL_MACHINE`, `_CURRENT_USER_GROUP_POLICY`, `_LOCAL_MACHINE_GROUP_POLICY` and `_LOCAL_MACHINE_ENTERPRISE`.
    const PLACES: [u32; 5] = [1 << 16, MACHINE, 7 << 16, 8 << 16, 9 << 16];
    const MACHINE: u32 = 2 << 16;
    const ROOT: &[u8] = b"ROOT";
    if provider == StoreProvider::MEMORY {
        return Ok(None);
    }
    let place = flags & PLACE;
    let is_known = provider == StoreProvider::SYSTEM && PLACES.contains(&place);
    let must_be_there = flags & IS_THERE != 0 || wrong!(AStoreIsMadeForWhoeverAsks);
    let Some(name) = name.filter(|_| is_known && must_be_there) else {
        return Err(Win32Error::CALL_NOT_IMPLEMENTED);
    };
    // No other letter has a large or a small form among these.
    let is_same = |(unit, its): (&u16, &u8)| {
        u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(its))
    };
    let is_root = name.len() == ROOT.len() && name.iter().zip(ROOT).all(is_same);
    if place == MACHINE && is_root || wrong!(EveryStoreIsThere) {
        // Windows leaves this one there, although the store has opened.
        Ok(Some(Win32Error::FILE_NOT_FOUND))
    } else {
        Err(Win32Error::FILE_NOT_FOUND)
    }
}

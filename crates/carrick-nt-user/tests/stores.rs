//! Stores of certificates. The errors are those of `node_more.json`, but for 120, which is ours.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{StoreProvider, opens_store};

#[test]
fn a_store_is_empty_or_not_there() {
    const MEMORY: StoreProvider = StoreProvider(2);
    const SYSTEM: StoreProvider = StoreProvider(10);
    /// As Node says it: it has to be there, and is only read.
    const NODE: u32 = 0x4000 | 0x8000;
    const MACHINE: u32 = 2 << 16;
    let opened = Ok(Some(Win32Error::FILE_NOT_FOUND));
    let nobody = Err(Win32Error::FILE_NOT_FOUND);
    let unwritten = Err(Win32Error::CALL_NOT_IMPLEMENTED);
    for (provider, flags, name, expected, or) in [
        (MEMORY, 0, None, Ok(None), "one in memory"),
        (
            SYSTEM,
            MACHINE | NODE,
            Some("ROOT"),
            opened,
            "the machine's",
        ),
        (
            SYSTEM,
            MACHINE | NODE,
            Some("Root"),
            opened,
            "other letters",
        ),
        (
            SYSTEM,
            MACHINE | NODE,
            Some("ROOTS"),
            nobody,
            "another name",
        ),
        (SYSTEM, MACHINE | NODE, Some(""), nobody, "no letters"),
        (SYSTEM, 1 << 16 | NODE, Some("ROOT"), nobody, "the user's"),
        (
            SYSTEM,
            9 << 16 | NODE,
            Some("CA"),
            nobody,
            "the enterprise's",
        ),
        (SYSTEM, MACHINE, Some("ROOT"), unwritten, "a new one"),
        (SYSTEM, MACHINE | NODE, None, unwritten, "no name"),
        (
            SYSTEM,
            3 << 16 | NODE,
            Some("ROOT"),
            unwritten,
            "a place that Node doesn't name",
        ),
        (SYSTEM, NODE, Some("ROOT"), unwritten, "no place"),
        (
            StoreProvider(9),
            MACHINE | NODE,
            None,
            unwritten,
            "another kind",
        ),
        (
            StoreProvider(0x1000),
            0,
            None,
            unwritten,
            "a name for the kind",
        ),
    ] {
        let name: Option<Vec<u16>> = name.map(|its| its.encode_utf16().collect());
        let its = opens_store(provider, flags, name.as_deref());
        assert_eq!(its, expected, "{or}");
    }
}

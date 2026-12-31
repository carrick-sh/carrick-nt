//! What a program gets from `advapi32.dll`: a provider of random bytes ("CryptAcquireContextW function"), one of events ("EventRegister function"), and a key of the registry ("RegOpenKeyExW
//! function"). `node_prints.json` and `node_cpus.json` have them.
//!
//! Nothing stands behind any of them. So each is only a handle of our kernel's, which counts and limits it, with a mark that says what it is for. The program never gets to see the bare
//! handle, and none of the calls for handles takes one with a mark.
use crate::ProcessorKey;
use carrick_nt_abi::{NtHandle, Win32Error};
use carrick_wire::wrong;

/// What a handle with a mark is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provides {
    /// `HCRYPTPROV`.
    RandomBytes,
    /// `REGHANDLE`.
    Events,
    /// `HKEY`, for a key of the registry that somebody has opened.
    Key(ProcessorKey),
}
impl Provides {
    /// Bare: the upper half of what the program gets. No handle of our kernel's has anything there.
    const fn mark(self) -> u64 {
        match self {
            Provides::RandomBytes => 0x1b << 32,
            Provides::Events => 0x1e << 32,
            Provides::Key(its) => 0x2e << 32 | its.word() << 40,
        }
    }
    /// What the program gets for this handle.
    ///
    /// Bare: a number, as the program keeps it.
    pub fn marks(self, handle: NtHandle) -> u64 {
        handle.as_u64() | self.mark()
    }
    /// The handle behind what a program says. `None` if it isn't for this.
    ///
    /// Bare: whatever the program says.
    pub fn handle(self, its: u64) -> Option<NtHandle> {
        const LOWER: u64 = u32::MAX as u64;
        let is_for_this = its & !LOWER == self.mark() || wrong!(EveryProviderHasEverything);
        let handle = its & LOWER;
        (is_for_this && handle != 0).then(|| NtHandle::from_raw(handle))
    }
}

/// The key behind what a program says, and its handle. `None` if it's no key that somebody has opened.
///
/// Bare: whatever the program says.
pub fn key_behind(its: u64) -> Option<(ProcessorKey, NtHandle)> {
    let key = ProcessorKey::of(its >> 40)?;
    Some((key, Provides::Key(key).handle(its)?))
}

/// Whether there is such a provider of random bytes.
///
/// There is one kind, `PROV_RSA_FULL`, for whoever says that it needs no keys (`CRYPT_VERIFYCONTEXT`). There are no keys here, and no provider with a name.
///
/// Bare: as a program says them. `name` is whether it wants a certain one, and `keys` whether it names a place with keys.
pub fn is_a_provider(
    name: IsNamed,
    keys: IsNamed,
    kind: u32,
    flags: u32,
) -> Result<(), Win32Error> {
    const RSA_FULL: u32 = 1;
    /// `PROV_INTEL_SEC`: OpenSSL asks for it in case there is an old chip.
    const INTEL: u32 = 22;
    /// wincrypt.h names no kind above this one (`PROV_RSA_AES`).
    const LAST: u32 = 24;
    const NO_KEYS: u32 = 0xf000_0000;
    const SILENT: u32 = 0x40;
    if kind == 0 || kind > LAST {
        return Err(Win32Error::NO_SUCH_PROVIDER_TYPE);
    }
    match (kind, name, keys) {
        (INTEL, IsNamed::Yes, _) => Err(Win32Error::NO_SUCH_PROVIDER),
        (RSA_FULL, IsNamed::No, IsNamed::No) if flags | SILENT == NO_KEYS | SILENT => Ok(()),
        _ if wrong!(EveryKindProvides) => Ok(()),
        _ => Err(Win32Error::CALL_NOT_IMPLEMENTED),
    }
}
/// Whether a program has said a name where it could.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "that says it")]
pub enum IsNamed {
    Yes,
    No,
}
impl IsNamed {
    /// Null is no name.
    ///
    /// Bare: a text of the program's, which nobody reads here.
    pub fn at(text: *const u16) -> IsNamed {
        if text.is_null() {
            IsNamed::No
        } else {
            IsNamed::Yes
        }
    }
}
/// Gives a provider back. With a flag it's gone all the same, and the program hears of the flag ("CryptReleaseContext function").
///
/// Bare: flags, as a program says them.
pub fn is_given_back(flags: u32) -> Result<(), Win32Error> {
    if flags != 0 && !wrong!(AFlagOfTheEndIsNoError) {
        return Err(Win32Error::BAD_PROVIDER_FLAGS);
    }
    Ok(())
}
/// What can be said of a provider of events ("EVENT_INFO_CLASS enumeration"). Its name is taken, and nobody ever asks for it.
///
/// Bare: a class, as a program says it.
pub fn takes_information(class: u32) -> Result<(), Win32Error> {
    /// `EventProviderSetTraits`.
    const TRAITS: u32 = 2;
    if class == TRAITS || wrong!(AProviderTakesEverything) {
        Ok(())
    } else {
        Err(Win32Error::NOT_SUPPORTED)
    }
}

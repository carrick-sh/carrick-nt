//! The names of our own libraries. Whoever has their files takes the names from here.
use crate::{file_name, RUNTIME};
use alloc::vec::Vec;
use carrick_nt_user::{is_a_set, BEHIND_THE_SETS};
use carrick_wire::wrong;

pub const NTDLL: &str = "ntdll.dll";
pub const KERNEL32: &str = "kernel32.dll";
pub const KERNELBASE: &str = BEHIND_THE_SETS;
pub const BCRYPTPRIMITIVES: &str = "bcryptprimitives.dll";
pub const WS2_32: &str = "ws2_32.dll";
pub const USER32: &str = "user32.dll";
pub const ADVAPI32: &str = "advapi32.dll";
pub const WINMM: &str = "winmm.dll";
pub const IPHLPAPI: &str = "iphlpapi.dll";
pub const CRYPT32: &str = "crypt32.dll";
pub const DBGHELP: &str = "dbghelp.dll";
/// All of them. No file can take the place of one.
pub const ALL: [&str; 11] = [
    NTDLL,
    KERNEL32,
    KERNELBASE,
    BCRYPTPRIMITIVES,
    WS2_32,
    USER32,
    ADVAPI32,
    WINMM,
    IPHLPAPI,
    CRYPT32,
    DBGHELP,
];
/// The name of the file that we have for it.
pub(crate) fn is_ours(name: &str) -> Option<&'static str> {
    if wrong!(AFileTakesThePlaceOfOurs) {
        return None;
    }
    let units: Vec<_> = name.encode_utf16().collect();
    if is_a_set(&units) && !wrong!(NobodyKnowsTheSets) {
        return Some(BEHIND_THE_SETS);
    }
    let its = ALL.iter().find(|its| its.eq_ignore_ascii_case(name));
    its.copied()
}

/// The same for a library that another one sends a function on to. Its name has an ending there already.
pub(crate) fn sent_to(name: &str) -> Option<&'static str> {
    is_ours(name).or_else(|| (file_name(name) == RUNTIME).then_some(RUNTIME))
}

//! What libuv and Node call as they start (`deps/uv/src/win` and `src/node_main.cc` in Node v26.15.1). `first_calls.json` and `version_plain.json` have what Windows
//! says.
use crate::{process, SetLastError};
use carrick_nt_abi::{GuestVa, StartupInfo, VersionWanted};
use carrick_nt_user::is_wanted;

/// Whether this Windows is as the program wants it.
///
/// Citations:
/// - Microsoft Learn: VerifyVersionInfoW function
///
/// # Safety
/// The record has to be there.
#[no_mangle]
pub unsafe extern "system" fn VerifyVersionInfoW(
    wanted: *const VersionWanted,
    fields: u32,
    mask: u64,
) -> i32 {
    match is_wanted(&crate::taken(wanted), fields, mask) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

/// Windows has a text at these three places, and nobody has asked which. Here it's an empty one.
static NOTHING: u16 = 0;
/// How the program was started: only its handles mean something.
///
/// Citations:
/// - Microsoft Learn: GetStartupInfoW function, STARTUPINFOW structure
///
/// # Safety
/// There has to be room for the record.
#[no_mangle]
pub unsafe extern "system" fn GetStartupInfoW(to: *mut StartupInfo) {
    let ours = &(*process()).ours;
    let text = GuestVa::new(&raw const NOTHING as u64);
    crate::gives(
        to,
        StartupInfo {
            len: size_of::<StartupInfo>() as u32,
            reserved: text,
            desktop: text,
            title: text,
            window: [0; 7],
            flags: StartupInfo::HAS_HANDLES,
            show: 0,
            more_len: 0,
            more: GuestVa::NULL,
            standard_input: ours.standard_input,
            standard_output: ours.standard_output,
            standard_error: ours.standard_error,
        },
    )
}

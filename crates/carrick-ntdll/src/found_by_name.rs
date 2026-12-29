//! Functions that libuv looks for by their names as it starts (`deps/uv/src/win/winapi.c` in Node v26.15.1). It ends the program if one isn't there, and calls none of them then.
//!
//! So they are there, and each says of every call that nobody has written it. Windows has more to say (`first_calls.json`).
use carrick_nt_abi::NtStatus;

macro_rules! not_written {
    ($($(#[$text:meta])* $name:ident;)*) => {$(
        $(#[$text])*
        #[no_mangle]
        extern "system" fn $name() -> NtStatus {
            NtStatus::STATUS_NOT_IMPLEMENTED
        }
    )*};
}
not_written! {
    /// Microsoft Learn: NtDeviceIoControlFile function.
    NtDeviceIoControlFile;
    /// Microsoft Learn: NtSetInformationFile function.
    NtSetInformationFile;
    /// Microsoft Learn: NtQueryVolumeInformationFile function.
    NtQueryVolumeInformationFile;
    /// Microsoft Learn: NtQueryDirectoryFile function.
    NtQueryDirectoryFile;
    /// Microsoft Learn: NtQuerySystemInformation function.
    NtQuerySystemInformation;
    /// Microsoft Learn: NtQueryInformationProcess function.
    NtQueryInformationProcess;
}

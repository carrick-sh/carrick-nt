//! A program's own pipes.
use crate::{gives, has_place, says};
use carrick_nt_abi::{GuestVa, NtHandle, NtStatus};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn carrick_make_pipe(size: u32, to: *mut [NtHandle; 2]) -> NtStatus;
    fn carrick_cancel(handle: NtHandle) -> NtStatus;
}

/// Makes a pipe: a handle for reading, and one for writing. A write waits until no more than `size` bytes are left to read.
///
/// Who calls it: a Go program that starts another one and wants to hear what it says (`os/exec`), and so do the tests of Go's `log` and `testing`.
///
/// Whether a child gets the handles isn't kept, as with `SetHandleInformation`. No program can start another one here yet.
///
/// Citations:
/// - Microsoft Learn: CreatePipe function
///
/// # Safety
/// The two places have to be there. If they aren't, the program hears of that before there is a pipe.
#[no_mangle]
pub unsafe extern "system" fn CreatePipe(
    reads: *mut NtHandle,
    writes: *mut NtHandle,
    _attributes: GuestVa,
    size: u32,
) -> i32 {
    has_place(reads);
    has_place(writes);
    let mut both = [NtHandle::NULL; 2];
    let status = carrick_make_pipe(size, &mut both);
    if status == NtStatus::STATUS_SUCCESS {
        let [read, write] = both;
        gives(reads, read);
        gives(writes, write)
    }
    says(status)
}

/// Ends the read or the write that a thread is in with this end of a pipe, and comes back once it has ended.
///
/// Who calls it: a Go program, for each pipe that it closes.
///
/// `overlapped` would name one of several that go on behind their threads' backs. There are none, so whoever names one hears that nobody has written that.
///
/// Citations:
/// - Microsoft Learn: CancelIoEx function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CancelIoEx(handle: NtHandle, overlapped: GuestVa) -> i32 {
    says(if overlapped.is_null() {
        carrick_cancel(handle)
    } else {
        NtStatus::STATUS_NOT_IMPLEMENTED
    })
}

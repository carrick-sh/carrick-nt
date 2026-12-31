//! Jobs: programs that end with the last handle of what holds them together. The kernel has them, and says what they can do (`docs/windows.md`).
use crate::{
    files::{done, yes},
    gives, marked, says, taken, SetLastError,
};
use carrick_nt_abi::{
    ExtendedLimits, GuestVa, JobLimits, NtHandle, NtStatus, UserLength, Win32Error,
};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn carrick_make_job(to: *mut NtHandle) -> NtStatus;
    fn carrick_limit_job(job: NtHandle, limits: *const ExtendedLimits, len: u32) -> NtStatus;
    fn carrick_tell_job(job: NtHandle, to: *mut JobLimits) -> NtStatus;
    fn carrick_join_job(job: NtHandle, process: NtHandle) -> NtStatus;
    fn carrick_is_in_job(process: NtHandle, job: NtHandle, to: *mut u32) -> NtStatus;
}

/// Makes a job without a name. One with a name would be there for other programs too, and nobody can find another program's yet.
///
/// Who calls it: libuv, once, as it starts the first child that has to end with it (`uv__init_global_job_handle` in `deps/uv/src/win/process.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateJobObjectW function
///
/// # Safety
/// What `security` names has to be there, or it's null.
#[no_mangle]
pub unsafe extern "system" fn CreateJobObjectW(security: GuestVa, name: GuestVa) -> NtHandle {
    let mut job = NtHandle::NULL;
    let status = if name.is_null() {
        carrick_make_job(&mut job)
    } else {
        NtStatus::STATUS_NOT_IMPLEMENTED
    };
    if says(status) != 0 {
        // Windows says that there was none with this name before, also if it has none, as for a semaphore. We have seen it in the first try of `child_ends.exe`.
        SetLastError(Win32Error::NONE)
    }
    marked(security, job)
}

/// `JobObjectExtendedLimitInformation`, the only class that we have.
const EXTENDED_LIMITS: i32 = 9;
/// How long its record is, in bytes.
const LEN: u32 = size_of::<ExtendedLimits>() as u32;
/// The classes from `JobObjectBasicAccountingInformation` to `JobObjectSecurityLimitInformation` and beyond that the page names, without ours.
fn knows(class: i32) -> Result<(), Win32Error> {
    match class {
        EXTENDED_LIMITS => Ok(()),
        1..=15 | 32..=35 => Err(Win32Error::INVALID_FUNCTION),
        _ => Err(Win32Error::INVALID_PARAMETER),
    }
}
/// Says all limits of a job. **One that we don't have is refused,** so no program counts on it.
///
/// Who calls it: libuv, for the same job. It wants the four limits that we have.
///
/// Citations:
/// - Microsoft Learn: SetInformationJobObject function
///
/// # Safety
/// The record has to be there. Without it Windows ends the caller too: that is what the first try of `child_ends.exe` has shown.
#[no_mangle]
pub unsafe extern "system" fn SetInformationJobObject(
    job: NtHandle,
    class: i32,
    limits: *const ExtendedLimits,
    len: UserLength,
) -> i32 {
    yes(knows(class).and_then(|()| {
        if len.as_u32() != LEN {
            return Err(Win32Error::BAD_LENGTH);
        }
        done(carrick_limit_job(job, &taken(limits), LEN))
    }))
}
/// Which limits a job has. Only `LimitFlags` says something, and all other fields are 0.
///
/// Who calls it: only our question program `child_ends`, which has to compare. So only that small part of it is there.
///
/// Citations:
/// - Microsoft Learn: QueryInformationJobObject function
///
/// # Safety
/// There has to be room for the record, and for the length unless that is null.
#[no_mangle]
pub unsafe extern "system" fn QueryInformationJobObject(
    job: NtHandle,
    class: i32,
    to: *mut ExtendedLimits,
    len: UserLength,
    len_to: *mut u32,
) -> i32 {
    yes(knows(class).and_then(|()| {
        if len.as_u32() != LEN {
            return Err(Win32Error::BAD_LENGTH);
        }
        let mut limits = JobLimits::NONE;
        done(carrick_tell_job(job, &mut limits))?;
        gives(to, ExtendedLimits::with(limits));
        if !len_to.is_null() {
            gives(len_to, LEN)
        }
        Ok(())
    }))
}
/// Puts a program into a job. It may be in others already.
///
/// Who calls it: libuv, for itself and for each child that isn't detached.
///
/// Citations:
/// - Microsoft Learn: AssignProcessToJobObject function
#[no_mangle]
pub unsafe extern "system" fn AssignProcessToJobObject(job: NtHandle, process: NtHandle) -> i32 {
    says(carrick_join_job(job, process))
}
/// Whether a program is in this job, or in any at all if it's null.
///
/// Who calls it: only our question program `child_ends`, as above.
///
/// Citations:
/// - Microsoft Learn: IsProcessInJob function
///
/// # Safety
/// There has to be room for the answer.
#[no_mangle]
pub unsafe extern "system" fn IsProcessInJob(
    process: NtHandle,
    job: NtHandle,
    to: *mut i32,
) -> i32 {
    let mut is_in = 0;
    yes(done(carrick_is_in_job(process, job, &mut is_in)).map(|()| gives(to, is_in as i32)))
}

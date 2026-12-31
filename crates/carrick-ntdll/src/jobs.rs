//! What our `kernel32` asks the kernel about jobs. `services!` has those that give nothing back.
use crate::{asks, files::gives};
use carrick_nt_abi::{JobLimits, NtHandle, NtServiceId, NtStatus};

/// `CreateJobObjectW`, without a name.
#[no_mangle]
unsafe extern "system" fn carrick_make_job(to: *mut NtHandle) -> NtStatus {
    gives(asks(NtServiceId::MakesJob, [0; 4]), to, NtHandle::from_raw)
}
/// `QueryInformationJobObject`: which limits it has.
#[no_mangle]
unsafe extern "system" fn carrick_tell_job(job: NtHandle, to: *mut JobLimits) -> NtStatus {
    let done = asks(NtServiceId::TellsJob, [job.as_u64(), 0, 0, 0]);
    // The kernel has none that isn't known.
    gives(done, to, |its| {
        JobLimits::of(its as u32).unwrap_or(JobLimits::NONE)
    })
}
/// `IsProcessInJob`: whether a program is in this job, or in any if it's null.
#[no_mangle]
unsafe extern "system" fn carrick_is_in_job(
    process: NtHandle,
    job: NtHandle,
    to: *mut u32,
) -> NtStatus {
    let done = asks(NtServiceId::IsInJob, [process.as_u64(), job.as_u64(), 0, 0]);
    gives(done, to, |its| its as u32)
}

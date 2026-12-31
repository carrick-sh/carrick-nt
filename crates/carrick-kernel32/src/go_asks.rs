//! What else a Go program names: all of its environment at once, a line for a console, how errors are reported, what the CPU can do, a
//! thread's priority, a timer with a short name, the machine's time zone, and an end that nobody can stop.
use crate::{
    carrick_allocate, carrick_fail_fast, carrick_free, carrick_set_thread_priority,
    carrick_tell_handle, carrick_tell_thread_priority, environment::reads, gives, says,
    CreateWaitableTimerExW, SetLastError,
};
use carrick_nt_abi::{
    exception::ExceptionRecord, GuestVa, NtHandle, NtStatus, PageKind, Protection, TimeZone,
    Win32Error,
};
use carrick_nt_user::{can, CpuSays, Reports};
use core::arch::x86_64::{__cpuid, __cpuid_count};

/// `MEM_COMMIT | MEM_RESERVE`, and `MEM_RELEASE`.
pub const NEW: u32 = 0x3000;
pub const GOES: u32 = 0x8000;
pub const READ_WRITE: Protection = Protection::of(PageKind::Write);

/// A copy of all variables. Null, if there is no memory.
///
/// Citations:
/// - Microsoft Learn: GetEnvironmentStringsW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetEnvironmentStringsW() -> *mut u16 {
    reads(|all| {
        let bytes = 2 * all.units().count() as u64;
        let mut to = GuestVa::NULL;
        let status = carrick_allocate(GuestVa::NULL, bytes, NEW, READ_WRITE.as_u32(), &mut to);
        if says(status) == 0 {
            return core::ptr::null_mut();
        }
        let to = to.as_u64() as *mut u16;
        for (nth, unit) in all.units().enumerate() {
            gives(to.add(nth), unit)
        }
        to
    })
}
/// Citations:
/// - Microsoft Learn: FreeEnvironmentStringsW function
///
/// With null it says yes, and does nothing.
///
/// # Safety
/// Nobody uses the copy any more.
#[no_mangle]
pub unsafe extern "system" fn FreeEnvironmentStringsW(all: GuestVa) -> i32 {
    if all == GuestVa::NULL {
        return 1;
    }
    says(carrick_free(all, 0, GOES))
}

/// Nothing is a console here, so this only says so. Windows has two errors for it: one for a pipe, and one for what can't be written to.
///
/// Citations:
/// - Microsoft Learn: WriteConsoleW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn WriteConsoleW(
    to: NtHandle,
    _text: *const u16,
    _count: u32,
    _written: *mut u32,
    _reserved: GuestVa,
) -> i32 {
    let status = carrick_tell_handle(to, &mut 0);
    SetLastError(if says(status) == 0 {
        Win32Error::INVALID_HANDLE
    } else {
        Win32Error::INVALID_FUNCTION
    });
    0
}

static REPORTS: Reports = Reports::new();
/// `S_OK`, `E_INVALIDARG`, and `ERROR_NOT_FOUND` as an `HRESULT`.
const DONE: u32 = 0;
const WRONG: u32 = 0x8007_0057;
const NOT_FOUND: u32 = 0x8007_0490;
/// Citations:
/// - Microsoft Learn: WerGetFlags function
///
/// # Safety
/// The place for the flags has to be there.
#[no_mangle]
pub unsafe extern "system" fn WerGetFlags(process: NtHandle, flags: *mut u32) -> u32 {
    if process != NtHandle::CURRENT_PROCESS {
        return WRONG;
    }
    let Some(now) = REPORTS.now() else {
        return NOT_FOUND;
    };
    gives(flags, now);
    DONE
}
/// Nobody gets a report here, so a program only finds what it has set.
///
/// Citations:
/// - Microsoft Learn: WerSetFlags function
#[no_mangle]
pub extern "system" fn WerSetFlags(flags: u32) -> u32 {
    REPORTS.sets(flags);
    DONE
}

/// Which bits of `MXCSR` a program may set. If the CPU says 0, it means `0xffbf` ("Guidelines for Writing to the MXCSR Register").
///
/// Bare: bits, as the CPU has them.
fn mxcsr_bits() -> u32 {
    let mut area = SavedArea([0; 128]);
    // SAFETY: every x86-64 CPU has this instruction, and the area is as long as it needs, at a multiple of 16.
    unsafe { core::arch::x86_64::_fxsave64(area.0.as_mut_ptr().cast()) }
    match area.0[7] {
        0 => 0xffbf,
        some => some,
    }
}
/// What FXSAVE writes, in words of 4 bytes.
#[repr(C, align(16))]
struct SavedArea([u32; 128]);
/// Citations:
/// - Microsoft Learn: IsProcessorFeaturePresent function
#[no_mangle]
pub extern "system" fn IsProcessorFeaturePresent(feature: u32) -> i32 {
    let one = __cpuid(1);
    let (mut seven, mut seven_more, mut extended) = ([0; 2], 0, [0; 2]);
    if __cpuid(0).eax >= 7 {
        let its = __cpuid_count(7, 0);
        seven = [its.ebx, its.ecx];
        // It says itself how many parts it has.
        if its.eax >= 1 {
            seven_more = __cpuid_count(7, 1).edx
        }
    }
    if __cpuid(0x8000_0000).eax >= 0x8000_0001 {
        let its = __cpuid(0x8000_0001);
        extended = [its.ecx, its.edx]
    }
    let mut kept = 0;
    if one.ecx & CpuSays::KEEPS != 0 {
        // SAFETY: the kernel has switched this instruction on, or the CPU wouldn't say so.
        unsafe {
            core::arch::asm!("xgetbv", in("ecx") 0, out("eax") kept, out("edx") _, options(nomem, nostack))
        }
    }
    let says = CpuSays {
        one: [one.ecx, one.edx],
        seven,
        seven_more,
        extended,
        mxcsr: mxcsr_bits(),
        kept,
    };
    can(feature, says).into()
}

/// How urgent a thread is beside the others of its program, or `THREAD_PRIORITY_ERROR_RETURN` and an error. It's what somebody has set last, also after the thread's
/// end. The handle needs the right to ask.
///
/// Who calls it: V8 (`deps/v8/src/base/platform/time.cc` in Node v26.15.1) and libuv (`uv_thread_getpriority` in `deps/uv/src/win/util.c`).
///
/// Citations:
/// - Microsoft Learn: GetThreadPriority function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetThreadPriority(thread: NtHandle) -> i32 {
    /// `THREAD_PRIORITY_ERROR_RETURN`.
    const NOBODY_KNOWS: i32 = i32::MAX;
    let mut its = NOBODY_KNOWS;
    says(carrick_tell_thread_priority(thread, &mut its));
    its
}
/// How urgent a thread is from now on. **It's only remembered,** and every thread here gets its turn like the others. The handle needs the right to change it.
///
/// Citations:
/// - Microsoft Learn: SetThreadPriority function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetThreadPriority(thread: NtHandle, to: i32) -> i32 {
    says(carrick_set_thread_priority(thread, to))
}

/// Citations:
/// - Microsoft Learn: CreateWaitableTimerA function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateWaitableTimerA(
    security: GuestVa,
    stays: i32,
    name: GuestVa,
) -> NtHandle {
    CreateWaitableTimerExW(security, name, (stays != 0).into(), 0)
}

/// Citations:
/// - Microsoft Learn: CreateWaitableTimerW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CreateWaitableTimerW(
    security: GuestVa,
    stays: i32,
    name: GuestVa,
) -> NtHandle {
    CreateWaitableTimerExW(security, name, (stays != 0).into(), 0)
}

/// Ends the program at once. No handler is asked.
///
/// Citations:
/// - Microsoft Learn: RaiseFailFastException function
///
/// # Safety
/// The record has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn RaiseFailFastException(
    record: *const ExceptionRecord,
    _context: GuestVa,
    _flags: u32,
) -> ! {
    let code = if record.is_null() {
        NtStatus::STATUS_FAIL_FAST_EXCEPTION.as_u32()
    } else {
        (*record).code
    };
    carrick_fail_fast(code)
}

/// A machine's clock is on UTC, and nobody can say another zone. The name is `UTC` and not Windows' own, because Go looks for that one in the registry.
///
/// Who calls it: Go's package `time`, for the first local time that a program asks for (`initLocal`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: GetTimeZoneInformation function
///
/// # Safety
/// The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetTimeZoneInformation(to: *mut TimeZone) -> u32 {
    gives(to, TimeZone::UTC);
    // Windows leaves no error either (`machine_says.json`).
    SetLastError(Win32Error::NONE);
    // "TIME_ZONE_ID_UNKNOWN": the zone has no summer.
    0
}

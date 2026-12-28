//! What else a Go program names: all of its environment at once, a line for a console, how errors are reported, what the CPU can do, a
//! thread's priority, a timer with a short name, and an end that nobody can stop.
use crate::{
    carrick_allocate, carrick_fail_fast, carrick_free, carrick_tell_handle, carrick_tell_thread,
    environment, gives, says, text, CreateWaitableTimerExW, SetLastError,
};
use carrick_nt_abi::{
    exception::ExceptionRecord, GuestVa, NtHandle, NtStatus, PageKind, Protection, Win32Error,
};
use carrick_nt_user::{can, CpuSays, Reports};
use core::arch::x86_64::{__cpuid, __cpuid_count};

/// `MEM_COMMIT | MEM_RESERVE`, and `MEM_RELEASE`.
const NEW: u32 = 0x3000;
const GOES: u32 = 0x8000;
const READ_WRITE: Protection = Protection::of(PageKind::Write);

/// A copy of all variables. Null, if there is no memory.
///
/// Citations:
/// - Microsoft Learn: GetEnvironmentStringsW function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn GetEnvironmentStringsW() -> *mut u16 {
    let all = environment();
    let mut len = 0;
    while *all.add(len) != 0 {
        len += text(all.add(len)).len() + 1
    }
    // One more zero is behind the last one, and an empty environment has two.
    len += if len == 0 { 2 } else { 1 };
    let mut to = GuestVa::NULL;
    let bytes = 2 * len as u64;
    let status = carrick_allocate(GuestVa::NULL, bytes, NEW, READ_WRITE.as_u32(), &mut to);
    if says(status) == 0 {
        return core::ptr::null_mut();
    }
    let to = to.as_u64() as *mut u16;
    for nth in 0..len {
        gives(to.add(nth), *all.add(nth))
    }
    to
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

/// Citations:
/// - Microsoft Learn: IsProcessorFeaturePresent function
#[no_mangle]
pub extern "system" fn IsProcessorFeaturePresent(feature: u32) -> i32 {
    let one = __cpuid(1);
    let seven = if __cpuid(0).eax >= 7 {
        __cpuid_count(7, 0).ebx
    } else {
        0
    };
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
        kept,
    };
    can(feature, says).into()
}

/// Says yes, and changes nothing: every thread here gets its turn like the others.
///
/// Citations:
/// - Microsoft Learn: SetThreadPriority function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetThreadPriority(its: NtHandle, to: i32) -> i32 {
    let mut found = [0; 2];
    let status = carrick_tell_thread(its, &mut found);
    if says(status) == 0 {
        return 0;
    }
    if !matches!(to, -2..=2 | -15 | 15) {
        SetLastError(Win32Error::INVALID_PARAMETER);
        return 0;
    }
    1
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

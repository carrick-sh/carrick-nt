//! `FlsAlloc` and its like: slots for a thread's own values, whose function hears of a value as the thread ends or as the slot is given back.
//!
//! Microsoft calls this fiber local storage. We have no fibers, so all of it belongs to threads.
use crate::SetLastError;
use carrick_nt_abi::{GuestVa, Win32Error};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_take_slot(function: GuestVa) -> u32;
    fn carrick_give_slot_back(index: u32) -> u32;
    fn carrick_tell_slot(index: u32, to: *mut u64) -> u32;
    fn carrick_set_slot(index: u32, value: u64) -> u32;
}
/// `FLS_OUT_OF_INDEXES`.
const NO_SLOT: u32 = u32::MAX;

/// Gives out a slot.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: FlsAlloc function
#[no_mangle]
pub extern "system" fn FlsAlloc(function: GuestVa) -> u32 {
    // SAFETY: nobody calls the function here.
    let its = unsafe { carrick_take_slot(function) };
    if its == NO_SLOT {
        SetLastError(Win32Error::NOT_ENOUGH_MEMORY)
    }
    its
}
/// Gives it back. Its function hears of the value of each thread, one after the other, on this thread.
///
/// Who calls it: `runtime_calls.exe`, which was recorded. Node's program names it, and it's a part of the same slots.
///
/// Citations:
/// - Microsoft Learn: FlsFree function
#[no_mangle]
pub extern "system" fn FlsFree(index: u32) -> i32 {
    // SAFETY: the program has said what its function is.
    let done = unsafe { carrick_give_slot_back(index) };
    if done == 0 {
        SetLastError(Win32Error::INVALID_PARAMETER);
        return 0;
    }
    1
}
/// The value, and the last error is 0 afterwards, as with `TlsGetValue`. If this thread has never set a value in any slot, the error is 87 (`left_behind.json`), and the value 0 too.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: FlsGetValue function
#[no_mangle]
pub extern "system" fn FlsGetValue(index: u32) -> u64 {
    let mut its = 0;
    // SAFETY: the place is on our stack.
    let is_there = unsafe { carrick_tell_slot(index, &mut its) } != 0;
    SetLastError(if is_there {
        Win32Error::NONE
    } else {
        Win32Error::INVALID_PARAMETER
    });
    its
}
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: FlsSetValue function
#[no_mangle]
pub extern "system" fn FlsSetValue(index: u32, value: u64) -> i32 {
    // SAFETY: it touches nothing of the program's.
    match unsafe { carrick_set_slot(index, value) } {
        1 => return 1,
        0 => SetLastError(Win32Error::INVALID_PARAMETER),
        _ => SetLastError(Win32Error::NOT_ENOUGH_MEMORY),
    }
    0
}

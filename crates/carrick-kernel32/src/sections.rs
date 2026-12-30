//! Critical sections. The lock itself is in `carrick-nt-user`, where a model runs it. Here it finds the program's memory, and a place to sleep.
use crate::SetLastError;
use carrick_nt_abi::{GuestVa, NtStatus};
use carrick_nt_user::{Shared32, Shared64, Sleeps, Spins};

/// `CRITICAL_SECTION`. A program only hands it on, but winnt.h says what is in it.
pub type Section = carrick_nt_user::Section<Shared32, Shared64>;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_waits_for_lock(address: GuestVa, was: u64, len: u32);
    fn carrick_wake_watchers(address: GuestVa, all: u32) -> NtStatus;
}
struct Kernel;
fn place(of: &Shared64) -> GuestVa {
    GuestVa::new(core::ptr::from_ref(of) as u64)
}
impl Sleeps<Shared64> for Kernel {
    fn sleeps(&self, at: &Shared64, was: u64) {
        const WHOLE_WORD: u32 = 8;
        // SAFETY: the section is there for as long as somebody waits for it.
        unsafe { carrick_waits_for_lock(place(at), was, WHOLE_WORD) }
    }
    fn wakes_one(&self, at: &Shared64) {
        // SAFETY: only the address counts, and nobody touches what is there.
        let _ = unsafe { carrick_wake_watchers(place(at), 0) };
    }
}
fn me() -> u64 {
    crate::GetCurrentThreadId().into()
}

/// Makes a section that nobody has.
///
/// Who calls it: libuv, as it starts.
///
/// Citations:
/// - Microsoft Learn: InitializeCriticalSection function
///
/// # Safety
/// There has to be room for it.
#[no_mangle]
pub unsafe extern "system" fn InitializeCriticalSection(to: *const Section) {
    (*to).is_made(Spins::NONE)
}
/// The same. How often a thread should try before it sleeps is only kept.
///
/// Who calls it: the start of Microsoft's C library in Node's program. It's the first function that it calls and that we didn't have.
///
/// Citations:
/// - Microsoft Learn: InitializeCriticalSectionAndSpinCount function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn InitializeCriticalSectionAndSpinCount(
    to: *const Section,
    spins: u32,
) -> i32 {
    (*to).is_made(Spins::of(spins));
    1
}
/// The same with flags.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: InitializeCriticalSectionEx function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn InitializeCriticalSectionEx(
    to: *const Section,
    spins: u32,
    flags: u32,
) -> i32 {
    match Spins::with(spins, flags) {
        Ok(spins) => {
            (*to).is_made(spins);
            1
        }
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}
/// Waits until this thread has the section. If it has it already, it has it once more.
///
/// Who calls it: Node's program and libuv.
///
/// Citations:
/// - Microsoft Learn: EnterCriticalSection function
///
/// # Safety
/// It has to be a section that somebody has made.
#[no_mangle]
pub unsafe extern "system" fn EnterCriticalSection(its: *const Section) {
    (*its).enters(me(), &Kernel)
}
/// The same without waiting. It says whether this thread has the section now.
///
/// Who calls it: our own programs that were recorded. It's a part of the same lock, and Node's program names it.
///
/// Citations:
/// - Microsoft Learn: TryEnterCriticalSection function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn TryEnterCriticalSection(its: *const Section) -> i32 {
    (*its).tries(me()).into()
}
/// Gives it back once.
///
/// Who calls it: whoever has entered.
///
/// Citations:
/// - Microsoft Learn: LeaveCriticalSection function
///
/// # Safety
/// As above, and this thread has it.
#[no_mangle]
pub unsafe extern "system" fn LeaveCriticalSection(its: *const Section) {
    (*its).leaves(&Kernel)
}
/// Nobody needs it any more.
///
/// Who calls it: Node's program at its end.
///
/// Citations:
/// - Microsoft Learn: DeleteCriticalSection function
///
/// # Safety
/// As above, and nobody has it or waits for it.
#[no_mangle]
pub unsafe extern "system" fn DeleteCriticalSection(its: *const Section) {
    (*its).is_gone()
}

//! Small locks, conditions, and work that is done once. What they do is in `carrick-nt-user`, where a model runs it. Here they find the program's memory, and a place to sleep.
use crate::{sections::Section, SetLastError};
use carrick_nt_abi::{GuestVa, NtStatus, Win32Error};
use carrick_nt_user::{
    Alone, Awake, Begins, Flags, Holds, Naps, Patience, Shared64, Shares, Wakes,
};

/// `SRWLOCK`.
pub type SmallLock = carrick_nt_user::SmallLock<Shared64>;
/// `CONDITION_VARIABLE`.
pub type Condition = carrick_nt_user::Condition<Shared64>;
/// `INIT_ONCE`.
pub type Once = carrick_nt_user::Once<Shared64>;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_watch(address: GuestVa, was: u64, len: u32, milliseconds: u32) -> NtStatus;
    fn carrick_waits_for_lock(address: GuestVa, was: u64, len: u32);
    fn carrick_wake_watchers(address: GuestVa, all: u32) -> NtStatus;
}
/// The lower half of a word comes first in memory.
const HALF: u32 = 4;
fn place(of: &Shared64) -> GuestVa {
    GuestVa::new(core::ptr::from_ref(of) as u64)
}
fn wakes(at: &Shared64, whom: Wakes) {
    // SAFETY: only the address counts, and nobody touches what is there.
    let _ = unsafe { carrick_wake_watchers(place(at), (whom == Wakes::All).into()) };
}
/// Where a thread sleeps that waits for a condition or for work. **It does so for good if nobody is left who could wake it,** also while the program ends, and Windows does the same
/// (`left_behind-once.json`, `left_behind-address.json`). Whoever runs the program can always end it.
struct Kernel;
impl Naps<Shared64> for Kernel {
    fn naps(&self, at: &Shared64, was: u32, patience: Patience) -> Awake {
        // SAFETY: the word is there for as long as somebody waits for it.
        match unsafe { carrick_watch(place(at), was.into(), HALF, patience.as_u32()) } {
            NtStatus::STATUS_TIMEOUT => Awake::IsLate,
            _ => Awake::LooksAgain,
        }
    }
    fn wakes(&self, at: &Shared64, whom: Wakes) {
        wakes(at, whom)
    }
}
/// And where one sleeps that wants a small lock. If the program is ending, it ends right there (`left_behind-lock.json`).
struct Locks;
impl Naps<Shared64> for Locks {
    fn naps(&self, at: &Shared64, was: u32, _: Patience) -> Awake {
        // SAFETY: as above.
        unsafe { carrick_waits_for_lock(place(at), was.into(), HALF) }
        Awake::LooksAgain
    }
    fn wakes(&self, at: &Shared64, whom: Wakes) {
        wakes(at, whom)
    }
}

/// Makes a lock that nobody has.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: InitializeSRWLock function
///
/// # Safety
/// There has to be room for it.
#[no_mangle]
pub unsafe extern "system" fn InitializeSRWLock(to: *const SmallLock) {
    (*to).is_made()
}
/// Waits until this thread has it alone.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: AcquireSRWLockExclusive function
///
/// # Safety
/// It has to be a lock.
#[no_mangle]
pub unsafe extern "system" fn AcquireSRWLockExclusive(its: *const SmallLock) {
    (*its).takes_alone(&Locks)
}
/// Waits until this thread shares it.
///
/// Who calls it: Node, as soon as it runs a script.
///
/// Citations:
/// - Microsoft Learn: AcquireSRWLockShared function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn AcquireSRWLockShared(its: *const SmallLock) {
    (*its).takes_shared(&Locks)
}
/// The same without waiting. It says whether this thread has it now.
///
/// Who calls it: `runtime_calls.exe`, which was recorded. Node's program names it, and it's a part of the same lock.
///
/// Citations:
/// - Microsoft Learn: TryAcquireSRWLockExclusive function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn TryAcquireSRWLockExclusive(its: *const SmallLock) -> u8 {
    (*its).tries_alone().into()
}
/// The same for a thread that shares it.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: TryAcquireSRWLockShared function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn TryAcquireSRWLockShared(its: *const SmallLock) -> u8 {
    (*its).tries_shared().into()
}
/// Gives it back.
///
/// Who calls it: whoever has it.
///
/// Citations:
/// - Microsoft Learn: ReleaseSRWLockExclusive function
///
/// # Safety
/// As above, and this thread has it alone.
#[no_mangle]
pub unsafe extern "system" fn ReleaseSRWLockExclusive(its: *const SmallLock) {
    (*its).gives_alone(&Locks)
}
/// This thread doesn't share it any more.
///
/// Who calls it: whoever shares it.
///
/// Citations:
/// - Microsoft Learn: ReleaseSRWLockShared function
///
/// # Safety
/// As above, and this thread shares it.
#[no_mangle]
pub unsafe extern "system" fn ReleaseSRWLockShared(its: *const SmallLock) {
    (*its).gives_shared(&Locks)
}

/// Makes a condition that nobody waits for.
///
/// Who calls it: `runtime_calls.exe`, and Node's program names it.
///
/// Citations:
/// - Microsoft Learn: InitializeConditionVariable function
///
/// # Safety
/// There has to be room for it.
#[no_mangle]
pub unsafe extern "system" fn InitializeConditionVariable(to: *const Condition) {
    (*to).is_made()
}
/// The one that has waited longest looks again.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: WakeConditionVariable function
///
/// # Safety
/// It has to be a condition.
#[no_mangle]
pub unsafe extern "system" fn WakeConditionVariable(its: *const Condition) {
    (*its).wakes(Wakes::One, &Kernel)
}
/// All that wait look again.
///
/// Who calls it: the start of Microsoft's C library in Node's program.
///
/// Citations:
/// - Microsoft Learn: WakeAllConditionVariable function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn WakeAllConditionVariable(its: *const Condition) {
    (*its).wakes(Wakes::All, &Kernel)
}
fn says(how: Awake) -> i32 {
    match how {
        Awake::LooksAgain => {
            // The recording has 0 here, whatever was there before.
            SetLastError(Win32Error::NONE);
            1
        }
        Awake::IsLate => {
            SetLastError(Win32Error::TIMEOUT);
            0
        }
    }
}
/// Gives the lock back, waits for the condition, and has the lock again.
///
/// Who calls it: `runtime_calls.exe`, and Node's program names it.
///
/// Citations:
/// - Microsoft Learn: SleepConditionVariableSRW function
///
/// # Safety
/// It has to be a condition, and this thread has the lock in the way that `flags` says.
#[no_mangle]
pub unsafe extern "system" fn SleepConditionVariableSRW(
    its: *const Condition,
    lock: *const SmallLock,
    milliseconds: u32,
    flags: u32,
) -> i32 {
    /// `CONDITION_VARIABLE_LOCKMODE_SHARED`.
    const SHARED: u32 = 1;
    let patience = Patience::of(milliseconds);
    says(match flags {
        0 => (*its).sleeps(&Alone(&*lock, &Locks), patience, &Kernel),
        SHARED => (*its).sleeps(&Shares(&*lock, &Locks), patience, &Kernel),
        // There is no other one, and nobody has asked.
        _ => {
            SetLastError(Win32Error::INVALID_PARAMETER);
            return 0;
        }
    })
}
/// The same with a critical section, which this thread has entered once.
///
/// Who calls it: Node's program names it, and it's the same wait with the other lock.
///
/// Citations:
/// - Microsoft Learn: SleepConditionVariableCS function
///
/// # Safety
/// It has to be a condition, and this thread has the section.
#[no_mangle]
pub unsafe extern "system" fn SleepConditionVariableCS(
    its: *const Condition,
    section: *const Section,
    milliseconds: u32,
) -> i32 {
    struct Entered(*const Section);
    impl Holds for Entered {
        fn lets_go(&self) {
            // SAFETY: the caller has it.
            unsafe { crate::sections::LeaveCriticalSection(self.0) }
        }
        fn has_again(&self) {
            // SAFETY: as above.
            unsafe { crate::sections::EnterCriticalSection(self.0) }
        }
    }
    says((*its).sleeps(&Entered(section), Patience::of(milliseconds), &Kernel))
}

/// Runs the program's function if nobody has, or waits until another thread has. If it fails, the next thread runs it again.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: InitOnceExecuteOnce function
/// - Microsoft Learn: PINIT_ONCE_FN callback function
///
/// # Safety
/// It has to be such a word, and `runs` is what the second page describes.
#[no_mangle]
pub unsafe extern "system" fn InitOnceExecuteOnce(
    its: *const Once,
    runs: unsafe extern "system" fn(*const Once, GuestVa, *mut u64) -> i32,
    wants: GuestVa,
    to: *mut u64,
) -> i32 {
    match (*its).begins(Flags::NONE, &Kernel) {
        Ok(Begins::IsDone(result)) => {
            if !to.is_null() {
                *to = result
            }
            1
        }
        Ok(Begins::Itself) => {
            let has_worked = runs(its, wants, to) != 0;
            let (how, result) = match (has_worked, to.is_null()) {
                (false, _) => (Flags::FAILED, 0),
                (true, true) => (Flags::NONE, 0),
                (true, false) => (Flags::NONE, *to),
            };
            match (*its).ends(how, result, &Kernel) {
                // What the function has left as the last error stays.
                Ok(()) => has_worked.into(),
                Err(why) => {
                    // Its result has low bits. The next one may try again.
                    let (Ok(()) | Err(_)) = (*its).ends(Flags::FAILED, 0, &Kernel);
                    SetLastError(why);
                    0
                }
            }
        }
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}
/// Says whether this thread has to do the work. It waits for another one that does it.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: InitOnceBeginInitialize function
///
/// # Safety
/// It has to be such a word, and `pending` has to be there.
#[no_mangle]
pub unsafe extern "system" fn InitOnceBeginInitialize(
    its: *const Once,
    flags: u32,
    pending: *mut i32,
    to: *mut u64,
) -> i32 {
    match (*its).begins(Flags::of(flags), &Kernel) {
        Ok(Begins::Itself) => *pending = 1,
        Ok(Begins::IsDone(result)) => {
            *pending = 0;
            if !to.is_null() {
                *to = result
            }
        }
        Err(why) => {
            SetLastError(why);
            return 0;
        }
    }
    1
}
/// Says how the work has ended.
///
/// Who calls it: Node's program, before its first line.
///
/// Citations:
/// - Microsoft Learn: InitOnceComplete function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn InitOnceComplete(its: *const Once, flags: u32, result: u64) -> i32 {
    match (*its).ends(Flags::of(flags), result, &Kernel) {
        Ok(()) => 1,
        Err(why) => {
            SetLastError(why);
            0
        }
    }
}

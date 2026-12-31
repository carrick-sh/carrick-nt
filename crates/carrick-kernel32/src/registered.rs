//! Waits that a program registers. What happens when is in [`carrick_nt_user::Waits`], where a model runs it. Here each list finds its lock, its thread and the kernel.
use crate::{
    carrick_copy_handle, carrick_fail_fast, carrick_make_event, carrick_set_event,
    carrick_wait_for_any,
    files::{done, yes},
    gives, has_place,
    heap::{GetProcessHeap, HeapAlloc, HeapFree},
    small::{Condition, Kernel, Locks, SmallLock},
    uses::GetTickCount64,
    CloseHandle, CreateThread, GetCurrentThreadId, GetLastError,
};
use carrick_nt_abi::{GuestVa, NtHandle, NtStatus, Win32Error};
use carrick_nt_user::{
    goes_round, registers, takes_back, Alone, Around, Back, By, Calls, CameOut, Moment, OneOf,
    Patience, Round, Shared64, Wait, WaitId, Waits, Wakes, Word, WAITS_OF_A_THREAD,
};
use core::cell::UnsafeCell;

/// So many threads a program can have for its waits. Each is made as soon as those before it have enough to wait for.
const LISTS: usize = 64;
struct List {
    lock: SmallLock,
    changed: Condition,
    waits: UnsafeCell<Waits<NtHandle, NtHandle>>,
    /// The thread's own event, once it's made. It stays for as long as the program.
    event: Shared64,
    /// The thread's number.
    thread: Shared64,
}
/// Where each list is, or 0. **A program that never waits has none.** Each comes from the program's heap with the first wait that needs it, and stays there.
static ALL: [Shared64; LISTS] = [const { Shared64::new(0) }; LISTS];

/// The list with this number, if it has been made.
fn list(at: usize) -> Option<&'static List> {
    let its = ALL.get(at)?.now() as *const List;
    // SAFETY: whoever has written that down has made the list before, and nobody gives it back.
    unsafe { its.as_ref() }
}
/// The same, and it's made if nobody has. If two do that at the same moment, one of them gives its own back.
fn list_or_new(at: usize) -> Result<&'static List, Win32Error> {
    let nowhere = Win32Error::NO_SYSTEM_RESOURCES;
    let place = ALL.get(at).ok_or(nowhere)?;
    if let Some(its) = list(at) {
        return Ok(its);
    }
    // SAFETY: the block is as large as a list, and nobody else has it yet.
    let new = unsafe {
        let new = HeapAlloc(GetProcessHeap(), 0, size_of::<List>() as u64);
        if new.is_null() {
            return Err(Win32Error::NOT_ENOUGH_MEMORY);
        }
        (new.as_u64() as *mut List).write(List {
            lock: SmallLock::new(Shared64::new(0)),
            changed: Condition::new(Shared64::new(0)),
            waits: UnsafeCell::new(Waits::new()),
            event: Shared64::new(0),
            thread: Shared64::new(0),
        });
        new
    };
    if place.goes(0, new.as_u64()).is_err() {
        // SAFETY: it's ours, and nobody has seen it.
        unsafe { HeapFree(GetProcessHeap(), 0, new) };
    }
    list(at).ok_or(nowhere)
}

impl List {
    fn event(&self) -> NtHandle {
        NtHandle::from_raw(self.event.now())
    }
    /// The first wait has come. If the thread can't be made, the event stays for the next try.
    fn makes_its_thread(&'static self) -> Result<(), Win32Error> {
        if self.event() == NtHandle::NULL {
            let mut event = NtHandle::NULL;
            // SAFETY: the place for the handle is ours.
            done(unsafe { carrick_make_event(0, 0, &mut event) })?;
            self.event.is(event.as_u64())
        }
        let runs = GuestVa::new(waits_for_all as *const () as u64);
        let list = GuestVa::new(core::ptr::from_ref(self) as u64);
        // SAFETY: that's a function for a thread, and the list is always there.
        let thread =
            unsafe { CreateThread(GuestVa::NULL, 0, runs, list, 0, core::ptr::null_mut()) };
        if thread == NtHandle::NULL {
            return Err(GetLastError());
        }
        closes(thread);
        Ok(())
    }
}
fn closes(handle: NtHandle) {
    // SAFETY: it's ours, and nobody uses it any more.
    let _ = unsafe { CloseHandle(handle) };
}
unsafe extern "system" fn waits_for_all(list: &'static List) -> u32 {
    list.thread.is(GetCurrentThreadId().into());
    loop {
        goes_round(&list)
    }
}
impl Around<WAITS_OF_A_THREAD> for &'static List {
    type Object = NtHandle;
    type Event = NtHandle;
    fn with<R>(&self, does: impl FnOnce(&mut Waits<NtHandle, NtHandle>) -> R) -> R {
        self.lock.takes_alone(&Locks);
        // SAFETY: this thread has the lock.
        let answer = does(unsafe { &mut *self.waits.get() });
        self.lock.gives_alone(&Locks);
        answer
    }
    fn until<R>(&self, mut does: impl FnMut(&mut Waits<NtHandle, NtHandle>) -> Option<R>) -> R {
        self.lock.takes_alone(&Locks);
        loop {
            // SAFETY: as above, and it's asked for anew after each sleep.
            if let Some(answer) = does(unsafe { &mut *self.waits.get() }) {
                self.lock.gives_alone(&Locks);
                return answer;
            }
            let lock = Alone(&self.lock, &Locks);
            // Its time is never over.
            let _ = self.changed.sleeps(&lock, Patience::FOR_EVER, &Kernel);
        }
    }
    fn has_changed(&self) {
        self.changed.wakes(Wakes::All, &Kernel)
    }
    fn tells_the_thread(&self) {
        self.sets(self.event())
    }
    fn now(&self) -> Moment {
        // SAFETY: it touches nothing.
        Moment::of(unsafe { GetTickCount64() })
    }
    fn waits(&self, round: &Round<NtHandle>) -> CameOut {
        let mut these = [self.event(); WAITS_OF_A_THREAD + 1];
        let mut count = 1;
        for (to, object) in these.iter_mut().skip(1).zip(round.objects()) {
            *to = object;
            count += 1
        }
        let mut which = 0;
        // SAFETY: the list and the place for the answer are ours.
        let status = unsafe {
            carrick_wait_for_any(count, these.as_ptr(), round.patience.as_u32(), &mut which)
        };
        match (status, which) {
            // The thread has a mutex then whose owner has ended with it.
            (NtStatus::STATUS_SUCCESS | NtStatus::STATUS_ABANDONED_WAIT_0, which) => (which
                as usize)
                .checked_sub(1)
                .map_or(CameOut::IsTold, CameOut::Object),
            (NtStatus::STATUS_TIMEOUT, _) => CameOut::IsLate,
            // The program has closed a handle that isn't its own. No other wait of this list would ever come.
            // SAFETY: the program ends.
            (why, _) => unsafe { carrick_fail_fast(why.as_u32()) },
        }
    }
    fn closes(&self, object: NtHandle) {
        closes(object)
    }
    fn sets(&self, event: NtHandle) {
        // SAFETY: only the kernel looks at it. If the program has closed its event, nobody hears of it.
        let _ = unsafe { carrick_set_event(event, 1) };
    }
    fn calls(&self, what: &Calls) {
        #[expect(
            clippy::disallowed_methods,
            reason = "an address becomes a function only like this"
        )]
        // SAFETY: the program says that it's such a function.
        let function: extern "system" fn(u64, u8) =
            unsafe { core::mem::transmute(what.function.as_u64()) };
        function(what.data, what.is_late.into())
    }
}
/// The list's own handle for what a program wants to wait for. If nobody can wait for that, the error is the one that a wait would have.
fn copy_of(object: NtHandle) -> Result<NtHandle, Win32Error> {
    let (mut copy, mut is_set) = (NtHandle::NULL, NtHandle::NULL);
    // SAFETY: both places are ours.
    unsafe {
        done(carrick_copy_handle(object, 0, 0, 0, &mut copy))?;
        let made = carrick_make_event(1, 1, &mut is_set);
        let can_be = if made == NtStatus::STATUS_SUCCESS {
            // The kernel looks at both handles, and then finds the event, which is the first. So this uses up nothing of the object.
            let status = carrick_wait_for_any(2, [is_set, copy].as_ptr(), 0, &mut 0);
            closes(is_set);
            status
        } else {
            made
        };
        done(can_be).inspect_err(|_| closes(copy))?
    }
    Ok(copy)
}
/// Calls a function as soon as an object is there, or when a time is over, in a thread of ours that waits. The answer is a number to take the wait back with.
///
/// Who calls it: libuv, to hear of the end of each child (`uv_spawn` in `deps/uv/src/win/process.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: RegisterWaitForSingleObject function
///
/// # Safety
/// `function` has to be one for such a wait, and `to` a place for the number.
#[no_mangle]
pub unsafe extern "system" fn RegisterWaitForSingleObject(
    to: *mut NtHandle,
    object: NtHandle,
    function: GuestVa,
    data: u64,
    milliseconds: u32,
    flags: u32,
) -> i32 {
    /// `WT_EXECUTEINWAITTHREAD`.
    const IN_THE_WAITING_THREAD: u32 = 4;
    /// `WT_EXECUTEONLYONCE`.
    const ONCE: u32 = 8;
    if object == NtHandle::NULL {
        return yes(Err(Win32Error::INVALID_PARAMETER));
    }
    if flags & !ONCE != IN_THE_WAITING_THREAD {
        return yes(Err(Win32Error::INVALID_FUNCTION));
    }
    has_place(to);
    let registered = copy_of(object).and_then(|copy| {
        let wait = Wait {
            object: copy,
            function,
            data,
            patience: Patience::of(milliseconds),
            once: flags & ONCE != 0,
        };
        is_in_a_list(wait).inspect_err(|_| closes(copy))
    });
    yes(registered.map(|id| gives(to, NtHandle::from_raw(id.as_u64()))))
}
fn is_in_a_list(wait: Wait<NtHandle>) -> Result<WaitId, Win32Error> {
    for at in 0..LISTS {
        let list = list_or_new(at)?;
        let one = OneOf {
            list: at as u64,
            lists: LISTS as u64,
        };
        if let Some(id) = registers(&list, wait, one, || list.makes_its_thread())? {
            return Ok(id);
        }
    }
    Err(Win32Error::NO_SYSTEM_RESOURCES)
}
/// Takes a wait back. If its function runs at this moment, the error is 997, and the wait goes afterwards.
///
/// Who calls it: libuv, once a child has ended (`uv__process_proc_exit`, the same file).
///
/// Citations:
/// - Microsoft Learn: UnregisterWait function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn UnregisterWait(wait: NtHandle) -> i32 {
    goes(wait, Back::Alone)
}
/// The same. An event is set as soon as the wait is gone and its function over. With `INVALID_HANDLE_VALUE` this waits for that.
///
/// Who calls it: libuv, if a program closes a child before it has ended (`uv__process_close`, the same file).
///
/// Citations:
/// - Microsoft Learn: UnregisterWaitEx function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn UnregisterWaitEx(wait: NtHandle, event: NtHandle) -> i32 {
    /// `INVALID_HANDLE_VALUE`.
    const WAITS: NtHandle = NtHandle::from_raw(u64::MAX);
    goes(
        wait,
        match event {
            NtHandle::NULL => Back::Alone,
            WAITS => Back::Waits,
            event => Back::Sets(event),
        },
    )
}
fn goes(wait: NtHandle, how: Back<NtHandle>) -> i32 {
    let id = WaitId::of(wait.as_u64());
    let Some(list) = id.list(LISTS).and_then(list) else {
        return yes(Err(Win32Error::INVALID_HANDLE));
    };
    let by = if list.thread.now() == GetCurrentThreadId().into() {
        By::ItsThread
    } else {
        By::Another
    };
    yes(takes_back(&list, id, how, by))
}

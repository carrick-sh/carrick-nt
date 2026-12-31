//! Functions that a program gives away to run. When each has its thread is in [`carrick_nt_user::Items`], where a model runs it. Here they find their lock, the program's heap and the threads.
use crate::{
    files::yes,
    heap::{back, takes},
    small::{Locks, SmallLock},
    CloseHandle, CreateThread, GetLastError,
};
use carrick_nt_abi::{GuestVa, NtHandle, Win32Error};
use carrick_nt_user::{queues, works, Items, Keeps, Shared64, ITEMS_AT_ONCE};
use core::{cell::UnsafeCell, ptr::null_mut};

/// One item, in the program's heap.
struct Item {
    function: GuestVa,
    data: GuestVa,
    /// Who is behind it in line, or null.
    behind: *mut Item,
}
struct All {
    lock: SmallLock,
    items: UnsafeCell<Items<*mut Item>>,
}
// SAFETY: whoever touches the items has the lock.
unsafe impl Sync for All {}
static ALL: All = All {
    lock: SmallLock::new(Shared64::new(0)),
    items: UnsafeCell::new(Items::new(ITEMS_AT_ONCE)),
};
/// The thread's function. What it says is never used.
unsafe extern "system" fn runs_items(first: *mut Item) -> u32 {
    works(&&ALL, first);
    0
}
impl Keeps for &'static All {
    type Item = *mut Item;
    type Failed = Win32Error;
    fn with<R>(&self, does: impl FnOnce(&mut Items<*mut Item>) -> R) -> R {
        self.lock.takes_alone(&Locks);
        // SAFETY: this thread has the lock.
        let answer = does(unsafe { &mut *self.items.get() });
        self.lock.gives_alone(&Locks);
        answer
    }
    fn makes_a_thread(&self, item: *mut Item) -> Result<(), Win32Error> {
        let runs = GuestVa::new(runs_items as *const () as u64);
        let item = GuestVa::new(item as u64);
        // SAFETY: that's a function for a thread, and the item is there until it has run.
        let thread = unsafe { CreateThread(GuestVa::NULL, 0, runs, item, 0, null_mut()) };
        if thread == NtHandle::NULL {
            return Err(GetLastError());
        }
        // SAFETY: it's ours, and nobody uses it any more.
        let _ = unsafe { CloseHandle(thread) };
        Ok(())
    }
    fn puts_behind(&self, item: *mut Item, next: *mut Item) {
        // SAFETY: it's in line, so it's there, and this thread has the lock.
        unsafe { (*item).behind = next }
    }
    fn behind(&self, item: *mut Item) -> Option<*mut Item> {
        // SAFETY: as above.
        let next = unsafe { (*item).behind };
        (!next.is_null()).then_some(next)
    }
    fn runs(&self, item: *mut Item) {
        // SAFETY: only this thread has it now. Its memory goes first, because the function may never come back.
        let Item { function, data, .. } = unsafe {
            let its = item.read();
            back(GuestVa::new(item as u64));
            its
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "an address becomes a function only like this"
        )]
        // SAFETY: the program says that it's such a function, and null isn't taken.
        let function: extern "system" fn(GuestVa) -> u32 =
            unsafe { core::mem::transmute(function.as_u64()) };
        function(data);
    }
}
/// Runs a function in a thread of its own. If there are 512 already, it waits in line until one of them is done with its own.
///
/// Who calls it: libuv, for whatever may take long at a pipe without an `OVERLAPPED` (`deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: QueueUserWorkItem function
///
/// # Safety
/// `function` has to be one for a thread.
#[no_mangle]
pub unsafe extern "system" fn QueueUserWorkItem(
    function: GuestVa,
    data: GuestVa,
    flags: u32,
) -> i32 {
    /// `WT_EXECUTELONGFUNCTION`. 0 is `WT_EXECUTEDEFAULT`. Here each has its thread anyway.
    const MAY_TAKE_LONG: u32 = 0x10;
    if flags & !MAY_TAKE_LONG != 0 {
        return yes(Err(Win32Error::INVALID_FUNCTION));
    }
    if function.is_null() {
        return yes(Err(Win32Error::INVALID_PARAMETER));
    }
    let item = takes(size_of::<Item>() as u64).as_u64() as *mut Item;
    if item.is_null() {
        return yes(Err(Win32Error::NOT_ENOUGH_MEMORY));
    }
    item.write(Item {
        function,
        data,
        behind: null_mut(),
    });
    yes(queues(&&ALL, item).inspect_err(|_| back(GuestVa::new(item as u64))))
}

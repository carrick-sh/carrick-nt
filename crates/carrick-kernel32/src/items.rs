//! Functions that a program gives away to run. **Each is one new thread, which counts like any other.** So none ever waits for another, and there is nothing to keep here.
use crate::{
    files::yes,
    gives,
    heap::{back, takes},
    taken, CloseHandle, CreateThread, GetLastError,
};
use carrick_nt_abi::{GuestVa, NtHandle, Win32Error};
use core::ptr::{null_mut, NonNull};

/// What the new thread is told, in the program's heap.
#[derive(Clone, Copy)]
struct Item {
    function: GuestVa,
    data: GuestVa,
}
/// Where that is. Whoever makes the thread has it until the thread is there.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Place(NonNull<Item>);
impl Place {
    fn address(self) -> GuestVa {
        GuestVa::new(self.0.as_ptr() as u64)
    }
}
/// The thread's function. What the program's says is never used.
unsafe extern "system" fn runs(item: Place) -> u32 {
    // The memory goes first, because the function may never come back.
    let Item { function, data } = taken(item.0.as_ptr());
    back(item.address());
    #[expect(
        clippy::disallowed_methods,
        reason = "an address becomes a function only like this"
    )]
    // SAFETY: the program says that it's such a function, and for null there is no thread.
    let function: extern "system" fn(GuestVa) -> u32 = core::mem::transmute(function.as_u64());
    function(data);
    0
}
/// Runs a function in a thread of its own. If there can't be one, the error is that of [`CreateThread`].
///
/// **Every flag is taken, as on Windows** (`node_pipes.json`), and changes nothing: they say in which thread it runs, and how many there may be.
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
    _flags: u32,
) -> i32 {
    // Windows says yes, and nothing comes of it (`node_pipes.json`).
    if function.is_null() {
        return 1;
    }
    let block = takes(size_of::<Item>() as u64);
    let Some(item) = NonNull::new(block.as_u64() as *mut Item) else {
        return yes(Err(Win32Error::NOT_ENOUGH_MEMORY));
    };
    gives(item.as_ptr(), Item { function, data });
    let its = GuestVa::new(runs as *const () as u64);
    let thread = CreateThread(GuestVa::NULL, 0, its, block, 0, null_mut());
    if thread == NtHandle::NULL {
        let why = GetLastError();
        back(block);
        return yes(Err(why));
    }
    // Nobody uses it any more.
    let _ = CloseHandle(thread);
    1
}

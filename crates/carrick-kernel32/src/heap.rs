//! The heap of the process. All of it is in our `ntdll`: here are the flags and the errors.
//!
//! There is no other heap, because `HeapCreate` isn't written. So any other handle is no heap's.
use crate::{says, SetLastError};
use carrick_nt_abi::{GuestVa, NtStatus, Win32Error};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_heap() -> GuestVa;
    fn carrick_heap_take(len: u64, zeros: u32) -> GuestVa;
    fn carrick_heap_back(block: GuestVa) -> u32;
    fn carrick_heap_tell(block: GuestVa) -> u64;
    fn carrick_heap_change(
        block: GuestVa,
        len: u64,
        zeros: u32,
        stays: u32,
        to: *mut GuestVa,
    ) -> NtStatus;
}
/// Every call may come from several threads at the same time, and none ever waits. So it says nothing here.
const NO_SERIALIZE: u32 = 1;
const ZERO_MEMORY: u32 = 8;
const REALLOC_IN_PLACE_ONLY: u32 = 0x10;

/// Whether that is the heap, and nobody asks for something else than these flags.
unsafe fn may(heap: GuestVa, how: u32, known: u32) -> bool {
    let why = if heap != carrick_heap() {
        Win32Error::INVALID_HANDLE
    } else if how & !(known | NO_SERIALIZE) != 0 {
        // Nobody has written it, such as an exception if there is no memory.
        Win32Error::INVALID_FUNCTION
    } else {
        return true;
    };
    SetLastError(why);
    false
}
unsafe fn or_no_memory(block: GuestVa) -> GuestVa {
    if block.is_null() {
        SetLastError(Win32Error::NOT_ENOUGH_MEMORY)
    }
    block
}
/// A block for our own library. Null if there is no room. The last error stays.
///
/// Bare: a count of bytes.
pub unsafe fn takes(bytes: u64) -> GuestVa {
    carrick_heap_take(bytes, 0)
}
/// One of these isn't needed any more.
pub unsafe fn back(block: GuestVa) {
    // If that isn't possible, the program is broken and on its way out. Nobody here can do anything about it.
    let _ = carrick_heap_back(block);
}
/// The heap that every process has.
///
/// Citations:
/// - Microsoft Learn: GetProcessHeap function
#[no_mangle]
pub extern "system" fn GetProcessHeap() -> GuestVa {
    // SAFETY: it only looks.
    unsafe { carrick_heap() }
}
/// A block of memory, at a multiple of 16. Null if there is none.
///
/// Citations:
/// - Microsoft Learn: HeapAlloc function
///
/// # Safety
/// Without `HEAP_ZERO_MEMORY` anything may be in it.
#[no_mangle]
pub unsafe extern "system" fn HeapAlloc(heap: GuestVa, how: u32, bytes: u64) -> GuestVa {
    if !may(heap, how, ZERO_MEMORY) {
        return GuestVa::NULL;
    }
    or_no_memory(carrick_heap_take(bytes, how & ZERO_MEMORY))
}
/// Gives a block back. If the program doesn't have it, that ends the program. If it's on its way out already, the call only fails.
///
/// Citations:
/// - Microsoft Learn: HeapFree function
///
/// # Safety
/// Nobody uses it any more.
#[no_mangle]
pub unsafe extern "system" fn HeapFree(heap: GuestVa, how: u32, block: GuestVa) -> i32 {
    if !may(heap, how, 0) {
        return 0;
    }
    if !block.is_null() && carrick_heap_back(block) == 0 {
        SetLastError(Win32Error::INVALID_PARAMETER);
        return 0;
    }
    1
}
/// The same as [`HeapAlloc`] from the program's own heap. A block that may move (`LMEM_MOVEABLE`) has a handle, and nobody on our way wants one.
///
/// Who calls it: Go's `syscall.StartProcess`, for its list of attributes (`newProcThreadAttributeList` in `src/syscall/syscall_windows.go` in Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: LocalAlloc function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn LocalAlloc(how: u32, bytes: u64) -> GuestVa {
    const ZEROS: u32 = 0x40; // LMEM_ZEROINIT
    if how & !ZEROS != 0 {
        SetLastError(Win32Error::INVALID_FUNCTION);
        return GuestVa::NULL;
    }
    let zeros = if how & ZEROS != 0 { ZERO_MEMORY } else { 0 };
    or_no_memory(carrick_heap_take(bytes, zeros))
}
/// Null if it's gone, or the block itself if not. "If the hMem parameter is NULL, LocalFree ignores the parameter and returns NULL."
///
/// Who calls it: the same place in Go.
///
/// Citations:
/// - Microsoft Learn: LocalFree function
///
/// # Safety
/// Nobody uses it any more.
#[no_mangle]
pub unsafe extern "system" fn LocalFree(block: GuestVa) -> GuestVa {
    if !block.is_null() && carrick_heap_back(block) == 0 {
        SetLastError(Win32Error::INVALID_HANDLE);
        return block;
    }
    GuestVa::NULL
}
/// A block becomes longer or shorter, and may lie somewhere else then. Null if there is no room, and then it's as before.
///
/// Citations:
/// - Microsoft Learn: HeapReAlloc function
///
/// # Safety
/// Nobody uses the old block any more, if there is a new one.
#[no_mangle]
pub unsafe extern "system" fn HeapReAlloc(
    heap: GuestVa,
    how: u32,
    block: GuestVa,
    bytes: u64,
) -> GuestVa {
    if !may(heap, how, ZERO_MEMORY | REALLOC_IN_PLACE_ONLY) {
        return GuestVa::NULL;
    }
    if block.is_null() {
        // There's nothing to change. Windows gives no block either, and says that nothing went wrong (`heap_rules.json`).
        SetLastError(Win32Error::NONE);
        return block;
    }
    let (zeros, stays) = (how & ZERO_MEMORY, how & REALLOC_IN_PLACE_ONLY);
    let mut its = GuestVa::NULL;
    says(carrick_heap_change(block, bytes, zeros, stays, &mut its));
    its
}
/// How long the program wanted the block. All bits are set if that is no heap, or if the program doesn't have the block and is on its way out.
///
/// Citations:
/// - Microsoft Learn: HeapSize function
///
/// # Safety
/// The program has this block.
#[no_mangle]
pub unsafe extern "system" fn HeapSize(heap: GuestVa, how: u32, block: GuestVa) -> u64 {
    if !may(heap, how, 0) {
        return u64::MAX;
    }
    let its = carrick_heap_tell(block);
    if its == u64::MAX {
        SetLastError(Win32Error::INVALID_PARAMETER)
    }
    its
}

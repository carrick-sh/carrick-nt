//! How a pipe is, for a program whose letters have one byte.
use crate::pipes::GetNamedPipeHandleStateW;
use carrick_nt_abi::NtHandle;

/// The same as [`GetNamedPipeHandleStateW`]. They differ only in the letters of the user's name, and nobody has written that part.
///
/// Who calls it: libuv, which only wants to see that a new pipe waits (`uv__create_pipe_pair` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetNamedPipeHandleStateA function
///
/// # Safety
/// Each place has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn GetNamedPipeHandleStateA(
    pipe: NtHandle,
    mode: *mut u32,
    count: *mut u32,
    together: *mut u32,
    waits: *mut u32,
    user: *mut u8,
    room: u32,
) -> i32 {
    GetNamedPipeHandleStateW(pipe, mode, count, together, waits, user.cast(), room)
}

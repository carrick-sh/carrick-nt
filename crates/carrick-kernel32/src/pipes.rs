//! A program's own pipes, and those that have a name. What their names and flags mean is in `carrick-nt-user`, where it can be tested.
use crate::{
    files::{count_at, done, or_says, with_whole, yes, CreateFileW, Overlapped},
    gives, has_place, marked, says, text,
    texts::wide,
    NtReadFile, NtWriteFile, SetLastError,
};
use carrick_nt_abi::{
    GuestVa, IoStatusBlock, NewNamedPipe, NtHandle, NtStatus, PipeRights, Win32Error,
};
use carrick_nt_user::{Coming, Making, PipeName};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn carrick_make_pipe(size: u32, to: *mut [NtHandle; 2]) -> NtStatus;
    fn carrick_set_modes(handle: NtHandle, modes: u32) -> NtStatus;
    fn carrick_cancel(handle: NtHandle, record: GuestVa, only_mine: u32) -> NtStatus;
    fn carrick_cancel_thread(thread: NtHandle) -> NtStatus;
    fn carrick_make_named_pipe(new: *const NewNamedPipe, to: *mut [u64; 2]) -> NtStatus;
    fn carrick_open_named_pipe(
        name: *const u16,
        units: u64,
        rights: PipeRights,
        goes_on: u32,
        to: *mut NtHandle,
    ) -> NtStatus;
    fn carrick_meet_at_pipe(
        server: NtHandle,
        block: GuestVa,
        event: NtHandle,
        packet: u32,
    ) -> NtStatus;
    fn carrick_wait_for_pipe(name: *const u16, units: u64, milliseconds: u32) -> NtStatus;
    fn carrick_tell_pipe(pipe: NtHandle, to: *mut [u64; 2]) -> NtStatus;
    fn carrick_look_into_pipe(pipe: NtHandle, to: *mut u64) -> NtStatus;
    fn NtQueryInformationFile(
        file: NtHandle,
        block: *mut IoStatusBlock,
        to: *mut u32,
        room: u32,
        class: u32,
    ) -> NtStatus;
}

/// Makes a pipe: a handle for reading, and one for writing. A write waits until no more than `size` bytes are left to read.
///
/// Who calls it: a Go program that starts another one and wants to hear what it says (`os/exec`), and so do the tests of Go's `log` and `testing`.
///
/// Citations:
/// - Microsoft Learn: CreatePipe function
///
/// # Safety
/// The two places have to be there. If they aren't, the program hears of that before there is a pipe.
#[no_mangle]
pub unsafe extern "system" fn CreatePipe(
    reads: *mut NtHandle,
    writes: *mut NtHandle,
    security: GuestVa,
    size: u32,
) -> i32 {
    has_place(reads);
    has_place(writes);
    let mut both = [NtHandle::NULL; 2];
    let status = carrick_make_pipe(size, &mut both);
    if status == NtStatus::STATUS_SUCCESS {
        let [read, write] = both;
        gives(reads, marked(security, read));
        gives(writes, marked(security, write))
    }
    says(status)
}

/// Ends the read or the write that a thread is in with this end of a pipe, and comes back once it has ended.
///
/// Who calls it: a Go program, for each pipe that it closes.
///
/// Of what goes on after its call, that is what has this record, or all of the program's if there is none. Nobody waits here until those are over.
///
/// Citations:
/// - Microsoft Learn: CancelIoEx function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CancelIoEx(handle: NtHandle, overlapped: GuestVa) -> i32 {
    says(carrick_cancel(handle, overlapped, 0))
}
/// The same for all that this thread has begun and that goes on. It says yes also if there is nothing.
///
/// Who calls it: libuv, if it can't go on with a socket (`uv__tcp_try_cancel_reqs` in `deps/uv/src/win/tcp.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CancelIo function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CancelIo(handle: NtHandle) -> i32 {
    says(carrick_cancel(handle, GuestVa::NULL, 1))
}
/// Ends the read, the write or the flush in which a thread waits at a pipe. If it's in none, the last error is 1168, and nothing is remembered. Nobody waits here until the call
/// has ended.
///
/// Who calls it: libuv, for a thread that reads 0 bytes from a pipe without `OVERLAPPED`, again and again until that says that it's out (`uv__pipe_interrupt_read` in
/// `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CancelSynchronousIo function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn CancelSynchronousIo(thread: NtHandle) -> i32 {
    says(carrick_cancel_thread(thread))
}
/// How a handle tells what is over: with 1, a call that is over at once brings no packet. With 2, nobody waits for the handle itself, and here nobody ever can.
///
/// Who calls it: Go, for each pipe that may go on (`(*FD).Init` in `internal/poll/fd_windows.go`, Go 1.25.5).
///
/// Citations:
/// - Microsoft Learn: SetFileCompletionNotificationModes function
///
/// # Safety
/// It touches nothing of the program's.
#[no_mangle]
pub unsafe extern "system" fn SetFileCompletionNotificationModes(
    handle: NtHandle,
    modes: u8,
) -> i32 {
    says(carrick_set_modes(handle, modes.into()))
}

/// Room for the longest name of a pipe with all that is before it, and a zero.
const NAME: usize = 513;
/// A name as `then` wants it: what is behind `pipe\`.
unsafe fn with_name<R>(
    name: PipeName<'_>,
    then: impl FnOnce(&[u16]) -> Result<R, Win32Error>,
) -> Result<R, Win32Error> {
    then(name.written(&mut [0; PipeName::LONGEST]))
}

/// Makes a pipe with a name, and is its server. Nobody has come to it yet. If others have the name already, the last error says so, and it isn't one.
///
/// A pipe carries bytes and never messages, and its calls wait. A program that wants something else hears that nobody has written it.
///
/// Who calls it: libuv, for each server of `net` with a path (`pipe_alloc_accept` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateNamedPipeW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn CreateNamedPipeW(
    name: *const u16,
    open: u32,
    mode: u32,
    most: u32,
    from_server: u32,
    to_server: u32,
    patience: u32,
    security: GuestVa,
) -> NtHandle {
    let made = Making::of(open, mode, most, patience).and_then(|wants| {
        if name.is_null() {
            return Err(Win32Error::PATH_NOT_FOUND);
        }
        with_whole(text(name), |path| {
            with_name(PipeName::to_make(path)?, |name| {
                let new = NewNamedPipe {
                    name: GuestVa::new(name.as_ptr() as u64),
                    units: name.len() as u64,
                    rights: wants.rights,
                    goes_on: wants.goes_on.into(),
                    is_first: wants.is_first.into(),
                    most: wants.most,
                    patience: wants.patience,
                    to_server,
                    from_server,
                    unused: 0,
                };
                let mut its = [0; 2];
                done(carrick_make_named_pipe(&new, &mut its))?;
                Ok(its)
            })
        })
    });
    let made = made.map(|[its, was_there]| {
        SetLastError(match was_there {
            0 => Win32Error::NONE,
            _ => Win32Error::ALREADY_EXISTS,
        });
        NtHandle::from_raw(its)
    });
    marked(security, or_says(made, NtHandle::INVALID))
}
/// The same with a name in bytes.
///
/// Who calls it: libuv, for each stream between a program and its child (`uv__pipe_server` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateNamedPipeA function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn CreateNamedPipeA(
    name: *const u8,
    open: u32,
    mode: u32,
    most: u32,
    from_server: u32,
    to_server: u32,
    patience: u32,
    security: GuestVa,
) -> NtHandle {
    let Some(name) = in_units(name) else {
        return NtHandle::INVALID;
    };
    let name = name.as_ptr();
    CreateNamedPipeW(
        name,
        open,
        mode,
        most,
        from_server,
        to_server,
        patience,
        security,
    )
}
/// `None` if it's too long for any pipe or file. Then the last error says so.
unsafe fn in_units(name: *const u8) -> Option<[u16; NAME]> {
    let its = if name.is_null() { None } else { wide(name) };
    if its.is_none() {
        SetLastError(Win32Error::PATH_NOT_FOUND)
    }
    its
}
/// Opens a file or a pipe whose name is in bytes.
///
/// Who calls it: libuv, for its own side of a stream to a child (`uv__create_pipe_pair` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CreateFileA function
///
/// # Safety
/// As [`CreateFileW`].
#[no_mangle]
pub unsafe extern "system" fn CreateFileA(
    name: *const u8,
    access: u32,
    shares: u32,
    security: GuestVa,
    how: u32,
    flags: u32,
    like: NtHandle,
) -> NtHandle {
    let Some(name) = in_units(name) else {
        return NtHandle::INVALID;
    };
    CreateFileW(name.as_ptr(), access, shares, security, how, flags, like)
}
/// `CreateFileW` with the name of a pipe: its other side. `None` if the name is a file's.
///
/// Bare: the access, how to open, and the flags.
pub(crate) unsafe fn open_pipe(
    name: *const u16,
    [access, how, flags]: [u32; 3],
) -> Option<Result<NtHandle, Win32Error>> {
    if name.is_null() {
        return None;
    }
    let its = with_whole(text(name), |path| {
        let Some(name) = PipeName::to_open(path) else {
            return Ok(None);
        };
        let wants = Coming::of(access, how, flags)?;
        with_name(name?, |name| {
            let mut its = NtHandle::NULL;
            let (at, units) = (name.as_ptr(), name.len() as u64);
            let goes_on = wants.goes_on.into();
            done(carrick_open_named_pipe(
                at,
                units,
                wants.rights,
                goes_on,
                &mut its,
            ))?;
            SetLastError(Win32Error::NONE);
            Ok(Some(its))
        })
    });
    its.transpose()
}

/// Waits until somebody has come to a server's side of a pipe. If they had come before, that is an error, and all is well.
///
/// With an `OVERLAPPED` it goes on after the call, if the pipe was made for that.
///
/// Who calls it: libuv, for each stream between a program and its child (`uv__create_pipe_pair` in `deps/uv/src/win/pipe.c` in Node v26.15.1), and with a record for each server
/// (`uv__pipe_queue_accept`).
///
/// Citations:
/// - Microsoft Learn: ConnectNamedPipe function
///
/// # Safety
/// The record has to be there until its end, or it's null.
#[no_mangle]
pub unsafe extern "system" fn ConnectNamedPipe(
    server: NtHandle,
    overlapped: *mut Overlapped,
) -> i32 {
    or_goes_on(if overlapped.is_null() {
        carrick_meet_at_pipe(server, GuestVa::NULL, NtHandle::NULL, 0)
    } else {
        let (event, packet) = Overlapped::tells(overlapped);
        let block = GuestVa::new(overlapped as u64);
        carrick_meet_at_pipe(server, block, event, (!packet.is_null()).into())
    })
}
/// Waits until a pipe of this name is free. It takes none, so somebody else may be faster.
///
/// Who calls it: libuv, if every pipe of a server is taken (`pipe_connect_thread_proc` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: WaitNamedPipeW function
///
/// # Safety
/// The name has to end with a zero.
#[no_mangle]
pub unsafe extern "system" fn WaitNamedPipeW(name: *const u16, milliseconds: u32) -> i32 {
    if name.is_null() {
        return says(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND);
    }
    yes(with_whole(text(name), |path| {
        // Nobody has asked Windows about a name that is no pipe's. It says the same of the other beginning.
        let name = PipeName::to_open(path).ok_or(Win32Error::BAD_PATHNAME)??;
        name.may_be_waited_for()?;
        with_name(name, |name| {
            done(carrick_wait_for_pipe(
                name.as_ptr(),
                name.len() as u64,
                milliseconds,
            ))
        })
    }))
}
/// `FilePipeLocalInformation`.
unsafe fn how_it_is(pipe: NtHandle) -> (NtStatus, [u32; 10]) {
    const CLASS: u32 = 24;
    let (mut block, mut its) = (IoStatusBlock::default(), [0; 10]);
    let status = NtQueryInformationFile(pipe, &mut block, its.as_mut_ptr(), 40, CLASS);
    (status, its)
}
/// Whether this is a side of a pipe with a name. Only there a read or a write can go on after its call.
pub(crate) unsafe fn has_a_name(handle: NtHandle) -> bool {
    how_it_is(handle).0 == NtStatus::STATUS_SUCCESS
}
/// Which way the bytes go, and where they are.
pub(crate) enum Does {
    Reads(*mut u8),
    Writes(*const u8),
}
/// A read or a write that may go on after its call. The kernel says how it ends, in the record.
pub(crate) unsafe fn goes_on(
    pipe: NtHandle,
    does: Does,
    len: u32,
    count: *mut u32,
    at: *mut Overlapped,
) -> i32 {
    let (event, packet) = Overlapped::tells(at);
    let block = Overlapped::block(at);
    let none = GuestVa::NULL;
    let key = core::ptr::null();
    let status = match does {
        Does::Reads(to) => NtReadFile(pipe, event, none, packet, block, to, len, none, key),
        Does::Writes(from) => NtWriteFile(pipe, event, none, packet, block, from, len, none, key),
    };
    if !count.is_null() {
        // Only a call that is over has a count, and what goes on may be over by now.
        let is_over = status == NtStatus::STATUS_SUCCESS;
        gives(count, if is_over { count_at(block) } else { 0 })
    }
    or_goes_on(status)
}
/// What a call says that may go on afterwards. For the kernel that is no error, and for the program it is one.
unsafe fn or_goes_on(status: NtStatus) -> i32 {
    let done = says(status);
    if status != NtStatus::STATUS_PENDING {
        return done;
    }
    SetLastError(Win32Error::IO_PENDING);
    0
}
/// How a pipe with a name is: it always waits, and carries bytes. And how many of its name have a server.
///
/// Who calls it: libuv, for each pipe that a program has by its handle (`uv__set_pipe_handle` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetNamedPipeHandleStateW function
///
/// # Safety
/// Each place has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn GetNamedPipeHandleStateW(
    pipe: NtHandle,
    mode: *mut u32,
    count: *mut u32,
    together: *mut u32,
    waits: *mut u32,
    user: *mut u16,
    _room: u32,
) -> i32 {
    // The first two are only for pipes between two machines, and nobody has written the third.
    if !together.is_null() || !waits.is_null() {
        return says(NtStatus::STATUS_INVALID_PARAMETER);
    }
    if !user.is_null() {
        return says(NtStatus::STATUS_NOT_IMPLEMENTED);
    }
    let (status, its) = how_it_is(pipe);
    if status == NtStatus::STATUS_SUCCESS {
        let [_, _, _, now, ..] = its;
        if !mode.is_null() {
            gives(mode, 0)
        }
        if !count.is_null() {
            gives(count, now)
        }
    }
    says(status)
}
unsafe fn programs(pipe: NtHandle) -> Result<[u64; 2], Win32Error> {
    let mut both = [0; 2];
    done(carrick_tell_pipe(pipe, &mut both))?;
    Ok(both)
}
/// The number of the program that has come to a pipe.
///
/// Who calls it: libuv, for a stream that carries handles too (`uv_pipe_open` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetNamedPipeClientProcessId function
///
/// # Safety
/// The place for the number has to be there.
#[no_mangle]
pub unsafe extern "system" fn GetNamedPipeClientProcessId(pipe: NtHandle, to: *mut u32) -> i32 {
    yes(programs(pipe).and_then(|[comer, _]| match comer {
        // Nobody has.
        0 => Err(Win32Error::NOT_FOUND),
        number => {
            gives(to, number as u32);
            Ok(())
        }
    }))
}
/// The number of the program that has made a pipe.
///
/// Who calls it: libuv, as above.
///
/// Citations:
/// - Microsoft Learn: GetNamedPipeServerProcessId function
///
/// # Safety
/// As above.
#[no_mangle]
pub unsafe extern "system" fn GetNamedPipeServerProcessId(pipe: NtHandle, to: *mut u32) -> i32 {
    yes(programs(pipe).map(|[_, server]| gives(to, server as u32)))
}
/// How many bytes are there to read. It takes none.
///
/// Whoever wants to see the bytes themselves hears that nobody has written that: libuv only counts them.
///
/// Who calls it: libuv, before it reads from a pipe (`uv__pipe_read_data` in `deps/uv/src/win/pipe.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: PeekNamedPipe function
///
/// # Safety
/// Each place has to be there, or null.
#[no_mangle]
pub unsafe extern "system" fn PeekNamedPipe(
    pipe: NtHandle,
    to: *mut u8,
    room: u32,
    read: *mut u32,
    there: *mut u32,
    in_message: *mut u32,
) -> i32 {
    if !to.is_null() && room > 0 {
        return says(NtStatus::STATUS_NOT_IMPLEMENTED);
    }
    let mut count = 0;
    let status = carrick_look_into_pipe(pipe, &mut count);
    if status == NtStatus::STATUS_SUCCESS {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        // There are no messages, so nothing is left of one.
        for (place, its) in [(read, 0), (there, count), (in_message, 0)] {
            if !place.is_null() {
                gives(place, its)
            }
        }
    }
    says(status)
}

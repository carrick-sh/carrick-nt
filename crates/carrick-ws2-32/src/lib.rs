//! Clean-room in-guest ws2_32.dll for Carrick NT: how a program begins with sockets, and what its machine is called. There are no sockets yet.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{
    GuestVa, MachineName, Peb, RtlUserProcessParameters, SocketsBegin, SocketsVersion, Teb,
    Win32Error,
};
use carrick_nt_user::{gives_name, limits, speaks, HasBegun, Shared64, Word};
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_ends_now(exit_status: u32) -> !;
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

/// The rest is zeros.
const fn text<const LEN: usize>(its: &str) -> [u8; LEN] {
    let mut all = [0; LEN];
    let (mut at, its) = (0, its.as_bytes());
    while at < its.len() {
        all[at] = its[at];
        at += 1
    }
    all
}
/// 1 once the program has begun with sockets, on any of its threads.
static BEGUN: Shared64 = Shared64::new(0);
fn has_begun() -> HasBegun {
    if BEGUN.now() == 0 {
        HasBegun::No
    } else {
        HasBegun::Yes
    }
}
/// Says which version of sockets the program should use. Only that it has begun is kept: whatever a socket needs comes with the socket.
///
/// Who calls it: Go's package `net`, when any program begins that names it (`InitWSA` in `internal/poll`, Go 1.27.5).
///
/// Citations:
/// - Microsoft Learn: WSAStartup function
///
/// # Safety
/// There has to be room for the answer, or null. If a place isn't there, that's an exception of the program's, as with any write.
#[no_mangle]
pub unsafe extern "system" fn WSAStartup(wanted: u16, to: *mut SocketsBegin) -> i32 {
    if to.is_null() {
        return Win32Error::SOCKETS_FAULT.as_u32() as i32;
    }
    // Whoever wants a version that is too old hears so, and the record says what there is.
    let version = speaks(SocketsVersion::from_raw(wanted));
    let is_there = version.is_some();
    let version = version.unwrap_or(SocketsVersion::V2_2);
    let [most_sockets, longest] = limits(version);
    // Field by field, because Windows leaves the one for the maker alone.
    (&raw mut (*to).version).write(version);
    (&raw mut (*to).highest).write(SocketsVersion::V2_2);
    (&raw mut (*to).most_sockets).write(most_sockets);
    (&raw mut (*to).longest).write(longest);
    (&raw mut (*to).what).write(text("WinSock 2.0"));
    (&raw mut (*to).state).write(text("Running"));
    if is_there {
        BEGUN.is(1);
        0
    } else {
        Win32Error::SOCKETS_VERSION.as_u32() as i32
    }
}

/// Says of every address family that there are no sockets of it, as Windows does for one that doesn't exist, or that the program hasn't begun yet (`first_calls.json`).
///
/// Who calls it: libuv asks for one as it starts, to learn something about it, and goes on without it (`deps/uv/src/win/winsock.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: socket function
#[no_mangle]
pub extern "system" fn socket(_family: i32, _kind: i32, _protocol: i32) -> u64 {
    // "INVALID_SOCKET".
    const NONE: u64 = u64::MAX;
    // SAFETY: each thread begins with its block there.
    unsafe {
        *last_error() = match has_begun() {
            HasBegun::Yes => Win32Error::SOCKETS_NO_FAMILY,
            HasBegun::No => Win32Error::SOCKETS_NOT_BEGUN,
        }
    }
    NONE
}
/// The name of the machine in bytes: the one that whoever started the program has given it.
///
/// Who calls it: c-ares, each time that somebody makes a resolver (`deps/cares/src/lib/ares_init.c` in Node v26.15.1). It looks for a domain in the name, and goes on without.
///
/// Citations:
/// - Microsoft Learn: gethostname function
///
/// # Safety
/// There has to be room for so many bytes.
#[no_mangle]
pub unsafe extern "system" fn gethostname(to: *mut u8, room: i32) -> i32 {
    name(to, room, |letter| letter)
}
/// The same in UTF-16.
///
/// Who calls it: libuv, for `os.hostname()` (`uv_os_gethostname` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: GetHostNameW function
///
/// # Safety
/// There has to be room for so many letters.
#[no_mangle]
pub unsafe extern "system" fn GetHostNameW(to: *mut u16, room: i32) -> i32 {
    name(to, room, u16::from)
}
unsafe fn name<T>(to: *mut T, room: i32, letter: impl Fn(u8) -> T) -> i32 {
    let its = ours();
    let letters = its.letters();
    let done = gives_name(has_begun(), letters.len(), GuestVa::new(to as u64), room);
    if done.is_ok() {
        for (nth, its) in letters.chain([0]).enumerate() {
            puts(to.add(nth), letter(its))
        }
    }
    // A yes takes the last error away (`node_names.json`).
    *last_error() = done.err().unwrap_or(Win32Error::NONE);
    // "SOCKET_ERROR".
    if done.is_ok() {
        0
    } else {
        -1
    }
}
/// If nobody can write there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn puts<T>(to: *mut T, its: T) {
    to.write_unaligned(its)
}
/// A copy, for the program can write there at any time.
fn ours() -> MachineName {
    // SAFETY: each thread begins with its block, that names the process's, and that one what the program was told.
    unsafe {
        let process = (*block()).process_environment_block.as_u64() as *const Peb;
        let told = (*process).process_parameters.as_u64() as *const RtlUserProcessParameters;
        (*told).ours.name
    }
}
fn block() -> *mut Teb {
    let block: *mut Teb;
    // SAFETY: each thread begins with its block there.
    unsafe {
        core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags))
    }
    block
}
fn last_error() -> *mut Win32Error {
    // SAFETY: as above.
    unsafe { &raw mut (*block()).last_error }
}
/// The last error of a call for sockets. It's the same one that `GetLastError` says (`runtime_calls.json`).
///
/// Who calls it: libuv, after each such call.
///
/// Citations:
/// - Microsoft Learn: WSAGetLastError function
#[no_mangle]
pub extern "system" fn WSAGetLastError() -> Win32Error {
    // SAFETY: as above.
    unsafe { *last_error() }
}
/// A number in the order in which networks send its bytes: the highest first.
///
/// Who calls it: Node's program, before its first line. It names it by its number, and `ntohs` has the same code on Windows (`library_numbers.json`).
///
/// Citations:
/// - Microsoft Learn: htons function
#[no_mangle]
pub extern "system" fn htons(its: u16) -> u16 {
    its.swap_bytes()
}
/// Back again.
///
/// Who calls it: `runtime_calls.exe`, and it's the other half of `htons`.
///
/// Citations:
/// - Microsoft Learn: ntohs function
#[no_mangle]
pub extern "system" fn ntohs(its: u16) -> u16 {
    its.swap_bytes()
}
/// The same for a longer number.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: htonl function
#[no_mangle]
pub extern "system" fn htonl(its: u32) -> u32 {
    its.swap_bytes()
}
/// Back again.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: ntohl function
#[no_mangle]
pub extern "system" fn ntohl(its: u32) -> u32 {
    its.swap_bytes()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

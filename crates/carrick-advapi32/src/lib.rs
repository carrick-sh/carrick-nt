//! Clean-room in-guest advapi32.dll for Carrick NT: the old way to random bytes, events that nobody listens to, and a registry that isn't there.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`). Which provider there is and what its handle looks like is in
//! `carrick-nt-user`.

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, NtHandle, NtStatus, Teb, Win32Error};
use carrick_nt_user::{
    is_a_provider, is_given_back, opens_key, takes_information, IsNamed, KeyName, Letters, Opens,
    Provides,
};
use carrick_wire::bytes_of;
use core::panic::PanicInfo;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_close(handle: NtHandle) -> NtStatus;
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_give_random(to: *mut [u64; 2]);
    fn carrick_make_event(stays: u32, is_set: u32, to: *mut NtHandle) -> NtStatus;
    fn carrick_tell_handle(handle: NtHandle, to: *mut u32) -> NtStatus;
}

// Where a library begins and ends. The linker looks for it. It is assembler because a Rust function with a name of its own would be
// exported too, and no program may call this one.
core::arch::global_asm!(
    ".globl DllMain",
    "DllMain:",
    "mov eax, 1", // TRUE
    "ret",
);

fn last_error_is(why: Win32Error) {
    // SAFETY: each thread begins with its block there.
    unsafe {
        let block: *mut Teb;
        core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags));
        (*block).last_error = why
    }
}
/// `TRUE`, or `FALSE` and why.
fn says(done: Result<(), Win32Error>) -> i32 {
    match done {
        Ok(()) => 1,
        Err(why) => {
            last_error_is(why);
            0
        }
    }
}
/// The calls for events give the error itself, and leave the thread's last one alone.
fn told(done: Result<(), Win32Error>) -> Win32Error {
    match done {
        Ok(()) => Win32Error::NONE,
        Err(why) => why,
    }
}
fn worked(status: NtStatus) -> Result<(), Win32Error> {
    Win32Error::of(status).map_or(Ok(()), Err)
}
/// A new one, or why there is none: the program has too many handles.
fn provides(what: Provides) -> Result<u64, Win32Error> {
    let mut handle = NtHandle::NULL;
    // SAFETY: there is room for it.
    worked(unsafe { carrick_make_event(1, 0, &mut handle) })?;
    Ok(what.marks(handle))
}
/// The handle, if it's one of these and still there.
fn is_there(what: Provides, its: u64, otherwise: Win32Error) -> Result<NtHandle, Win32Error> {
    let handle = what.handle(its).ok_or(otherwise)?;
    // SAFETY: there is room for the answer.
    match unsafe { carrick_tell_handle(handle, &mut 0) } {
        // It's no file.
        NtStatus::STATUS_OBJECT_TYPE_MISMATCH => Ok(handle),
        _ => Err(otherwise),
    }
}
fn goes_back(what: Provides, its: u64, otherwise: Win32Error) -> Result<(), Win32Error> {
    let handle = is_there(what, its, otherwise)?;
    // SAFETY: only the program that gives it back has it.
    worked(unsafe { carrick_close(handle) })
}

/// A provider of random bytes, for whoever needs no keys. There is no other one.
///
/// Who calls it: OpenSSL, for its first random bytes (`providers/implementations/rands/seeding/rand_win.c` in `deps/openssl` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: CryptAcquireContextW function
///
/// # Safety
/// The place for the answer has to be there. Nobody reads the names.
#[no_mangle]
pub unsafe extern "system" fn CryptAcquireContextW(
    to: *mut u64,
    keys: *const u16,
    name: *const u16,
    kind: u32,
    flags: u32,
) -> i32 {
    let its = is_a_provider(IsNamed::at(name), IsNamed::at(keys), kind, flags);
    says(
        its.and_then(|()| provides(Provides::RandomBytes))
            .map(|its| {
                to.write(its);
                // So it is on Windows (`node_prints.json`).
                last_error_is(Win32Error::NONE)
            }),
    )
}
/// Fills the place with random bytes that nobody else gets. What stood there before doesn't matter.
///
/// Who calls it: OpenSSL, as [`CryptAcquireContextW`].
///
/// Citations:
/// - Microsoft Learn: CryptGenRandom function
///
/// # Safety
/// The place for so many bytes has to be there. If not, that's an exception of the program's, as with any write.
#[no_mangle]
pub unsafe extern "system" fn CryptGenRandom(provider: u64, count: u32, to: *mut u8) -> i32 {
    let its = is_there(
        Provides::RandomBytes,
        provider,
        Win32Error::INVALID_PARAMETER,
    );
    says(its.map(|_| fills(to, count as usize)))
}
/// `RtlGenRandom`: fills the place with random bytes that nobody else gets, and always says yes. For 0 bytes no place is needed.
///
/// Who calls it: c-ares (`deps/cares/src/lib/util/ares_rand.c` in Node v26.15.1), which doesn't look at the answer, and libuv if `ProcessPrng` has said no.
///
/// Citations:
/// - Microsoft Learn: RtlGenRandom function, which says that it has this name in the library
///
/// # Safety
/// As with [`CryptGenRandom`].
#[no_mangle]
pub unsafe extern "system" fn SystemFunction036(to: *mut u8, count: u32) -> u8 {
    fills(to, count as usize);
    1
}
/// Our kernel gives 16 at a time.
unsafe fn fills(to: *mut u8, count: usize) {
    let mut done = 0;
    while done < count {
        let mut some = [0; 2];
        carrick_give_random(&mut some);
        for its in bytes_of(&some).iter().take(count - done) {
            to.add(done).write(*its);
            done += 1
        }
    }
}
/// Who calls it: OpenSSL, as [`CryptAcquireContextW`].
///
/// Citations:
/// - Microsoft Learn: CryptReleaseContext function
#[no_mangle]
pub extern "system" fn CryptReleaseContext(provider: u64, flags: u32) -> i32 {
    let done = goes_back(
        Provides::RandomBytes,
        provider,
        Win32Error::INVALID_PARAMETER,
    );
    says(done.and_then(|()| is_given_back(flags)))
}

/// A provider of events. Nobody can listen here, so its function is never called.
///
/// Who calls it: V8, so that others can see which code it has made (`src/diagnostics/etw-jit-win.cc` in `deps/v8` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: EventRegister function
///
/// # Safety
/// The place for the answer has to be there.
#[no_mangle]
pub unsafe extern "system" fn EventRegister(
    _provider: GuestVa,
    _function: GuestVa,
    _context: GuestVa,
    to: *mut u64,
) -> Win32Error {
    told(provides(Provides::Events).map(|its| to.write(its)))
}
/// Who calls it: V8, as [`EventRegister`], to say its name.
///
/// Citations:
/// - Microsoft Learn: EventSetInformation function
#[no_mangle]
pub extern "system" fn EventSetInformation(
    provider: u64,
    class: u32,
    _about: GuestVa,
    _count: u32,
) -> Win32Error {
    let its = is_there(Provides::Events, provider, Win32Error::INVALID_HANDLE);
    told(its.and_then(|_| takes_information(class)))
}
/// Nobody listens, and that's no error.
///
/// Who calls it: V8, as [`EventRegister`].
///
/// Citations:
/// - Microsoft Learn: EventWriteTransfer function
#[no_mangle]
pub extern "system" fn EventWriteTransfer(
    provider: u64,
    _event: GuestVa,
    _activity: GuestVa,
    _related: GuestVa,
    _count: u32,
    _data: GuestVa,
) -> Win32Error {
    told(is_there(Provides::Events, provider, Win32Error::INVALID_HANDLE).map(|_| ()))
}
/// Who calls it: V8, as [`EventRegister`], when it ends.
///
/// Citations:
/// - Microsoft Learn: EventUnregister function
#[no_mangle]
pub extern "system" fn EventUnregister(provider: u64) -> Win32Error {
    told(goes_back(
        Provides::Events,
        provider,
        Win32Error::INVALID_HANDLE,
    ))
}

/// The letters of a program's text, up to its zero. Null has none.
///
/// Bare: a letter in either form.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn letters<T: Copy + Into<u16>>(mut at: *const T) -> impl Iterator<Item = u16> {
    core::iter::from_fn(move || {
        if at.is_null() {
            return None;
        }
        // SAFETY: the text goes on up to its zero, and nobody asks behind that. If it isn't there, that's an exception of the program's.
        let its = unsafe { at.read_unaligned() }.into();
        at = at.wrapping_add(1);
        (its != 0).then_some(its)
    })
}
/// The place is looked at first.
unsafe fn opens(parent: u64, name: KeyName, letters: Letters, to: *mut u64) -> Win32Error {
    if to.is_null() {
        return Win32Error::INVALID_PARAMETER;
    }
    let Opens { error, place } = opens_key(parent, name, letters);
    if let Some(its) = place {
        to.write(its)
    }
    error
}
/// As [`RegOpenKeyExW`], with a name in bytes.
///
/// Who calls it: c-ares, for the ends of names that a network has (`get_SuffixList_Windows` in `deps/cares/src/lib/ares_sysconfig_win.c` in Node v26.15.1), and
/// goes on without.
///
/// Citations:
/// - Microsoft Learn: RegOpenKeyExA function
///
/// # Safety
/// The name has to end with a zero, and the place for the answer has to be there, unless it's null.
#[no_mangle]
pub unsafe extern "system" fn RegOpenKeyExA(
    parent: u64,
    name: *const u8,
    _options: u32,
    _rights: u32,
    to: *mut u64,
) -> Win32Error {
    opens(parent, KeyName::of(letters(name)), Letters::Narrow, to)
}
/// Says of every key that it isn't there. Only the parent is, for whoever gives no name. The answer is the error itself, and the thread's last one stays as it is.
///
/// Who calls it: libuv, for the longer name of this Windows, and goes on without it (`uv_os_uname` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: RegOpenKeyExW function
///
/// # Safety
/// As [`RegOpenKeyExA`].
#[no_mangle]
pub unsafe extern "system" fn RegOpenKeyExW(
    parent: u64,
    name: *const u16,
    _options: u32,
    _rights: u32,
    to: *mut u64,
) -> Win32Error {
    opens(parent, KeyName::of(letters(name)), Letters::Wide, to)
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

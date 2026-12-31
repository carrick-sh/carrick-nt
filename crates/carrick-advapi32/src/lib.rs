//! Clean-room in-guest advapi32.dll for Carrick NT: the old way to random bytes, events that nobody listens to, and a registry that knows only the processors.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`). Which provider there is and what its handle looks like is in
//! `carrick-nt-user`.

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, NtHandle, NtStatus, Teb, Win32Error};
use carrick_nt_user::{
    finds_key, is_a_parent, is_a_provider, is_given_back, key_behind, name_of, opens_key, speed_of,
    takes_information, tells_value, IsNamed, KeyName, Letters, Opens, ProcessorKey, ProcessorValue,
    Provides, ValueSays, WantsValue,
};
use carrick_wire::bytes_of;
use core::{
    arch::x86_64::{__cpuid, __cpuid_count},
    panic::PanicInfo,
};

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn carrick_close(handle: NtHandle) -> NtStatus;
    fn carrick_ends_now(exit_status: u32) -> !;
    fn carrick_give_random(to: *mut [u64; 2]);
    fn carrick_make_event(stays: u32, is_set: u32, to: *mut NtHandle) -> NtStatus;
    fn carrick_tell_handle(handle: NtHandle, to: *mut u32) -> NtStatus;
    fn carrick_tell_machine(to: *mut [u64; 2]);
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
unsafe fn letters<T: Copy + Into<u16>>(mut at: *const T) -> impl Iterator<Item = u16> + Clone {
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
unsafe fn opens(
    parent: u64,
    name: KeyName,
    letters: Letters,
    rights: u32,
    to: *mut u64,
) -> Win32Error {
    if to.is_null() {
        return Win32Error::INVALID_PARAMETER;
    }
    let mut machine = [0; 2];
    carrick_tell_machine(&mut machine);
    let [processors, _] = machine;
    let Opens { error, place } = match finds_key(parent, name, rights, processors.count_ones()) {
        None => opens_key(parent, name, letters),
        Some(found) => match found.and_then(|key| provides(Provides::Key(key))) {
            Ok(key) => Opens {
                error: Win32Error::NONE,
                place: Some(key),
            },
            Err(error) => Opens {
                error,
                place: Some(0),
            },
        },
    };
    if let Some(its) = place {
        puts(to, its)
    }
    error
}
/// Null gets nothing. If nobody can write there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn puts<T>(to: *mut T, its: T) {
    if !to.is_null() {
        to.write_unaligned(its)
    }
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
    rights: u32,
    to: *mut u64,
) -> Win32Error {
    let name = KeyName::of(letters(name));
    opens(parent, name, Letters::Narrow, rights, to)
}
/// Opens the key of a processor, or gives back the parent for whoever says no name. Every other key isn't there. The answer is the error itself, and the thread's last one stays as it is.
///
/// Who calls it: libuv, for each processor (`uv_cpu_info`), and for the longer name of this Windows, without which it goes on (`uv_os_uname`, both in `deps/uv/src/win/util.c` in Node v26.15.1).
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
    rights: u32,
    to: *mut u64,
) -> Win32Error {
    let name = KeyName::of(letters(name));
    opens(parent, name, Letters::Wide, rights, to)
}

/// The key of a processor with its handle, `None` for a parent, or an error if it's neither.
fn key_at(its: u64) -> Result<Option<(ProcessorKey, NtHandle)>, Win32Error> {
    if is_a_parent(its) {
        return Ok(None);
    }
    let (key, _) = key_behind(its).ok_or(Win32Error::INVALID_HANDLE)?;
    let handle = is_there(Provides::Key(key), its, Win32Error::INVALID_HANDLE)?;
    Ok(Some((key, handle)))
}
/// What a value may have in bytes: a name of 48 letters with its zero.
const LONGEST: usize = 98;
/// The value, and how many bytes it has.
fn read(its: ProcessorValue) -> ([u8; LONGEST], usize) {
    let mut to = [0; LONGEST];
    let put = |to: &mut [u8; LONGEST], bytes: &[u8]| {
        for (to, from) in to.iter_mut().zip(bytes) {
            *to = *from
        }
    };
    let answer = |leaf| {
        let its = __cpuid_count(leaf, 0);
        [its.eax, its.ebx, its.ecx, its.edx]
    };
    match its {
        ProcessorValue::Speed => {
            // A processor answers a number above its last one as if it were the last one.
            let last = __cpuid(0).eax;
            let [counts, base] =
                [0x15, 0x16].map(|leaf| if leaf <= last { answer(leaf) } else { [0; 4] });
            let its = speed_of(counts, base).to_le_bytes();
            put(&mut to, &its);
            (to, its.len())
        }
        ProcessorValue::Name => {
            const FIRST: u32 = 0x8000_0002;
            const LAST: u32 = 0x8000_0004;
            let mut answers = [[0; 4]; 3];
            if __cpuid(0x8000_0000).eax >= LAST {
                for (to, leaf) in answers.iter_mut().zip(FIRST..=LAST) {
                    *to = answer(leaf)
                }
            }
            let mut len = 0;
            for (to, letter) in to.chunks_exact_mut(2).zip(name_of(&answers)) {
                to.copy_from_slice(&letter.to_le_bytes());
                len += 2
            }
            // The zero behind it is there already.
            (to, len + 2)
        }
    }
}
/// What a processor is called, and how fast it is: as the machine shows it to any program (`docs/windows.md`). The answer is the error itself, and the thread's last one stays as it is.
///
/// Who calls it: libuv, for each processor (`uv_cpu_info` in `deps/uv/src/win/util.c` in Node v26.15.1).
///
/// Citations:
/// - Microsoft Learn: RegQueryValueExW function
///
/// # Safety
/// The name has to end with a zero, and each place has to be there, unless it's null.
#[no_mangle]
pub unsafe extern "system" fn RegQueryValueExW(
    key: u64,
    name: *const u16,
    // "This parameter is reserved and must be NULL."
    reserved: *const u32,
    kind: *mut u32,
    to: *mut u8,
    len: *mut u32,
) -> Win32Error {
    if !reserved.is_null() {
        return Win32Error::INVALID_PARAMETER;
    }
    let key = match key_at(key) {
        Ok(key) => key.map(|(key, _)| key),
        Err(why) => return why,
    };
    let its = ProcessorValue::named(letters(name)).map(|its| (its.kind(), read(its)));
    let wants = if to.is_null() {
        WantsValue::Nothing
    } else if len.is_null() {
        WantsValue::WithoutARoom
    } else {
        WantsValue::Into(gets(len))
    };
    let known = its.as_ref().map(|(kind, (_, len))| (*kind, *len as u32));
    let says: ValueSays = tells_value(key, known, wants);
    if let Some(its) = says.kind {
        puts(kind, its)
    }
    if let Some(its) = says.len {
        puts(len, its)
    }
    if let Some((_, (bytes, len))) = its.filter(|_| says.writes) {
        for (nth, byte) in bytes.iter().take(len).enumerate() {
            to.add(nth).write(*byte)
        }
    }
    says.error
}
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn gets(at: *const u32) -> u32 {
    at.read_unaligned()
}
/// Closes a key. One of the seven parents stays, and the answer is yes all the same.
///
/// Who calls it: libuv, as [`RegQueryValueExW`].
///
/// Citations:
/// - Microsoft Learn: RegCloseKey function
#[no_mangle]
pub extern "system" fn RegCloseKey(key: u64) -> Win32Error {
    told(key_at(key).and_then(|its| match its {
        None => Ok(()),
        // SAFETY: only the program that closes it has it.
        Some((_, handle)) => worked(unsafe { carrick_close(handle) }),
    }))
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

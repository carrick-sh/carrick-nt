//! Clean-room in-guest crypt32.dll for Carrick NT: stores of certificates, and nobody has one in them.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, Teb, Win32Error};
use carrick_nt_user::{opens_store, StoreProvider};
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

/// What a program has as a store. All of them are empty and nobody can put anything in, so there is nothing to keep, and one place is enough for all.
static STORE: u8 = 0;

/// Opens a store that has no certificates. Which there are is in [`opens_store`].
///
/// Who calls it: Node, for `--use-system-ca` and `tls.getCACertificates('system')` (`src/crypto/crypto_context.cc` in Node v26.15.1). It passes over a store that isn't there.
///
/// Citations:
/// - Microsoft Learn: CertOpenStore function
///
/// # Safety
/// If the store is one of Windows' own, `name` is null or a text with a zero at its end.
#[no_mangle]
pub unsafe extern "system" fn CertOpenStore(
    provider: StoreProvider,
    _encoding: u32,
    _keys: GuestVa,
    flags: u32,
    name: *const u16,
) -> GuestVa {
    // Another kind of store could have something else there. So no more than this many letters are read, and `ROOT` is shorter.
    const LONGEST: usize = 8;
    let mut letters = [0; LONGEST];
    let mut len = 0;
    let is_a_text = provider == StoreProvider::SYSTEM && !name.is_null();
    while is_a_text && len < LONGEST {
        let unit = letter(name.add(len));
        if unit == 0 {
            break;
        }
        letters[len] = unit;
        len += 1
    }
    match opens_store(provider, flags, is_a_text.then_some(&letters[..len])) {
        Ok(after) => {
            if let Some(why) = after {
                last_error_is(why)
            }
            GuestVa::new(&raw const STORE as u64)
        }
        Err(why) => {
            last_error_is(why);
            GuestVa::NULL
        }
    }
}
/// If nobody can read there, that's an exception of the program's.
#[expect(clippy::disallowed_methods, reason = "a program's address may be odd")]
unsafe fn letter(at: *const u16) -> u16 {
    at.read_unaligned()
}
/// The next certificate in a store. There is none.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: CertEnumCertificatesInStore function
#[no_mangle]
pub extern "system" fn CertEnumCertificatesInStore(_store: GuestVa, _last: GuestVa) -> GuestVa {
    last_error_is(Win32Error::NO_MORE_CERTIFICATES);
    GuestVa::NULL
}
/// Closes a store. Nothing was kept for it, so it always goes well, also for null.
///
/// Who calls it: as above. Node ends itself if this says no.
///
/// Citations:
/// - Microsoft Learn: CertCloseStore function
#[no_mangle]
pub extern "system" fn CertCloseStore(_store: GuestVa, _flags: u32) -> i32 {
    1
}
fn last_error_is(why: Win32Error) {
    // SAFETY: each thread begins with its block there.
    unsafe {
        let block: *mut Teb;
        core::arch::asm!("mov {}, gs:[0x30]", out(reg) block, options(pure, readonly, nostack, preserves_flags));
        (*block).last_error = why
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: it only ends the program, as with a panic in `ntdll`.
    unsafe { carrick_ends_now(1) }
}

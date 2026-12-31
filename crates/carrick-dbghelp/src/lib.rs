//! Clean-room in-guest dbghelp.dll for Carrick NT: names of addresses, and nobody knows one.
//!
//! **A function is exported only if a program on our way calls it, and real Windows has been asked about it** (`every_export_has_its_question`).

#![cfg(windows)]
#![no_std]

use carrick_nt_abi::{GuestVa, NtHandle, Teb, Win32Error};
use carrick_nt_user::Symbols;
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

static ALL: Symbols = Symbols::new();

/// The program begins to ask for names. Where to look for them changes nothing, nor whether all libraries should be looked at now.
///
/// Who calls it: Node, for the stack in a report (`src/debug_utils.cc` in Node v26.15.1). It goes on without names if this says no.
///
/// Citations:
/// - Microsoft Learn: SymInitialize function
#[no_mangle]
pub extern "system" fn SymInitialize(who: NtHandle, _path: GuestVa, _looks: i32) -> i32 {
    let its = ALL.begins(who);
    let (Ok(why) | Err(why)) = its;
    last_error_is(why);
    its.is_ok().into()
}
/// It's done with that.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: SymCleanup function
#[no_mangle]
pub extern "system" fn SymCleanup(who: NtHandle) -> i32 {
    let its = ALL.ends(who);
    last_error_is(its.err().unwrap_or(Win32Error::NONE));
    its.is_ok().into()
}
/// What the program wants to see of names. It gives back the same.
///
/// Who calls it: as above.
///
/// Citations:
/// - Microsoft Learn: SymSetOptions function
#[no_mangle]
pub extern "system" fn SymSetOptions(to: u32) -> u32 {
    ALL.sets_options(to)
}
/// Who calls it: V8 finds it by its name, to change some of the options (`deps/v8/src/base/platform/platform-win32.cc`).
///
/// Citations:
/// - Microsoft Learn: SymGetOptions function
#[no_mangle]
pub extern "system" fn SymGetOptions() -> u32 {
    ALL.options()
}
/// The name of what is at an address. Nobody knows one, and nothing is written.
///
/// Who calls it: as [`SymInitialize`].
///
/// Citations:
/// - Microsoft Learn: SymFromAddr function
#[no_mangle]
pub extern "system" fn SymFromAddr(who: NtHandle, _at: u64, _away: GuestVa, _to: GuestVa) -> i32 {
    last_error_is(ALL.no_name(who));
    0
}
/// The line of a source from which it comes. The same.
///
/// Who calls it: as [`SymInitialize`].
///
/// Citations:
/// - Microsoft Learn: SymGetLineFromAddr64 function
#[no_mangle]
pub extern "system" fn SymGetLineFromAddr64(
    who: NtHandle,
    _at: u64,
    _away: GuestVa,
    _to: GuestVa,
) -> i32 {
    last_error_is(ALL.no_name(who));
    0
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

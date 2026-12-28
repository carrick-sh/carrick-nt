//! Clean-room x86_64 Windows console fixture asking the same as `last_thread.exe`: with which code a program ends whose last thread returns 5 from the
//! entry point. This one has data for each thread, and a function that hears of threads, as `tls_rules.exe` does. The function does nothing.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use core::sync::atomic::AtomicU32;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;

/// `IMAGE_TLS_DIRECTORY64`.
#[repr(C)]
struct Directory {
    begins: *const u8,
    ends: *const u8,
    index: *const AtomicU32,
    callbacks: *const [Option<Callback>; 2],
    zeros: u32,
    kind: u32,
}
unsafe impl Sync for Directory {}
type Callback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void);

const LEN: usize = 16;
#[link_section = ".data"]
static mut FIRST: [u8; LEN] = *b"thread-local one";
static INDEX: AtomicU32 = AtomicU32::new(777);
static CALLBACKS: [Option<Callback>; 2] = [Some(hears), None];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: (&raw const FIRST).cast(),
    ends: unsafe { (&raw const FIRST).cast::<u8>().add(LEN) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 0,
};
unsafe extern "system" fn hears(_: *mut c_void, _: u32, _: *mut c_void) {}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> u32 {
    let line = b"the entry point returns 5, and there is no other thread\r\n";
    let mut written = 0u32;
    unsafe {
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.as_ptr(),
            line.len() as u32,
            &mut written,
            null_mut(),
        );
    }
    5
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking what follows if a function that hears of a program's start, its end or its threads has an exception that nobody takes, and other files
//! have such functions behind it.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: every program with a library that has an entry point, so Node and Chrome. `entry_points.json` has the entry point that fails as the program starts or ends, or as a thread begins, and
//! `ends_inside-frame.json` has the program's own function that fails as a thread ends. This has what is left.
//!
//! It makes a program and two libraries for each question, starts them, and takes them away again. All three have an entry point and a function in a `.tls` list. The program makes two threads,
//! one after the other. Something fails only once, so the second thread shows whether others still begin and end. Its end shows it as well: a program that
//! doesn't end within 20 seconds is ended, and its number is 259 then.
#![no_std]
#![no_main]

#[path = "../../made_files.rs"]
#[macro_use]
mod made_files;
use core::panic::PanicInfo;
use core::ptr::null;
use made_files::{
    makes, starts, takes_away, tells, Made, Path,
    Plan::{self, Fails, Nothing},
    Whose::{EntryPoint, Function},
    OFFERS, PROGRAM, TOO_LONG,
};
use windows_sys::Win32::Storage::FileSystem::{CreateDirectoryW, RemoveDirectoryW};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX,
};
use windows_sys::Win32::System::Threading::ExitProcess;

// The compiler may call these two, and there is no library that has them.
#[no_mangle]
unsafe extern "C" fn memcpy(to: *mut u8, from: *const u8, len: usize) -> *mut u8 {
    core::arch::asm!("rep movsb", inout("rdi") to => _, inout("rsi") from => _, inout("rcx") len => _);
    to
}
#[no_mangle]
unsafe extern "C" fn memset(to: *mut u8, byte: i32, len: usize) -> *mut u8 {
    core::arch::asm!("rep stosb", inout("rdi") to => _, in("al") byte as u8, inout("rcx") len => _);
    to
}

const PROGRAM_ENDS: u32 = 0;
const PROGRAM_BEGINS: u32 = 1;
const THREAD_BEGINS: u32 = 2;
const THREAD_ENDS: u32 = 3;
/// A program, and what its two libraries do. The second one is the first to hear that something ends.
#[inline(never)]
unsafe fn asks(question: &str, first: Plan, second: Plan) {
    let file = |name, letter, names, plan| Made {
        name,
        letter,
        names,
        plan,
        has_list: true,
    };
    let names = [("carrick_a.dll", OFFERS), ("carrick_b.dll", OFFERS)];
    let all = [
        file(PROGRAM, b'p', &names, Nothing),
        file(names[0].0, b'a', &[], first),
        file(names[1].0, b'b', &[], second),
    ];
    makes(question, &all);
    match starts(TOO_LONG) {
        Err(error) => say!("  it doesn't start, error {error}"),
        Ok(its) => {
            // Which of them have heard before is luck.
            if !matches!(first, Fails(THREAD_BEGINS, _)) {
                tells(&its)
            }
            say!("  a wait {:#x}, and it ends with {:#x}", its.wait, its.code)
        }
    }
    takes_away(&all)
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // Nobody can answer a window. New programs inherit this.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        CreateDirectoryW(Path::folder().at(), null());
        asks("nobody fails", Nothing, Nothing);
        asks(
            "the second library's function fails as a thread ends",
            Nothing,
            Fails(THREAD_ENDS, Function),
        );
        asks("its entry point", Nothing, Fails(THREAD_ENDS, EntryPoint));
        asks(
            "the first library's function fails as a thread begins",
            Fails(THREAD_BEGINS, Function),
            Nothing,
        );
        asks(
            "the first library's function fails as the program starts",
            Fails(PROGRAM_BEGINS, Function),
            Nothing,
        );
        asks(
            "the second library's function fails as the program ends",
            Nothing,
            Fails(PROGRAM_ENDS, Function),
        );
        RemoveDirectoryW(Path::folder().at());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

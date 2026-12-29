//! What a program finds in its registers at its entry point. "x64 calling convention" says it of a function that is called, and nowhere
//! does a page say how an entry point is entered.
//!
//! It prints one line for each, in hexadecimal:
//!
//! - the stack pointer modulo 16. After a call it's 8;
//! - the direction flag;
//! - the x87 control word, and MXCSR;
//! - whether the 8 bytes at GS:0x30 say where GS begins: what is 0x30 behind that place is then the same again, and so is the
//!   environment block's address at 0x60.
#![no_std]
#![no_main]

use core::{
    arch::{asm, naked_asm},
    panic::PanicInfo,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::WriteFile,
    System::{
        Console::{GetStdHandle, STD_OUTPUT_HANDLE},
        Threading::ExitProcess,
    },
};

/// Nothing may touch the registers before it has looked at them.
#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "system" fn mainCRTStartup() -> ! {
    naked_asm!(
        "mov rcx, rsp",
        "pushfq",
        "pop rdx",
        "cld",
        "and rsp, -16",
        "call {says}",
        "ud2",
        says = sym says,
    )
}

unsafe extern "system" fn says(sp: u64, flags: u64) -> ! {
    let (mut x87, mut mxcsr) = (0u16, 0u32);
    let (at_30, at_60): (u64, u64);
    unsafe {
        asm!("fnstcw word ptr [{}]", in(reg) &mut x87);
        asm!("stmxcsr dword ptr [{}]", in(reg) &mut mxcsr);
        asm!("mov {}, gs:[0x30]", out(reg) at_30);
        asm!("mov {}, gs:[0x60]", out(reg) at_60);
        let there = |more: u64| {
            let word: u64;
            asm!("mov {}, qword ptr [{}]", out(reg) word, in(reg) at_30 + more);
            word
        };
        let begins = at_30 != 0 && there(0x30) == at_30 && there(0x60) == at_60;

        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        line(out, b"rsp modulo 16: ", (sp % 16) as u32);
        line(out, b"direction flag: ", (flags >> 10) as u32 & 1);
        line(out, b"x87 control word: ", x87.into());
        line(out, b"mxcsr: ", mxcsr);
        line(out, b"gs:30 is where gs begins: ", begins.into());
        ExitProcess(0)
    }
}
unsafe fn line(out: HANDLE, name: &[u8], value: u32) {
    let mut digits = *b"00000000\r\n";
    for (n, digit) in digits.iter_mut().take(8).enumerate() {
        let half = (value >> (28 - 4 * n)) as u8 & 15;
        *digit = half + if half < 10 { b'0' } else { b'a' - 10 };
    }
    write(out, name);
    write(out, &digits)
}
unsafe fn write(out: HANDLE, bytes: &[u8]) {
    let mut written = 0;
    WriteFile(
        out,
        bytes.as_ptr(),
        bytes.len() as u32,
        &mut written,
        null_mut(),
    );
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

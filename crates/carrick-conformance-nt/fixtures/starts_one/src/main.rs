//! Starts one other file, waits for it, and ends with its code. A call that fails is a code too: the error, and above it [`NOT_STARTED`].
//!
//! Its own line says what the call gets. Behind the program's name come a name, a line and a folder, with `|` between them, and one that is empty isn't given: `s.exe one.exe|one.exe x|C:\sub`. A number
//! and a `~` before all that: it goes so many KiB down its own stack, and ends with [`CAME_BACK`]. Nobody is started then.
//!
//! A `?` before the name: the new program takes no step, and the code is how many KiB it has cost.
//!
//! A `=` before the name: nobody is started. The bytes of the first file go into the second one, which is made for that or emptied first, and it ends with [`COPIED`]. With a `+` it does the same and
//! then starts the second file. The third field is the line then. The new program takes its first step after the call is back: until then this one has the file open, and the other one couldn't write to it.
//!
//! It asks Windows nothing that `other_files` hasn't asked.
#![no_std]
#![no_main]

use core::{
    hint::black_box,
    mem::zeroed,
    panic::PanicInfo,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, CREATE_ALWAYS, FILE_SHARE_READ, OPEN_EXISTING,
    },
    System::{
        Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
        Environment::GetCommandLineW,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            CreateProcessW, ExitProcess, TerminateProcess, CREATE_SUSPENDED, GetExitCodeProcess, ResumeThread, WaitForSingleObject, INFINITE,
            PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
        },
    },
};

const NOT_STARTED: u32 = 0x4000_0000;
const CAME_BACK: u32 = 0x33;
const COPIED: u32 = 0x44;
/// As long as a line may be here, with the zeros that it gets.
const LONG: usize = 1024;
static mut SAID: [u16; LONG] = [0; LONG];

/// Goes down by about a page at a time.
#[inline(never)]
fn goes_down(pages: u32) -> u8 {
    let page = black_box([1u8; 4000]);
    if pages == 0 {
        return page[0];
    }
    goes_down(pages - 1).wrapping_add(black_box(&page)[1])
}
/// How much of the machine's memory is free, in KiB.
unsafe fn free() -> u32 {
    let mut its: MEMORYSTATUSEX = zeroed();
    its.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    GlobalMemoryStatusEx(&mut its);
    (its.ullAvailPhys / 1024) as u32
}
/// What becomes of the new program.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    Runs,
    /// Only after the call that has started it is back.
    RunsLater,
    /// It takes no step, and the code is what it has cost.
    Goes,
}
unsafe fn starts(name: *const u16, line: *mut u16, folder: *const u16, then: Then) -> u32 {
    let mut how: STARTUPINFOW = zeroed();
    how.cb = size_of::<STARTUPINFOW>() as u32;
    how.dwFlags = STARTF_USESTDHANDLES;
    how.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    how.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
    how.hStdError = GetStdHandle(STD_ERROR_HANDLE);
    let mut its: PROCESS_INFORMATION = zeroed();
    let before = free();
    let flags = if then == Then::Runs { 0 } else { CREATE_SUSPENDED };
    if CreateProcessW(name, line, null(), null(), 1, flags, null(), folder, &how, &mut its) == 0 {
        return NOT_STARTED | GetLastError();
    }
    if then == Then::Goes {
        let after = free();
        TerminateProcess(its.hProcess, 1);
        WaitForSingleObject(its.hProcess, INFINITE);
        return before.saturating_sub(after);
    }
    if then == Then::RunsLater && ResumeThread(its.hThread) != 1 {
        return NOT_STARTED | GetLastError();
    }
    let mut code = 0;
    if WaitForSingleObject(its.hProcess, INFINITE) != 0 || GetExitCodeProcess(its.hProcess, &mut code) == 0 {
        return NOT_STARTED;
    }
    code
}
/// The error, if one of the calls fails.
unsafe fn copies(from: *const u16, to: *const u16) -> Result<(), u32> {
    const LONG: usize = 2048;
    let opens = |name, rights, how| {
        let its = CreateFileW(name, rights, FILE_SHARE_READ, null(), how, 0, null_mut());
        if its == INVALID_HANDLE_VALUE {
            Err(NOT_STARTED | GetLastError())
        } else {
            Ok(its)
        }
    };
    let from = opens(from, GENERIC_READ, OPEN_EXISTING)?;
    let to = opens(to, GENERIC_WRITE, CREATE_ALWAYS)?;
    let mut bytes = [0u8; LONG];
    loop {
        let (mut has, mut done) = (0, 0);
        if ReadFile(from, bytes.as_mut_ptr(), LONG as u32, &mut has, null_mut()) == 0 {
            return Err(NOT_STARTED | GetLastError());
        }
        if has == 0 {
            break;
        }
        if WriteFile(to, bytes.as_ptr(), has, &mut done, null_mut()) == 0 || done != has {
            return Err(NOT_STARTED | GetLastError());
        }
    }
    // Whoever still has it open to write can't start it.
    CloseHandle(from);
    CloseHandle(to);
    Ok(())
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    // SAFETY: the line ends with a zero, and this is the only thread.
    unsafe {
        let mut from = GetCommandLineW();
        while *from != 0 && *from != u16::from(b' ') {
            from = from.add(1)
        }
        if *from != 0 {
            from = from.add(1)
        }
        let before = *from;
        let is = |letter: u8| before == u16::from(letter);
        let (only_looks, only_copies, copies_first) = (is(b'?'), is(b'='), is(b'+'));
        if only_looks || only_copies || copies_first {
            from = from.add(1)
        }
        let said = &raw mut SAID as *mut u16;
        let mut fields = [said; 3];
        let (mut nth, mut at, mut number) = (0, 0, 0u32);
        let mut is_number = true;
        while *from != 0 && at + 1 < LONG {
            let unit = *from;
            from = from.add(1);
            if unit == u16::from(b'~') && is_number {
                goes_down(number / 4);
                ExitProcess(CAME_BACK)
            }
            is_number &= (48..58).contains(&unit);
            number = number.wrapping_mul(10).wrapping_add(u32::from(unit).wrapping_sub(48));
            if unit == u16::from(b'|') && nth < 2 {
                // The zero is there already.
                nth += 1;
                at += 1;
                fields[nth] = said.add(at);
                continue;
            }
            *said.add(at) = unit;
            at += 1
        }
        // A field that isn't said isn't empty by chance.
        while nth < 2 {
            nth += 1;
            fields[nth] = said.add(LONG - 1)
        }
        let [name, line, folder] = fields.map(|its| if *its == 0 { null::<u16>() } else { its });
        if only_copies || copies_first {
            ExitProcess(match copies(name, line) {
                Err(why) => why,
                Ok(()) if only_copies => COPIED,
                Ok(()) => starts(line, folder.cast_mut(), null(), Then::RunsLater),
            })
        }
        let then = if only_looks { Then::Goes } else { Then::Runs };
        ExitProcess(starts(name, line.cast_mut(), folder, then))
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}

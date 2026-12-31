//! Clean-room x86_64 Windows console fixture asking what a new program finds of the `STARTUPINFOW` that it was started with, and above all of the block in
//! `lpReserved2` and `cbReserved2`.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Who needs it: libuv (`src/win/process.c` and `src/win/process-stdio.c`, MIT licence). It gives each child its open files in this block, and the child's C
//! runtime takes them out again. Here the block has bytes that mean nothing to anybody, so an answer shows what Windows itself does with them.
//!
//! It starts itself. The new program writes its lines to a copy of the standard output, whose number is behind its name, and whoever has started it waits until
//! it has ended. So the lines have one order. Where no handle goes along, the exit code has the answer.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is right.

#![no_std]
#![no_main]

use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualProtect, MEM_COMMIT, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, ExitProcess, GetCurrentProcess, GetExitCodeProcess, GetStartupInfoW,
    WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
    STARTF_USESTDHANDLES, STARTUPINFOW,
};

/// One line of text, written with one call.
struct Line {
    bytes: [u8; 512],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for &byte in text.as_bytes() {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        Ok(())
    }
}
/// Where the lines go. There is one thread in each program.
static mut OUTPUT: HANDLE = null_mut();
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 512], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(OUTPUT, line.bytes.as_ptr(), line.len as u32, &mut written, null_mut());
    }};
}
/// No call leaves this there by itself.
const BEFORE: u32 = 777;
/// Only if something is wrong. Each wait here ends much sooner.
const TOO_LONG: u32 = 20_000;
/// The longest block that there can be.
const LONGEST: usize = u16::MAX as usize;
const PAGE: usize = 4096;
/// How many bytes libuv gives to a child with four files.
const FOUR_FILES: u16 = 40;

/// What a new program does.
#[derive(Clone, Copy, PartialEq)]
enum Task {
    /// It says what it finds.
    Tells = 1,
    /// The exit code says whether there are 40 bytes, and the right ones.
    Counts = 2,
    /// It says what it finds, and starts another one without a block that does the same.
    HandsOn = 3,
    /// It starts one with a block whose second half isn't there.
    HalfABlock = 4,
    /// It starts one with a block that lies nowhere.
    NoBlock = 5,
    /// It says whether what it writes into the block is there at the next call.
    Writes = 6,
}
/// The byte at each place of a block. The first four aren't a likely number of files.
fn byte(at: usize) -> u8 {
    (at * 7 + 0xe5 + at / 256) as u8
}
static mut BLOCK: [u8; LONGEST] = [0; LONGEST];
unsafe fn block() -> *mut u8 {
    (&raw mut BLOCK).cast()
}

/// `text` as Windows wants it, with a 0 behind it.
fn wide<const N: usize>(text: &[u8]) -> [u16; N] {
    let mut its = [0; N];
    for (to, from) in its[..N - 1].iter_mut().zip(text) {
        *to = u16::from(*from)
    }
    its
}
unsafe fn same_text(one: *const u16, other: *const u16) -> bool {
    if one.is_null() || other.is_null() {
        return one == other;
    }
    let mut at = 0;
    while *one.add(at) == *other.add(at) {
        if *one.add(at) == 0 {
            return true;
        }
        at += 1
    }
    false
}
fn yes(its: bool) -> &'static str {
    if its {
        "yes"
    } else {
        "no"
    }
}
unsafe fn my_name() -> [u16; 320] {
    let mut path = [0u16; 320];
    GetModuleFileNameW(null_mut(), path.as_mut_ptr(), 319);
    path
}

/// Starts this program with this task, and gives back its exit code, or the error if it doesn't start.
#[inline(never)]
unsafe fn starts(task: Task, how: &mut STARTUPINFOW, inherits: bool) -> Result<u32, u32> {
    let path = my_name();
    let mut text = Line {
        bytes: [0; 512],
        len: 0,
    };
    let _ = write!(text, "x {} {}", task as u32, OUTPUT as usize);
    let mut line: [u16; 64] = wide(&text.bytes[..text.len]);
    how.cb = size_of::<STARTUPINFOW>() as u32;
    let mut child: PROCESS_INFORMATION = zeroed();
    SetLastError(BEFORE);
    let started = CreateProcessW(
        path.as_ptr(),
        line.as_mut_ptr(),
        null(),
        null(),
        inherits.into(),
        CREATE_UNICODE_ENVIRONMENT,
        null(),
        null(),
        how,
        &mut child,
    );
    if started == 0 {
        return Err(GetLastError());
    }
    let mut code = BEFORE;
    WaitForSingleObject(child.hProcess, TOO_LONG);
    GetExitCodeProcess(child.hProcess, &mut code);
    CloseHandle(child.hThread);
    CloseHandle(child.hProcess);
    Ok(code)
}
#[inline(never)]
unsafe fn runs(question: &str, task: Task, how: &mut STARTUPINFOW, inherits: bool) {
    say!("{}:", question);
    match starts(task, how, inherits) {
        Ok(code) => say!("  it ends with {:#x}", code),
        Err(error) => say!("  it doesn't start, error {}", error),
    }
}
unsafe fn with(bytes: *mut u8, len: u16) -> STARTUPINFOW {
    let mut how: STARTUPINFOW = zeroed();
    how.lpReserved2 = bytes;
    how.cbReserved2 = len;
    how
}

unsafe fn found() -> STARTUPINFOW {
    let mut its: STARTUPINFOW = zeroed();
    GetStartupInfoW(&mut its);
    its
}
/// How many bytes from the start are the right ones.
unsafe fn right(its: &STARTUPINFOW) -> usize {
    if its.lpReserved2.is_null() {
        return 0;
    }
    (0..usize::from(its.cbReserved2))
        .take_while(|at| its.lpReserved2.add(*at).read_volatile() == byte(*at))
        .count()
}
#[inline(never)]
unsafe fn tells() {
    let its = found();
    say!(
        "  block: {} bytes, null {}, right {}, at a multiple of 8 {}, at the same place again {}",
        its.cbReserved2,
        yes(its.lpReserved2.is_null()),
        right(&its),
        yes(its.lpReserved2 as usize % 8 == 0),
        yes(found().lpReserved2 == its.lpReserved2)
    );
    say!(
        "  size {} flags {:#x} show {} place {} {} size {} {} letters {} {} colours {:#x}",
        its.cb,
        its.dwFlags,
        its.wShowWindow,
        its.dwX,
        its.dwY,
        its.dwXSize,
        its.dwYSize,
        its.dwXCountChars,
        its.dwYCountChars,
        its.dwFillAttribute
    );
}
#[inline(never)]
unsafe fn tells_texts() {
    let its = found();
    let (title, reserved) = (wide::<16>(b"a title"), wide::<16>(b"a word"));
    let empty = |text: *const u16| yes(!text.is_null() && *text == 0);
    say!(
        "  title: null {}, empty {}, the one that was given {}, the program's file {}",
        yes(its.lpTitle.is_null()),
        empty(its.lpTitle),
        yes(same_text(its.lpTitle, title.as_ptr())),
        yes(same_text(its.lpTitle, my_name().as_ptr()))
    );
    say!(
        "  reserved: null {}, empty {}, the one that was given {}",
        yes(its.lpReserved.is_null()),
        empty(its.lpReserved),
        yes(same_text(its.lpReserved, reserved.as_ptr()))
    );
    let standard = [
        (its.hStdInput, STD_INPUT_HANDLE),
        (its.hStdOutput, STD_OUTPUT_HANDLE),
        (its.hStdError, STD_ERROR_HANDLE),
    ]
    .map(|(told, which)| yes(told == GetStdHandle(which)));
    say!(
        "  the three handles are those of GetStdHandle: {} {} {}",
        standard[0],
        standard[1],
        standard[2]
    );
}
#[inline(never)]
unsafe fn writes() {
    let its = found();
    if its.cbReserved2 == 0 || its.lpReserved2.is_null() {
        say!("  there is no block");
        return;
    }
    its.lpReserved2.write_volatile(0x11);
    let again = found();
    say!(
        "  after a write the next call has it: {}",
        yes(again.lpReserved2.read_volatile() == 0x11)
    );
}
/// The new program.
unsafe fn works(task: u32) -> u32 {
    if task == Task::Tells as u32 {
        tells();
        tells_texts();
    } else if task == Task::Counts as u32 {
        let its = found();
        return u32::from(its.cbReserved2) << 8 | u32::from(right(&its) == FOUR_FILES.into());
    } else if task == Task::HandsOn as u32 {
        tells();
        runs(
            " and one that it starts without a block",
            Task::Tells,
            &mut zeroed(),
            true,
        )
    } else if task == Task::HalfABlock as u32 {
        let pages = VirtualAlloc(null(), 2 * PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        let mut old = 0;
        if pages.is_null()
            || VirtualProtect(
                pages.cast::<u8>().add(PAGE).cast(),
                PAGE,
                PAGE_NOACCESS,
                &mut old,
            ) == 0
        {
            return 9;
        }
        let start = pages.cast::<u8>().add(PAGE - usize::from(FOUR_FILES) / 2);
        for at in 0..usize::from(FOUR_FILES) / 2 {
            start.add(at).write(byte(at))
        }
        runs(" its call", Task::Tells, &mut with(start, FOUR_FILES), true)
    } else if task == Task::NoBlock as u32 {
        // The first 64 KiB of a program are never there.
        runs(
            " its call",
            Task::Tells,
            &mut with(PAGE as *mut u8, FOUR_FILES),
            true,
        )
    } else if task == Task::Writes as u32 {
        writes()
    } else {
        return 9;
    }
    0
}

/// The numbers behind the program's name: the task, and where the lines go. `None` if there are none.
unsafe fn numbers() -> Option<[usize; 2]> {
    let mut at = GetCommandLineW();
    while *at != 0 && *at != b' ' as u16 {
        at = at.add(1)
    }
    let mut all = [0; 2];
    for its in &mut all {
        if *at != b' ' as u16 {
            return None;
        }
        at = at.add(1);
        while let Some(digit) = (*at).checked_sub(b'0' as u16).filter(|its| *its < 10) {
            *its = *its * 10 + usize::from(digit);
            at = at.add(1)
        }
    }
    Some(all)
}

#[inline(never)]
unsafe fn blocks() {
    for (question, len) in [
        ("a block of 40 bytes", FOUR_FILES),
        ("of 1", 1),
        ("of 2", 2),
        ("of 3", 3),
        ("of 4", 4),
        ("of 5", 5),
        ("of 4,096", 4096),
        ("of 32,768", 32_768),
        ("of 65,535", u16::MAX),
        ("a block without a length", 0),
    ] {
        runs(question, Task::Tells, &mut with(block(), len), true)
    }
    runs(
        "a length without a block",
        Task::Tells,
        &mut with(null_mut(), FOUR_FILES),
        true,
    );
    runs(
        "a block of 40 bytes, and no handle goes along",
        Task::Counts,
        &mut with(block(), FOUR_FILES),
        false,
    );
    runs(
        "a program that has a block and starts another",
        Task::HandsOn,
        &mut with(block(), FOUR_FILES),
        true,
    );
    runs(
        "a program that writes into its block",
        Task::Writes,
        &mut with(block(), FOUR_FILES),
        true,
    );
    runs(
        "somebody gives a block whose second half isn't there",
        Task::HalfABlock,
        &mut zeroed(),
        true,
    );
    runs(
        "somebody gives a block that lies nowhere",
        Task::NoBlock,
        &mut zeroed(),
        true,
    );
}
/// The rest of the structure, with something in every field that is a number.
unsafe fn numbered(flags: u32) -> STARTUPINFOW {
    let mut how: STARTUPINFOW = zeroed();
    how.dwFlags = flags;
    how.wShowWindow = 10;
    (how.dwX, how.dwY) = (11, 12);
    (how.dwXSize, how.dwYSize) = (640, 480);
    (how.dwXCountChars, how.dwYCountChars) = (81, 301);
    how.dwFillAttribute = 7;
    how
}
#[inline(never)]
unsafe fn others() {
    let standard =
        [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| GetStdHandle(which));
    for (question, flags) in [
        ("numbers in every field, and no flag", 0),
        ("with the flag for the window", STARTF_USESHOWWINDOW),
        ("with the flag for the handles", STARTF_USESTDHANDLES),
        (
            "with both, as libuv does it",
            STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES,
        ),
        // The size, the place, the letters and the colours.
        ("with those for the other fields", 0x1e),
        ("with a flag that nobody knows", 0x4000_0000),
    ] {
        let mut how = numbered(flags);
        if flags & STARTF_USESTDHANDLES != 0 {
            [how.hStdInput, how.hStdOutput, how.hStdError] = standard
        }
        runs(question, Task::Tells, &mut how, true)
    }
    let mut hidden: STARTUPINFOW = zeroed();
    hidden.dwFlags = STARTF_USESHOWWINDOW;
    runs("a window that is hidden", Task::Tells, &mut hidden, true);
    let mut text = wide::<16>(b"a title");
    let mut how: STARTUPINFOW = zeroed();
    how.lpTitle = text.as_mut_ptr();
    runs("a title", Task::Tells, &mut how, true);
    let mut text = wide::<16>(b"a word");
    let mut how: STARTUPINFOW = zeroed();
    how.lpReserved = text.as_mut_ptr();
    runs("a word in lpReserved", Task::Tells, &mut how, true);
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if let Some([task, output]) = numbers() {
            OUTPUT = output as HANDLE;
            ExitProcess(works(task as u32))
        }
        let me = GetCurrentProcess();
        let mine = GetStdHandle(STD_OUTPUT_HANDLE);
        if DuplicateHandle(me, mine, me, &raw mut OUTPUT, 0, 1, DUPLICATE_SAME_ACCESS) == 0 {
            ExitProcess(9)
        }
        for at in 0..LONGEST {
            block().add(at).write(byte(at))
        }
        blocks();
        others();
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

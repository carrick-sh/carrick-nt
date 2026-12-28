//! Clean-room x86_64 Windows console fixture asking what follows after something has gone wrong: where a file's next read begins after one
//! that had no place for its bytes, how a program ends if the thread that ends it leaves in the middle, and what happens if a block of the heap
//! is given back twice.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//! - "PE Format", "The .tls Section", describes the function that hears of the program's end.
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right.
//!
//! Without a word it reads files. It works in a folder of its own, below the folder for temporary files, and takes that away again. With the
//! word `leaves` a function of its file calls `ExitThread` while `ExitProcess` runs, and with `stays` another thread is there too. With `twice`
//! it gives a block back twice. How it ends then is the answer.

#![no_std]
#![no_main]

use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, GENERIC_READ,
    GENERIC_WRITE, HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, CreateFileW, DeleteFileW, GetTempPathW, ReadFile, RemoveDirectoryW,
    SetFilePointerEx, WriteFile, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_CURRENT, FILE_SHARE_READ,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCommandLineW, SetCurrentDirectoryW};
use windows_sys::Win32::System::Memory::{
    GetProcessHeap, HeapAlloc, HeapFree, VirtualAlloc, VirtualProtect, MEM_COMMIT, MEM_RESERVE,
    PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, SetEvent,
    WaitForSingleObject, INFINITE,
};

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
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
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.bytes.as_ptr(),
            line.len as u32,
            &mut written,
            null_mut(),
        );
    }};
}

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
#[link_section = ".data"]
static mut FIRST: [u8; 8] = [1; 8];
static INDEX: AtomicU32 = AtomicU32::new(0);
static CALLBACKS: [Option<Callback>; 2] = [Some(hears), None];
/// The linker looks for this name.
#[no_mangle]
#[used]
static _tls_used: Directory = Directory {
    begins: (&raw const FIRST).cast(),
    ends: unsafe { (&raw const FIRST).cast::<u8>().add(8) },
    index: &INDEX,
    callbacks: &CALLBACKS,
    zeros: 0,
    kind: 0,
};
/// Not 0 if the function leaves when the program ends.
static LEAVES: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn hears(_: *mut c_void, reason: u32, _: *mut c_void) {
    // Whether it hears of the thread's end after that isn't the same in each run, so nobody asks.
    if reason == 0 && LEAVES.swap(2, SeqCst) == 1 {
        say!("  the function hears that the program ends");
        ExitThread(7)
    }
}
unsafe extern "system" fn waits(event: *mut c_void) -> u32 {
    SetEvent(event);
    WaitForSingleObject(CreateEventW(null(), 1, 0, null()), INFINITE);
    0
}

/// No call leaves this there by itself.
const BEFORE: u32 = 777;
const PAGE: usize = 4096;
const FILE: *const u16 = w!("numbers");
/// Each four bytes of the file say where they are.
const LEN: usize = 5 * PAGE;

unsafe fn reads(question: &str, file: HANDLE, to: *mut u8, len: usize) {
    let mut count = 99;
    SetLastError(BEFORE);
    let done = ReadFile(file, to, len as u32, &mut count, null_mut());
    let error = GetLastError();
    let mut place = -99i64;
    SetFilePointerEx(file, 0, &mut place, FILE_CURRENT);
    say!(
        "{}: {} error {} count {}, and the next one begins at {}",
        question,
        done,
        error,
        count,
        place
    );
}
unsafe fn questions() {
    let file = CreateFileW(
        FILE,
        GENERIC_WRITE,
        0,
        null(),
        CREATE_NEW,
        FILE_ATTRIBUTE_NORMAL,
        null_mut(),
    );
    for nth in 0..(LEN / 4) as u32 {
        let mut count = 0;
        WriteFile(file, (&raw const nth).cast(), 4, &mut count, null_mut());
    }
    CloseHandle(file);

    let open = || {
        CreateFileW(
            FILE,
            GENERIC_READ,
            FILE_SHARE_READ,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            null_mut(),
        )
    };
    let file = open();
    // Three pages. Nobody may touch the second one, and the third one can only be read.
    let room = VirtualAlloc(null(), 3 * PAGE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) as *mut u8;
    let mut old = 0;
    VirtualProtect(room.add(PAGE).cast(), PAGE, PAGE_NOACCESS, &mut old);
    VirtualProtect(room.add(2 * PAGE).cast(), PAGE, PAGE_READONLY, &mut old);
    reads("8 bytes", file, room, 8);
    reads("8 to nowhere", file, null_mut(), 8);
    reads("8 to where nobody may write", file, room.add(PAGE), 8);
    reads("8 to where one can only read", file, room.add(2 * PAGE), 8);
    reads("8, and only 4 have a place", file, room.add(PAGE - 4), 8);
    reads("two pages, and one has a place", file, room, 2 * PAGE);
    reads("no bytes to nowhere", file, null_mut(), 0);
    VirtualProtect(
        room.add(PAGE).cast(),
        PAGE,
        PAGE_READWRITE | PAGE_GUARD,
        &mut old,
    );
    reads("two pages, and the second is a guard", file, room, 2 * PAGE);
    reads("the same again", file, room, 2 * PAGE);
    reads("8 after that", file, room, 8);
    say!("  they are number {}", *room.cast::<u32>());

    let second = open();
    reads("another handle of its own", second, room, 4);
    let mut copy = null_mut();
    let me = GetCurrentProcess();
    DuplicateHandle(me, second, me, &mut copy, 0, 0, DUPLICATE_SAME_ACCESS);
    reads("a copy of that one", copy, room, 4);
    reads("that one again", second, room, 4);
    CloseHandle(second);
    reads("the copy, without the first", copy, room, 4);
    CloseHandle(copy);

    SetFilePointerEx(file, (LEN - 4) as i64, null_mut(), 0);
    reads(
        "8, and 4 are left, and only they have a place",
        file,
        room.add(2 * PAGE - 4),
        8,
    );
    SetFilePointerEx(file, LEN as i64, null_mut(), 0);
    reads("at the end, to nowhere", file, null_mut(), 8);
    CloseHandle(file);
}
/// The first letters of the program's one word, or 0.
unsafe fn word() -> [u16; 2] {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return [*line.add(at + 1), *line.add(at + 2)];
        }
        at += 1
    }
    [0; 2]
}
#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        let word = word().map(|letter| letter as u8);
        if &word == b"tw" {
            let heap = GetProcessHeap();
            let its = HeapAlloc(heap, 0, 100);
            say!("a block is given back: {}", HeapFree(heap, 0, its));
            let done = HeapFree(heap, 0, its);
            say!("once more: {}", done);
            ExitProcess(6)
        }
        if &word == b"le" || &word == b"st" {
            if &word == b"st" {
                let event = CreateEventW(null(), 1, 0, null());
                CloseHandle(CreateThread(null(), 0, Some(waits), event, 0, null_mut()));
                WaitForSingleObject(event, INFINITE);
            }
            say!("the program ends with 5, and its function ends the thread with 7");
            LEAVES.store(1, SeqCst);
            ExitProcess(5)
        }
        let mut path = [0u16; 512];
        let len = GetTempPathW(400, path.as_mut_ptr()) as usize;
        for (to, from) in path[len..].iter_mut().zip(b"carrick_what_follows") {
            *to = u16::from(*from)
        }
        CreateDirectoryW(path.as_ptr(), null());
        if SetCurrentDirectoryW(path.as_ptr()) == 0 {
            ExitProcess(2)
        }
        questions();
        DeleteFileW(FILE);
        SetCurrentDirectoryW(w!("C:\\"));
        let done = RemoveDirectoryW(path.as_ptr());
        say!("the folder goes: {}", done);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

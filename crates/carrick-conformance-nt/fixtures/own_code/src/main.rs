//! Clean-room x86_64 Windows console fixture asking about code that a program has written itself while it ran, and has told Windows about, as V8 does: which tables of functions
//! Windows takes, who is found in them, and what happens when a stack is walked, an exception is raised or a frame is left while such code is in the middle.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature. The two for tables are looked up by their names, as V8 does it.
//!
//! The code has one function over all of its pages, with the prologue `push rbp` and `mov rbp, rsp`, and a handler. That is what V8 says of its own code
//! (`deps/v8/src/diagnostics/unwinding-info-win64.cc` in Node v26.15.1, BSD licence).
//!
//! Each line of output is `question: answer`. The program says what it saw and never whether that is
//! right. It has one thread.
//!
//! With a word it asks one more thing, and that may end the program. `gone`: the memory goes back while the table is still there. `three`: a table with three functions. `short`: a range
//! that ends before its function does. All others are a second table that is odd: `empty` has a range without a byte, `within` such a one in the middle of the first table, `backwards` one
//! that ends before it begins, `odd` one that begins at an odd address, `many` has more functions than it may ever have, and `none` may never have one.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::mem::{size_of, transmute};
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::core::{s, w};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RaiseException, RtlLookupFunctionEntry, RtlUnwindEx, CONTEXT,
    DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD, IMAGE_RUNTIME_FUNCTION_ENTRY,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualFree};
use windows_sys::Win32::System::Threading::ExitProcess;

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for byte in text.bytes() {
            *self.bytes.get_mut(self.len).ok_or(core::fmt::Error)? = byte;
            self.len += 1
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
global_asm!(
    // It calls its first argument with its second one, and takes every exception.
    ".globl below",
    ".seh_proc below",
    "below:",
    "push rbx",
    ".seh_pushreg rbx",
    "push rbp",
    ".seh_pushreg rbp",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "mov ebx, 0x101",
    "mov ebp, 0x102",
    "mov rax, rcx",
    "mov rcx, rdx",
    "call rax",
    "mov eax, 0",
    "jmp 3f",
    ".globl lands_here",
    "lands_here:",
    "mov eax, 1",
    "3:",
    "mov dword ptr [rip + WHERE], eax",
    "mov dword ptr [rip + FOUND], ebx",
    "mov dword ptr [rip + FOUND + 4], ebp",
    "add rsp, 0x28",
    "pop rbp",
    "pop rbx",
    "ret",
    ".globl below_ends",
    "below_ends:",
    ".seh_handler below_hears, @except, @unwind",
    ".seh_handlerdata",
    ".long 0",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn below(code: usize, calls: usize);
    fn lands_here();
    fn below_ends();
}
/// Where it went on, and what it had in its registers there.
#[no_mangle]
static WHERE: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static FOUND: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

const PAGE: usize = 4096;
/// Where the code lies.
static BASE: AtomicUsize = AtomicUsize::new(0);
/// In its first page there are the list of its functions, what is said of the one, and a way to the handler.
const LIST: usize = 0x40;
const SAID: usize = 0x80;
const WAY: usize = 0xc0;
/// It has two entrances. The first one calls what it's told, and comes back here.
const CALLS: usize = 0x1000;
const COMES_BACK: usize = CALLS + 10;
/// The second one has an instruction that nobody can run, here.
const FAILS: usize = 0x1040;
const FAILS_AT: usize = FAILS + 8;
const PAGES: usize = 16;
/// `EXCEPTION_UNWINDING` and `EXCEPTION_EXIT_UNWIND`.
const LEFT: u32 = 2 | 4;
/// What one of its functions raises.
const RAISED: u32 = 0xe000_0001;

/// `PAGE_READWRITE` and `PAGE_EXECUTE_READWRITE`.
const WRITE: u32 = 4;
const RUN: u32 = 0x40;
/// `MEM_COMMIT` and `MEM_RESERVE`, and `MEM_RELEASE`.
const NEW: u32 = 0x3000;
const RELEASE: u32 = 0x8000;

type Adds = unsafe extern "system" fn(
    *mut *mut c_void,
    *const IMAGE_RUNTIME_FUNCTION_ENTRY,
    u32,
    u32,
    usize,
    usize,
) -> u32;
type Captures = unsafe extern "system" fn(u32, u32, *mut *mut c_void, *mut u32) -> u16;
type Deletes = unsafe extern "system" fn(*mut c_void);

unsafe fn writes(at: usize, bytes: &[u8]) {
    for (nth, byte) in bytes.iter().enumerate() {
        ((at + nth) as *mut u8).write_volatile(*byte)
    }
}
/// Its pages, with all that belongs to the code.
unsafe fn makes_code() -> usize {
    let at = VirtualAlloc(null(), PAGES * PAGE, NEW, RUN) as usize;
    if at == 0 {
        say!("no memory for code");
        ExitProcess(2)
    }
    BASE.store(at, SeqCst);
    // One function from the first byte to the end of the fourth page.
    let list = (at + LIST) as *mut IMAGE_RUNTIME_FUNCTION_ENTRY;
    (*list).BeginAddress = 0;
    (*list).EndAddress = (4 * PAGE) as u32;
    (*list).Anonymous.UnwindInfoAddress = SAID as u32;
    // Version 1 with a handler for exceptions only, 4 bytes of prologue, 2 codes, `rbp` is the frame. Then: `mov rbp, rsp` ends behind byte 4, `push rbp` behind byte 1.
    writes(at + SAID, &[1 | 1 << 3, 4, 2, 5, 4, 3, 1, 5 << 4]);
    writes(at + SAID + 8, &(WAY as u32).to_le_bytes());
    // `mov rax, handler` and `jmp rax`.
    writes(at + WAY, &[0x48, 0xb8]);
    writes(
        at + WAY + 2,
        &(code_hears as *const () as usize).to_le_bytes(),
    );
    writes(at + WAY + 10, &[0xff, 0xe0]);
    // `push rbp`, `mov rbp, rsp` and `sub rsp, 32`.
    let begins = [0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x20];
    // `mov rsp, rbp`, `pop rbp` and `ret`.
    let ends = [0x48, 0x89, 0xec, 0x5d, 0xc3];
    writes(at + CALLS, &begins);
    writes(at + CALLS + 8, &[0xff, 0xd1]);
    writes(at + COMES_BACK, &ends);
    writes(at + FAILS, &begins);
    writes(at + FAILS_AT, &[0x0f, 0x0b]);
    writes(at + FAILS_AT + 2, &ends);
    at
}

unsafe extern "system" fn vectored(its: *mut EXCEPTION_POINTERS) -> i32 {
    let its = &*(*its).ExceptionRecord;
    let far = (its.ExceptionAddress as usize).wrapping_sub(BASE.load(SeqCst));
    let code = its.ExceptionCode as u32;
    if far < PAGES * PAGE {
        say!("  exception {code:#x} at {far:#x} of its code")
    } else {
        say!("  exception {code:#x} somewhere else")
    }
    if code == 0xc000_0005 {
        ExitProcess(5)
    }
    // "EXCEPTION_CONTINUE_SEARCH".
    0
}
/// The handler of the code that the program has written.
unsafe extern "system" fn code_hears(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let base = BASE.load(SeqCst);
    let told = &*told;
    say!(
        "  the code hears {:#x} flags {:#x}, at {:#x}",
        (*record).ExceptionCode as u32,
        (*record).ExceptionFlags,
        told.ControlPc as usize - base
    );
    say!(
        "    it begins where it does {}, the entry {}, the handler {:#x}, its data {:#x}",
        told.ImageBase as usize == base,
        told.FunctionEntry as usize == base + LIST,
        (told.LanguageHandler.map_or(0, |its| its as usize)).wrapping_sub(base),
        (told.HandlerData as usize).wrapping_sub(base)
    );
    say!(
        "    who called it has its stack {:#x} above the frame, and rbp {:#x}",
        (*told.ContextRecord).Rsp as usize - frame as usize,
        (*told.ContextRecord).Rbp
    );
    // "ExceptionContinueSearch".
    1
}
#[no_mangle]
unsafe extern "system" fn below_hears(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    told: *mut DISPATCHER_CONTEXT,
) -> u32 {
    let flags = (*record).ExceptionFlags;
    let code = (*record).ExceptionCode as u32;
    say!("  the one below hears {code:#x} flags {flags:#x}");
    if flags & LEFT == 0 {
        RtlUnwindEx(
            frame,
            lands_here as *const c_void,
            record,
            null(),
            (*told).ContextRecord,
            (*told).HistoryTable,
        );
        say!("  the unwinding came back")
    }
    1
}
unsafe fn runs(question: &str, entrance: usize, calls: usize) {
    say!("{question}");
    WHERE.store(9, SeqCst);
    below(BASE.load(SeqCst) + entrance, calls);
    say!(
        "  the one below goes on at place {}, with {:#x} and {:#x}",
        WHERE.load(SeqCst),
        FOUND[0].load(SeqCst),
        FOUND[1].load(SeqCst)
    );
}

unsafe extern "system" fn is_called() {
    say!("  it's called")
}
unsafe extern "system" fn raises() {
    RaiseException(RAISED, 0, 0, null())
}
/// It shows the way to itself, from the code on.
unsafe extern "system" fn walks() {
    let mut all = [null_mut(); 8];
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let Some(captures) = GetProcAddress(ntdll, s!("RtlCaptureStackBackTrace")) else {
        return say!("  nobody shows the way");
    };
    let captures = transmute::<unsafe extern "system" fn() -> isize, Captures>(captures);
    let count = captures(0, 8, all.as_mut_ptr(), null_mut());
    let base = BASE.load(SeqCst);
    let is_below =
        |at: usize| (below as *const () as usize..below_ends as *const () as usize).contains(&at);
    for nth in 1..3 {
        let at = all[nth] as usize;
        let far = at.wrapping_sub(base);
        if nth >= usize::from(count) {
            say!("  frame {nth}: none")
        } else if far < PAGES * PAGE {
            say!("  frame {nth}: {far:#x} of its code")
        } else {
            say!("  frame {nth}: the one below {}", is_below(at))
        }
    }
    say!("  more behind these: {}", count > 3);
}

struct Tables {
    adds: Adds,
    deletes: Deletes,
}
impl Tables {
    unsafe fn finds(&self, question: &str, at: usize) {
        let base = BASE.load(SeqCst);
        let mut its_base = 1u64;
        let its = RtlLookupFunctionEntry((base + at) as u64, &mut its_base, null_mut()) as usize;
        let which = |its: usize| -> isize {
            if its == 0 {
                -1
            } else {
                let far = its.wrapping_sub(base + LIST) as isize;
                far / size_of::<IMAGE_RUNTIME_FUNCTION_ENTRY>() as isize
            }
        };
        let begins = its_base as usize;
        if begins >= base && begins < base + PAGES * PAGE {
            say!(
                "  {question}: entry {}, and it begins at {:#x}",
                which(its),
                begins - base
            )
        } else {
            say!(
                "  {question}: entry {}, and it begins at {}",
                which(its),
                begins
            )
        }
    }
    unsafe fn adds(
        &self,
        question: &str,
        how_many: (u32, u32),
        from: usize,
        to: usize,
    ) -> *mut c_void {
        let base = BASE.load(SeqCst);
        let mut its = null_mut();
        let list = (base + LIST) as *const IMAGE_RUNTIME_FUNCTION_ENTRY;
        let (count, most) = how_many;
        let status = (self.adds)(&mut its, list, count, most, base + from, base + to);
        say!("{question}: {status:#x}, one is there {}", !its.is_null());
        its
    }
    /// The same, and it's gone again at once.
    unsafe fn tries(&self, question: &str, how_many: (u32, u32), from: usize, to: usize) {
        let its = self.adds(question, how_many, from, to);
        if !its.is_null() {
            (self.deletes)(its)
        }
    }
}
/// How many functions a table has, and how many it may ever have.
const ONE: (u32, u32) = (1, 1);
unsafe fn asks(word: Word) {
    let ntdll = GetModuleHandleW(w!("ntdll.dll"));
    let find = |name| GetProcAddress(ntdll, name);
    let (Some(adds), Some(deletes)) = (
        find(s!("RtlAddGrowableFunctionTable")),
        find(s!("RtlDeleteGrowableFunctionTable")),
    ) else {
        return say!("the functions aren't there");
    };
    let tables = Tables {
        adds: transmute::<unsafe extern "system" fn() -> isize, Adds>(adds),
        deletes: transmute::<unsafe extern "system" fn() -> isize, Deletes>(deletes),
    };
    let base = makes_code();
    AddVectoredExceptionHandler(1, Some(vectored));

    tables.finds("before there is a table", CALLS);
    let table = tables.adds("a table that can't grow", ONE, 0, 4 * PAGE);
    let odd = |question, how_many, from, to| tables.tries(question, how_many, from, to);
    match word {
        Word::No => {}
        Word::Gone => {
            VirtualFree(base as *mut c_void, 0, RELEASE);
            say!("its memory is gone");
            return tables.finds("where it was", CALLS);
        }
        Word::Three => return three(&tables, base, table),
        Word::Short => return short(&tables),
        Word::Empty => return odd("one without a byte", ONE, 12 * PAGE, 12 * PAGE),
        Word::Within => return odd("one without a byte, in its middle", ONE, PAGE, PAGE),
        Word::Backwards => {
            return odd(
                "one from the end to the beginning",
                ONE,
                13 * PAGE,
                12 * PAGE,
            )
        }
        Word::Odd => return odd("one with an odd beginning", ONE, 8 * PAGE + 1, 9 * PAGE),
        Word::Many => {
            return odd(
                "one with more functions than it may ever have",
                (2, 1),
                8 * PAGE,
                9 * PAGE,
            )
        }
        Word::Never => return odd("one that may never have one", (0, 0), 8 * PAGE, 9 * PAGE),
    }
    tables.finds("its first byte", 0);
    tables.finds("in the middle", CALLS);
    tables.finds("its last byte", 4 * PAGE - 1);
    tables.finds("right behind it", 4 * PAGE);

    runs("it calls somebody", CALLS, is_called as *const () as usize);
    runs(
        "whoever it calls looks around",
        CALLS,
        walks as *const () as usize,
    );
    runs(
        "whoever it calls raises an exception",
        CALLS,
        raises as *const () as usize,
    );
    runs("it fails itself", FAILS, 0);

    say!("more tables beside that one, each for a moment");
    tables.tries("  right behind it", ONE, 4 * PAGE, 8 * PAGE);
    tables.tries("  from its last byte on", ONE, 4 * PAGE - 1, 8 * PAGE);
    tables.tries("  in its middle", ONE, PAGE, 2 * PAGE);
    tables.tries("  the same once more", ONE, 0, 4 * PAGE);
    tables.tries("  all around it", ONE, 0, 8 * PAGE);
    if !table.is_null() {
        (tables.deletes)(table)
    }
    say!("the first one is gone");
    tables.finds("in the middle", CALLS);
    tables.tries("the same table once more", ONE, 0, 4 * PAGE);
    VirtualFree(base as *mut c_void, 0, RELEASE);
}
/// A range that ends before its function does.
unsafe fn short(tables: &Tables) {
    // Its function goes on for four pages, and the range has two.
    let short = tables.adds(
        "a table for two pages, and its function has four",
        ONE,
        8 * PAGE,
        10 * PAGE,
    );
    tables.finds("in its second page", 9 * PAGE);
    tables.finds("in the page behind that", 10 * PAGE);
    tables.finds("in the first table", CALLS);
    if !short.is_null() {
        (tables.deletes)(short)
    }
    tables.finds("in its second page, once it's gone", 9 * PAGE);
}
/// Three functions with gaps, in a table of their own.
unsafe fn three(tables: &Tables, base: usize, first: *mut c_void) {
    if !first.is_null() {
        (tables.deletes)(first)
    }
    // A list in the order of its addresses, with a gap.
    let list = (base + LIST) as *mut IMAGE_RUNTIME_FUNCTION_ENTRY;
    for (nth, begins) in [0x1000, 0x1100, 0x1200].into_iter().enumerate() {
        let its = list.add(nth);
        (*its).BeginAddress = begins;
        (*its).EndAddress = begins + 0x80;
        (*its).Anonymous.UnwindInfoAddress = SAID as u32;
    }
    let table = tables.adds("a table with three functions", (3, 3), 0, 4 * PAGE);
    tables.finds("in the first", 0x1010);
    tables.finds("between two", 0x1090);
    tables.finds("in the last", 0x1210);
    tables.finds("behind the last", 0x1280);
    if !table.is_null() {
        (tables.deletes)(table)
    }
}
/// What the program is asked for.
enum Word {
    No,
    Gone,
    Three,
    Short,
    Empty,
    Within,
    Backwards,
    Odd,
    Many,
    Never,
}
/// The program's word goes by its first letter.
unsafe fn word() -> Word {
    let line = GetCommandLineW();
    let mut at = 0;
    while *line.add(at) != 0 {
        if *line.add(at) == b' ' as u16 && *line.add(at + 1) > b' ' as u16 {
            return match *line.add(at + 1) as u8 {
                b'g' => Word::Gone,
                b't' => Word::Three,
                b's' => Word::Short,
                b'e' => Word::Empty,
                b'w' => Word::Within,
                b'b' => Word::Backwards,
                b'o' => Word::Odd,
                b'm' => Word::Many,
                b'n' => Word::Never,
                _ => Word::No,
            };
        }
        at += 1
    }
    Word::No
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        asks(word());
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

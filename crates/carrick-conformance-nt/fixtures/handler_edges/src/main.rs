//! Clean-room x86_64 Windows console fixture asking about the edges of handling an
//! exception that `handler_rules` leaves open: what a handler begins with, handlers
//! that fail or raise themselves, places where no program can go on, and a second
//! pass that can't end well.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`, or what somebody heard, in order. The
//! program says what it saw and never whether that is right: the recording from
//! Windows is the answer.
//!
//! Without an argument it asks everything that it can survive, and ends with 0.
//! With one, the program may end, and the exit code is part of the answer. Record
//! each of them: `list-raises`, `filter-raises`, `instead`, `fails-too`, `no-stack`,
//! `nowhere`, `mxcsr`, `lands-nowhere`, `left-0`, `left-2`, `left-3`, `left-4`.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, RaiseException, RtlUnwindEx, SetUnhandledExceptionFilter, CONTEXT,
    DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::ExitProcess;

const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;
/// What a frame's handler answers.
const GO_ON: u32 = 0;
const ASK_THE_NEXT: u32 = 1;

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

/// How often anybody was asked. If it isn't the stack that ends this, the program does.
static HEARD: AtomicU32 = AtomicU32::new(0);
const ENOUGH: u32 = 30;
macro_rules! hear {
    ($($text:tt)*) => {{
        if HEARD.fetch_add(1, SeqCst) == ENOUGH {
            say!("  asked {} times, and still no end", ENOUGH);
            ExitProcess(3);
        }
        say!($($text)*);
    }};
}

static PLAN: AtomicU32 = AtomicU32::new(0);
const NOTHING: u32 = 0;
/// The first handler notes what it begins with, and goes on.
const FINDS: u32 = 1;
/// The handler from the list raises another exception, or the filter does, once.
const LIST_RAISES: u32 = 2;
const FILTER_RAISES: u32 = 3;
/// Frame 2 says twice that the program goes on. It can't.
const FRAME_GOES_ON: u32 = 4;
const FRAME_GOES_ON_AGAIN: u32 = 5;
/// The handler from the list fails each time, and says nothing.
const FAILS_TOO: u32 = 6;
/// The program goes on at a place that no address has, or with bits in `mxcsr` that
/// no CPU knows.
const GOES_NOWHERE: u32 = 7;
const GOES_ON_WITH_ALL_BITS: u32 = 8;
/// Frame 1 takes the exception, and names a frame that isn't there.
const LANDS_NOWHERE: u32 = 9;
/// Frame 1 takes it, and frame 2 answers with what `ANSWER` says when it's left.
const ANSWERS_WHEN_LEFT: u32 = 10;

/// Is this the plan? If so, it's done.
fn once(plan: u32) -> bool {
    PLAN.compare_exchange(plan, NOTHING, SeqCst, SeqCst).is_ok()
}
fn is_planned(plan: u32) -> bool {
    PLAN.load(SeqCst) == plan
}
static ANSWER: AtomicU32 = AtomicU32::new(0);

const ONE: u32 = 0xe000_0001;
const TWO: u32 = 0xe000_0002;
/// "EXCEPTION_NONCONTINUABLE" in the public header.
const FINAL: u32 = 1;
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND".
const UNWINDS: u32 = 0x2 | 0x4;
/// Nobody has such an address, on any CPU of today.
const NOWHERE: u64 = 0x0100_0000_0000_0000;

/// What `finds` found: the control word, the status word, and `mxcsr`.
#[no_mangle]
static FOUND: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// What the program had after it went on.
#[no_mangle]
static HAS: AtomicU32 = AtomicU32::new(0);
/// Where the first exception was.
static WAS_AT: AtomicU64 = AtomicU64::new(0);
/// Where a program goes on after `FINDS` and `GOES_ON_WITH_ALL_BITS`.
static NEXT: AtomicU64 = AtomicU64::new(0);

// The first handler of the list. It notes the settings before a compiler can use
// them. None of these instructions waits for an error that is pending.
global_asm!(
    ".globl finds",
    "finds:",
    "fnstcw word ptr [rip + FOUND]",
    "fnstsw word ptr [rip + FOUND + 4]",
    "stmxcsr dword ptr [rip + FOUND + 8]",
    "jmp first",
    // Two functions that change the settings, and fail then.
    "sets_others:",
    "sub rsp, 8",
    "mov dword ptr [rsp], 0x0a7f",
    "fninit",
    "fldcw word ptr [rsp]",
    "mov dword ptr [rsp], 0x7f80",
    "ldmxcsr dword ptr [rsp]",
    "ud2",
    "leaves_an_error:",
    "sub rsp, 8",
    "mov dword ptr [rsp], 0x037b",
    "fninit",
    "fldcw word ptr [rsp]",
    "fld1",
    "fldz",
    "fdivp",
    "ud2",
    "goes_on_here:",
    "stmxcsr dword ptr [rip + HAS]",
    "fninit",
    "mov dword ptr [rsp], 0x1f80",
    "ldmxcsr dword ptr [rsp]",
    "add rsp, 8",
    "ret",
    // A `call` can't come here, because there is no way back.
    "fails_without_a_stack:",
    "mov esp, 0x10008",
    "ud2",
    "divides:",
    "xor ecx, ecx",
    "div ecx",
    "ret",
);
type Calls = unsafe extern "system" fn();
extern "system" {
    fn finds(what: *mut EXCEPTION_POINTERS) -> i32;
    fn sets_others();
    fn leaves_an_error();
    fn goes_on_here();
    fn fails_without_a_stack();
    fn divides();
    fn outer(calls: Calls);
    fn outer_back();
}

/// The codes of a record and of those that it leads to.
unsafe fn say_chain(mut record: *const EXCEPTION_RECORD) {
    let mut line = Line {
        bytes: [0; 256],
        len: 0,
    };
    for _ in 0..4 {
        if record.is_null() {
            break;
        }
        let _ = write!(line, " {:#010x}", (*record).ExceptionCode as u32);
        record = (*record).ExceptionRecord;
    }
    let codes = core::str::from_utf8_unchecked(&line.bytes[..line.len]);
    say!("    its records:{}", codes);
}

#[no_mangle]
unsafe extern "system" fn first(what: *mut EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&*(*what).ExceptionRecord, &mut *(*what).ContextRecord);
    if is_planned(FAILS_TOO) {
        divides();
    }
    if once(FINDS) {
        context.Rip = NEXT.load(SeqCst);
        SEGMENTS[0].store(context.SegDs.into(), SeqCst);
        SEGMENTS[1].store(context.SegEs.into(), SeqCst);
        SEGMENTS[2].store(context.SegFs.into(), SeqCst);
        SEGMENTS[3].store(context.SegGs.into(), SeqCst);
        return CONTINUE_EXECUTION;
    }
    hear!(
        "  the list hears {:#010x} flags {:#x}",
        record.ExceptionCode as u32,
        record.ExceptionFlags
    );
    if is_planned(FRAME_GOES_ON) {
        WAS_AT.store(record.ExceptionAddress as u64, SeqCst);
    } else if WAS_AT.load(SeqCst) != 0 {
        let same = record.ExceptionAddress as u64 == WAS_AT.load(SeqCst);
        say!("    at the same place as the first one: {}", same);
        say_chain(record);
    }
    if once(GOES_NOWHERE) {
        say!("  it goes on at a place that no address has");
        context.Rip = NOWHERE;
        return CONTINUE_EXECUTION;
    }
    if context.Rip == NOWHERE {
        let arguments = record.ExceptionInformation;
        say!(
            "    it's there, with {} arguments: {:#x} {:#x}",
            record.NumberParameters,
            arguments[0],
            arguments[1]
        );
    }
    if once(GOES_ON_WITH_ALL_BITS) {
        context.Rip = NEXT.load(SeqCst);
        // The one place, and the other.
        context.MxCsr = u32::MAX;
        context.Anonymous.FltSave.MxCsr = u32::MAX;
        return CONTINUE_EXECUTION;
    }
    if once(LIST_RAISES) {
        hear!("  it raises another");
        RaiseException(TWO, 0, 0, null());
        hear!("  it goes on after that");
    }
    CONTINUE_SEARCH
}
/// `ds`, `es`, `fs` and `gs`, as the handler was told.
static SEGMENTS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

/// Goes on with whatever can go on.
unsafe extern "system" fn filter(what: *const EXCEPTION_POINTERS) -> i32 {
    let record = &*(*what).ExceptionRecord;
    hear!(
        "  the filter hears {:#010x} flags {:#x}",
        record.ExceptionCode as u32,
        record.ExceptionFlags
    );
    if once(FILTER_RAISES) {
        hear!("  it raises another");
        RaiseException(TWO, 0, 0, null());
        hear!("  it goes on after that");
    }
    // Only an exception that was raised is over after that. A failed instruction fails again.
    if record.ExceptionFlags & FINAL == 0 && record.ExceptionFlags & 0x80 != 0 {
        hear!("  it says: go on");
        return CONTINUE_EXECUTION;
    }
    CONTINUE_SEARCH
}

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    _context: *mut CONTEXT,
    dispatcher: *mut c_void,
) -> u32 {
    let told = &*(dispatcher as *const DISPATCHER_CONTEXT);
    let who = *(told.HandlerData as *const u32);
    let flags = (*record).ExceptionFlags;
    hear!(
        "  frame {} hears {:#010x} flags {:#x}",
        who,
        (*record).ExceptionCode as u32,
        flags
    );
    let unwinds = flags & UNWINDS != 0;
    if who == 2 && !unwinds {
        let again = once(FRAME_GOES_ON_AGAIN);
        if again
            || PLAN
                .compare_exchange(FRAME_GOES_ON, FRAME_GOES_ON_AGAIN, SeqCst, SeqCst)
                .is_ok()
        {
            hear!("  it says: go on");
            return GO_ON;
        }
    }
    if who == 2 && unwinds && once(ANSWERS_WHEN_LEFT) {
        let answer = ANSWER.load(SeqCst);
        hear!("  it says: {}", answer);
        return answer;
    }
    if who == 1 && !unwinds {
        let lands = if once(LANDS_NOWHERE) {
            hear!("  it takes it, and names a place below its frame");
            frame.cast::<u8>().sub(16).cast()
        } else if is_planned(ANSWERS_WHEN_LEFT) {
            hear!("  it takes it");
            frame
        } else {
            return ASK_THE_NEXT;
        };
        RtlUnwindEx(
            lands,
            outer_back as *const c_void,
            record,
            null(),
            told.ContextRecord,
            told.HistoryTable,
        );
        hear!("  the unwinding came back");
    }
    ASK_THE_NEXT
}

// Two frames that run, and call what `rcx` says.
global_asm!(
    ".seh_proc outer",
    "outer:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "call inner",
    "outer_back:",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    ".seh_proc inner",
    "inner:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "call rcx",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
    // Only a leaf, so whoever searches finds frame 2 from here.
    "undefined:",
    "ud2",
    "ret",
);
extern "system" {
    fn undefined();
}

unsafe extern "system" fn raises() {
    RaiseException(ONE, 0, 0, null());
}
unsafe extern "system" fn raises_final() {
    RaiseException(ONE, FINAL, 0, null());
}

unsafe fn ask(question: &str, plan: u32, calls: Calls) {
    say!("{}", question);
    PLAN.store(plan, SeqCst);
    outer(calls);
    say!("  the program goes on");
}

/// What a handler begins with, if the program had other settings.
unsafe fn settings() {
    NEXT.store(goes_on_here as *const () as u64, SeqCst);
    for (question, calls) in [
        ("the program has settings of its own", sets_others as Calls),
        ("the program has an error pending", leaves_an_error as Calls),
    ] {
        PLAN.store(FINDS, SeqCst);
        say!("{}", question);
        calls();
        say!(
            "  the handler begins with control {:#06x} status {:#06x} mxcsr {:#x}",
            FOUND[0].load(SeqCst),
            // The error, and that there is one. A division leaves some of the others undefined.
            FOUND[1].load(SeqCst) & 0x80ff,
            FOUND[2].load(SeqCst)
        );
        say!("  the program has mxcsr {:#x} again", HAS.load(SeqCst));
    }
    let told = |index: usize| SEGMENTS[index].load(SeqCst);
    say!(
        "the data segments: ds {:#x} es {:#x} fs {:#x} gs {:#x}",
        told(0),
        told(1),
        told(2),
        told(3)
    );
}

/// The program's first argument, without its marks.
struct Word {
    letters: [u8; 24],
    len: usize,
}
impl Word {
    unsafe fn read() -> Word {
        let mut at = GetCommandLineW();
        let quoted = *at == u16::from(b'"');
        if quoted {
            at = at.add(1);
        }
        let ends = if quoted { b'"' } else { b' ' };
        while *at != 0 && *at != u16::from(ends) {
            at = at.add(1);
        }
        while *at == u16::from(b'"') || *at == u16::from(b' ') {
            at = at.add(1);
        }
        let mut word = Word {
            letters: [0; 24],
            len: 0,
        };
        for letter in word.letters.iter_mut() {
            if *at == 0 || *at == u16::from(b'"') || *at == u16::from(b' ') {
                break;
            }
            *letter = *at as u8;
            word.len += 1;
            at = at.add(1);
        }
        word
    }
}

/// Without another handler that answers, the program ends here or is changed for good.
unsafe fn ends(word: &[u8]) {
    let left = |answer: u32| {
        ANSWER.store(answer, SeqCst);
        ask("frame 2 answers while it's left", ANSWERS_WHEN_LEFT, raises)
    };
    match word {
        b"list-raises" => ask("the list raises another", LIST_RAISES, raises),
        b"filter-raises" => ask("the filter raises another", FILTER_RAISES, raises),
        b"instead" => ask("frame 2 goes on twice", FRAME_GOES_ON, raises_final),
        b"fails-too" => ask("the list fails too", FAILS_TOO, undefined),
        b"no-stack" => {
            say!("a fault with a stack pointer that points nowhere");
            fails_without_a_stack()
        }
        b"nowhere" => ask("the list goes nowhere", GOES_NOWHERE, undefined),
        b"mxcsr" => {
            say!("the program goes on with every bit of mxcsr");
            NEXT.store(goes_on_here as *const () as u64, SeqCst);
            PLAN.store(GOES_ON_WITH_ALL_BITS, SeqCst);
            sets_others();
            // Some CPUs know one more bit.
            say!("  the program has mxcsr {:#x}", HAS.load(SeqCst) & 0xffff);
        }
        b"lands-nowhere" => ask("frame 1 takes it", LANDS_NOWHERE, raises),
        b"left-0" => left(0),
        b"left-2" => left(2),
        b"left-3" => left(3),
        b"left-4" => left(4),
        _ => ExitProcess(2),
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
        AddVectoredExceptionHandler(1, Some(finds));
        let word = Word::read();
        match &word.letters[..word.len] {
            [] => settings(),
            word => ends(word),
        }
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

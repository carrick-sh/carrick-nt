//! Clean-room x86_64 Windows console fixture asking about the edges of handling an
//! exception: a list of handlers that changes while it is asked, answers that no
//! handler may give, an exception that can't go on, and which registers count
//! when the program goes on.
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
//! each of them: `final-list`, `final-list-always`, `final-frame-always`,
//! `final-filter`, `final-filter-always`, `answers-2`, `answers-3`, `answers-4`,
//! `answers-minus-1`, `outside`, `odd`, `segments`.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredContinueHandler, AddVectoredExceptionHandler, RaiseException,
    RemoveVectoredContinueHandler, RemoveVectoredExceptionHandler, SetUnhandledExceptionFilter,
    CONTEXT, DISPATCHER_CONTEXT, EXCEPTION_POINTERS, EXCEPTION_RECORD,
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

/// How often anybody was asked since the question began.
static HEARD: AtomicU32 = AtomicU32::new(0);
/// Only so many are printed. If each answer leads to another exception, the rest of
/// them says nothing new.
const PRINTED: u32 = 10;
/// More than a whole stack has room for. If it isn't the stack that ends this, the
/// program does.
const ENOUGH: u32 = 10_000;

unsafe fn is_printed() -> bool {
    let before = HEARD.fetch_add(1, SeqCst);
    if before == PRINTED {
        say!("  and so on");
    }
    if before == ENOUGH {
        say!("  asked {} times, and still no end", ENOUGH);
        ExitProcess(3);
    }
    before < PRINTED
}
macro_rules! hear {
    ($($text:tt)*) => {
        if is_printed() {
            say!($($text)*);
        }
    };
}

/// Whoever has a plan follows it instead of asking the next one.
static PLAN: AtomicU32 = AtomicU32::new(0);
const NOTHING: u32 = 0;
/// Go on: once, or always.
const LIST_GOES_ON: u32 = 1;
const LIST_ALWAYS_GOES_ON: u32 = 2;
const FRAME_ALWAYS_GOES_ON: u32 = 3;
const FILTER_GOES_ON: u32 = 4;
const FILTER_ALWAYS_GOES_ON: u32 = 5;
/// The first handler moves the registers to frame 1, and asks the next one.
const LIST_MOVES: u32 = 6;
/// Frame 2 answers with what `ANSWER` says, once.
const FRAME_ANSWERS: u32 = 7;
/// What the first handler does with the list.
const ADDS: u32 = 8;
const REMOVES_THE_NEXT: u32 = 9;
const REMOVES_ITSELF: u32 = 10;
/// It changes the registers of `goes_on`.
const CHANGES: u32 = 11;

static ANSWER: AtomicU32 = AtomicU32::new(0);
/// The handles that the list has given for its handlers.
static FIRST: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(0);
static FRONT: AtomicU64 = AtomicU64::new(0);
static END: AtomicU64 = AtomicU64::new(0);
/// Where the program was before `LIST_MOVES`.
static WAS_AT: AtomicU64 = AtomicU64::new(0);
static STACK_WAS_AT: AtomicU64 = AtomicU64::new(0);

/// Is this the plan? If so, it's done.
fn once(plan: u32) -> bool {
    PLAN.compare_exchange(plan, NOTHING, SeqCst, SeqCst).is_ok()
}

type Handler = unsafe extern "system" fn(*mut EXCEPTION_POINTERS) -> i32;
unsafe fn add(to: &AtomicU64, at_the_front: u32, handler: Handler) {
    let handle = AddVectoredExceptionHandler(at_the_front, Some(handler));
    to.store(handle as u64, SeqCst);
}
/// Whether it was there.
unsafe fn remove(from: &AtomicU64) -> bool {
    RemoveVectoredExceptionHandler(from.swap(0, SeqCst) as *const c_void) != 0
}

unsafe fn code(what: *const EXCEPTION_POINTERS) -> u32 {
    (*(*what).ExceptionRecord).ExceptionCode as u32
}
unsafe fn flags(what: *const EXCEPTION_POINTERS) -> u32 {
    (*(*what).ExceptionRecord).ExceptionFlags
}

unsafe extern "system" fn first(what: *mut EXCEPTION_POINTERS) -> i32 {
    hear!(
        "  the first of the list hears {:#010x} flags {:#x}",
        code(what),
        flags(what)
    );
    if once(LIST_GOES_ON) || PLAN.load(SeqCst) == LIST_ALWAYS_GOES_ON {
        hear!("  it says: go on");
        return CONTINUE_EXECUTION;
    }
    if once(LIST_MOVES) {
        let context = &mut *(*what).ContextRecord;
        WAS_AT.store(context.Rip, SeqCst);
        STACK_WAS_AT.store(context.Rsp, SeqCst);
        context.Rip = outer_back as *const () as u64;
        context.Rsp = BODY.load(SeqCst);
    }
    if once(ADDS) {
        add(&FRONT, 1, front);
        add(&END, 0, end);
        hear!("  it puts one at the front, and one at the end");
    }
    if once(REMOVES_THE_NEXT) {
        let there = remove(&NEXT);
        hear!("  it takes the next one out: {}", there);
    }
    if once(REMOVES_ITSELF) {
        let there = remove(&FIRST);
        hear!("  it takes itself out: {}", there);
    }
    CONTINUE_SEARCH
}
unsafe extern "system" fn next(_: *mut EXCEPTION_POINTERS) -> i32 {
    hear!("  the next one hears it");
    CONTINUE_SEARCH
}
unsafe extern "system" fn front(_: *mut EXCEPTION_POINTERS) -> i32 {
    hear!("  the one at the front hears it");
    CONTINUE_SEARCH
}
unsafe extern "system" fn end(_: *mut EXCEPTION_POINTERS) -> i32 {
    hear!("  the one at the end hears it");
    CONTINUE_SEARCH
}
unsafe extern "system" fn continues(what: *mut EXCEPTION_POINTERS) -> i32 {
    hear!("  the continue handler hears {:#010x}", code(what));
    CONTINUE_SEARCH
}

/// Puts back what `LIST_MOVES` has changed.
unsafe fn move_back(context: &mut CONTEXT) {
    let was_at = WAS_AT.swap(0, SeqCst);
    if was_at != 0 {
        context.Rip = was_at;
        context.Rsp = STACK_WAS_AT.load(SeqCst);
    }
}
/// Goes on with whatever can go on, unless the plan says something else.
unsafe extern "system" fn filter(what: *const EXCEPTION_POINTERS) -> i32 {
    hear!(
        "  the filter hears {:#010x} flags {:#x}",
        code(what),
        flags(what)
    );
    let can = flags(what) & 1 == 0 && MAY_END.load(SeqCst) == 0;
    if can || once(FILTER_GOES_ON) || PLAN.load(SeqCst) == FILTER_ALWAYS_GOES_ON {
        hear!("  it says: go on");
        move_back(&mut *(*what).ContextRecord);
        return CONTINUE_EXECUTION;
    }
    CONTINUE_SEARCH
}
/// Not 0 if the program was started to see how it ends.
static MAY_END: AtomicU32 = AtomicU32::new(0);

/// The stack pointer in frame 1.
#[no_mangle]
static BODY: AtomicU64 = AtomicU64::new(0);

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    _frame: *mut c_void,
    context: *mut CONTEXT,
    dispatcher: *mut c_void,
) -> u32 {
    let told = &*(dispatcher as *const DISPATCHER_CONTEXT);
    let who = *(told.HandlerData as *const u32);
    let context = &mut *context;
    hear!(
        "  frame {} hears {:#010x} flags {:#x}",
        who,
        (*record).ExceptionCode as u32,
        (*record).ExceptionFlags
    );
    if WAS_AT.load(SeqCst) != 0 {
        hear!(
            "    the registers are those of frame 1: {}",
            context.Rip == outer_back as *const () as u64
        );
        if who == 1 {
            hear!("  it says: go on");
            move_back(context);
            return GO_ON;
        }
    }
    if who == 2 && once(FRAME_ANSWERS) {
        let answer = ANSWER.load(SeqCst);
        hear!("  it says: {}", answer as i32);
        return answer;
    }
    if who == 2 && PLAN.load(SeqCst) == FRAME_ALWAYS_GOES_ON {
        hear!("  it says: go on");
        return GO_ON;
    }
    ASK_THE_NEXT
}

// Two frames that run, and call what `rcx` says. The last two functions call frame 2
// with a stack pointer that is unusual, and have a frame pointer, so that there is a
// way up through them.
global_asm!(
    ".seh_proc outer",
    "outer:",
    "sub rsp, 40",
    ".seh_stackalloc 40",
    ".seh_endprologue",
    "mov [rip + BODY], rsp",
    "call inner",
    "outer_back:",
    "nop",
    "add rsp, 40",
    "ret",
    ".seh_handler heard, @except",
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
    ".seh_handler heard, @except",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
    ".seh_proc on_another_stack",
    "on_another_stack:",
    "push rbp",
    ".seh_pushreg rbp",
    "mov rbp, rsp",
    ".seh_setframe rbp, 0",
    ".seh_endprologue",
    "mov rsp, rdx",
    "call inner",
    "nop",
    "lea rsp, [rbp]",
    "pop rbp",
    "ret",
    ".seh_handler heard, @except",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    ".seh_proc on_an_odd_stack",
    "on_an_odd_stack:",
    "push rbp",
    ".seh_pushreg rbp",
    "mov rbp, rsp",
    ".seh_setframe rbp, 0",
    ".seh_endprologue",
    "sub rsp, 0x104",
    "call inner",
    "nop",
    "lea rsp, [rbp]",
    "pop rbp",
    "ret",
    ".seh_handler heard, @except",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    "undefined:",
    "ud2",
    "ret",
    // It faults, and then writes down what it finds in its registers. It keeps all
    // that it must, because it may get back other registers than it had.
    "goes_on:",
    "push rbx",
    "push rbp",
    "push rsi",
    "push rdi",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "sub rsp, 8",
    "mov ebx, 0x11",
    "cmp eax, eax",
    "ud2",
    "goes_on_next:",
    "pushfq",
    "pop [rip + FOUND]",
    "push 0x202",
    "popfq",
    "mov [rip + FOUND + 8], rbx",
    "stmxcsr [rip + FOUND + 16]",
    "mov [rip + FOUND + 24], cs",
    "mov [rip + FOUND + 32], ss",
    "mov dword ptr [rsp], 0x1f80",
    "ldmxcsr [rsp]",
    "add rsp, 8",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "pop rbx",
    "ret",
);
type Calls = unsafe extern "system" fn();
extern "system" {
    fn outer(calls: Calls);
    fn outer_back();
    fn on_another_stack(calls: Calls, stack: *mut c_void);
    fn on_an_odd_stack(calls: Calls);
    fn undefined();
    fn goes_on();
    fn goes_on_next();
}
/// What `goes_on` finds: its flags, `rbx`, `mxcsr`, `cs` and `ss`.
#[no_mangle]
static FOUND: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
fn found(which: usize) -> u64 {
    FOUND[which].load(SeqCst)
}

const ONE: u32 = 0xe000_0001;
/// "EXCEPTION_NONCONTINUABLE" in the public header.
const FINAL: u32 = 1;
unsafe extern "system" fn raises() {
    RaiseException(ONE, 0, 0, null());
}
unsafe extern "system" fn raises_final() {
    RaiseException(ONE, FINAL, 0, null());
}

unsafe fn ask(question: &str, plan: u32, calls: Calls) {
    say!("{}", question);
    HEARD.store(0, SeqCst);
    PLAN.store(plan, SeqCst);
    outer(calls);
    PLAN.store(NOTHING, SeqCst);
    say!("  the program goes on");
}

/// The list, and who is asked if it changes.
unsafe fn lists() {
    add(&FIRST, 1, first);
    add(&NEXT, 0, next);
    let continue_handler = AddVectoredContinueHandler(1, Some(continues));
    ask("the first of the list goes on", LIST_GOES_ON, raises);
    ask(
        "the first of the list moves the registers to frame 1",
        LIST_MOVES,
        raises,
    );
    ask("the list grows while it's asked", ADDS, raises);
    ask("the same list once more", NOTHING, raises);
    say!("  taken out: {} {}", remove(&FRONT), remove(&END));
    ask(
        "the next one goes while the list is asked",
        REMOVES_THE_NEXT,
        raises,
    );
    ask("the same list once more", NOTHING, raises);
    add(&NEXT, 0, next);
    ask(
        "the first one goes while the list is asked",
        REMOVES_ITSELF,
        raises,
    );
    ask("the same list once more", NOTHING, raises);
    say!("  taken out: {}", remove(&NEXT));
    say!(
        "  the continue handler taken out: {}",
        RemoveVectoredContinueHandler(continue_handler) != 0
    );
}

/// How `changes` changes the registers.
static CHANGE: AtomicU32 = AtomicU32::new(0);
const NO_CHANGE: u32 = 0;
const BOTH_MXCSR: u32 = 1;
const ONLY_CONTROL: u32 = 2;
const FLAGS_ON: u32 = 3;
const FLAGS_OFF: u32 = 4;
const DEBUG_ON: u32 = 5;
const DEBUG_OFF: u32 = 6;
const SEGMENTS: u32 = 7;
/// From the public header: `CONTEXT_CONTROL` and `CONTEXT_DEBUG_REGISTERS` of this CPU.
const CONTROL: u32 = 0x10_0001;
const DEBUG: u32 = 0x10_0010;

unsafe extern "system" fn changes(what: *mut EXCEPTION_POINTERS) -> i32 {
    if PLAN.load(SeqCst) != CHANGES {
        return CONTINUE_SEARCH;
    }
    let context = &mut *(*what).ContextRecord;
    context.Rip = goes_on_next as *const () as u64;
    match CHANGE.load(SeqCst) {
        BOTH_MXCSR => {
            context.MxCsr = 0x3f80;
            context.Anonymous.FltSave.MxCsr = 0x5f80;
        }
        ONLY_CONTROL => {
            context.Rbx = 0x55;
            context.ContextFlags = CONTROL;
        }
        FLAGS_ON => context.EFlags |= 0x4_7000,
        FLAGS_OFF => context.EFlags = 0,
        DEBUG_ON => {
            say!(
                "  told before: dr0 {:#x} dr6 {:#x} dr7 {:#x}",
                context.Dr0,
                context.Dr6,
                context.Dr7
            );
            // Nobody ever runs what lies there.
            context.Dr0 = FOUND.as_ptr() as u64;
            context.Dr7 = 1;
            context.ContextFlags |= DEBUG;
        }
        DEBUG_OFF => {
            say!(
                "  told after: dr0 is ours: {} dr6 {:#x} dr7 {:#x}",
                context.Dr0 == FOUND.as_ptr() as u64,
                context.Dr6,
                context.Dr7
            );
            context.Dr0 = 0;
            context.Dr7 = 0;
            context.ContextFlags |= DEBUG;
        }
        SEGMENTS => {
            say!("  told: cs {:#x} ss {:#x}", context.SegCs, context.SegSs);
            context.SegCs = 0;
            context.SegSs = 0;
        }
        _ => {}
    }
    CONTINUE_EXECUTION
}

unsafe fn change(question: &str, how: u32) {
    CHANGE.store(how, SeqCst);
    PLAN.store(CHANGES, SeqCst);
    say!("{}", question);
    goes_on();
    PLAN.store(NOTHING, SeqCst);
    let rbx = match found(1) {
        rbx @ (0x11 | 0x55) => rbx,
        _ => 0,
    };
    say!(
        "  goes on with flags {:#x} rbx {:#x} mxcsr {:#x} cs {:#x} ss {:#x}",
        found(0),
        rbx,
        found(2),
        found(3),
        found(4)
    );
}

/// What counts in the registers that a handler gives back. If `rbx` is neither what
/// the program had nor what the handler wrote, it is printed as 0.
unsafe fn registers() {
    change("the handler changes only the place", NO_CHANGE);
    change("mxcsr has two places, and they differ", BOTH_MXCSR);
    change("only the control registers are said to count", ONLY_CONTROL);
    change("flags that a program may not change, on", FLAGS_ON);
    change("every flag off", FLAGS_OFF);
    change("debug registers, on", DEBUG_ON);
    change("debug registers, off", DEBUG_OFF);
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

/// Room for a stack that Windows doesn't know as one.
const ROOM: usize = 0x2_0000;
#[repr(C, align(16))]
struct Room([u8; ROOM]);
static mut ANOTHER_STACK: Room = Room([0; ROOM]);

/// Without another handler that answers, the program ends here or is changed for good.
unsafe fn ends(word: &[u8]) {
    let answers = |answer: i32| {
        ANSWER.store(answer as u32, SeqCst);
        ask("frame 2 answers", FRAME_ANSWERS, raises)
    };
    match word {
        b"final-list" => ask("the list goes on once", LIST_GOES_ON, raises_final),
        b"final-list-always" => ask("the list goes on", LIST_ALWAYS_GOES_ON, raises_final),
        b"final-frame-always" => ask("frame 2 goes on", FRAME_ALWAYS_GOES_ON, raises_final),
        b"final-filter" => ask("the filter goes on once", FILTER_GOES_ON, raises_final),
        b"final-filter-always" => ask("the filter goes on", FILTER_ALWAYS_GOES_ON, raises_final),
        b"answers-2" => answers(2),
        b"answers-3" => answers(3),
        b"answers-4" => answers(4),
        b"answers-minus-1" => answers(-1),
        b"outside" => {
            say!("a fault on a stack that isn't the thread's");
            let stack = addr_of_mut!(ANOTHER_STACK).cast::<u8>().add(ROOM);
            on_another_stack(undefined, stack.cast());
        }
        b"odd" => {
            say!("a fault with a stack pointer that is odd by 4");
            on_an_odd_stack(undefined);
        }
        _ => ExitProcess(2),
    }
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        SetUnhandledExceptionFilter(Some(filter));
        let word = Word::read();
        match &word.letters[..word.len] {
            [] => {
                lists();
                AddVectoredExceptionHandler(1, Some(changes));
                registers();
            }
            b"segments" => {
                AddVectoredExceptionHandler(1, Some(changes));
                change("cs and ss are 0", SEGMENTS);
            }
            word => {
                MAY_END.store(1, SeqCst);
                add(&FIRST, 1, first);
                AddVectoredContinueHandler(1, Some(continues));
                ends(word);
            }
        }
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

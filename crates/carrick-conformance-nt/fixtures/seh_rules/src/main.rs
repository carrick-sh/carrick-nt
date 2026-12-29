//! Clean-room x86_64 Windows console fixture asking what `__C_specific_handler` does with a program's `__try`, `__except` and `__finally`, and what
//! `__current_exception` and `__current_exception_context` say meanwhile.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies. It names three functions of `vcruntime140.dll` and has none of them in it. That library
//!   comes with Microsoft's redistributable, and the machine that records has it already.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - The table is written by hand. LLVM says what is in it: `llvm/lib/CodeGen/AsmPrinter/WinException.cpp`, at commit
//!   4434dabb69916856b824f68a64b029c67175e532, Apache-2.0 with the LLVM exception. What a filter and a `__finally` are called with is in
//!   `clang/lib/CodeGen/CGException.cpp` of the same commit.
//! - No page of Microsoft's says anything about the other two functions. The program calls them without a value, and looks at what comes back as an
//!   address that may be wrong. It never says an address, only what it's the same as.
//!
//! Its function looks like this. At each number the program looks into a plan, which may say that it fails there.
//!
//! ```text
//! __try {
//!   __try { 1 } __except (inner filter) { inner takes }
//!   __try { 2 } __finally { 4 }
//!   3
//! } __except (outer filter: 5) { outer takes }
//! ```
//!
//! Around it is one more, whose filter is the number 1 in the table: `guard`.
//!
//! Each line of output is a question, and then all that has happened, in order.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, ReadProcessMemory, EXCEPTION_POINTERS,
};
use windows_sys::Win32::System::Threading::{
    CreateThread, ExitProcess, GetCurrentProcess, WaitForSingleObject, INFINITE,
};

#[link(name = "vcruntime140", kind = "raw-dylib")]
extern "C" {
    fn __C_specific_handler();
    fn __current_exception() -> *const u64;
    fn __current_exception_context() -> *const u64;
}

/// All that a line says, one letter after the other.
static LINE: [AtomicU32; 1024] = [const { AtomicU32::new(0) }; 1024];
static LEN: AtomicUsize = AtomicUsize::new(0);
fn say(text: &[u8]) {
    for byte in text {
        let at = LEN.fetch_add(1, SeqCst);
        if at < LINE.len() {
            LINE[at].store((*byte).into(), SeqCst);
        }
    }
}
fn say_hex(number: u32) {
    say(b"0x");
    for nth in (0..8).rev() {
        say(&[b"0123456789abcdef"[(number >> (4 * nth)) as usize % 16]]);
    }
}
unsafe fn ends_the_line() {
    say(b"\r\n");
    let len = LEN.swap(0, SeqCst).min(LINE.len());
    let mut bytes = [0u8; 1024];
    for (to, from) in bytes.iter_mut().zip(&LINE) {
        *to = from.load(SeqCst) as u8;
    }
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    let mut written = 0;
    WriteFile(out, bytes.as_ptr(), len as u32, &mut written, null_mut());
}

/// What happens at each place, once.
static PLAN: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
const RAISES: u32 = 1;
/// The program can't go on after this one.
const RAISES_FOR_GOOD: u32 = 2;
/// An instruction that fails: it reads address 0.
const READS: u32 = 3;
const FINALLY: usize = 4;
const FILTER: usize = 5;
/// What the inner filter answers first, and then each time, and the same for the outer one.
static ANSWERS: [[AtomicI32; 2]; 2] = [const { [const { AtomicI32::new(0) }; 2] }; 2];
/// The record and the registers that a filter was called with last.
static TOLD: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// Whether the other two functions are asked too.
static LOOKS: AtomicU32 = AtomicU32::new(0);

unsafe fn may_fail(place: usize) {
    let code = 0xe000_0000 | place as u32;
    match PLAN[place].swap(0, SeqCst) {
        0 => return,
        RAISES => RaiseException(code, 0, 0, null()),
        RAISES_FOR_GOOD => RaiseException(code, 1, 0, null()),
        _ => core::arch::asm!("mov {0}, [{0}]", inout(reg) 0u64 => _),
    }
    say(b" and goes on");
}
#[no_mangle]
unsafe extern "system" fn is_at(place: u32) {
    say(&[b' ', b'0' + place as u8]);
    may_fail(place as usize)
}
#[no_mangle]
unsafe extern "system" fn filter(told: *const EXCEPTION_POINTERS, which: u32) -> i32 {
    let (record, context) = ((*told).ExceptionRecord, (*told).ContextRecord);
    TOLD[0].store(record as u64, SeqCst);
    TOLD[1].store(context as u64, SeqCst);
    say([b" inner?" as &[u8], b" outer?"][which as usize]);
    say_hex((*record).ExceptionCode as u32);
    looks();
    if which == 1 {
        may_fail(FILTER);
    }
    let answers = &ANSWERS[which as usize];
    let later = answers[1].load(SeqCst);
    answers[0].swap(later, SeqCst)
}
/// The first value says whether something went wrong. Only its lowest byte is read.
#[no_mangle]
unsafe extern "system" fn finally(is_wrong: u8) {
    say(&[
        b' ',
        b'f',
        b'i',
        b'n',
        b'a',
        b'l',
        b'l',
        b'y',
        b'0' + is_wrong,
    ]);
    looks();
    may_fail(FINALLY);
}
#[no_mangle]
unsafe extern "system" fn takes(code: u32, which: u32) {
    say([b" inner" as &[u8], b" outer", b" guard"][which as usize]);
    say(b" takes ");
    say_hex(code);
    looks();
}
#[no_mangle]
unsafe extern "system" fn is_whole() {
    say(b" whole");
}

/// What one of the two says: nothing, an address that can't be read, or one that has something there.
unsafe fn look(its: *const u64) {
    if its.is_null() {
        return say(b"null");
    }
    let mut there = 0u64;
    let to = (&raw mut there).cast();
    if ReadProcessMemory(GetCurrentProcess(), its.cast(), to, 8, null_mut()) == 0 {
        return say(b"unreadable");
    }
    let [record, context] = [0, 1].map(|nth| TOLD[nth].load(SeqCst));
    say(match (its as u64, there) {
        (its, _) if its == record => b"the record",
        (its, _) if its == context => b"the registers",
        (_, 0) => b"a place with 0",
        (_, there) if there == record => b"a place with the record",
        (_, there) if there == context => b"a place with the registers",
        _ => b"a place with something",
    })
}
unsafe fn looks() {
    if LOOKS.load(SeqCst) != 0 {
        say(b" (");
        look(__current_exception());
        say(b", ");
        look(__current_exception_context());
        say(b")");
    }
}

global_asm!(
    ".globl tries",
    ".seh_proc tries",
    "tries:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "2:",
    "mov ecx, 1",
    "call is_at",
    "nop",
    "3:",
    "mov ecx, 2",
    "call is_at",
    "nop",
    "4:",
    "xor ecx, ecx",
    "call finally",
    "mov ecx, 3",
    "call is_at",
    "nop",
    "5:",
    "call is_whole",
    "jmp 8f",
    // Windows comes here with the exception's code in `eax`.
    "6:",
    "mov ecx, eax",
    "xor edx, edx",
    "call takes",
    "jmp 3b",
    "7:",
    "mov ecx, eax",
    "mov edx, 1",
    "call takes",
    "8:",
    "add rsp, 0x28",
    "ret",
    ".seh_handler __C_specific_handler, @except, @unwind",
    ".seh_handlerdata",
    // From where, to where, the filter or the `__finally`, and where the program goes on: 0 for a `__finally`. The inner ones come first.
    ".long 3",
    ".long 2b@IMGREL, 3b@IMGREL, inner_filter@IMGREL, 6b@IMGREL",
    ".long 3b@IMGREL, 4b@IMGREL, its_finally@IMGREL, 0",
    ".long 2b@IMGREL, 5b@IMGREL, outer_filter@IMGREL, 7b@IMGREL",
    ".text",
    ".seh_endproc",
    // `rcx` has the exception, or for a `__finally` whether there is one. `rdx` has the function's frame.
    "inner_filter:",
    "xor edx, edx",
    "jmp filter",
    "outer_filter:",
    "mov edx, 1",
    "jmp filter",
    "its_finally:",
    "jmp finally",
    ".globl guarded",
    ".seh_proc guarded",
    "guarded:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "2:",
    "call tries",
    "nop",
    "3:",
    "jmp 5f",
    "4:",
    "mov ecx, eax",
    "mov edx, 2",
    "call takes",
    "5:",
    "add rsp, 0x28",
    "ret",
    ".seh_handler __C_specific_handler, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    // 1 in place of a filter takes everything.
    ".long 2b@IMGREL, 3b@IMGREL, 1, 4b@IMGREL",
    ".text",
    ".seh_endproc",
);
extern "system" {
    fn guarded();
}

/// The plan has pairs of a place and what happens there.
unsafe fn asks(question: &[u8], plan: &[(usize, u32)], inner: [i32; 2], outer: [i32; 2]) {
    for (place, what) in plan {
        PLAN[*place].store(*what, SeqCst);
    }
    for (to, from) in ANSWERS.iter().zip([inner, outer]) {
        to[0].store(from[0], SeqCst);
        to[1].store(from[1], SeqCst);
    }
    say(question);
    say(b":");
    guarded();
    for place in &PLAN {
        place.store(0, SeqCst);
    }
    ends_the_line()
}
const NEXT: [i32; 2] = [0, 0];
const TAKE: [i32; 2] = [1, 1];

unsafe fn who_takes_it() {
    asks(b"nothing fails", &[], NEXT, NEXT);
    asks(b"1, the inner one takes it", &[(1, RAISES)], TAKE, NEXT);
    asks(b"1, the outer one takes it", &[(1, RAISES)], NEXT, TAKE);
    asks(b"1, neither takes it", &[(1, RAISES)], NEXT, NEXT);
    asks(b"1, the inner one goes on", &[(1, RAISES)], [-1, 0], NEXT);
    asks(b"1, the outer one goes on", &[(1, RAISES)], NEXT, [-1, 0]);
    asks(b"2, the outer one takes it", &[(2, RAISES)], NEXT, TAKE);
    asks(b"2, nobody takes it", &[(2, RAISES)], NEXT, NEXT);
    asks(b"2, the outer one goes on", &[(2, RAISES)], NEXT, [-1, 0]);
    asks(b"3, the outer one takes it", &[(3, RAISES)], TAKE, TAKE);
    asks(b"1 and then 2", &[(1, RAISES), (2, RAISES)], TAKE, TAKE);
    asks(b"1 reads nowhere", &[(1, READS)], TAKE, NEXT);
}
unsafe fn other_answers() {
    for (question, answer) in [
        (b"the inner one answers 2" as &[u8], 2),
        (b"the inner one answers -2", -2),
        (b"the inner one answers the highest number", i32::MAX),
        (b"the inner one answers the lowest number", i32::MIN),
    ] {
        asks(question, &[(1, RAISES)], [answer, 0], NEXT);
    }
    let for_good = &[(1, RAISES_FOR_GOOD)];
    asks(b"it can't go on, and does", for_good, [-1, 0], TAKE);
}
unsafe fn one_more() {
    let both = &[(2, RAISES), (FINALLY, RAISES)];
    asks(b"the finally fails too", both, NEXT, TAKE);
    asks(b"  and nobody takes either", both, NEXT, NEXT);
    let both = &[(1, RAISES), (FILTER, RAISES)];
    asks(b"the outer filter fails too", both, NEXT, TAKE);
    asks(b"only the finally fails", &[(FINALLY, RAISES)], NEXT, TAKE);
}

/// Where each function's place was on the first thread.
static PLACES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
unsafe fn places() -> [u64; 2] {
    [
        __current_exception() as u64,
        __current_exception_context() as u64,
    ]
}
fn say_yes(is_so: bool) {
    say(if is_so { b" yes" } else { b" no" });
}
unsafe extern "system" fn another_thread(_: *mut c_void) -> u32 {
    say(b"on another thread:");
    looks();
    ends_the_line();
    let (here, there) = (places(), [0, 1].map(|nth| PLACES[nth].load(SeqCst)));
    say(b"  the same places as on the first:");
    say_yes(here[0] == there[0]);
    say_yes(here[1] == there[1]);
    ends_the_line();
    asks(b"  1, the inner one takes it", &[(1, RAISES)], TAKE, NEXT);
    0
}
unsafe fn what_is_the_current_one() {
    LOOKS.store(1, SeqCst);
    say(b"the current one, before all:");
    looks();
    ends_the_line();
    let now = places();
    PLACES[0].store(now[0], SeqCst);
    PLACES[1].store(now[1], SeqCst);
    say(b"  the same places again:");
    let again = places();
    say_yes(again == now);
    ends_the_line();
    asks(b"  1, the inner one takes it", &[(1, RAISES)], TAKE, NEXT);
    asks(b"  2, the outer one takes it", &[(2, RAISES)], NEXT, TAKE);
    asks(b"  1, the inner one goes on", &[(1, RAISES)], [-1, 0], NEXT);
    say(b"  and afterwards:");
    looks();
    ends_the_line();
    let thread = CreateThread(null(), 0, Some(another_thread), null(), 0, null_mut());
    WaitForSingleObject(thread, INFINITE);
}

#[no_mangle]
pub unsafe extern "C" fn mainCRTStartup() -> ! {
    who_takes_it();
    other_answers();
    one_more();
    what_is_the_current_one();
    ExitProcess(7)
}
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

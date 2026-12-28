//! Clean-room x86_64 Windows console fixture asking who takes an exception that comes out of a `catch`, and what runs on the way. `rust_panics` can't
//! ask that: Rust's own `catch` throws nothing.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies. It names two functions of `vcruntime140.dll` and has none of them in it. That library
//!   comes with Microsoft's redistributable, and the machine that records needs it.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - The tables are written by hand. LLVM says what is in them: `llvm/lib/CodeGen/AsmPrinter/WinException.cpp`, at commit
//!   4434dabb69916856b824f68a64b029c67175e532, Apache-2.0 with the LLVM exception.
//!
//! Its one function looks like this. At each number the program looks into a plan, which may say that it throws there.
//!
//! ```text
//! { a;
//!   try {
//!     b;
//!     try { c; 1 }
//!     catch (One&) {
//!       2; d;
//!       try { 3 }
//!       catch (...) { 4 }
//!       5
//!     }
//!     6
//!   } catch (Two&) { 7 }
//!   8
//! }
//! ```
//!
//! Each line of output is a plan, and then all that has happened: the places, what has gone (`a` to `d`), and each object that was dropped. An object
//! has the number of the place where it was thrown. `out` means that the exception has left the function, and `end` that it came back.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Threading::ExitProcess;

#[link(name = "vcruntime140", kind = "raw-dylib")]
extern "system" {
    fn _CxxThrowException(object: *mut c_void, says: *const c_void) -> !;
    fn __CxxFrameHandler3();
}

/// All that a line says, one letter after the other.
static LINE: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];
static LEN: AtomicUsize = AtomicUsize::new(0);
fn say(text: &[u8]) {
    for byte in text {
        let at = LEN.fetch_add(1, SeqCst);
        if at < LINE.len() {
            LINE[at].store((*byte).into(), SeqCst);
        }
    }
}
unsafe fn ends_the_line() {
    say(b"\r\n");
    let len = LEN.swap(0, SeqCst).min(LINE.len());
    let mut bytes = [0u8; 256];
    for (to, from) in bytes.iter_mut().zip(&LINE) {
        *to = from.load(SeqCst) as u8;
    }
    let out = GetStdHandle(STD_OUTPUT_HANDLE);
    let mut written = 0;
    WriteFile(out, bytes.as_ptr(), len as u32, &mut written, null_mut());
}

/// What is thrown at each place: 0 for nothing.
static PLAN: [AtomicU32; 9] = [const { AtomicU32::new(0) }; 9];
const ONE: u32 = 1;
const TWO: u32 = 2;

#[no_mangle]
unsafe extern "system" fn is_at(place: u32) {
    say(&[b' ', b'0' + place as u8]);
    // Once, or a loop would have no end.
    let mut object = place;
    match PLAN[place as usize].swap(0, SeqCst) {
        0 => (),
        ONE => _CxxThrowException((&raw mut object).cast(), &raw const throws_one),
        _ => _CxxThrowException((&raw mut object).cast(), &raw const throws_two),
    }
}
#[no_mangle]
unsafe extern "system" fn goes(what: u32) {
    say(&[b' ', what as u8]);
}
/// A `catch` has got this object.
#[no_mangle]
unsafe extern "system" fn has(object: *const u32) {
    say(&[b' ', b'g', b'e', b't', b's', b'0' + *object as u8]);
}
#[no_mangle]
unsafe extern "system" fn drops(object: *const u32) {
    say(&[b' ', b'd', b'r', b'o', b'p', b's', b'0' + *object as u8]);
}

extern "C" {
    static throws_one: c_void;
    static throws_two: c_void;
}
extern "system" {
    /// Calls the function, and takes all that comes out of it. 1 if something did.
    fn calls_it() -> u32;
}

// A part of the function that runs on the way out. `rdx` has the function's frame.
macro_rules! goes {
    ($name:literal, $letter:literal) => {
        concat!(
            ".seh_proc ", $name, "\n", $name, ":\n",
            "mov [rsp + 16], rdx\n",
            "push rbp\n", ".seh_pushreg rbp\n",
            "sub rsp, 0x20\n", ".seh_stackalloc 0x20\n",
            "lea rbp, [rdx + 0x60]\n", ".seh_endprologue\n",
            "mov ecx, ", $letter, "\n",
            "call goes\n", "nop\n",
            "add rsp, 0x20\n", "pop rbp\n", "ret\n",
            ".seh_endproc\n"
        )
    };
}
// A `catch` begins and ends like this. It returns the place where its function goes on.
macro_rules! catch_begins {
    ($name:literal) => {
        concat!(
            ".seh_proc ", $name, "\n", $name, ":\n",
            "mov [rsp + 16], rdx\n",
            "push rbp\n", ".seh_pushreg rbp\n",
            "sub rsp, 0x20\n", ".seh_stackalloc 0x20\n",
            "lea rbp, [rdx + 0x60]\n", ".seh_endprologue\n"
        )
    };
}
macro_rules! catch_ends {
    ($goes_on:literal, $tables:literal) => {
        concat!(
            "lea rax, [rip + ", $goes_on, "]\n",
            "add rsp, 0x20\n", "pop rbp\n", "ret\n",
            ".seh_handler __CxxFrameHandler3, @unwind, @except\n",
            ".seh_handlerdata\n",
            ".long ", $tables, "@IMGREL\n",
            ".text\n", ".seh_endproc\n"
        )
    };
}
macro_rules! is_at {
    ($place:literal) => {
        concat!("mov ecx, ", $place, "\n", "call is_at\n", "nop\n")
    };
}

global_asm!(
    // Its frame begins at `rsp`, and `rbp` lies 0x60 above that. The word for the handler is at 0x58, and the two objects at 0x48 and 0x50.
    ".seh_proc the_function",
    "the_function:",
    "push rbp",
    ".seh_pushreg rbp",
    "sub rsp, 0x60",
    ".seh_stackalloc 0x60",
    "lea rbp, [rsp + 0x60]",
    ".seh_setframe rbp, 0x60",
    ".seh_endprologue",
    "mov qword ptr [rbp - 8], -2",
    "in_1:",
    is_at!("1"),
    "in_6:",
    is_at!("6"),
    "in_8:",
    is_at!("8"),
    "in_end:",
    "add rsp, 0x60",
    "pop rbp",
    "ret",
    ".seh_handler __CxxFrameHandler3, @unwind, @except",
    ".seh_handlerdata",
    ".long its_tables@IMGREL",
    ".text",
    ".seh_endproc",
    goes!("goes_a", "'a'"),
    goes!("goes_b", "'b'"),
    goes!("goes_c", "'c'"),
    goes!("goes_d", "'d'"),
    catch_begins!("catch_one"),
    "mov rcx, [rbp - 0x18]",
    "call has",
    "nop",
    "in_2:",
    is_at!("2"),
    "in_3:",
    is_at!("3"),
    "in_5:",
    is_at!("5"),
    "in_5_ends:",
    // `d` goes at the end of the block too.
    "mov ecx, 'd'",
    "call goes",
    "nop",
    catch_ends!("in_6", "its_tables"),
    catch_begins!("catch_all"),
    "in_4:",
    is_at!("4"),
    catch_ends!("in_5", "its_tables"),
    catch_begins!("catch_two"),
    "mov rcx, [rbp - 0x10]",
    "call has",
    "nop",
    "in_7:",
    is_at!("7"),
    catch_ends!("in_8", "its_tables"),
    ".section .rdata, \"dr\"",
    ".p2align 2",
    "its_tables:",
    ".long 0x19930522, 10, its_states@IMGREL, 3, its_tries@IMGREL, 13, its_places@IMGREL, 0x58, 0, 1",
    "its_states:",
    ".long -1, goes_a@IMGREL", // 0
    ".long 0, 0",              // 1: the outer try
    ".long 1, goes_b@IMGREL",  // 2
    ".long 2, 0",              // 3: the inner try
    ".long 3, goes_c@IMGREL",  // 4
    ".long 2, 0",              // 5: its catch
    ".long 5, goes_d@IMGREL",  // 6
    ".long 6, 0",              // 7: the try in there
    ".long 6, 0",              // 8: its catch
    ".long 0, 0",              // 9: the outer catch
    "its_tries:",
    ".long 1, 8, 9, 1, for_two@IMGREL",
    ".long 3, 4, 8, 1, for_one@IMGREL",
    ".long 7, 7, 8, 1, for_all@IMGREL",
    // 8 is a reference, and 0x40 "...". The frame of a `catch` has its function's at 0x38.
    "for_two: .long 8, type_two@IMGREL, 0x50, catch_two@IMGREL, 0x38",
    "for_one: .long 8, type_one@IMGREL, 0x48, catch_one@IMGREL, 0x38",
    "for_all: .long 0x40, 0, 0, catch_all@IMGREL, 0x38",
    "its_places:",
    ".long the_function@IMGREL, -1",
    ".long in_1@IMGREL, 4",
    ".long in_6@IMGREL, 2",
    ".long in_8@IMGREL, 0",
    ".long in_end@IMGREL, -1",
    ".long catch_one@IMGREL, 5",
    ".long in_3@IMGREL, 7",
    ".long in_5@IMGREL, 6",
    ".long in_5_ends@IMGREL, 5",
    ".long catch_all@IMGREL, 8",
    ".long catch_two@IMGREL, 9",
    ".long catch_two@IMGREL, 9",
    ".long catch_two@IMGREL, 9",
    ".text",
    // The one that calls it.
    ".globl calls_it",
    ".seh_proc calls_it",
    "calls_it:",
    "push rbp",
    ".seh_pushreg rbp",
    "sub rsp, 0x60",
    ".seh_stackalloc 0x60",
    "lea rbp, [rsp + 0x60]",
    ".seh_setframe rbp, 0x60",
    ".seh_endprologue",
    "mov qword ptr [rbp - 8], -2",
    "mov dword ptr [rbp - 0x10], 0",
    "calls:",
    "call the_function",
    "nop",
    "came_back:",
    "mov eax, [rbp - 0x10]",
    "add rsp, 0x60",
    "pop rbp",
    "ret",
    ".seh_handler __CxxFrameHandler3, @unwind, @except",
    ".seh_handlerdata",
    ".long all_tables@IMGREL",
    ".text",
    ".seh_endproc",
    catch_begins!("catches_all"),
    "mov dword ptr [rbp - 0x10], 1",
    catch_ends!("came_back", "all_tables"),
    ".section .rdata, \"dr\"",
    ".p2align 2",
    "all_tables:",
    ".long 0x19930522, 2, all_states@IMGREL, 1, all_tries@IMGREL, 4, all_places@IMGREL, 0x58, 0, 1",
    "all_states: .long -1, 0, -1, 0",
    "all_tries: .long 0, 0, 1, 1, for_every@IMGREL",
    "for_every: .long 0x40, 0, 0, catches_all@IMGREL, 0x38",
    "all_places:",
    ".long calls_it@IMGREL, -1",
    ".long calls@IMGREL, 0",
    ".long came_back@IMGREL, -1",
    ".long catches_all@IMGREL, 1",
    // What is thrown: a number of four bytes, with one type.
    ".globl throws_one",
    "throws_one: .long 0, drops@IMGREL, 0, kinds_one@IMGREL",
    "kinds_one: .long 1, kind_one@IMGREL",
    "kind_one: .long 0, type_one@IMGREL, 0, -1, 0, 4, 0",
    ".globl throws_two",
    "throws_two: .long 0, drops@IMGREL, 0, kinds_two@IMGREL",
    "kinds_two: .long 1, kind_two@IMGREL",
    "kind_two: .long 0, type_two@IMGREL, 0, -1, 0, 4, 0",
    // Two addresses, and a name. Whoever compares them may write into the second one.
    ".data",
    ".p2align 3",
    "type_one: .quad 0, 0",
    ".asciz \".?AUOne@@\"",
    ".p2align 3",
    "type_two: .quad 0, 0",
    ".asciz \".?AUTwo@@\"",
    ".text",
);

unsafe fn asks(plan: &[(u32, u32)]) {
    say(b"plan");
    for place in &PLAN {
        place.store(0, SeqCst);
    }
    for (place, what) in plan {
        PLAN[*place as usize].store(*what, SeqCst);
        let what: &[u8] = if *what == ONE { b":One" } else { b":Two" };
        say(&[b' ', b'0' + *place as u8]);
        say(what);
    }
    say(b" =>");
    let out = calls_it();
    say(if out == 0 { b" end" } else { b" out" });
    ends_the_line();
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        // The compiler sees only its address in the tables.
        core::hint::black_box(__CxxFrameHandler3 as *const ());
        asks(&[]);
        // From the function itself.
        for place in [1, 6, 8] {
            asks(&[(place, ONE)]);
            asks(&[(place, TWO)]);
        }
        // From each place in the inner `catch`, and from the one inside of that.
        for what in [ONE, TWO] {
            asks(&[(1, ONE), (2, what)]);
            asks(&[(1, ONE), (3, what)]);
            asks(&[(1, ONE), (5, what)]);
            asks(&[(1, ONE), (3, ONE), (4, what)]);
            asks(&[(1, ONE), (3, TWO), (5, what)]);
        }
        // After a `catch` has ended, and from the outer one.
        for what in [ONE, TWO] {
            asks(&[(1, ONE), (6, what)]);
            asks(&[(1, ONE), (3, ONE), (6, what)]);
            asks(&[(1, TWO), (7, what)]);
            asks(&[(1, TWO), (8, what)]);
            asks(&[(1, ONE), (2, TWO), (7, what)]);
            asks(&[(1, ONE), (3, ONE), (4, TWO), (7, what)]);
            asks(&[(1, ONE), (3, ONE), (4, TWO), (8, what)]);
        }
        // As often as anybody wants.
        asks(&[(1, ONE), (3, ONE), (4, TWO), (7, TWO)]);
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

//! Clean-room x86_64 Windows console fixture asking how an exception goes through
//! the frames of a program: what one step up does to the registers, which handler
//! hears what, and what a frame gets back when it takes the exception.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! The first part never runs the functions that it asks about. It shows each to
//! `RtlVirtualUnwind`, with a stack that it has filled itself. Word 3 of that
//! stack holds a value that is printed as `s[3]`. So a line says from which word a
//! register came back.
//!
//! The second part has two real frames, and each has the same handler. The outer
//! one is number 1, the inner one number 2.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ffi::c_void;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    RaiseException, RtlLookupFunctionEntry, RtlUnwindEx, RtlVirtualUnwind, CONTEXT,
    CONTEXT_ALL_AMD64, DISPATCHER_CONTEXT, EXCEPTION_RECORD, UNW_FLAG_EHANDLER, UNW_FLAG_UHANDLER,
};
use windows_sys::Win32::System::Threading::ExitProcess;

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

impl Line {
    fn new() -> Self {
        Line {
            bytes: [0; 256],
            len: 0,
        }
    }

    unsafe fn say(mut self) {
        let _ = self.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            self.bytes.as_ptr(),
            self.len as u32,
            &mut written,
            null_mut(),
        );
    }
}

macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line::new();
        let _ = write!(line, $($text)*);
        line.say();
    }};
}

// Functions with every kind of unwind code. Nobody ever calls them. A label
// stands behind each instruction that the unwinder may find a thread at.
global_asm!(
    // Two registers on the stack.
    ".seh_proc pushes",
    "pushes:",
    "push rbx",
    ".seh_pushreg rbx",
    "pushes_1:",
    "push r14",
    ".seh_pushreg r14",
    ".seh_endprologue",
    "pushes_in:",
    "nop",
    "pushes_pop:",
    "pop r14",
    "pushes_pop_2:",
    "pop rbx",
    "pushes_ret:",
    "ret",
    ".seh_endproc",
    // Room of three sizes. Each has a code of its own.
    ".seh_proc small",
    "small:",
    "sub rsp, 0x80",
    ".seh_stackalloc 0x80",
    ".seh_endprologue",
    "small_in:",
    "nop",
    "small_add:",
    "add rsp, 0x80",
    "small_ret:",
    "ret",
    ".seh_endproc",
    ".seh_proc large",
    "large:",
    "sub rsp, 0x88",
    ".seh_stackalloc 0x88",
    ".seh_endprologue",
    "large_in:",
    "nop",
    "add rsp, 0x88",
    "ret",
    ".seh_endproc",
    ".seh_proc huge",
    "huge:",
    "sub rsp, 0x80008",
    ".seh_stackalloc 0x80008",
    ".seh_endprologue",
    "huge_in:",
    "nop",
    "add rsp, 0x80008",
    "ret",
    ".seh_endproc",
    // Its stack pointer may be anywhere, and another register says where it was.
    ".seh_proc frame",
    "frame:",
    "push rbp",
    ".seh_pushreg rbp",
    "frame_pushed:",
    "sub rsp, 0x40",
    ".seh_stackalloc 0x40",
    "frame_sub:",
    "lea rbp, [rsp + 0x20]",
    ".seh_setframe rbp, 0x20",
    ".seh_endprologue",
    "frame_in:",
    "nop",
    "frame_lea:",
    "lea rsp, [rbp + 0x20]",
    "frame_pop:",
    "pop rbp",
    "ret",
    ".seh_endproc",
    // Registers that are moved into room that is there already.
    ".seh_proc saves",
    "saves:",
    "sub rsp, 0x48",
    ".seh_stackalloc 0x48",
    "saves_sub:",
    "mov [rsp + 0x40], rdi",
    ".seh_savereg rdi, 0x40",
    "saves_rdi:",
    "movaps [rsp + 0x20], xmm6",
    ".seh_savexmm xmm6, 0x20",
    ".seh_endprologue",
    "saves_in:",
    "nop",
    "movaps xmm6, [rsp + 0x20]",
    "mov rdi, [rsp + 0x40]",
    "add rsp, 0x48",
    "ret",
    ".seh_endproc",
    // The same, so far away that the distance needs another code.
    ".seh_proc saves_far",
    "saves_far:",
    "sub rsp, 0x100018",
    ".seh_stackalloc 0x100018",
    "mov [rsp + 0x80008], r15",
    ".seh_savereg r15, 0x80008",
    "movaps [rsp + 0x100000], xmm15",
    ".seh_savexmm xmm15, 0x100000",
    ".seh_endprologue",
    "saves_far_in:",
    "nop",
    "add rsp, 0x100018",
    "ret",
    ".seh_endproc",
    // What the CPU leaves on the stack when it's interrupted, without and with an
    // error code.
    ".seh_proc machine",
    "machine:",
    ".seh_pushframe",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "machine_in:",
    "nop",
    "pop rsi",
    "iretq",
    ".seh_endproc",
    ".seh_proc machine_code",
    "machine_code:",
    ".seh_pushframe @code",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "machine_code_in:",
    "nop",
    "pop rsi",
    "add rsp, 8",
    "iretq",
    ".seh_endproc",
    // One entry goes on where another one ends. The assembler would let the first one
    // cover both, and then a search could find either. So the data is written by hand.
    "chained:",
    "push rbx",
    "nop",
    "chained_part:",
    "push r12",
    "chained_in:",
    "nop",
    "pop r12",
    "nop",
    "pop rbx",
    "ret",
    "chained_end:",
    ".section .xdata,\"dr\"",
    ".p2align 2",
    "chained_first_data:",
    ".byte 1, 1, 1, 0",
    ".byte 1, 0x30, 0, 0",
    "chained_part_data:",
    ".byte 0x21, 2, 1, 0",
    ".byte 2, 0xc0, 0, 0",
    ".long chained@IMGREL, chained_part@IMGREL, chained_first_data@IMGREL",
    ".section .pdata,\"dr\"",
    ".p2align 2",
    ".long chained@IMGREL, chained_part@IMGREL, chained_first_data@IMGREL",
    ".long chained_part@IMGREL, chained_end@IMGREL, chained_part_data@IMGREL",
    ".text",
    // It ends with a jump to another function.
    ".seh_proc jumps",
    "jumps:",
    "push rbx",
    ".seh_pushreg rbx",
    ".seh_endprologue",
    "nop",
    "pop rbx",
    "jumps_jmp:",
    "jmp pushes",
    ".seh_endproc",
    // Or with a jump to wherever a register says, or a word in memory. The last two
    // differ in one bit that means nothing.
    ".seh_proc by_rax",
    "by_rax:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "by_rax_add:",
    "add rsp, 0x20",
    "by_rax_pop:",
    "pop rbx",
    "by_rax_jmp:",
    ".byte 0x48, 0xff, 0xe0",
    ".seh_endproc",
    ".seh_proc by_rax_short",
    "by_rax_short:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "by_rax_short_add:",
    "add rsp, 0x20",
    "by_rax_short_pop:",
    "pop rbx",
    "by_rax_short_jmp:",
    "jmp rax",
    ".seh_endproc",
    ".seh_proc by_word",
    "by_word:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "by_word_add:",
    "add rsp, 0x20",
    "by_word_pop:",
    "pop rbx",
    "by_word_jmp:",
    "jmp [rax]",
    ".seh_endproc",
    ".seh_proc by_word_r10",
    "by_word_r10:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "by_word_r10_add:",
    "add rsp, 0x20",
    "by_word_r10_pop:",
    "pop rbx",
    "by_word_r10_jmp:",
    ".byte 0x41, 0xff, 0x22",
    ".seh_endproc",
    ".seh_proc by_word_r10_wide",
    "by_word_r10_wide:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "by_word_r10_wide_add:",
    "add rsp, 0x20",
    "by_word_r10_wide_pop:",
    "pop rbx",
    "by_word_r10_wide_jmp:",
    ".byte 0x49, 0xff, 0x22",
    ".seh_endproc",
    // The later part of a function that has a frame pointer. The assembler doesn't
    // repeat that in the later part's data, as the public page wants it. So the data
    // of both is written by hand here.
    "later:",
    "push rbp",
    "sub rsp, 0x60",
    "lea rbp, [rsp + 0x20]",
    "nop",
    "later_part:",
    "mov [rbp + 0x20], rsi",
    "later_in:",
    "nop",
    "ud2",
    "later_end:",
    ".section .xdata,\"dr\"",
    ".p2align 2",
    "later_first_data:",
    ".byte 1, 10, 3, 0x25",
    ".byte 10, 0x03, 5, 0xb2, 1, 0x50, 0, 0",
    "later_part_data:",
    ".byte 0x21, 4, 2, 0x25",
    ".byte 4, 0x64, 8, 0",
    ".long later@IMGREL, later_part@IMGREL, later_first_data@IMGREL",
    ".section .pdata,\"dr\"",
    ".p2align 2",
    ".long later@IMGREL, later_part@IMGREL, later_first_data@IMGREL",
    ".long later_part@IMGREL, later_end@IMGREL, later_part_data@IMGREL",
    ".text",
    // A handler for exceptions only, and one for unwinding only.
    ".seh_proc handles",
    "handles:",
    "push rbx",
    ".seh_pushreg rbx",
    "handles_1:",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "handles_in:",
    "nop",
    "handles_on:",
    "nop",
    "add rsp, 0x20",
    "handles_pop:",
    "pop rbx",
    "ret",
    ".seh_handler heard, @except",
    ".seh_handlerdata",
    ".long 0x1234",
    ".text",
    ".seh_endproc",
    ".seh_proc cleans",
    "cleans:",
    "sub rsp, 0x28",
    ".seh_stackalloc 0x28",
    ".seh_endprologue",
    "cleans_in:",
    "nop",
    "add rsp, 0x28",
    "ret",
    ".seh_handler heard, @unwind",
    ".seh_handlerdata",
    ".long 0x5678",
    ".text",
    ".seh_endproc",
    // No unwind data at all.
    "leaf:",
    "nop",
    "ret",
    // More ends with a jump. They stand here so that everything above keeps its place.
    ".seh_proc by_r9",
    "by_r9:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "add rsp, 0x20",
    "by_r9_pop:",
    "pop rbx",
    "by_r9_jmp:",
    ".byte 0x41, 0xff, 0xe1",
    ".seh_endproc",
    // The same with the bit that means nothing.
    ".seh_proc by_r9_wide",
    "by_r9_wide:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "add rsp, 0x20",
    "by_r9_wide_pop:",
    "pop rbx",
    "by_r9_wide_jmp:",
    ".byte 0x49, 0xff, 0xe1",
    ".seh_endproc",
    // The code itself says how far away the word is.
    ".seh_proc by_far_word",
    "by_far_word:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "add rsp, 0x20",
    "by_far_word_pop:",
    "pop rbx",
    "by_far_word_jmp:",
    ".byte 0xff, 0x25, 0, 0, 0, 0",
    ".seh_endproc",
    ".seh_proc by_far_word_wide",
    "by_far_word_wide:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "add rsp, 0x20",
    "by_far_word_wide_pop:",
    "pop rbx",
    "by_far_word_wide_jmp:",
    ".byte 0x48, 0xff, 0x25, 0, 0, 0, 0",
    ".seh_endproc",
    ".seh_proc by_word_wide",
    "by_word_wide:",
    "push rbx",
    ".seh_pushreg rbx",
    "sub rsp, 0x20",
    ".seh_stackalloc 0x20",
    ".seh_endprologue",
    "nop",
    "add rsp, 0x20",
    "by_word_wide_pop:",
    "pop rbx",
    "by_word_wide_jmp:",
    ".byte 0x48, 0xff, 0x20",
    ".seh_endproc",
    // Compilers get a little room with a push, and give it back with a pop into a register that belongs to nobody.
    ".seh_proc room",
    "room:",
    "push rax",
    ".seh_stackalloc 8",
    ".seh_endprologue",
    "room_in:",
    "nop",
    "room_pop:",
    "pop rcx",
    "room_ret:",
    "ret",
    ".seh_handler heard, @except",
    ".seh_handlerdata",
    ".long 0x4321",
    ".text",
    ".seh_endproc",
);

macro_rules! places {
    ($($name:ident)*) => {
        #[allow(dead_code)]
        extern "system" {
            $(fn $name();)*
        }
    };
}
places!(
    pushes pushes_1 pushes_in pushes_pop pushes_pop_2 pushes_ret
    small_in small_add small_ret large_in huge_in
    frame frame_pushed frame_sub frame_in frame_lea frame_pop
    saves_sub saves_rdi saves_in saves_far_in
    machine_in machine_code_in chained_in jumps_jmp
    by_rax_add by_rax_pop by_rax_jmp by_rax_short_pop by_rax_short_jmp
    by_word_pop by_word_jmp by_word_r10_pop by_word_r10_jmp
    by_word_r10_wide_pop by_word_r10_wide_jmp later_part later_in
    handles handles_1 handles_in handles_on handles_pop cleans_in leaf
    by_r9_pop by_r9_jmp by_r9_wide_pop by_r9_wide_jmp
    by_far_word_pop by_far_word_jmp by_far_word_wide_pop by_far_word_wide_jmp
    by_word_wide_pop by_word_wide_jmp
    room_in room_pop room_ret
);
type Place = unsafe extern "system" fn();

/// The stack that `RtlVirtualUnwind` sees. The program never runs on it.
const WORDS: usize = 0x3_0000;
#[repr(C, align(16))]
struct Words([u64; WORDS]);
static mut STACK: Words = Words([0; WORDS]);
/// Where the stack pointer is. Words below it are there too.
const TOP: usize = 0x100;
const WORD: u64 = 0x5ac4_0000_0000_0000;

/// The registers. Windows wants them aligned to 16 bytes.
#[repr(C, align(16))]
struct Registers(CONTEXT);
static mut REGISTERS: Registers = Registers(unsafe { core::mem::zeroed() });

/// What a register holds: a word of the stack above the stack pointer, or a
/// distance from that pointer, or something else.
struct Held(u64);
impl core::fmt::Display for Held {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        if self.0 & 0xffff_0000_0000_0000 == WORD {
            let word = (self.0 & 0xffff_ffff) as i64 - TOP as i64;
            return write!(f, "s[{word:#x}]");
        }
        let distance = self.0.wrapping_sub(top()) as i64;
        if distance.unsigned_abs() < 8 * WORDS as u64 {
            return write!(f, "rsp{distance:+#x}");
        }
        write!(f, "{:#x}", self.0)
    }
}
fn top() -> u64 {
    addr_of!(STACK) as u64 + 8 * TOP as u64
}

/// The names in the order in which the CPU numbers them.
const NAMES: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];
fn general(of: &CONTEXT) -> [u64; 16] {
    [
        of.Rax, of.Rcx, of.Rdx, of.Rbx, of.Rsp, of.Rbp, of.Rsi, of.Rdi, of.R8, of.R9, of.R10,
        of.R11, of.R12, of.R13, of.R14, of.R15,
    ]
}

/// One step up from `at`. `rbp` is this far above the stack pointer.
unsafe fn up(question: &str, at: Place, rbp: u64, kind: u32) {
    let seen = &mut (*addr_of_mut!(REGISTERS)).0;
    *seen = core::mem::zeroed();
    seen.ContextFlags = CONTEXT_ALL_AMD64;
    seen.Rip = at as *const () as u64;
    let mark = |number: u64| 0x1000 + number;
    (seen.Rax, seen.Rcx, seen.Rdx, seen.Rbx) = (mark(0), mark(1), mark(2), mark(3));
    (seen.Rsp, seen.Rbp) = (top(), top() + rbp);
    (seen.Rsi, seen.Rdi, seen.R8, seen.R9) = (mark(6), mark(7), mark(8), mark(9));
    (seen.R10, seen.R11, seen.R12, seen.R13) = (mark(10), mark(11), mark(12), mark(13));
    (seen.R14, seen.R15) = (mark(14), mark(15));
    let before = general(seen);

    let mut base = 0u64;
    let entry = RtlLookupFunctionEntry(seen.Rip, &mut base, null_mut());
    if entry.is_null() {
        say!("{}: no entry", question);
        return;
    }
    let (mut data, mut frame) = (null_mut(), 0u64);
    let handler = RtlVirtualUnwind(
        kind,
        base,
        seen.Rip,
        entry,
        seen,
        &mut data,
        &mut frame,
        null_mut(),
    );
    let mut line = Line::new();
    let _ = write!(
        line,
        "{question}: rip {} frame {}",
        Held(seen.Rip),
        Held(frame)
    );
    for ((name, was), is) in NAMES.iter().zip(before).zip(general(seen)) {
        if was != is {
            let _ = write!(line, " {name} {}", Held(is));
        }
    }
    let vectors = &seen.Anonymous.Anonymous;
    for (name, it) in [("xmm6", vectors.Xmm6), ("xmm15", vectors.Xmm15)] {
        if it.Low != 0 || it.High != 0 {
            let _ = write!(line, " {name} {} {}", Held(it.Low), Held(it.High as u64));
        }
    }
    if let Some(handler) = handler {
        let ours = handler as *const () as usize == heard as *const () as usize;
        let data = *(data as *const u32);
        let _ = write!(line, " handler, ours: {ours}, data {data:#x}");
    }
    line.say();
}

unsafe fn steps() {
    let words = &mut (*addr_of_mut!(STACK)).0;
    for (index, word) in words.iter_mut().enumerate() {
        *word = WORD | index as u64;
    }
    say!("one step up");
    let plain = |question, at| up(question, at, 0x100, 0);
    plain("pushes, at its first byte", pushes);
    plain("pushes, after one", pushes_1);
    plain("pushes, inside", pushes_in);
    plain("pushes, before its first pop", pushes_pop);
    plain("pushes, before its last pop", pushes_pop_2);
    plain("pushes, before ret", pushes_ret);
    plain("small, inside", small_in);
    plain("small, before its add", small_add);
    plain("small, before ret", small_ret);
    plain("large, inside", large_in);
    plain("huge, inside", huge_in);
    plain("frame, at its first byte", frame);
    plain("frame, after the push", frame_pushed);
    plain("frame, before rbp is set", frame_sub);
    plain("frame, inside", frame_in);
    plain("frame, before its lea", frame_lea);
    plain("frame, before its pop", frame_pop);
    plain("saves, before the first", saves_sub);
    plain("saves, after rdi", saves_rdi);
    plain("saves, inside", saves_in);
    plain("saves far away, inside", saves_far_in);
    plain("chained, inside", chained_in);
    plain("jumps, before its jmp", jumps_jmp);
    plain("ends with jmp rax, before its add", by_rax_add);
    plain("ends with jmp rax, before its pop", by_rax_pop);
    plain("ends with jmp rax, before its jmp", by_rax_jmp);
    plain(
        "the same without a prefix, before its pop",
        by_rax_short_pop,
    );
    plain(
        "the same without a prefix, before its jmp",
        by_rax_short_jmp,
    );
    plain("ends with jmp [rax], before its pop", by_word_pop);
    plain("ends with jmp [rax], before its jmp", by_word_jmp);
    plain("ends with jmp [r10], before its pop", by_word_r10_pop);
    plain("ends with jmp [r10], before its jmp", by_word_r10_jmp);
    plain(
        "the same with a wide prefix, before its pop",
        by_word_r10_wide_pop,
    );
    plain(
        "the same with a wide prefix, before its jmp",
        by_word_r10_wide_jmp,
    );
    // The stack pointer isn't where the prologue has left it.
    plain("later part with a frame, at its first byte", later_part);
    plain("later part with a frame, inside", later_in);
    plain("leaf", leaf);

    // Here the words are what the CPU leaves: where it was, its code segment, its
    // flags, its stack pointer, and its stack segment.
    plain("machine frame", machine_in);
    plain("machine frame with a code", machine_code_in);

    plain("ends with jmp r9, before its pop", by_r9_pop);
    plain("ends with jmp r9, before its jmp", by_r9_jmp);
    plain("jmp r9 with a wide prefix, before its pop", by_r9_wide_pop);
    plain("jmp r9 with a wide prefix, before its jmp", by_r9_wide_jmp);
    plain("ends with jmp [rip + 0], before its pop", by_far_word_pop);
    plain("ends with jmp [rip + 0], before its jmp", by_far_word_jmp);
    plain(
        "jmp [rip + 0] with a wide prefix, before its pop",
        by_far_word_wide_pop,
    );
    plain(
        "jmp [rip + 0] with a wide prefix, before its jmp",
        by_far_word_wide_jmp,
    );
    plain(
        "jmp [rax] with a wide prefix, before its pop",
        by_word_wide_pop,
    );
    plain(
        "jmp [rax] with a wide prefix, before its jmp",
        by_word_wide_jmp,
    );
    plain("room by a push, inside", room_in);
    plain("room by a push, before its pop", room_pop);
    plain("room by a push, before ret", room_ret);

    for (kind, name) in [
        (UNW_FLAG_EHANDLER, "for exceptions"),
        (UNW_FLAG_UHANDLER, "for unwinding"),
    ] {
        say!("asked for a handler {}", name);
        let asks = |question, at| up(question, at, 0x100, kind);
        asks("handles, right behind its prologue", handles_in);
        asks("handles, further inside", handles_on);
        asks("handles, at its first byte", handles);
        asks("handles, inside its prologue", handles_1);
        asks("handles, before its pop", handles_pop);
        asks("cleans, inside", cleans_in);
        asks("room by a push, inside", room_in);
        asks("room by a push, before its pop", room_pop);
        asks("room by a push, before ret", room_ret);
    }
}

// Two frames that run. Each keeps what it must, gives its registers values of its
// own, and calls what it's told. The outer one looks at its registers when it's
// back, at `lands`: by returning, or because somebody unwound to there.
global_asm!(
    ".seh_proc outer",
    "outer:",
    "push rbp",
    ".seh_pushreg rbp",
    "push rbx",
    ".seh_pushreg rbx",
    "push rsi",
    ".seh_pushreg rsi",
    "push rdi",
    ".seh_pushreg rdi",
    "push r12",
    ".seh_pushreg r12",
    "push r13",
    ".seh_pushreg r13",
    "push r14",
    ".seh_pushreg r14",
    "push r15",
    ".seh_pushreg r15",
    "sub rsp, 0x38",
    ".seh_stackalloc 0x38",
    "movaps [rsp + 0x20], xmm6",
    ".seh_savexmm xmm6, 0x20",
    ".seh_endprologue",
    "mov [rip + BODIES], rsp",
    "mov ebx, 0x103",
    "mov ebp, 0x105",
    "mov esi, 0x106",
    "mov edi, 0x107",
    "mov r12d, 0x112",
    "mov r13d, 0x113",
    "mov r14d, 0x114",
    "mov r15d, 0x115",
    "mov eax, 0x116",
    "movd xmm6, eax",
    "call inner",
    "outer_back:",
    "mov eax, 0x99",
    "lands:",
    "mov [rip + LANDED], rax",
    "mov [rip + LANDED + 8], rbx",
    "mov [rip + LANDED + 16], rbp",
    "mov [rip + LANDED + 24], rsi",
    "mov [rip + LANDED + 32], rdi",
    "mov [rip + LANDED + 40], r12",
    "mov [rip + LANDED + 48], r13",
    "mov [rip + LANDED + 56], r14",
    "mov [rip + LANDED + 64], r15",
    "movq [rip + LANDED + 72], xmm6",
    "mov [rip + LANDED + 80], rsp",
    "movaps xmm6, [rsp + 0x20]",
    "add rsp, 0x38",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "pop rbp",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 1",
    ".text",
    ".seh_endproc",
    // The stack pointer moves once more after the prologue.
    ".seh_proc inner",
    "inner:",
    "push rbp",
    ".seh_pushreg rbp",
    "push rbx",
    ".seh_pushreg rbx",
    "push rsi",
    ".seh_pushreg rsi",
    "push rdi",
    ".seh_pushreg rdi",
    "push r12",
    ".seh_pushreg r12",
    "push r13",
    ".seh_pushreg r13",
    "push r14",
    ".seh_pushreg r14",
    "push r15",
    ".seh_pushreg r15",
    "sub rsp, 0x38",
    ".seh_stackalloc 0x38",
    "movaps [rsp + 0x20], xmm6",
    ".seh_savexmm xmm6, 0x20",
    "lea rbp, [rsp + 0x30]",
    ".seh_setframe rbp, 0x30",
    ".seh_endprologue",
    "sub rsp, 0x40",
    "mov [rip + BODIES + 8], rsp",
    "mov ebx, 0x203",
    "mov esi, 0x206",
    "mov edi, 0x207",
    "mov r12d, 0x212",
    "mov r13d, 0x213",
    "mov r14d, 0x214",
    "mov r15d, 0x215",
    "mov eax, 0x216",
    "movd xmm6, eax",
    "call qword ptr [rip + FAILS]",
    "inner_back:",
    "nop",
    "movaps xmm6, [rbp - 0x10]",
    "lea rsp, [rbp + 8]",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rdi",
    "pop rsi",
    "pop rbx",
    "pop rbp",
    "ret",
    ".seh_handler heard, @except, @unwind",
    ".seh_handlerdata",
    ".long 2",
    ".text",
    ".seh_endproc",
    // It has no unwind data, and its second instruction faults.
    "reads_null:",
    "xor eax, eax",
    "mov al, byte ptr [rax]",
    "ret",
    "reads_end:",
    "nop",
);
places!(outer inner outer_back inner_back lands reads_null reads_end);

/// The stack pointer in each frame's body.
#[no_mangle]
static BODIES: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// What the outer frame has in its registers when it goes on.
#[no_mangle]
static LANDED: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];
/// What the inner frame calls.
#[no_mangle]
static FAILS: AtomicU64 = AtomicU64::new(0);

/// What the handlers do beside listening.
static PLAN: AtomicU32 = AtomicU32::new(0);
/// The outer frame takes every exception.
const TAKES: u32 = 0;
/// And the inner one raises another when it hears the first, once.
const RAISES_WHEN_ASKED: u32 = 1;
/// And the inner one raises another when it is unwound, once.
const RAISES_WHEN_UNWOUND: u32 = 2;
/// And the inner one says "go on" to an exception that can't, once.
const GOES_ON: u32 = 3;
/// Whether to say everything that a handler is told.
static ALL: AtomicU32 = AtomicU32::new(0);

const FIRST: u32 = 0xe000_0001;
const SECOND: u32 = 0xe000_0002;
/// "EXCEPTION_UNWINDING" and "EXCEPTION_EXIT_UNWIND" in the public header.
const UNWINDS: u32 = 0x2 | 0x4;
const RETURNED: usize = 0x77;

fn within(place: u64, from: Place, to: Place) -> bool {
    (from as *const () as u64..to as *const () as u64).contains(&place)
}

/// What a register of a frame has: one of the numbers that the frames give it, or
/// something of Windows' own. Addresses are different in each run.
struct Given(u64);
impl core::fmt::Display for Given {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let far = self.0.wrapping_sub(BODIES[1].load(SeqCst)) as i64;
        if self.0 < 0x1000 {
            write!(f, "{:#x}", self.0)
        } else if far.unsigned_abs() < 0x1_0000 {
            OnStack(self.0).fmt(f)
        } else {
            f.write_str("something else")
        }
    }
}

/// The place of a stack pointer: a distance from one of the two bodies.
struct OnStack(u64);
impl core::fmt::Display for OnStack {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (outer, inner) = (BODIES[0].load(SeqCst), BODIES[1].load(SeqCst));
        if self.0 >= outer {
            write!(f, "body 1 {:+#x}", self.0.wrapping_sub(outer) as i64)
        } else if self.0 >= inner {
            write!(f, "body 2 {:+#x}", self.0.wrapping_sub(inner) as i64)
        } else {
            f.write_str("below body 2")
        }
    }
}

#[no_mangle]
unsafe extern "system" fn heard(
    record: *mut EXCEPTION_RECORD,
    frame: *mut c_void,
    context: *mut CONTEXT,
    dispatcher: *mut c_void,
) -> u32 {
    let told = &*(dispatcher as *const DISPATCHER_CONTEXT);
    let who = *(told.HandlerData as *const u32);
    let (code, flags) = ((*record).ExceptionCode as u32, (*record).ExceptionFlags);
    say!("  frame {} hears {:#010x} flags {:#x}", who, code, flags);
    if ALL.load(SeqCst) != 0 {
        say_told(frame as u64, &*context, told);
    }
    let unwinds = flags & UNWINDS != 0;
    let plan = PLAN.load(SeqCst);
    if who == 2 {
        if plan == RAISES_WHEN_ASKED && !unwinds || plan == RAISES_WHEN_UNWOUND && unwinds {
            PLAN.store(TAKES, SeqCst);
            say!("  frame 2 raises another");
            RaiseException(SECOND, 0, 0, null());
        }
        if plan == GOES_ON && !unwinds {
            PLAN.store(TAKES, SeqCst);
            say!("  frame 2 says: go on");
            return 0;
        }
    }
    if who == 1 && !unwinds {
        say!("  frame 1 takes it");
        RtlUnwindEx(
            frame,
            lands as *const c_void,
            record,
            RETURNED as *const c_void,
            told.ContextRecord,
            told.HistoryTable,
        );
        say!("  the unwinding came back");
    }
    1
}

/// What a handler hears about its frame.
unsafe fn say_told(frame: u64, context: &CONTEXT, told: &DISPATCHER_CONTEXT) {
    let pc = told.ControlPc;
    let back = if within(pc, outer, lands) {
        pc.wrapping_sub(outer_back as *const () as u64)
    } else {
        pc.wrapping_sub(inner_back as *const () as u64)
    };
    say!(
        "    frame {}, the same twice: {}",
        OnStack(frame),
        frame == told.EstablisherFrame
    );
    let entry = &*told.FunctionEntry;
    let begins = told.ImageBase + u64::from(entry.BeginAddress);
    say!(
        "    pc after the call {:+}, the entry is of frame {}, handler ours: {}",
        back as i64,
        if begins == outer as *const () as u64 {
            1
        } else if begins == inner as *const () as u64 {
            2
        } else {
            0
        },
        told.LanguageHandler
            .is_some_and(|it| it as *const () as usize == heard as *const () as usize)
    );
    say!(
        "    target is lands: {}, scope {}",
        told.TargetIp == lands as *const () as u64,
        told.ScopeIndex
    );
    // The exception's own registers may be those of a function of Windows, so only
    // their place is told.
    let its = context;
    say!(
        "    the exception's registers: in {}, rsp {}",
        place(its.Rip),
        OnStack(its.Rsp)
    );
    let its = &*told.ContextRecord;
    say!(
        "    the dispatcher's registers: in {}, rsp {}, rbx {} r15 {}",
        place(its.Rip),
        OnStack(its.Rsp),
        Given(its.Rbx),
        Given(its.R15)
    );
}

/// Whose code this is.
fn place(at: u64) -> &'static str {
    if within(at, outer, lands) {
        "frame 1"
    } else if within(at, inner, reads_null) {
        "frame 2"
    } else if within(at, reads_null, reads_end) {
        "reads_null"
    } else {
        "elsewhere"
    }
}

unsafe extern "system" fn raises_first() {
    RaiseException(FIRST, 0, 0, null());
}
unsafe extern "system" fn raises_final() {
    RaiseException(FIRST, 1, 0, null());
}

unsafe fn run(question: &str, fails: Place, plan: u32, all: bool) {
    say!("{}", question);
    FAILS.store(fails as *const () as u64, SeqCst);
    PLAN.store(plan, SeqCst);
    ALL.store(all.into(), SeqCst);
    outer();
    let landed = |index: usize| LANDED[index].load(SeqCst);
    say!(
        "  goes on: rax {:#x} rbx {:#x} rbp {:#x} rsi {:#x} rdi {:#x} rsp {}",
        landed(0),
        landed(1),
        landed(2),
        landed(3),
        landed(4),
        OnStack(landed(10))
    );
    say!(
        "    r12 {:#x} r13 {:#x} r14 {:#x} r15 {:#x} xmm6 {:#x}",
        landed(5),
        landed(6),
        landed(7),
        landed(8),
        landed(9)
    );
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        steps();
        run("raised, and frame 1 takes it", raises_first, TAKES, true);
        run("a fault, and frame 1 takes it", reads_null, TAKES, true);
        run(
            "another one while frame 2 is asked",
            raises_first,
            RAISES_WHEN_ASKED,
            false,
        );
        run(
            "another one while frame 2 is unwound",
            raises_first,
            RAISES_WHEN_UNWOUND,
            false,
        );
        run(
            "frame 2 goes on, and it can't",
            raises_final,
            GOES_ON,
            false,
        );
        ExitProcess(0);
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

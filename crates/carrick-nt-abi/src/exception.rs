//! What a program is told when one of its instructions fails, as it lies in the program's memory. This is for x86-64.
//!
//! Citations:
//! - Microsoft Learn: `EXCEPTION_RECORD`
//!   <https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-exception_record>
//! - Microsoft Learn: `CONTEXT` for x86-64, and `XMM_SAVE_AREA32` in it
//!   <https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-context>
//! - Microsoft Learn: "x64 exception handling", `UWOP_PUSH_MACHFRAME`
//!   <https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64>
use carrick_wire::{laid_out, record, x86::StReg};
use core::mem::{offset_of, size_of};

record! {
    /// The upper halves of the 16 vector registers of AVX, which `CONTEXT` has no room for. The place is our own.
    ///
    /// Bare: as the CPU has them.
    pub struct UpperHalves(pub [[u64; 2]; 16]);
}
record! {
    /// `EXCEPTION_RECORD`: what has happened, and where.
    ///
    /// Bare: a status, flags, addresses, and arguments that mean something else for each status. The program can write there.
    pub struct ExceptionRecord {
        pub code: u32,
        pub flags: u32,
        /// The record of the exception during which this one came, or 0.
        pub before: u64,
        /// Where the instruction is.
        pub address: u64,
        /// How many of the arguments mean something.
        pub count: u32,
        pub unused: u32,
        pub arguments: [u64; 15],
    }
    /// The first part of `CONTEXT`: all registers but those for vectors and x87.
    ///
    /// Bare: whatever the program had in them. The program can write there.
    pub struct Registers {
        /// Room for the four arguments of a function, and two more. Nothing is in it.
        pub home: [u64; 6],
        /// `ContextFlags`: which parts of the record mean something.
        pub parts: u32,
        pub mxcsr: u32,
        pub cs: u16,
        pub ds: u16,
        pub es: u16,
        pub fs: u16,
        pub gs: u16,
        pub ss: u16,
        pub eflags: u32,
        pub debug: [u64; 6],
        pub rax: u64,
        pub rcx: u64,
        pub rdx: u64,
        pub rbx: u64,
        pub rsp: u64,
        pub rbp: u64,
        pub rsi: u64,
        pub rdi: u64,
        pub r8: u64,
        pub r9: u64,
        pub r10: u64,
        pub r11: u64,
        pub r12: u64,
        pub r13: u64,
        pub r14: u64,
        pub r15: u64,
        pub rip: u64,
    }
    /// `XMM_SAVE_AREA32`: x87, and the lower half of each vector register. `FXSAVE` writes the same, and there [`Rest::unused`]
    /// belongs to it.
    ///
    /// Bare: as the CPU has them.
    pub struct Float {
        pub fcw: u16,
        pub fsw: u16,
        pub ftw: u8,
        pub unused: u8,
        pub fop: u16,
        pub fip: u64,
        pub fdp: u64,
        pub mxcsr: u32,
        pub mxcsr_mask: u32,
        pub st: [StReg; 8],
        pub xmm: [[u64; 2]; 16],
    }
    /// The end of `CONTEXT`: room for vector registers that nobody fills any more, and what a debugger may ask for. All of it is zero.
    ///
    /// Bare: nothing of it means anything here.
    pub struct Rest {
        pub unused: [u64; 12],
        pub vectors: [[u64; 2]; 26],
        pub control: [u64; 2],
        /// The last branches and exceptions, for a debugger.
        pub last: [u64; 4],
    }
    /// `CONTEXT`: what a program had in its registers.
    pub struct Context {
        pub registers: Registers,
        pub float: Float,
        pub rest: Rest,
    }
    /// `EXCEPTION_POINTERS`: what a handler out of a list is called with, and the filter for what nobody handles.
    ///
    /// Bare: the addresses of an [`ExceptionRecord`] and of a [`Context`].
    pub struct Pointers {
        pub record: u64,
        pub context: u64,
    }
    /// `DISPATCHER_CONTEXT`: what the handler of a frame hears about the frame, from "x64 exception handling".
    ///
    /// Bare: addresses. The handler can write there.
    pub struct Dispatcher {
        /// Where the program was in this frame, and the image that this is in.
        pub pc: u64,
        pub image: u64,
        /// The function's entry in the image's list.
        pub function: u64,
        pub established: u64,
        /// Where the program goes on. Only in the second pass.
        pub target: u64,
        pub context: u64,
        pub handler: u64,
        pub data: u64,
        /// We don't keep one.
        pub history: u64,
        /// For the handler. It's 0 at first.
        pub scope: u32,
        pub unused: u32,
    }
    /// What a CPU leaves on the stack as it goes to a handler. The unwinder finds the program's own place in it.
    ///
    /// Bare: the interrupted registers.
    pub struct MachineFrame {
        pub rip: u64,
        pub cs: u64,
        pub eflags: u64,
        pub rsp: u64,
        pub ss: u64,
    }
    /// All of it, from the stack pointer upwards, as our `ntdll` finds it.
    pub struct Told {
        pub record: ExceptionRecord,
        /// Bare: it keeps what follows at a multiple of 16.
        pub unused: u64,
        pub upper: UpperHalves,
        pub context: Context,
        pub interrupted: MachineFrame,
    }
}
const _: () = {
    laid_out(size_of::<ExceptionRecord>() == 152);
    laid_out(size_of::<Registers>() == 256 && size_of::<Float>() == 416);
    laid_out(size_of::<Context>() == 1232);
    laid_out(offset_of!(Context, rest) == 0x2a0 && offset_of!(Context, rest.last) == 0x4b0);
    laid_out(offset_of!(Dispatcher, scope) == 72 && size_of::<Dispatcher>() == 80);
    laid_out(offset_of!(Registers, parts) == 48 && offset_of!(Registers, eflags) == 68);
    laid_out(offset_of!(Registers, rax) == 120 && offset_of!(Registers, rip) == 248);
    laid_out(offset_of!(Told, context) % 16 == 0 && offset_of!(Told, upper) % 16 == 0);
};
impl Registers {
    /// `CONTEXT_ALL` for x86-64: control, integer, segments, floating point and debug registers. Real Windows says so
    /// (`exceptions.json`, "registers told").
    ///
    /// Bare: `ContextFlags`.
    pub const ALL_PARTS: u32 = 0x0010_001f;
    /// The same without the debug registers, as `RtlCaptureContext` leaves it (`rust_names.json`).
    ///
    /// Bare: as above.
    pub const CAPTURED: u32 = 0x0010_000f;
    /// `CONTEXT_CONTROL` for x86-64: `rip`, `rsp`, the flags and two segments.
    ///
    /// Bare: a part of `ContextFlags`, like the next two.
    pub const CONTROL: u32 = 0x0010_0001;
    /// `CONTEXT_INTEGER`: the other general registers.
    pub const INTEGER: u32 = 0x0010_0002;
    /// `CONTEXT_FLOATING_POINT`: x87 and SSE.
    pub const FLOATING_POINT: u32 = 0x0010_0008;
    /// The code segment of a program with 64 bits, as the CPU has it.
    ///
    /// Bare: a selector.
    pub const CODE_SEGMENT: u16 = 0x33;
    /// Its stack segment.
    ///
    /// Bare: a selector.
    pub const STACK_SEGMENT: u16 = 0x2b;
}

//! The registers that a frame gives back.
use crate::{CodeVa, StackVa};
use carrick_nt_abi::exception::{Context, Float, Registers as Its};
use carrick_wire::wrong;

/// A general register. The CPU numbers them so, and unwind data does too ("Operation info").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are the CPU's")]
pub enum Register {
    Rax,
    Rcx,
    Rdx,
    Rbx,
    Rsp,
    Rbp,
    Rsi,
    Rdi,
    R8,
    R9,
    R10,
    R11,
    R12,
    R13,
    R14,
    R15,
}
impl Register {
    /// In the CPU's order.
    pub const ALL: [Register; 16] = [
        Register::Rax,
        Register::Rcx,
        Register::Rdx,
        Register::Rbx,
        Register::Rsp,
        Register::Rbp,
        Register::Rsi,
        Register::Rdi,
        Register::R8,
        Register::R9,
        Register::R10,
        Register::R11,
        Register::R12,
        Register::R13,
        Register::R14,
        Register::R15,
    ];
    /// Bare: the CPU's number for it. Only the lowest four bits count.
    pub(crate) fn numbered(number: u8) -> Register {
        let [first, .., last] = Self::ALL;
        let found = Self::ALL.get(usize::from(number & 15));
        // There are sixteen, so it's always there.
        found
            .copied()
            .unwrap_or(if number == 0 { first } else { last })
    }
}
/// One of `xmm0` to `xmm15`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VectorRegister(u8);
impl VectorRegister {
    /// Bare: the CPU's number for it. There are sixteen.
    pub const fn new(number: u8) -> Option<VectorRegister> {
        if number < 16 {
            Some(VectorRegister(number))
        } else {
            None
        }
    }
    pub(crate) fn numbered(number: u8) -> VectorRegister {
        VectorRegister(number & 15)
    }
}
/// What is in one of them.
///
/// Bare: a program's data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vector {
    /// The lower half.
    pub low: u64,
    /// The upper half.
    pub high: u64,
}

/// All that one step up from a frame can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registers {
    /// Where the program is, or where it goes on.
    pub pc: CodeVa,
    /// Bare: whatever the program has there.
    general: [u64; 16],
    vectors: [Vector; 16],
}
impl Registers {
    /// All others are zero.
    pub const fn new(pc: CodeVa) -> Registers {
        Registers {
            pc,
            general: [0; 16],
            vectors: [Vector { low: 0, high: 0 }; 16],
        }
    }
    /// Bare: whatever the program has there.
    pub fn get(&self, which: Register) -> u64 {
        self.general.get(which as usize).copied().unwrap_or(0)
    }
    /// Bare: whatever the program shall have there.
    pub fn set(&mut self, which: Register, to: u64) {
        if let Some(place) = self.general.get_mut(which as usize) {
            *place = to
        }
    }
    /// A vector register.
    pub fn vector(&self, VectorRegister(which): VectorRegister) -> Vector {
        let found = self.vectors.get(usize::from(which));
        found.copied().unwrap_or_default()
    }
    /// Changes one.
    pub fn set_vector(&mut self, VectorRegister(which): VectorRegister, to: Vector) {
        if let Some(place) = self.vectors.get_mut(usize::from(which)) {
            *place = to
        }
    }
    /// The stack pointer.
    pub fn sp(&self) -> StackVa {
        StackVa(self.get(Register::Rsp))
    }
    pub(crate) fn set_sp(&mut self, StackVa(to): StackVa) {
        self.set(Register::Rsp, to)
    }
    /// As a program finds them in `CONTEXT`.
    pub fn of(context: &Context) -> Registers {
        let its = &context.registers;
        let mut registers = Registers::new(CodeVa(its.rip));
        registers.general = [
            its.rax, its.rcx, its.rdx, its.rbx, its.rsp, its.rbp, its.rsi, its.rdi, its.r8, its.r9,
            its.r10, its.r11, its.r12, its.r13, its.r14, its.r15,
        ];
        for (to, [low, high]) in registers.vectors.iter_mut().zip(&context.float.xmm) {
            (to.low, to.high) = (*low, *high)
        }
        registers
    }
    /// Puts them there. All else in it stays as it was.
    pub fn put_into(&self, context: &mut Context) {
        let its = &mut context.registers;
        its.rip = self.pc.0;
        [
            its.rax, its.rcx, its.rdx, its.rbx, its.rsp, its.rbp, its.rsi, its.rdi, its.r8, its.r9,
            its.r10, its.r11, its.r12, its.r13, its.r14, its.r15,
        ] = self.general;
        for (to, from) in context.float.xmm.iter_mut().zip(&self.vectors) {
            *to = [from.low, from.high]
        }
    }
}

/// What of a `CONTEXT` may come back by [`only_what_counts`]. All of it is on the stack of whoever has the exception while handlers run, and that
/// may be short. So the rest isn't here.
#[derive(Clone, Copy, Debug)]
pub struct Before {
    registers: Its,
    float: Float,
}
impl Before {
    /// As they are now.
    pub fn of(context: &Context) -> Before {
        Before {
            registers: context.registers,
            float: context.float,
        }
    }
}
/// A handler says in `ContextFlags` which registers count when the program goes on. The others stay as they were when the exception came.
///
/// The segments and the debug registers are left to the kernel, which doesn't let a program change them.
pub fn only_what_counts(context: &mut Context, was: &Before) {
    let (its, was_there) = (&mut context.registers, &was.registers);
    let parts = its.parts;
    let counts = |part| parts & part == part || wrong!(EveryRegisterCounts);
    if !counts(Its::CONTROL) {
        (its.rip, its.rsp, its.eflags) = (was_there.rip, was_there.rsp, was_there.eflags)
    }
    if !counts(Its::INTEGER) {
        (its.rax, its.rcx, its.rdx) = (was_there.rax, was_there.rcx, was_there.rdx);
        (its.rbx, its.rbp) = (was_there.rbx, was_there.rbp);
        (its.rsi, its.rdi) = (was_there.rsi, was_there.rdi);
        (its.r8, its.r9, its.r10, its.r11) =
            (was_there.r8, was_there.r9, was_there.r10, was_there.r11);
        (its.r12, its.r13, its.r14, its.r15) =
            (was_there.r12, was_there.r13, was_there.r14, was_there.r15)
    }
    if !counts(Its::FLOATING_POINT) {
        its.mxcsr = was_there.mxcsr;
        context.float.clone_from(&was.float)
    }
}

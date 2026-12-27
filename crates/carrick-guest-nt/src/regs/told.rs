//! What the program had in its registers, as our library finds it, and back.
use super::{Extra, Regs};
use crate::{
    door::range,
    exception::{Exception, Stopped},
};
use carrick_arch::{Arch, UserVa};
use carrick_kernel::Cx;
use carrick_mem::{AccessError, Sys, Transfer, UserRange};
use carrick_nt_abi::exception::{
    Context, ExceptionRecord, Float, MachineFrame, Registers, Rest, Told, UpperHalves,
};
use carrick_wire::{
    bytes_of, laid_out, low_half, must, received, wrong,
    x86::{MxcsrBits, StReg, XSave},
};
use core::mem::offset_of;

/// Of the flags. A program is always interrupted, whatever it says, and bit 1 is always set.
const ALWAYS: u64 = 0x202;
/// "Trap flag": one instruction at a time.
const STEP: u64 = 1 << 8;
/// "Direction flag". It's clear when a function is called ("x64 calling convention").
const BACKWARDS: u64 = 1 << 10;
/// "Resume flag". The CPU sets it in what it keeps for a fault, and the core leaves it out.
const RESUME: u64 = 1 << 16;
/// Bits 0, 1 and 2 of XSTATE_BV.
const X87: u64 = 1;
const SSE: u64 = 1 << 1;
const AVX: u64 = 1 << 2;

/// Everything that isn't in [`Regs`].
struct Vectors {
    float: Float,
    upper: UpperHalves,
}
impl Vectors {
    /// `XSAVE` says which parts have anything in them. The others are as after a reset.
    fn of(from: &XSave) -> Vectors {
        let fresh = XSave::default();
        let has = |part: u64| from.xstate_bv & part != 0;
        let x87 = if has(X87) { from } else { &fresh };
        let sse = if has(SSE) { from } else { &fresh };
        let avx = if has(AVX) { from } else { &fresh };
        Vectors {
            float: Float {
                fcw: x87.fcw,
                fsw: x87.fsw,
                ftw: x87.ftw,
                unused: 0,
                fop: x87.fop,
                fip: x87.fip,
                fdp: x87.fdp,
                mxcsr: from.mxcsr,
                mxcsr_mask: MxcsrBits::of(from).get(),
                st: x87.st,
                xmm: sse.xmm,
                rest: [0; 12],
            },
            upper: UpperHalves(avx.ymm_hi),
        }
    }
    /// Any value may be in them. [`Extra::set_vectors_with`] leaves out what the CPU would refuse.
    fn go_to(&self, to: &mut XSave) {
        let Vectors {
            float,
            upper: UpperHalves(upper),
        } = self;
        to.fcw = float.fcw;
        to.fsw = float.fsw;
        to.ftw = float.ftw;
        to.fop = float.fop;
        to.fip = float.fip;
        to.fdp = float.fdp;
        to.mxcsr = float.mxcsr;
        // What is behind the 80 bits of a register is nobody's.
        to.st = float.st.map(|its| StReg {
            reserved: [0; 6],
            ..its
        });
        to.xmm = float.xmm;
        if !wrong!(UpperHalvesAreForgotten) {
            to.ymm_hi = *upper
        }
        to.xstate_bv = X87 | SSE | AVX
    }
}
fn registers(regs: &Regs, extra: &Extra) -> Registers {
    Registers {
        home: [0; 6],
        parts: Registers::ALL_PARTS,
        mxcsr: extra.vectors().mxcsr,
        cs: Registers::CODE_SEGMENT,
        ds: extra.ds,
        es: extra.es,
        fs: extra.fs,
        gs: extra.gs,
        ss: Registers::STACK_SEGMENT,
        eflags: low_half(regs.rflags),
        debug: [0; 6],
        rax: regs.rax,
        rcx: regs.rcx,
        rdx: regs.rdx,
        rbx: regs.rbx,
        rsp: regs.rsp,
        rbp: regs.rbp,
        rsi: regs.rsi,
        rdi: regs.rdi,
        r8: regs.r8,
        r9: regs.r9,
        r10: regs.r10,
        r11: regs.r11,
        r12: regs.r12,
        r13: regs.r13,
        r14: regs.r14,
        r15: regs.r15,
        rip: regs.rip,
    }
}
fn regs(from: &Registers) -> Regs {
    Regs {
        rax: from.rax,
        rcx: from.rcx,
        rdx: from.rdx,
        rbx: from.rbx,
        rbp: from.rbp,
        rsi: from.rsi,
        rdi: from.rdi,
        r8: from.r8,
        r9: from.r9,
        r10: from.r10,
        r11: from.r11,
        r12: from.r12,
        r13: from.r13,
        r14: from.r14,
        r15: from.r15,
        rsp: from.rsp,
        rip: from.rip,
        rflags: from.eflags.into(),
    }
}
/// The place of a [`Told`] below this stack pointer.
///
/// Bare: whatever the program had in its register.
fn below(sp: u64) -> Option<(UserVa, UserRange)> {
    let lowest = sp.checked_sub(size_of::<Told>() as u64)?;
    let start = UserVa::new(lowest & !15)?;
    Some((start, range(start.get(), size_of::<Told>())?))
}

/// Nowhere in the program's half.
const NOWHERE: AccessError = AccessError::Fault { done: 0 };
/// `told` writes one of these after the other.
const _: () = {
    laid_out(offset_of!(Told, unused) == size_of::<ExceptionRecord>());
    laid_out(offset_of!(Told, upper) == offset_of!(Told, unused) + size_of::<u64>());
    laid_out(offset_of!(Told, context) == offset_of!(Told, upper) + size_of::<UpperHalves>());
    laid_out(offset_of!(Told, interrupted) == offset_of!(Told, context) + size_of::<Context>());
};
const NOTHING: Rest = Rest {
    vectors: [[0; 2]; 26],
    control: [0; 6],
};

/// Writes a [`Told`] below the program's stack pointer, and the program goes on at `exceptions`.
pub(super) fn told<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Exception,
    exceptions: UserVa,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut was = cx.regs().clone();
    match what.stopped {
        Stopped::At => was.rflags |= RESUME,
        // The CPU is behind the one byte of `int3`, and Windows says where that byte is. For the form with two bytes it goes back by one too.
        Stopped::ForADebugger if wrong!(ABreakpointIsBehindItself) => {}
        Stopped::ForADebugger => was.rip = was.rip.wrapping_sub(1),
        Stopped::AfterAStep => was.rflags &= !STEP,
    }
    was.rflags |= ALWAYS;
    let (start, place) = below(was.rsp).ok_or(NOWHERE)?;
    write(cx, what, &was, place)?;
    // The others stay as they were, so whoever looks for the program's own functions from here finds what they had.
    *cx.regs() = Regs {
        rcx: start.get(),
        rsp: start.get(),
        rip: exceptions.get(),
        rflags: was.rflags & !(STEP | BACKWARDS | RESUME),
        ..was
    };
    Ok(())
}
#[inline(never)]
fn write<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Exception,
    was: &Regs,
    place: UserRange,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut its = None;
    cx.extra(|extra| its = Some((registers(was, extra), Vectors::of(extra.vectors()))));
    let (registers, Vectors { float, upper }) = must(its, "`extra` calls it once");
    let record = what.record(was.rip);
    let interrupted = MachineFrame {
        rip: was.rip,
        cs: Registers::CODE_SEGMENT.into(),
        eflags: was.rflags,
        rsp: was.rsp,
        ss: Registers::STACK_SEGMENT.into(),
    };
    let mut to = Transfer::new(&cx.space, place);
    for piece in [
        bytes_of(&record),
        bytes_of(&0u64),
        bytes_of(&upper),
        bytes_of(&registers),
        bytes_of(&float),
        bytes_of(&NOTHING),
        bytes_of(&interrupted),
    ] {
        to.put_bytes(&mut cx.at, &cx.me, piece)?
    }
    Ok(())
}

/// The thread has the registers that the program has written there. Until all of it is here, nothing has changed.
///
/// Bare: the addresses of a `CONTEXT` and of [`UpperHalves`], as the program has them.
pub(super) fn goes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    upper: u64,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let context = range(context, size_of::<Context>()).ok_or(NOWHERE)?;
    let upper = range(upper, size_of::<UpperHalves>()).ok_or(NOWHERE)?;
    let mut from = Transfer::new(&cx.space, context);
    let registers: Registers = received(|to| from.get(&mut cx.at, &cx.me, to))?;
    let float = received(|to| from.get(&mut cx.at, &cx.me, to))?;
    let mut from = Transfer::new(&cx.space, upper);
    let upper = received(|to| from.get(&mut cx.at, &cx.me, to))?;
    let vectors = Vectors { float, upper };
    cx.extra(|extra| extra.set_vectors_with(|all| vectors.go_to(all)));
    *cx.regs() = regs(&registers);
    Ok(())
}

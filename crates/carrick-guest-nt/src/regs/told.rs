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
    Record, bytes_of, laid_out, low_half, must, received, wrong,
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
/// "Nested task" and "alignment check". Windows takes them out of what a handler gives back (`handler_rules.json`).
const NOT_FROM_A_HANDLER: u64 = 1 << 14 | 1 << 18;
/// Bits 0, 1 and 2 of XSTATE_BV.
const X87: u64 = 1;
const SSE: u64 = 1 << 1;
const AVX: u64 = 1 << 2;
pub(super) const X87_AND_SSE: u64 = X87 | SSE;

/// x87 and SSE as they are after a reset.
pub(super) const FRESH: Float = Float {
    fcw: 0x037f,
    fsw: 0,
    ftw: 0,
    unused: 0,
    fop: 0,
    fip: 0,
    fdp: 0,
    mxcsr: 0,
    mxcsr_mask: 0,
    st: [StReg {
        mantissa: 0,
        exponent_sign: 0,
        reserved: [0; 6],
    }; 8],
    xmm: [[0; 2]; 16],
};
/// `XSAVE` says which parts have anything in them. The others are as after a reset, and `to` is that already.
pub(super) fn take_float(from: &XSave, to: &mut Float) {
    to.mxcsr = from.mxcsr;
    to.mxcsr_mask = MxcsrBits::of(from).get();
    if from.xstate_bv & X87 != 0 {
        to.fcw = from.fcw;
        to.fsw = from.fsw;
        to.ftw = from.ftw;
        to.fop = from.fop;
        to.fip = from.fip;
        to.fdp = from.fdp;
        to.st = from.st
    }
    if from.xstate_bv & SSE != 0 {
        to.xmm = from.xmm
    }
}
/// The other way. Any value may be in them: [`Extra::set_vectors_with`] leaves out what the CPU would refuse.
///
/// `CONTEXT` has two places for `mxcsr`. The one beside the general registers counts (`handler_rules.json`).
fn give(float: &Float, mxcsr: u32, upper: &UpperHalves, to: &mut XSave) {
    x87_and_sse(float, mxcsr, to);
    if !wrong!(UpperHalvesAreForgotten) {
        to.ymm_hi = upper.0
    }
    to.xstate_bv |= AVX
}
/// All but the upper halves.
pub(super) fn x87_and_sse(float: &Float, mxcsr: u32, to: &mut XSave) {
    to.fcw = float.fcw;
    to.fsw = float.fsw;
    to.ftw = float.ftw;
    to.fop = float.fop;
    to.fip = float.fip;
    to.fdp = float.fdp;
    to.mxcsr = if wrong!(TheOtherMxcsrCounts) {
        float.mxcsr
    } else {
        mxcsr
    };
    to.st = float.st;
    to.xmm = float.xmm;
    to.xstate_bv |= X87_AND_SSE
}
/// `put_registers` knows the rest.
pub(super) fn registers(regs: &Regs) -> Registers {
    Registers {
        home: [0; 6],
        parts: Registers::ALL_PARTS,
        mxcsr: 0,
        cs: Registers::CODE_SEGMENT,
        ds: 0,
        es: 0,
        fs: 0,
        gs: 0,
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
/// Windows takes the lower 48 bits of an address that somebody else chooses for a thread, and the others are like the highest of them, as the CPU
/// wants it (`thread_stops.json`). So no thread is ever at an address that can't be.
///
/// Bare: whatever the program has written.
fn that_can_be(address: u64) -> u64 {
    if wrong!(AThreadIsAtNoAddress) {
        return address;
    }
    ((address << 16).cast_signed() >> 16).cast_unsigned()
}
pub(super) fn regs(from: &Registers) -> Regs {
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
        rip: that_can_be(from.rip),
        rflags: if wrong!(AHandlerSetsEveryFlag) {
            from.eflags.into()
        } else {
            u64::from(from.eflags) & !NOT_FROM_A_HANDLER
        },
    }
}
/// The place of a [`Told`] below this stack pointer.
///
/// Bare: whatever the program had in its register.
fn below(sp: u64) -> Option<(UserVa, UserRange)> {
    // Nothing more than that: the stack may be short, and the program's handlers need some of it too.
    let more = if wrong!(AnExceptionHasMuchRoom) {
        2048
    } else {
        0
    };
    let lowest = sp.checked_sub(size_of::<Told>() as u64 + more)?;
    let start = UserVa::new(lowest & !15)?;
    Some((start, range(start.get(), size_of::<Told>())?))
}

/// Nowhere in the program's half.
pub(super) const NOWHERE: AccessError = AccessError::Fault { done: 0 };
/// `write` puts one of these behind the other.
const _: () = {
    laid_out(size_of::<ExceptionRecord>() == 152 && offset_of!(Told, unused) == 152);
    laid_out(size_of::<UpperHalves>() == 256 && offset_of!(Told, upper) == 160);
    laid_out(size_of::<Context>() == 1232 && offset_of!(Told, context) == 416);
    laid_out(offset_of!(Told, interrupted) == 1648);
};
const NOTHING: Rest = Rest {
    unused: [0; 12],
    vectors: [[0; 2]; 26],
    control: [0; 2],
    last: [0; 4],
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
/// From the lowest address up. Each piece has a function of its own, so that they never lie on the kernel's stack together.
fn write<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Exception,
    was: &Regs,
    place: UserRange,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let rest = put_record(cx, what, was, place)?;
    let rest = put_upper(cx, rest)?;
    let rest = put_registers(cx, was, rest)?;
    let rest = put_float(cx, rest)?;
    let rest = put(cx, rest, &NOTHING)?;
    let interrupted = MachineFrame {
        rip: was.rip,
        cs: Registers::CODE_SEGMENT.into(),
        eflags: was.rflags,
        rsp: was.rsp,
        ss: Registers::STACK_SEGMENT.into(),
    };
    put(cx, rest, &interrupted)?;
    Ok(())
}
/// Says what of the range is left.
fn put<S: Sys>(
    cx: &mut Cx<'_, S>,
    to: UserRange,
    piece: &impl Record,
) -> Result<UserRange, AccessError> {
    let piece = bytes_of(piece);
    let (its, rest) = must(to.split_at(piece.len()), "it's a part of `Told`");
    Transfer::new(&cx.space, its).put_bytes(&mut cx.at, &cx.me, piece)?;
    Ok(rest)
}
#[inline(never)]
fn put_record<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Exception,
    was: &Regs,
    to: UserRange,
) -> Result<UserRange, AccessError> {
    let rest = put(cx, to, &what.record(was.rip))?;
    put(cx, rest, &0u64)
}
#[inline(never)]
fn put_upper<S: Sys>(cx: &mut Cx<'_, S>, to: UserRange) -> Result<UserRange, AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut upper = UpperHalves([[0; 2]; 16]);
    cx.extra(|extra| {
        let from = extra.vectors();
        if from.xstate_bv & AVX != 0 {
            upper.0 = from.ymm_hi
        }
    });
    put(cx, to, &upper)
}
#[inline(never)]
fn put_registers<S: Sys>(
    cx: &mut Cx<'_, S>,
    was: &Regs,
    to: UserRange,
) -> Result<UserRange, AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut its = registers(was);
    cx.extra(|extra| {
        its.mxcsr = extra.vectors().mxcsr;
        (its.ds, its.es, its.fs, its.gs) = (extra.ds, extra.es, extra.fs, extra.gs)
    });
    put(cx, to, &its)
}
#[inline(never)]
fn put_float<S: Sys>(cx: &mut Cx<'_, S>, to: UserRange) -> Result<UserRange, AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut float = FRESH;
    cx.extra(|extra| take_float(extra.vectors(), &mut float));
    put(cx, to, &float)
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
    let float = context.split_at(size_of::<Registers>()).ok_or(NOWHERE)?.1;
    let (next, mxcsr) = get_registers(cx, context)?;
    vectors_go_on(cx, float, mxcsr, upper)?;
    *cx.regs() = next;
    Ok(())
}
#[inline(never)]
pub(super) fn get<S: Sys, T: Record>(
    cx: &mut Cx<'_, S>,
    from: UserRange,
) -> Result<T, AccessError> {
    let mut from = Transfer::new(&cx.space, from);
    received(|to| from.get(&mut cx.at, &cx.me, to))
}
/// For a large one: whoever has two of them has no room for what `get` returns.
#[inline(never)]
pub(super) fn get_into<S: Sys, T: Record>(
    cx: &mut Cx<'_, S>,
    from: UserRange,
    to: &mut T,
) -> Result<(), AccessError> {
    *to = get(cx, from)?;
    Ok(())
}
#[inline(never)]
fn get_registers<S: Sys>(cx: &mut Cx<'_, S>, from: UserRange) -> Result<(Regs, u32), AccessError> {
    let its: Registers = get(cx, from)?;
    Ok((regs(&its), its.mxcsr))
}
#[inline(never)]
fn vectors_go_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    float: UserRange,
    mxcsr: u32,
    upper: UserRange,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut its = FRESH;
    let mut its_upper = UpperHalves([[0; 2]; 16]);
    get_into(cx, float, &mut its)?;
    get_into(cx, upper, &mut its_upper)?;
    cx.extra(|extra| extra.set_vectors_with(|all| give(&its, mxcsr, &its_upper, all)));
    Ok(())
}

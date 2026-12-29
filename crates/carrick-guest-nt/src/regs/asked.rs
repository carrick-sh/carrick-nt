//! Between a program's `CONTEXT` and a [`Question`], one part after the other. Whatever its flags don't name stays as it is, on both sides.
use super::{
    Extra, Regs,
    told::{FRESH, NOWHERE, X87_AND_SSE, get, get_into, registers, regs, take_float, x87_and_sse},
};
use crate::{
    door::{Early, not_copied, probe_writable, range},
    stops::{Question, Wish},
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{AccessError, Sys, Transfer};
use carrick_nt_abi::{
    NtStatus,
    exception::{Context, Float, Registers},
};
use carrick_wire::{Record, bytes_of, must, wrong};
use core::mem::offset_of;

/// Of the flags. A program is always interrupted. The core keeps this bit for nobody who has run. So if it's there, somebody has set the flags since.
const INTERRUPTED: u64 = 1 << 9;
/// Always set while a program runs. In flags that somebody has set, Windows doesn't show it before (`thread_stops.json`).
const ALWAYS: u64 = 1 << 1;
/// The flags that somebody else can set for a thread (the same recording).
const A_PROGRAMS: u64 = 1 << 21 | 1 << 16 | 1 << 11 | 1 << 10 | 1 << 8 | 0xd5;

/// The last branches and exceptions, which nobody records.
const NO_BRANCHES: [u64; 4] = [0; 4];

/// `ContextFlags`: which parts of a record count.
///
/// Bare: as "`CONTEXT`" has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts(u32);
impl Parts {
    /// Of this CPU. If a program leaves it out, or names another one, it's this one all the same (`thread_stops.json`).
    const OF_X86_64: u32 = 0x10_0000;
    /// `rip`, `rsp`, the flags, and the segments of both.
    const CONTROL: u32 = 1;
    /// All other general registers.
    const INTEGER: u32 = 1 << 1;
    const SEGMENTS: u32 = 1 << 2;
    /// x87, SSE and `mxcsr`.
    const FLOATING_POINT: u32 = 1 << 3;
    const DEBUG: u32 = 1 << 4;
    #[cfg(test)]
    pub(crate) const ALL: Parts = Parts(Parts::OF_X86_64 | 0b1111);
    /// All that we know.
    const EACH: u32 =
        Parts::CONTROL | Parts::INTEGER | Parts::SEGMENTS | Parts::FLOATING_POINT | Parts::DEBUG;
    fn of(flags: u32) -> Parts {
        Parts(flags & Parts::EACH | Parts::OF_X86_64)
    }
    fn has(self, part: u32) -> bool {
        self.0 & part != 0 || wrong!(EveryPartIsMeant)
    }
    pub(crate) fn has_vectors(self) -> bool {
        self.has(Parts::FLOATING_POINT)
    }
}
/// `CONTEXT` lies at a multiple of this.
const ALIGNED: u64 = 16;
/// What the program says in its record.
pub(super) fn parts<S: Sys>(cx: &mut Cx<'_, S>, context: u64, wish: Wish) -> Result<Parts, Early> {
    if !context.is_multiple_of(ALIGNED) {
        return Err(NtStatus::STATUS_DATATYPE_MISALIGNMENT.into());
    }
    if wish == Wish::Tell && !wrong!(ARecordHasNoGuard) {
        probe_writable(cx, context, size_of::<Context>())?;
    }
    let at = context.saturating_add(offset_of!(Context, registers.parts) as u64);
    let at = range(at, size_of::<u32>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let flags: u32 = get(cx, at).map_err(|why| not_copied(cx, why))?;
    Ok(Parts::of(flags))
}
/// One field of the program's record, or some that lie behind each other. `field` is where they begin.
fn put<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    field: usize,
    its: &impl Record,
) -> Result<(), AccessError> {
    let its = bytes_of(its);
    let to = context.checked_add(field as u64);
    let to = to.and_then(|to| range(to, its.len())).ok_or(NOWHERE)?;
    Transfer::new(&cx.space, to).put_bytes(&mut cx.at, &cx.me, its)
}
/// Only what was asked for goes out.
pub(super) fn puts<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    from: &Question<S>,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    put(cx, context, offset_of!(Context, registers.parts), &parts.0)?;
    general_out(cx, context, parts, from)?;
    if parts.has_vectors() {
        vectors_out(cx, context, from)?
    }
    Ok(())
}
#[inline(never)]
fn general_out<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    from: &Question<S>,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let its = from.with(&mut cx.at, |its| its.regs.take());
    let mut its = must(its, "the thread has answered");
    if its.rflags & INTERRUPTED == 0 {
        its.rflags |= INTERRUPTED | ALWAYS
    }
    let its = registers(&its);
    control_out(cx, context, parts, &its)?;
    others_out(cx, context, parts, &its)
}
#[inline(never)]
fn control_out<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    its: &Registers,
) -> Result<(), AccessError> {
    if parts.has(Parts::CONTROL) {
        put(cx, context, offset_of!(Registers, cs), &its.cs)?;
        put(cx, context, offset_of!(Registers, ss), &its.ss)?;
        put(cx, context, offset_of!(Registers, eflags), &its.eflags)?;
        put(cx, context, offset_of!(Registers, rsp), &its.rsp)?;
        put(cx, context, offset_of!(Registers, rip), &its.rip)?
    }
    Ok(())
}
#[inline(never)]
fn others_out<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    its: &Registers,
) -> Result<(), AccessError> {
    if parts.has(Parts::INTEGER) {
        let first = [its.rax, its.rcx, its.rdx, its.rbx];
        put(cx, context, offset_of!(Registers, rax), &first)?;
        let others = [
            its.rbp, its.rsi, its.rdi, its.r8, its.r9, its.r10, its.r11, its.r12, its.r13, its.r14,
            its.r15,
        ];
        put(cx, context, offset_of!(Registers, rbp), &others)?
    }
    if parts.has(Parts::SEGMENTS) {
        let all = [its.ds, its.es, its.fs, its.gs];
        put(cx, context, offset_of!(Registers, ds), &all)?
    }
    if parts.has(Parts::DEBUG) {
        put(cx, context, offset_of!(Registers, debug), &its.debug)?;
        put(cx, context, offset_of!(Context, rest.last), &NO_BRANCHES)?
    }
    Ok(())
}
#[inline(never)]
fn vectors_out<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    from: &Question<S>,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mut float = FRESH;
    from.with(&mut cx.at, |its| {
        take_float(its.vectors.vectors(), &mut float)
    });
    let mxcsr = offset_of!(Registers, mxcsr);
    put(cx, context, mxcsr, &float.mxcsr)?;
    put(cx, context, offset_of!(Context, float), &float)
}

/// All of it is here before anybody is asked. Any value may be in it, as when a program goes on after an exception.
pub(super) fn gets<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    to: &Question<S>,
) -> Result<(), Early>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let mxcsr = general_in(cx, context, parts, to)?;
    if parts.has_vectors() {
        vectors_in(cx, context, mxcsr, to).map_err(|why| not_copied(cx, why))?
    }
    Ok(())
}
#[inline(never)]
fn general_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    parts: Parts,
    to: &Question<S>,
) -> Result<u32, Early>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let from = range(context, size_of::<Registers>()).ok_or(nowhere)?;
    let its: Registers = get(cx, from).map_err(|why| not_copied(cx, why))?;
    if parts.has(Parts::DEBUG) && its.debug != [0; 6] {
        // Nobody can stop at an address yet.
        return Err(Early::Unwritten);
    }
    to.with(&mut cx.at, |to| to.regs = Some(regs(&its)));
    Ok(its.mxcsr)
}
#[inline(never)]
fn vectors_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    context: u64,
    mxcsr: u32,
    to: &Question<S>,
) -> Result<(), AccessError>
where
    S::A: Arch<Regs = Regs, Extra = Extra>,
{
    let from = context.checked_add(offset_of!(Context, float) as u64);
    let from = from.and_then(|from| range(from, size_of::<Float>()));
    let mut float = FRESH;
    get_into(cx, from.ok_or(NOWHERE)?, &mut float)?;
    to.with(&mut cx.at, |to| {
        to.vectors
            .set_vectors_with(|all| x87_and_sse(&float, mxcsr, all))
    });
    Ok(())
}

/// The parts that are meant are as in `from`. The others stay.
pub(super) fn parts_are(to: &mut Regs, parts: Parts, from: &Regs) {
    let was = to.clone();
    if parts.has(Parts::INTEGER) || wrong!(AChangeTakesEverything) {
        *to = Regs {
            rip: was.rip,
            rsp: was.rsp,
            rflags: was.rflags,
            ..from.clone()
        }
    }
    if parts.has(Parts::CONTROL) {
        (to.rip, to.rsp, to.rflags) = (from.rip, from.rsp, from.rflags & A_PROGRAMS | INTERRUPTED)
    }
}
/// x87 and SSE are as in `from`. The upper halves stay: a `CONTEXT` has no room for them.
pub(super) fn vectors_are(to: &mut Extra, from: &Extra) {
    let from = from.vectors();
    to.set_vectors_with(|to| {
        if wrong!(TheUpperHalvesGo) {
            *to = *from;
            return;
        }
        to.fcw = from.fcw;
        to.fsw = from.fsw;
        to.ftw = from.ftw;
        to.fop = from.fop;
        to.fip = from.fip;
        to.fdp = from.fdp;
        to.mxcsr = from.mxcsr;
        to.st = from.st;
        to.xmm = from.xmm;
        to.xstate_bv = to.xstate_bv & !X87_AND_SSE | from.xstate_bv & X87_AND_SSE
    })
}

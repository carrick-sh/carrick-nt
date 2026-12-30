//! Which calls have led to a place (`RtlCaptureStackBackTrace`, "CaptureStackBackTrace function"; `node_prints.json`).
use crate::{CodeVa, Frame, Handles, LeftBy, Modules, Registers, StackRange, StackVa, Steps};
use carrick_wire::{low_half, wrong};

/// Which part of the way up a program wants to have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// Bare: a count of frames, from the innermost on, that the program doesn't want.
    pub skips: u32,
    /// Bare: how many it has room for.
    pub room: u32,
}
/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    /// Bare: how many places the program has got.
    pub count: u16,
    /// The sum of all of them. "A value that can be used to organize hash tables": the page says no more of it, and Windows' own sum differs in each run.
    ///
    /// Bare: only a number.
    pub sum: u32,
}
/// Says for each frame where the program goes on in it, from the innermost one on. `from` are the registers of a function that has just been called by the first one that counts.
///
/// The way up ends at the thread's first function, at a frame that nobody can leave, and once the program has all that it wants. It ends in code that the program has written itself too, also if there is
/// a table for it: whoever that code calls sees its place in it, and nobody further out (`own_code.json`). An exception goes on there. Nobody's handler is asked.
pub fn traces<'a>(
    mut from: Registers,
    wanted: Wanted,
    modules: &impl Modules<'a>,
    stack: StackRange,
    read: &mut impl FnMut(StackVa) -> Option<u64>,
    mut gives: impl FnMut(u16, CodeVa),
) -> Trace {
    let mut found = Trace::default();
    let mut skips = wanted.skips;
    let mut steps = Steps::for_a_search();
    while u32::from(found.count) < wanted.room {
        let before = from.sp();
        let Some(its) = goes_up(&mut from, modules, stack, read, &mut steps) else {
            break;
        };
        let is_the_end = from.pc == CodeVa(0) && its.left_by == LeftBy::ACall;
        if is_the_end || (from.sp() <= before && !wrong!(ATraceMayGoDown)) {
            break;
        }
        if let Some(less) = skips.checked_sub(1)
            && !wrong!(NoFrameIsSkipped)
        {
            skips = less;
            continue;
        }
        let Some(next) = found.count.checked_add(1) else {
            break;
        };
        gives(found.count, from.pc);
        found = Trace {
            count: next,
            sum: found.sum.wrapping_add(low_half(from.pc.0)),
        }
    }
    found
}
fn goes_up<'a>(
    registers: &mut Registers,
    modules: &impl Modules<'a>,
    stack: StackRange,
    read: &mut impl FnMut(StackVa) -> Option<u64>,
    steps: &mut Steps,
) -> Option<Frame> {
    let mut read = |at| stack.has_word(at).then(|| read(at))?;
    // Each frame costs something, also one without unwind data.
    match modules.with(registers.pc) {
        Some(module) if module.is_written() && !wrong!(ATraceGoesThroughWrittenCode) => None,
        Some(module) => module
            .unwind(registers, Handles::Exceptions, steps, &mut read)
            .ok(),
        None => Frame::without_a_module(registers, steps, &mut read).ok(),
    }
}

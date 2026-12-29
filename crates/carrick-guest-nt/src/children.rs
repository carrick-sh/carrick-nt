//! A program starts another one.
//!
//! **What the program says is only a wish.** It names a list of parts and which of its handles go along, and nothing else: which file the parts come
//! from, the container and every right are those of the caller's own process, and there is no field in which it could say something else. Each number
//! is checked before anybody works by it.
use crate::{
    door::{Early, not_copied, range},
    nt::NtThread,
    objects::{
        Handles,
        children::{Goes, goes_along},
    },
    regs::Call,
};
use carrick_kernel::Cx;
use carrick_mem::{Sys, Transfer};
use carrick_nt_abi::{Along, NewProgram, NtHandle, NtStatus};
use carrick_nt_payload::Image;
use carrick_wire::{received, wrong};

/// `CreateProcessW`: the last step, after our `kernel32` has put the list together.
#[inline(never)]
pub(crate) fn starts<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let [at, ..] = call.first;
    let from = range(at, size_of::<NewProgram>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, from);
    let asks: Result<NewProgram, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let asks = asks.map_err(|why| not_copied(cx, why))?;
    // Before a single byte of it is copied, or any memory is taken for that.
    let len = usize::try_from(asks.len).ok();
    let len = len.filter(|len| *len <= Image::MOST_LEN || wrong!(ADescriptionHasNoLimit));
    let len = len.ok_or(NtStatus::STATUS_NO_MEMORY)?;
    let _list = range(asks.payload.as_u64(), len).ok_or(nowhere)?;
    let along = asks.along.along();
    let along = along.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    let _handles = handles(cx, me, along)?;
    // The core can't start a program inside of a container yet.
    Err(Early::Unwritten)
}
/// Those that the new program begins with. A handle of a list is looked at as soon as it's there, and others get a turn after each.
#[inline(never)]
fn handles<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    along: Along,
) -> Result<Handles<S>, Early> {
    let ours = &me.process.handles;
    let mut its = Handles::none();
    match along {
        Along::Nothing => {}
        Along::Marked => goes_along(cx, ours, Goes::Marked, &mut its)?,
        Along::Only { list, count } => {
            for nth in 0..count {
                let at = nth.checked_mul(size_of::<NtHandle>() as u64);
                let at = at.and_then(|at| list.as_u64().checked_add(at));
                let one = listed(cx, at.ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?)?;
                goes_along(cx, ours, Goes::These(&[one]), &mut its)?
            }
        }
    }
    Ok(its)
}
/// Bare: an address, as the program has said it.
fn listed<S: Sys>(cx: &mut Cx<'_, S>, at: u64) -> Result<NtHandle, Early> {
    let from = range(at, size_of::<NtHandle>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let its = received(|to| from.get(&mut cx.at, &cx.me, to));
    its.map_err(|why| not_copied(cx, why))
}

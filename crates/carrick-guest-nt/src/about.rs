//! What a program asks about its machine, itself and its handles.
use crate::{
    door::Early,
    nt::NtThread,
    objects::{Object, Room},
    regs::{Call, NtRegs},
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::Sys;
use carrick_nt_abi::{HandleKind, NtHandle, NtStatus};
use carrick_wire::{Cursor, Racy, must, wrong};

/// On which CPUs its threads may run, a bit for each, and the process's number.
///
/// A machine has 64 CPUs at most, so all of them are in one "processor group".
pub(crate) fn tell_machine<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let kernel = cx.kernel();
    let cpus = kernel.cpus(&mut cx.at).each();
    let cpus = cpus.fold(0, |all, cpu| all | 1u64.checked_shl(cpu.0).unwrap_or(0));
    let its = if wrong!(AProcessIsItsFirstThread) {
        me.number
    } else {
        me.process.number
    };
    cx.regs().gives([cpus, its.id().into()])
}
/// 16 random bytes that nobody else gets. They go out in registers, so a place that isn't there is the program's own matter.
pub(crate) fn gives_random<S: Sys>(cx: &mut Cx<'_, S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut bytes = [0; 16];
    if !wrong!(RandomIsTheSame) {
        cx.kernel().random(&mut cx.at, &mut bytes)
    }
    let both = Cursor::new(&bytes).take();
    cx.regs().gives(must(both, "as long as both numbers"));
    // The program's keys may be among them. These writes are volatile, or the compiler would leave them out.
    Racy::of(&mut bytes).copy_from(&[0; 16])
}
/// `GetFileType`: what a handle is for.
pub(crate) fn tell_handle<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    let kind = match its {
        Object::Input(Some(_)) | Object::Output(Some(_)) => HandleKind::Pipe,
        // Whatever goes there is gone, and nothing ever comes: that is Windows' `NUL`.
        Object::Input(None) | Object::Output(None) => HandleKind::Device,
        Object::Waitable(_) | Object::Port(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    cx.regs().gives([kind.as_u32().into(), 0]);
    Ok(())
}
/// `DuplicateHandle`: a second handle for the same thing, in the same process. This thread knows itself without a handle, and gets a real one
/// so.
pub(crate) fn copy_handle<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    if handle == NtHandle::CURRENT_PROCESS {
        // Nobody can do anything with a process's handle yet.
        return Err(Early::Unwritten);
    }
    let all = &me.process.handles;
    let its = if handle == NtHandle::CURRENT_THREAD {
        Object::Waitable(me.object.clone())
    } else {
        all.with(&mut cx.at, |all, _| all.get(handle))?
    };
    if let Object::Port(_) = its {
        // A port is closed with its handle, and nobody counts how many it has.
        return Err(Early::Unwritten);
    }
    let room = Room::new(&mut cx.at).map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
    let copy = all.with(&mut cx.at, |all, _| all.add(room, its))?;
    cx.regs().gives([copy.as_u64(), 0]);
    Ok(())
}

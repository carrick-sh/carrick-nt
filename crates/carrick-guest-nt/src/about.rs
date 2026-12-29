//! What a program asks about its machine, itself and its handles.
use crate::{
    door::{Early, fifth, index_of, not_copied, probe_writable, says_how},
    nt::NtThread,
    objects::{GoesAlong, MayEnd, Object, Room},
    regs::{Call, NtRegs},
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Sys, Transfer};
use carrick_nt_abi::{HandleKind, IoStatusBlock, NtHandle, NtStatus, ProgramTimes};
use carrick_wire::{Cursor, Racy, bytes_of, low_half, must, record, wrong};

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
        Object::Input(None) | Object::Output(None) | Object::Nothing(_) => HandleKind::Device,
        Object::File(_) => HandleKind::File,
        Object::Waitable(_) | Object::Process(..) | Object::Port(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    cx.regs().gives([kind.as_u32().into(), 0]);
    Ok(())
}
record! {
    /// `FILE_MODE_INFORMATION`.
    ///
    /// Bare: bits, as the page has them.
    struct Mode {
        mode: u32,
    }
}
impl Mode {
    /// `FileModeInformation`, among the numbers of `FILE_INFORMATION_CLASS`.
    const CLASS: u32 = 16;
    /// `FILE_SYNCHRONOUS_IO_NONALERT`: a read or a write is done when it comes back.
    const WAITS: Mode = Mode { mode: 0x20 };
}
/// `NtQueryInformationFile`. No other number has an answer yet. Which mistake is named if there are two, nobody has asked Windows.
pub(crate) fn tell_file<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, block, to, room] = call.first;
    if low_half(fifth(cx, call)?) != Mode::CLASS {
        return Err(NtStatus::STATUS_INVALID_INFO_CLASS.into());
    }
    let len = size_of::<Mode>();
    if index_of(room) < len && !wrong!(AModeNeedsNoRoom) {
        return Err(NtStatus::STATUS_INFO_LENGTH_MISMATCH.into());
    }
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    let to = probe_writable(cx, to, len)?;
    let handle = NtHandle::from_raw(handle);
    let mode = match (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))? {
        Object::File(its) if !its.waits() => Mode { mode: 0 },
        Object::Input(_) | Object::Output(_) | Object::File(_) | Object::Nothing(_) => Mode::WAITS,
        Object::Waitable(_) | Object::Process(..) | Object::Port(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&mode));
    done.map_err(|why| not_copied(cx, why))?;
    says_how(cx, block, len)
}
/// `DuplicateHandle`: a second handle for the same thing, in the same process. Whether it goes along, whether it has other rights than the first
/// one, and which. A thread and its program know themselves without a handle, and get a real one so.
pub(crate) fn copy_handle<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, along, has_others, rights] = call.first;
    let handle = NtHandle::from_raw(handle);
    let all = &me.process.handles;
    let mut its = if handle == NtHandle::CURRENT_THREAD {
        Object::Waitable(me.object.clone())
    } else if handle == NtHandle::CURRENT_PROCESS {
        Object::Process(me.process.object.clone(), MayEnd::Yes)
    } else {
        all.with(&mut cx.at, |all, _| all.get(handle))?
    };
    // A port is closed with its handle, and nobody counts how many it has. Only for a program does a right make a difference.
    match &mut its {
        Object::Port(_) => return Err(Early::Unwritten),
        Object::Process(_, may) if low_half(has_others) != 0 => *may = MayEnd::of(low_half(rights)),
        Object::Process(..) => {}
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(_)
        | Object::File(_)
        | Object::Nothing(_) => {
            if low_half(has_others) != 0 {
                return Err(Early::Unwritten);
            }
        }
    }
    let room = Room::new(&mut cx.at).map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
    let along = GoesAlong::of(low_half(along));
    let copy = all.with(&mut cx.at, |all, _| all.add_marked(room, its, along))?;
    cx.regs().gives([copy.as_u64(), 0]);
    Ok(())
}
/// `SetHandleInformation`: whether the handle goes along to a program that this one starts.
pub(crate) fn mark_handle<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, along, ..] = call.first;
    let (handle, along) = (NtHandle::from_raw(handle), GoesAlong::of(low_half(along)));
    (me.process.handles).with(&mut cx.at, |all, _| all.mark(handle, along))?;
    Ok(())
}
/// `OpenProcess`: a program's number, and what the handle has to be good for. A program finds only itself, because nobody can start another one
/// yet.
pub(crate) fn open_process<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [number, may, ..] = call.first.map(low_half);
    if number != me.process.number.id() {
        return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
    }
    let its = Object::Process(me.process.object.clone(), MayEnd::of(may));
    let room = Room::new(&mut cx.at).map_err(|_| NtStatus::STATUS_NO_MEMORY)?;
    let handle = (me.process.handles).with(&mut cx.at, |all, _| all.add(room, its))?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// `GetExitCodeProcess` and `GetProcessId`: what a program has ended with, and its number.
pub(crate) fn tell_process<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let (its, _) = me.program(&mut cx.at, NtHandle::from_raw(handle))?;
    let code = its
        .program_code(&mut cx.at)
        .unwrap_or(NtStatus::STATUS_PENDING);
    let more = [code.as_u32(), its.process_number()?.id()];
    cx.regs().gives(more.map(u64::from));
    Ok(())
}
/// `GetProcessTimes`: when a program began and ended, and how long it has had a CPU.
pub(crate) fn tell_times<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, to, ..] = call.first;
    let to = probe_writable(cx, to, size_of::<ProgramTimes>())?;
    let (its, _) = me.program(&mut cx.at, NtHandle::from_raw(handle))?;
    // A program that still runs is the one that asks: nobody can have a handle of another one yet.
    let until_now = cx.used_by_the_process();
    let times = its.times(&mut cx.at, until_now)?;
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&times));
    done.map_err(|why| not_copied(cx, why))
}

//! What a program asks about its machine, itself and its handles.
use crate::{
    door::{Early, fifth, index_of, not_copied, probe_writable, says_how},
    nt::NtThread,
    objects::{Object, Room},
    regs::{Call, NtRegs},
};
use carrick_arch::{Arch, PAGE, Pages};
use carrick_kernel::Cx;
use carrick_mem::{Sys, Transfer};
use carrick_nt_abi::{HandleKind, IoStatusBlock, NtHandle, NtStatus, Opens};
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
        Object::Waitable(_) | Object::Port(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    cx.regs().gives([kind.as_u32().into(), 0]);
    Ok(())
}
/// How much memory the whole machine has, and how much of it is free. It's the same for each container, as for a program of Linux.
pub(crate) fn tell_free_memory<S: Sys>(cx: &mut Cx<'_, S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let frames = &S::memory().frames;
    let all = frames.all();
    let free = if wrong!(AllMemoryIsFree) {
        all
    } else {
        frames.free(&mut cx.at.lend())
    };
    let bytes =
        |its: Pages| u64::try_from(its.0).map_or(u64::MAX, |its| its.saturating_mul(PAGE as u64));
    cx.regs().gives([bytes(all), bytes(free)])
}
record! {
    /// `FILE_MODE_INFORMATION` and `FILE_ACCESS_INFORMATION`: both are one number.
    ///
    /// Bare: bits, as the pages have them.
    struct Bits {
        its: u32,
    }
}
/// What a program asks of a handle, among the numbers of `FILE_INFORMATION_CLASS`.
#[derive(Clone, Copy)]
enum OfAHandle {
    /// `FileAccessInformation`: what may be done with it.
    Rights,
    /// `FileModeInformation`: how it waits.
    Mode,
}
impl OfAHandle {
    /// Bare: as the program says it.
    fn numbered(class: u32) -> Option<OfAHandle> {
        match class {
            8 => Some(OfAHandle::Rights),
            16 => Some(OfAHandle::Mode),
            _ => None,
        }
    }
    fn says<S: Sys>(self, its: &Object<S>) -> Result<Bits, NtStatus> {
        /// `FILE_SYNCHRONOUS_IO_NONALERT`: a read or a write is done when it comes back.
        const WAITS: u32 = 0x20;
        let its = match (self, its) {
            (_, Object::Waitable(_) | Object::Port(_)) => {
                return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH);
            }
            (OfAHandle::Mode, Object::File(its)) if !its.waits() => 0,
            (OfAHandle::Mode, _) => WAITS,
            (OfAHandle::Rights, Object::Input(_)) => rights(Opens::TO_READ),
            // Whoever started the program gave it one that isn't for asking.
            (OfAHandle::Rights, Object::Output(_)) => rights(Opens::TO_WRITE) & !ASKS,
            (OfAHandle::Rights, Object::Nothing(how)) => rights(*how),
            (OfAHandle::Rights, Object::File(its)) => rights(its.how()),
        };
        Ok(Bits { its })
    }
}
/// `FILE_READ_ATTRIBUTES`.
const ASKS: u32 = 0x80;
/// What a program may do with something that it has opened so: `FILE_GENERIC_READ`, `FILE_GENERIC_WRITE` or both. Who can only ask may do that, and wait (`node_prints.json`).
///
/// Bare: an "Access Mask", as Windows' pages have it.
fn rights(how: Opens) -> u32 {
    const READS: u32 = 0x12_0089;
    const WRITES: u32 = 0x12_0116;
    /// `SYNCHRONIZE`.
    const WAITS: u32 = 0x10_0000;
    let of = |what, its| if how.has(what) { its } else { 0 };
    let its = ASKS | WAITS | of(Opens::TO_READ, READS) | of(Opens::TO_WRITE, WRITES);
    if wrong!(EveryHandleMayWrite) {
        its | WRITES
    } else {
        its
    }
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
    let asked = OfAHandle::numbered(low_half(fifth(cx, call)?));
    let asked = asked.ok_or(NtStatus::STATUS_INVALID_INFO_CLASS)?;
    let len = size_of::<Bits>();
    if index_of(room) < len && !wrong!(AModeNeedsNoRoom) {
        return Err(NtStatus::STATUS_INFO_LENGTH_MISMATCH.into());
    }
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    let to = probe_writable(cx, to, len)?;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    let its = asked.says(&its)?;
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&its));
    done.map_err(|why| not_copied(cx, why))?;
    says_how(cx, block, len)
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

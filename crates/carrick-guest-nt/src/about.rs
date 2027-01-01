//! What a program asks about its machine, itself and its handles.
use crate::{
    door::{Early, fifth, index_of, not_copied, probe_writable, range, says_status},
    files::{File, facts, whole_len},
    nt::NtThread,
    objects::{self, Allows, GoesAlong, Object, Room},
    pipe_names::{self, Local},
    regs::{AskedRegs, Call, NtRegs},
};
use carrick_arch::{Arch, PAGE, Pages};
use carrick_kernel::Cx;
use carrick_mem::{Sys, Transfer};
use carrick_nt_abi::{
    GuestVa, HandleKind, IoStatusBlock, NtHandle, NtServiceId, NtStatus, Opens, ProcessUse,
    ProgramTimes, VOLUME_NUMBER, file::FOLDER,
};
use carrick_wire::{Cursor, Racy, bytes_of, laid_out, low_half, must, record, wrong};
use core::mem::offset_of;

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
/// `NtQuerySystemInformation`: only how long each processor has worked (`node_cpus.json`).
///
/// **Our kernel doesn't count that,** so each time is 0, and there is a record for each processor.
///
/// Which mistake is named if there are two, nobody has asked Windows.
pub(crate) fn tell_system<S: Sys>(cx: &mut Cx<'_, S>, call: &Call) -> Result<(), Early> {
    let [class, to, room, len_to] = call.first;
    match low_half(class) {
        // `SystemProcessorPerformanceInformation`.
        8 => {}
        // The others that Microsoft's page of the function names, from `SystemBasicInformation` to `SystemPolicyInformation`.
        0 | 2 | 3 | 5 | 23 | 33 | 37 | 45 | 103 | 134 if !wrong!(WhatIsMissingIsNobodys) => {
            return Err(Early::Unwritten);
        }
        _ => return Err(NtStatus::STATUS_INVALID_INFO_CLASS.into()),
    }
    let one = size_of::<Worked>();
    let kernel = cx.kernel();
    let all = kernel.cpus(&mut cx.at).each().count();
    let room = index_of(room);
    // As many as there is room for. No room, or room for a part of one, is a mistake.
    let fit = room.checked_div(one).unwrap_or(0);
    let is_whole = room.checked_rem(one) == Some(0) || wrong!(APartOfAProcessorIsNoMistake);
    let count = if wrong!(ThereAreAsManyProcessorsAsRoom) {
        fit
    } else {
        fit.min(all)
    };
    let (count, status) = if fit > 0 && is_whole {
        (count, NtStatus::STATUS_SUCCESS)
    } else {
        (0, NtStatus::STATUS_INFO_LENGTH_MISMATCH)
    };
    let len = if count == 0 { all } else { count }.saturating_mul(one);
    let len = u32::try_from(len).unwrap_or(u32::MAX);
    let len_to = match len_to {
        0 => None,
        at => Some(probe_writable(cx, at, size_of::<u32>())?),
    };
    if count > 0 {
        let to = range(to, count.saturating_mul(one)).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
        let mut to = Transfer::new(&cx.space, to);
        let one = Worked::default();
        let done = (0..count).try_for_each(|_| to.put_bytes(&mut cx.at, &cx.me, bytes_of(&one)));
        done.map_err(|why| not_copied(cx, why))?
    }
    if let Some(to) = len_to {
        let mut to = Transfer::new(&cx.space, to);
        let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&len));
        done.map_err(|why| not_copied(cx, why))?
    }
    match status {
        NtStatus::STATUS_SUCCESS => Ok(()),
        why => Err(why.into()),
    }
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
        Object::Input(Some(_))
        | Object::Output(Some(_))
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => HandleKind::Pipe,
        // Whatever goes there is gone, and nothing ever comes: that is Windows' `NUL`.
        Object::Input(None) | Object::Output(None) | Object::Nothing(_) => HandleKind::Device,
        Object::File(_) => HandleKind::File,
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => {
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
/// What the process has used until now.
pub(crate) fn tell_use<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [to, ..] = call.first;
    let to = probe_writable(cx, to, size_of::<Uses>())?;
    let used = cx.used_by_the_process();
    let moved = me.process.moved.with(&mut cx.at, |moved, _| *moved);
    let bytes =
        |its: Pages| u64::try_from(its.0).map_or(u64::MAX, |its| its.saturating_mul(PAGE as u64));
    // More than that is 58,000 years.
    let time = |ticks| {
        let its = cx.kernel().time_of(ticks);
        u64::try_from(its.as_nanos() / 100).unwrap_or(u64::MAX)
    };
    let there = cx.space.pages_now();
    let (in_program, in_kernel) = if wrong!(TheTwoTimesChangePlaces) {
        (used.time.kernel, used.time.program)
    } else {
        (used.time.program, used.time.kernel)
    };
    let its = Uses {
        there: bytes(there),
        // Another thread may bring one more between the two looks.
        most_there: bytes(if wrong!(TheMostIsForgotten) {
            Pages(0)
        } else {
            cx.space.most_pages().max(there)
        }),
        holds: bytes(cx.space.holds()),
        brought: used.faults.0,
        in_program: time(in_program),
        in_kernel: time(in_kernel),
        reads: moved.reads,
        writes: moved.writes,
        read: moved.read,
        written: moved.written,
    };
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&its));
    done.map_err(|why| not_copied(cx, why))
}
const _: () = {
    laid_out(size_of::<Uses>() == size_of::<ProcessUse>());
    laid_out(offset_of!(Uses, there) == offset_of!(ProcessUse, there));
    laid_out(offset_of!(Uses, most_there) == offset_of!(ProcessUse, most_there));
    laid_out(offset_of!(Uses, holds) == offset_of!(ProcessUse, holds));
    laid_out(offset_of!(Uses, brought) == offset_of!(ProcessUse, brought));
    laid_out(offset_of!(Uses, in_program) == offset_of!(ProcessUse, in_program));
    laid_out(offset_of!(Uses, in_kernel) == offset_of!(ProcessUse, in_kernel));
    laid_out(offset_of!(Uses, reads) == offset_of!(ProcessUse, reads));
    laid_out(offset_of!(Uses, writes) == offset_of!(ProcessUse, writes));
    laid_out(offset_of!(Uses, read) == offset_of!(ProcessUse, read));
    laid_out(offset_of!(Uses, written) == offset_of!(ProcessUse, written));
};
const _: () = laid_out(size_of::<Worked>() == 48);
record! {
    /// `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION`: how long one processor has worked.
    ///
    /// Bare: numbers for programs, as the page has them. Times are in units of 100 ns.
    #[derive(Default)]
    struct Worked {
        idle: u64,
        /// With the time in which nobody had anything to do.
        kernel: u64,
        user: u64,
        others: [u64; 2],
        count: u32,
        unused: u32,
    }
    /// [`ProcessUse`].
    ///
    /// Bare: as there.
    struct Uses {
        there: u64,
        most_there: u64,
        holds: u64,
        brought: u64,
        in_program: u64,
        in_kernel: u64,
        reads: u64,
        writes: u64,
        read: u64,
        written: u64,
    }
    /// `FILE_MODE_INFORMATION` and `FILE_ACCESS_INFORMATION`: both are one number.
    ///
    /// Bare: bits, as the pages have them.
    struct Bits {
        its: u32,
    }
    /// `FILE_BASIC_INFORMATION`.
    ///
    /// Bare: numbers for programs, as the page has them. Times are in units of 100 ns since 1601.
    struct Basics {
        made: u64,
        read: u64,
        written: u64,
        changed: u64,
        attributes: u32,
        unused: u32,
    }
    /// `FILE_ALL_INFORMATION` with the first two letters of the name.
    ///
    /// Bare: numbers for programs, as the page has them. Times are in units of 100 ns since 1601.
    struct All {
        made: u64,
        read: u64,
        written: u64,
        changed: u64,
        attributes: u32,
        unused: u32,
        takes: u64,
        len: u64,
        links: u32,
        /// In its lowest byte whether it's going away, and in the next one whether it's a folder.
        going_and_folder: u32,
        number: u64,
        extended_len: u32,
        rights: u32,
        place: u64,
        mode: u32,
        aligned: u32,
        /// In bytes.
        name_len: u32,
        backslash: u16,
        letter: u16,
    }
    /// `FILE_FS_VOLUME_INFORMATION` without a name.
    ///
    /// Bare: numbers for programs, as the page has them.
    struct Volume {
        made: u64,
        number: u32,
        name_len: u32,
        /// In its lowest byte whether files have numbers of their own.
        has_numbers: u32,
        unused: u32,
    }
    /// `FILE_FS_FULL_SIZE_INFORMATION`.
    ///
    /// Bare: numbers for programs, as the page has them. The first three are counts of units.
    struct Size {
        all: u64,
        free: u64,
        free_in_all: u64,
        sectors: u32,
        sector: u32,
    }
    /// `FILE_FS_DEVICE_INFORMATION`.
    ///
    /// Bare: numbers for programs, as the page has them.
    struct Device {
        kind: u32,
        characteristics: u32,
    }
}
/// What a program asks of a handle, among the numbers of `FILE_INFORMATION_CLASS` and `FS_INFORMATION_CLASS`.
#[derive(Clone, Copy)]
enum OfAHandle {
    /// `FileBasicInformation`: the times and the marks.
    Basics,
    /// `FileAccessInformation`: what may be done with it.
    Rights,
    /// `FileModeInformation`: how it waits.
    Mode,
    /// `FileNameInformation`: what a pipe is called.
    Name,
    /// `FilePipeLocalInformation`: how a pipe with a name is.
    Pipe,
    /// `FileAllInformation`: both, and all that is known of the file.
    All,
    /// `FileFsVolumeInformation`: the volume that has the file.
    Volume,
    /// `FileFsFullSizeInformation`: how large that is.
    Size,
    /// `FileFsDeviceInformation`: what kind of thing it lies on.
    Device,
}
/// Bare: where the name begins in a `FILE_FS_VOLUME_INFORMATION`, in bytes.
const VOLUME_LEN: usize = 18;
/// One answer.
enum Says {
    Bits(Bits),
    Basics(Basics),
    All(All),
    Volume(Volume),
    Size(Size),
    Device(Device),
    Pipe(Local),
}
impl Says {
    fn bytes(&self) -> &[u8] {
        match self {
            Says::Bits(its) => bytes_of(its),
            Says::Basics(its) => bytes_of(its),
            Says::All(its) => bytes_of(its),
            Says::Volume(its) => bytes_of(its),
            Says::Size(its) => bytes_of(its),
            Says::Device(its) => bytes_of(its),
            Says::Pipe(its) => bytes_of(its),
        }
    }
}
impl Says {
    /// How a call with so much room ends, and how many bytes it writes. A name that doesn't fit is cut.
    ///
    /// Bare: in bytes.
    fn end(&self, room: usize) -> Result<(NtStatus, usize), Early> {
        let bytes = self.bytes().len();
        let its = match self {
            Says::All(its) => its,
            // Without a name it ends where that would begin.
            Says::Volume(_) => return Ok((NtStatus::STATUS_SUCCESS, VOLUME_LEN)),
            Says::Bits(_) | Says::Basics(_) | Says::Size(_) | Says::Device(_) | Says::Pipe(_) => {
                return Ok((NtStatus::STATUS_SUCCESS, bytes));
            }
        };
        // Two letters of the name.
        let head = bytes.saturating_sub(size_of::<[u16; 2]>());
        let whole = head.saturating_add(index_of(its.name_len.into()));
        if whole > room && !wrong!(ACutNameLooksWhole) {
            Ok((NtStatus::STATUS_BUFFER_OVERFLOW, bytes))
        } else if whole <= bytes || wrong!(ACutNameLooksWhole) {
            Ok((NtStatus::STATUS_SUCCESS, whole))
        } else {
            // The kernel knows only how the name begins and how long it is.
            Err(Early::Unwritten)
        }
    }
}
impl OfAHandle {
    /// Bare: as the program says it.
    fn numbered(class: u32) -> Option<OfAHandle> {
        match class {
            4 => Some(OfAHandle::Basics),
            8 => Some(OfAHandle::Rights),
            9 => Some(OfAHandle::Name),
            16 => Some(OfAHandle::Mode),
            18 => Some(OfAHandle::All),
            24 => Some(OfAHandle::Pipe),
            _ => None,
        }
    }
    /// Bare: as the program says it.
    fn of_a_volume(class: u32) -> Option<OfAHandle> {
        match class {
            1 => Some(OfAHandle::Volume),
            4 => Some(OfAHandle::Device),
            7 => Some(OfAHandle::Size),
            _ => None,
        }
    }
    /// Bare: how many bytes the answer has.
    fn len(self) -> usize {
        match self {
            OfAHandle::Rights | OfAHandle::Mode => size_of::<Bits>(),
            OfAHandle::Basics => size_of::<Basics>(),
            // Its length, one letter, and what aligns that.
            OfAHandle::Name => size_of::<[u32; 2]>(),
            OfAHandle::Pipe => size_of::<Local>(),
            OfAHandle::All => size_of::<All>(),
            OfAHandle::Volume => size_of::<Volume>(),
            OfAHandle::Size => size_of::<Size>(),
            OfAHandle::Device => size_of::<Device>(),
        }
    }
    fn says<S: Sys>(
        self,
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        its: Object<S>,
    ) -> Result<Says, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let refused = |why: NtStatus| Err(why.into());
        // It doesn't keep the side. Otherwise nobody would hear meanwhile that the last handle has gone.
        let its = match (self, its) {
            (OfAHandle::Pipe, Object::Named(its)) => return Ok(Says::Pipe(its.local(cx, me)?)),
            (_, its) => its,
        };
        let its = &its;
        match (self, its) {
            // So the functions below never see one of these.
            (
                _,
                Object::Waitable(..)
                | Object::Process(..)
                | Object::Thread(..)
                | Object::Port(_)
                | Object::Socket(_)
                | Object::Job(_),
            ) => refused(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
            // Of a pipe with a name both have been told already. The names of files say other calls.
            (OfAHandle::Pipe | OfAHandle::Name, _) => refused(NtStatus::STATUS_INVALID_INFO_CLASS),
            (OfAHandle::Device, Object::Named(_)) => Err(Early::Unwritten),
            // Nobody has asked Windows this of an end that a program has made itself.
            (OfAHandle::Device, Object::ReadEnd(_) | Object::WriteEnd(_)) => Err(Early::Unwritten),
            (OfAHandle::Rights, _) => Ok(Says::Bits(Bits {
                its: rights_of(its),
            })),
            (OfAHandle::Mode, _) => Ok(Says::Bits(Bits { its: mode_of(its) })),
            (OfAHandle::All, Object::File(file)) => all_of(cx, me, file, its),
            (OfAHandle::Basics, Object::File(file)) => basics_of(cx, me, file),
            (OfAHandle::Volume, Object::File(_)) => Ok(Says::Volume(Volume {
                made: 0,
                number: VOLUME_NUMBER,
                name_len: 0,
                has_numbers: 0,
                unused: 0,
            })),
            (OfAHandle::Size, Object::File(_)) => Ok(Says::Size(size_of_all(whole_len(cx, me)?))),
            (OfAHandle::Device, _) => Ok(Says::Device(device_of(its))),
            (OfAHandle::All, Object::Nothing(_)) => refused(NtStatus::STATUS_INVALID_INFO_CLASS),
            (OfAHandle::Volume | OfAHandle::Size, Object::Nothing(_)) => {
                refused(NtStatus::STATUS_INVALID_DEVICE_REQUEST)
            }
            // What Windows says of a pipe is in `node_reads-pipes.json`. Here only a program's input and output are pipes, and nobody on our way
            // asks this of them.
            (OfAHandle::All | OfAHandle::Volume | OfAHandle::Size, _) => Err(Early::Unwritten),
            // Nobody has asked Windows this of anything but a file.
            (OfAHandle::Basics, _) => Err(Early::Unwritten),
        }
    }
}
/// **All of it is in use, and nothing is free:** nobody can write to the image, and this says nothing of a folder in memory. The unit is our own choice, because an image has none: a page, and sectors as on most disks. The last unit counts as a
/// whole one.
///
/// Bare: a count of bytes.
fn size_of_all(len: u64) -> Size {
    const SECTOR: u32 = 512;
    const SECTORS: u32 = 8;
    let all = len.div_ceil(PAGE as u64);
    let free = if wrong!(AVolumeHasRoom) { all } else { 0 };
    Size {
        all,
        free,
        free_in_all: free,
        sectors: SECTORS,
        sector: SECTOR,
    }
}
const _: () = laid_out(size_of::<Size>() == 32 && PAGE == 8 * 512);
/// Bare: `FILE_MODE_INFORMATION`.
fn mode_of<S: Sys>(its: &Object<S>) -> u32 {
    /// `FILE_SYNCHRONOUS_IO_NONALERT`: a read or a write is done when it comes back.
    const WAITS: u32 = 0x20;
    match its {
        Object::File(its) if !its.waits() => 0,
        Object::Named(its) if its.handled().goes_on => 0,
        Object::Input(_)
        | Object::Output(_)
        | Object::File(_)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => WAITS,
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => 0,
    }
}
/// Bare: `FILE_ACCESS_INFORMATION`.
fn rights_of<S: Sys>(its: &Object<S>) -> u32 {
    match its {
        Object::Input(_) => rights(Opens::TO_READ),
        // Whoever started the program gave it one that isn't for asking.
        Object::Output(_) => rights(Opens::TO_WRITE) & !ASKS,
        Object::Nothing(how) => rights(*how),
        Object::File(its) => its.rights().as_u32(),
        Object::Named(its) => its.handled().rights.as_u32(),
        // Both may change how the pipe waits (`node_pipes.json`). Writing has that right anyway.
        Object::ReadEnd(_) if wrong!(AReadEndOnlyReads) => rights(Opens::TO_READ),
        Object::ReadEnd(_) => rights(Opens::TO_READ) | CHANGES,
        Object::WriteEnd(_) => rights(Opens::TO_WRITE),
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => 0,
    }
}
#[inline(never)]
fn basics_of<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, file: &File<S>) -> Result<Says, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let facts = facts(cx, me.stops(), file)?;
    Ok(Says::Basics(Basics {
        made: facts.made,
        read: facts.read,
        written: facts.changed,
        changed: facts.touched,
        attributes: facts.attributes,
        unused: 0,
    }))
}
#[inline(never)]
fn all_of<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    its: &Object<S>,
) -> Result<Says, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let facts = facts(cx, me.stops(), file)?;
    let path = file.path();
    let is_folder = facts.attributes & FOLDER != 0;
    Ok(Says::All(All {
        made: facts.made,
        read: facts.read,
        written: facts.changed,
        changed: facts.touched,
        attributes: facts.attributes,
        unused: 0,
        takes: facts.len,
        len: facts.len,
        links: facts.links,
        going_and_folder: u32::from(facts.has_no_name()) | u32::from(is_folder) << 8,
        number: facts.number,
        extended_len: 0,
        rights: rights_of(its),
        place: file.place(cx, me.stops())?,
        mode: mode_of(its),
        aligned: 0,
        name_len: path.letters().saturating_mul(2),
        backslash: u16::from(b'\\'),
        letter: if wrong!(ANameIsOnlyABackslash) {
            0
        } else {
            path.letter
        },
    }))
}
/// The kinds are `FILE_DEVICE_NAMED_PIPE`, `FILE_DEVICE_NULL` and `FILE_DEVICE_DISK`. The other numbers are what Windows says of them (`node_reads.json`, and of a pipe `node_reads-pipes.json`).
fn device_of<S: Sys>(its: &Object<S>) -> Device {
    let (kind, characteristics) = match its {
        Object::Input(Some(_)) | Object::Output(Some(_)) => (0x11, 0x2_0000),
        Object::Input(None) | Object::Output(None) | Object::Nothing(_) => (0x15, 0x100),
        Object::File(_) => (0x7, 0x2_0020),
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => (0, 0),
    };
    Device {
        kind,
        characteristics,
    }
}
/// `FILE_READ_ATTRIBUTES`.
const ASKS: u32 = 0x80;
/// `FILE_WRITE_ATTRIBUTES`.
const CHANGES: u32 = 0x100;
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
/// `NtQueryInformationFile`.
pub(crate) fn tell_file<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    tell(cx, me, call, OfAHandle::numbered)
}
/// `NtQueryVolumeInformationFile`.
pub(crate) fn tell_volume<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    tell(cx, me, call, OfAHandle::of_a_volume)
}
/// Both of them, by what `numbered` knows. No other number has an answer yet. Which mistake is named if there are two, nobody has asked Windows.
fn tell<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    numbered: fn(u32) -> Option<OfAHandle>,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, block, at, room] = call.first;
    let asked = numbered(low_half(fifth(cx, call)?));
    let asked = asked.ok_or(NtStatus::STATUS_INVALID_INFO_CLASS)?;
    let len = asked.len();
    if index_of(room) < len && !wrong!(AModeNeedsNoRoom) {
        return Err(NtStatus::STATUS_INFO_LENGTH_MISMATCH.into());
    }
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    let to = probe_writable(cx, at, len)?;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    if let (OfAHandle::Name, Object::Named(named)) = (asked, &its) {
        let inside = named.inside().clone();
        drop(its);
        return pipe_names::tell_name(cx, &inside, (GuestVa::new(at), index_of(room)), block);
    }
    let its = asked.says(cx, me, its)?;
    let (status, len) = its.end(index_of(room))?;
    let bytes = its.bytes();
    let bytes = bytes.get(..len).unwrap_or(bytes);
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes);
    done.map_err(|why| not_copied(cx, why))?;
    says_status(cx, block, status, len)?;
    match status {
        NtStatus::STATUS_SUCCESS => Ok(()),
        _ => Err(status.into()),
    }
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
        Object::Thread(me.object.clone(), Allows::ALL)
    } else if handle == NtHandle::CURRENT_PROCESS {
        Object::Process(me.process.object.clone(), Allows::ALL)
    } else {
        all.with(&mut cx.at, |all, _| all.get(handle))?
    };
    // A port is closed with its handle, and nobody counts how many it has. Only for a program and a thread do rights make a difference.
    match &mut its {
        Object::Port(_) => return Err(Early::Unwritten),
        Object::Process(_, may) | Object::Thread(_, may) => {
            if low_half(has_others) != 0 {
                *may = Allows::of(low_half(rights))
            }
        }
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(..)
        | Object::File(_)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_)
        | Object::Socket(_)
        | Object::Job(_) => {
            if low_half(has_others) != 0 {
                return Err(Early::Unwritten);
            }
        }
    }
    let room = Room::new(&mut cx.at, &me.process.session.records)?;
    let along = GoesAlong::of(low_half(along));
    let copy = objects::adds(cx, me, room, its, along)?;
    cx.regs().gives([copy.as_u64(), 0]);
    Ok(())
}
/// A handle's mark: whether it goes along to a program that this one starts.
pub(crate) fn mark<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    if which == NtServiceId::TellsMark {
        tell_mark(cx, me, call)
    } else {
        mark_handle(cx, me, call)
    }
}
/// `SetHandleInformation`: from now on it goes along, or it doesn't.
fn mark_handle<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, along, ..] = call.first;
    let (handle, along) = (NtHandle::from_raw(handle), GoesAlong::of(low_half(along)));
    (me.process.handles).with(&mut cx.at, |all, _| all.mark(handle, along))?;
    Ok(())
}
/// `GetHandleInformation`: whether the handle goes along.
fn tell_mark<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.mark_of(handle))?;
    let is_marked = its == GoesAlong::Yes || wrong!(EveryHandleSaysItIsMarked);
    cx.regs().gives([is_marked.into(), 0]);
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
    let until_now = match its.runs(&mut cx.at) {
        Some(other)
            if its.process_number()? != me.process.number && !wrong!(TheAskersTimeIsEverybodys) =>
        {
            cx.kernel().used(&other, &mut cx.at.lend())
        }
        // It's the one that asks. Or it's over, and then nobody looks at this.
        Some(_) | None => cx.used_by_the_process(),
    };
    let times = its.times(&mut cx.at, until_now)?;
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&times));
    done.map_err(|why| not_copied(cx, why))
}

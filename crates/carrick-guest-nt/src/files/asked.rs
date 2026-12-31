//! `NtCreateFile` (`open_rules.json`): what a program says, copied once, and then the file or the folder with a handle.
//!
//! **Whatever can fail comes before the entry into the table of open files, but for a full list of handles.** Then the open has its first handle already, and goes as with any last one.
use super::*;
use crate::nt::Nt;
use crate::{
    door::{read_stack, says_status},
    objects::{adds, let_go},
};
use carrick_mem::Vacant;
use carrick_nt_abi::{FileMarks, FileShares, ObjectAttributes, OpenOptions};
use carrick_nt_user::{FileAsked, FileDone, There};
use carrick_wire::{Record, received};

record! {
    /// The arguments of `NtCreateFile` behind the fourth. "The callee can ignore the upper bits" of one that is shorter.
    ///
    /// Bare: as the program has written them.
    struct More {
        /// Where a length for a new file is.
        len_at: u64,
        marks: u64,
        shares: u64,
        how: u64,
        options: u64,
        /// More marks, by names of their own ("extended attributes"), and how many bytes.
        others: u64,
        others_len: u64,
    }
    /// `OBJECT_ATTRIBUTES`, with its gaps.
    ///
    /// Bare: as the program has written them.
    struct Named {
        len: u32,
        gap: u32,
        root: u64,
        name: u64,
        marks: u32,
        another_gap: u32,
        security: u64,
        quality: u64,
    }
    /// `UNICODE_STRING`, with its gap.
    ///
    /// Bare: as the program has written it. Both lengths are in bytes.
    struct Text {
        len: u16,
        room: u16,
        gap: u32,
        at: u64,
    }
}
const _: () = {
    laid_out(size_of::<Named>() == size_of::<ObjectAttributes>());
    laid_out(offset_of!(Named, root) == offset_of!(ObjectAttributes, root_directory));
    laid_out(offset_of!(Named, name) == offset_of!(ObjectAttributes, object_name));
    laid_out(offset_of!(Named, marks) == offset_of!(ObjectAttributes, attributes));
};
/// `OBJ_INHERIT`: the handle goes along to a program that this one starts.
const GOES: u32 = 2;

/// Bare: an address, as the program has written it.
fn copied<S: Sys, T: Record>(cx: &mut Cx<'_, S>, at: u64) -> Result<T, Early> {
    let from = range(at, size_of::<T>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let its = received(|to| from.get(&mut cx.at, &cx.me, to));
    its.map_err(|why| not_copied(cx, why))
}
/// What it wants, below which handle, by which name, and whether the new handle is marked. The mistakes that can be seen here are named in the order in which Windows names them.
#[inline(never)]
fn said<S: Sys>(
    cx: &mut Cx<'_, S>,
    call: &Call,
) -> Result<(FileAsked, NtHandle, UserRange, GoesAlong), Early> {
    let more: More = read_stack(cx, call.stack)?;
    let [_, rights, named, _] = call.first;
    let asked = FileAsked::of(
        low_half(rights),
        low_half(more.marks),
        low_half(more.shares),
        low_half(more.how),
        low_half(more.options),
    )?;
    if low_half(more.others_len) != 0 {
        return Err(Early::Unwritten);
    }
    let named: Named = copied(cx, named)?;
    if index(named.len.into()) != size_of::<Named>() {
        return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
    }
    let name: Text = copied(cx, named.name)?;
    if !name.len.is_multiple_of(2) {
        return Err(NtStatus::STATUS_OBJECT_NAME_INVALID.into());
    }
    let path = range(name.at, name.len.into()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let along = GoesAlong::of(named.marks & GOES);
    Ok((asked, NtHandle::from_raw(named.root), path, along))
}
/// `NtCreateFile`. `NtOpenFile` is the same in our `ntdll`, for something that is there.
pub(crate) fn create<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [to, _, _, block] = call.first;
    let to = probe_writable(cx, to, size_of::<NtHandle>())?;
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    let (handle, done) = opens(cx, me, call)?;
    let mut to = Transfer::new(&cx.space, to);
    let told = sent(handle.as_u64(), |from| to.put(&mut cx.at, &cx.me, from));
    let told = told.map_err(|why| not_copied(cx, why));
    let success = NtStatus::STATUS_SUCCESS;
    let told = told.and_then(|()| says_status(cx, block, success, done as usize));
    if told.is_err()
        && let Ok(its) = me.process.takes_back(&mut cx.at, handle)
    {
        // Another thread has taken the place for the answer away, so nobody knows this handle.
        let_go(cx, its)?
    }
    told
}
/// From what the program says to a handle that nobody has told it yet.
#[inline(never)]
fn opens<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(NtHandle, FileDone), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let (asked, root, path, along) = said(cx, call)?;
    if root.is_null() {
        return Err(without_a_root(cx, path));
    }
    let mut here = here_is(cx, me, root)?;
    asked.kinds_agree()?;
    let refused = NtStatus::STATUS_INVALID_PARAMETER;
    let went = walks(cx, me.stops(), &mut here, path, refused);
    comes_in(cx, me, (went, &here), (asked, along))
}
/// Such a name begins with a backslash, and none of those is written yet: our `kernel32` has its own way to the drive.
fn without_a_root<S: Sys>(cx: &mut Cx<'_, S>, path: UserRange) -> Early {
    let mut path = Path::of(path);
    match path.next_unit(cx) {
        Ok(Some(BACKSLASH)) => Early::Unwritten,
        Ok(_) => NtStatus::STATUS_OBJECT_PATH_SYNTAX_BAD.into(),
        Err(why) => why,
    }
}
/// What this handle is for, as the place where a path begins. What the handle may do says nothing about that (`open_rules.json`).
#[inline(never)]
fn here_is<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, root: NtHandle) -> Result<Here<S>, Early> {
    let file = me.process.file(cx, root.as_u64())?;
    Ok(Here {
        node: file.node.clone(),
        attr: file.attr,
        is_the_drive: file.is_the_drive,
        path: file.path,
        listed: file.listed.clone(),
        looked: 0,
    })
}
/// Our own way: a path below the drive, and what our `kernel32` knows to say.
pub(super) fn as_said(how: Opens) -> FileAsked {
    let rights = if how.has(Opens::TO_READ) {
        FileRights::TO_READ
    } else {
        FileRights::TO_ASK
    };
    let mut options = OpenOptions::NONE;
    if !how.has(Opens::FOLDERS_TOO) && !wrong!(AFolderOpensAsAFile) {
        options = options.with(OpenOptions::NO_FOLDER)
    }
    if !how.has(Opens::WITHOUT_A_PLACE) {
        options = options.with(OpenOptions::WAITS)
    }
    FileAsked::to_open(rights, FileShares::ALL, options)
}
/// Whether it may have what is there: what the handle is good for then, and what has been done. `went` says why the way has ended before.
#[inline(never)]
fn may_have<S: Sys>(
    (went, here): (Result<(), Early>, &Here<S>),
    asked: FileAsked,
) -> Result<(FileRights, FileDone), Early> {
    let not_there = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
    if let Err(Early::Refused(why)) = went
        && why == not_there
    {
        asked.only_reads(asked.finds(None)?)?;
    }
    went?;
    let there = match here.attr.kind {
        Kind::File => There::File(FileMarks::of(attributes(&here.attr))),
        Kind::Folder => There::Folder,
        // Nobody can put one into an image for us.
        Kind::Link | Kind::Special => return Err(NtStatus::STATUS_FILE_CORRUPT_ERROR.into()),
    };
    let done = asked.finds(Some(there))?;
    Ok((asked.only_reads(done)?, done))
}
/// The last part, whoever asks: whether it may have what is there, whether the others share it, and then a handle.
#[inline(never)]
pub(super) fn comes_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    here: (Result<(), Early>, &Here<S>),
    (asked, along): (FileAsked, GoesAlong),
) -> Result<(NtHandle, FileDone), Early> {
    let its = here.1;
    let (rights, done) = may_have(here, asked)?;
    let process = &me.process;
    let room = HandleRoom::new(&mut cx.at, &process.session.records)?;
    let file = is_open(cx, (process.kind, &process.session), its, (rights, asked))?;
    let handle = adds(cx, me, room, Object::File(file), along)?;
    Ok((handle, done))
}
/// It's in the table, and has no handle yet. **Nothing may fail between this and its first handle.**
#[inline(never)]
pub(super) fn is_open<S: Sys>(
    cx: &mut Cx<'_, S>,
    (kind, session): (&'static Nt<S>, &Ref<Session<S>>),
    its: &Here<S>,
    (rights, asked): (FileRights, FileAsked),
) -> Result<Ref<File<S>>, Early> {
    let taken = session.takes(if wrong!(AFileCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let which = Which::of(its.attr.id);
    #[cfg(carrick_planted)]
    let which = if wrong!(AnOpenIsKnownByItsName) {
        which.by_its_name(its.path.letter)
    } else {
        which
    };
    let claim = Claim::of(rights, asked.shares);
    let file = File {
        node: its.node.clone(),
        attr: its.attr,
        rights,
        waits: asked.options.has(OpenOptions::WAITS)
            || asked.options.has(OpenOptions::WAITS_ALERTED),
        is_the_drive: its.is_the_drive,
        path: its.path,
        listed: its.listed.clone(),
        next: Locked::new(Place(0)),
        handles: Locked::new(HandleCount::NEW),
        counts: claim.map(|claim| (which, claim)),
        session: session.clone(),
        _taken: taken,
    };
    let file = Ref::new(&mut cx.at, &kind.files, file)?;
    if let Some(claim) = claim {
        let its = Vacant::new(&mut cx.at)?;
        #[cfg(carrick_planted)]
        session.looks_first(cx, which, claim)?;
        session.enters(&mut cx.at, its, which, claim)?
    }
    Ok(file)
}

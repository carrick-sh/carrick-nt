//! `NtCreateFile` (`open_rules.json`): what a program says, copied once, and then the file or the folder with a handle.
//!
//! **Whatever can fail comes before the entry into the table of open files, but for a full list of handles.** Then the open has its first handle already, and goes as with any last one.
use super::*;
use crate::{budget::Full, nt::Nt};
use crate::{
    door::{read_stack, says_status},
    objects::{adds, let_go},
    open_names::{Opening, rooms},
};
#[cfg(carrick_planted)]
use carrick_files::Stamps;
use carrick_mem::TakeError;
use carrick_nt_abi::{FileMarks, FileShares, ObjectAttributes, OpenOptions};
#[cfg(carrick_planted)]
use carrick_nt_user::open_names::TheFile;
use carrick_nt_user::{FileDone, NewNames, There, changes::Leaves};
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
pub(super) fn copied<S: Sys, T: Record>(cx: &mut Cx<'_, S>, at: u64) -> Result<T, Early> {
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
    let refused = NtStatus::STATUS_INVALID_PARAMETER;
    // It's large, so it's in our stack once.
    match here_is(cx, me, root) {
        Ok(ref mut here) => {
            asked.kinds_agree()?;
            goes_in(cx, me, here, (path, refused), (asked, along))
        }
        Err(why) => Err(why),
    }
}
/// Goes the whole way, and opens what is at its end. `refused` is as in [`walks`].
#[inline(never)]
pub(super) fn goes_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    here: &mut Here<S>,
    (path, refused): (UserRange, NtStatus),
    what: (FileAsked, GoesAlong),
) -> Result<(NtHandle, FileDone), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut name = OneName::NONE;
    let session = &me.process.session;
    let went = walks(cx, (session, me.stops()), (here, &mut name), path, refused);
    let came = comes_in(cx, me, (went, here, &name), what);
    here.stands_nowhere(cx, session);
    came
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
pub(super) fn here_is<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    root: NtHandle,
) -> Result<Here<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let file = me.process.file(cx, root.as_u64())?;
    let open = file.open(&mut cx.at);
    Ok(Here {
        node: file.node.clone(),
        attr: about(cx, me.stops(), &file.node)?,
        is_the_drive: file.is_the_drive,
        path: file.path,
        listed: file.listed.clone(),
        entry: file.entry,
        // Another thread has closed it meanwhile.
        stands: Stands::By(open.ok_or(NtStatus::STATUS_INVALID_HANDLE)?),
        memory: file.memory.clone(),
        looked: 0,
    })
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
    let done = asked.finds(Some(there_is(&here.attr)?))?;
    // A file in memory has an entry, and its handle says which. Nothing is emptied in this way: nobody asks for that by a handle.
    let can_change = here.entry.is_some() && done == FileDone::Opened;
    let new = if can_change {
        NewNames::Come
    } else {
        NewNames::Never
    };
    let rights = asked.may_here(done, new)?;
    if can_change {
        asked.may_go(FileMarks::of(attributes(&here.attr)))?
    }
    Ok((rights, done))
}
pub(super) fn there_is(attr: &Attr) -> Result<There, NtStatus> {
    Ok(match attr.kind {
        Kind::File => There::File(FileMarks::of(attributes(attr))),
        Kind::Folder if wrong!(AFolderOpensAsAFile) => There::File(FileMarks::of(0)),
        Kind::Folder => There::Folder,
        // Nobody can put one into an image for us, and no program of ours makes one.
        Kind::Link | Kind::Special => return Err(NtStatus::STATUS_FILE_CORRUPT_ERROR),
    })
}
/// The last part, whoever asks: whether it may have what is there, whether the others share it, and then a handle.
#[inline(never)]
fn comes_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (went, here, name): (Result<Went, Early>, &mut Here<S>, &OneName),
    (asked, along): (FileAsked, GoesAlong),
) -> Result<(NtHandle, FileDone), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let process = &me.process;
    let (room, file, done) = match went {
        Ok(Went::ToTheLastName) => {
            let room = HandleRoom::new(&mut cx.at, &process.session.records)?;
            let (file, done) = made::comes(cx, me, here, (name, asked))?;
            (room, file, done)
        }
        went => {
            let (rights, done) = may_have((went.map(drop), here), asked)?;
            let room = HandleRoom::new(&mut cx.at, &process.session.records)?;
            let file = is_open(cx, (process.kind, &process.session), here, (rights, asked))?;
            (room, file, done)
        }
    };
    let handle = adds(cx, me, room, Object::File(file), along)?;
    Ok((handle, done))
}
/// The first program's file, where no path of a program leads, or `None` if the launch has none.
#[inline(never)]
fn first_of_all<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    root: &Node<S>,
) -> Result<Option<Node<S>>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let name = Name::new(FIRST.as_bytes()).map_err(|_| NtStatus::STATUS_FILE_CORRUPT_ERROR)?;
    asks(cx, mine, |cx, until| {
        root.lookup(&mut cx.at, &us(&cx.me), name, until)
    })
}
/// The open itself, as of a library: nobody may write to the file meanwhile.
pub(super) fn the_first<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    root: &Node<S>,
) -> Result<NtHandle, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    match first_of_all(cx, me.stops(), root)? {
        Some(node) => {
            let room = HandleRoom::new(&mut cx.at, &me.process.session.records)?;
            let file = opens_it(cx, me, node)?;
            adds(cx, me, room, Object::File(file), GoesAlong::No)
        }
        None => Ok(NtHandle::NULL),
    }
}
/// It has no handle yet, as after [`is_open`].
#[inline(never)]
fn opens_it<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    node: Node<S>,
) -> Result<Ref<File<S>>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut here = begins_at(cx, me.stops(), node, None)?;
    here.is_the_drive = false;
    let process = &me.process;
    let shares = FileShares::READING.with(FileShares::DELETING);
    let rights = FileRights::TO_READ;
    let asked = FileAsked::to_open(rights, shares, OpenOptions::WAITS);
    is_open(cx, (process.kind, &process.session), &here, (rights, asked))
}
/// It's in the table, and has no handle yet. **Nothing may fail between this and its first handle.**
#[inline(never)]
pub(super) fn is_open<S: Sys>(
    cx: &mut Cx<'_, S>,
    (kind, session): (&'static Nt<S>, &Ref<Session<S>>),
    its: &Here<S>,
    (rights, asked): (FileRights, FileAsked),
) -> Result<Ref<File<S>>, Early> {
    let taken = counts(session)?;
    let file = the_file(its.attr.id);
    #[cfg(carrick_planted)]
    let file = if wrong!(AnOpenIsKnownByItsName) {
        let tree = its.path.letter.into();
        TheFile { tree, ..file }
    } else {
        file
    };
    let claims = Claim::of(rights, asked.shares);
    // No step has been made from that open, so it's for the same thing.
    let meets = match its.stands {
        Stands::By(open) => Meets::Again(open),
        Stands::AtTheTop | Stands::Walks(_) => Meets::There(file, its.entry),
    };
    let file = new_file(cx, kind, (session, its, (rights, asked)), taken)?;
    #[cfg(carrick_planted)]
    let claims = if wrong!(TheLookIsNotTheEntry) {
        // The mistake: a look of its own, and others come before the entry.
        let open = is_let_in(cx, session, (claims, Leaves::AsItIs), meets)?;
        session.closes(&mut cx.at.lend(), &file.node, open, Stamps::default());
        cx.turns_for_nothing(3);
        None
    } else {
        claims
    };
    let open = is_let_in(cx, session, (claims, asked.leaves()), meets)?;
    file.comes_in(&mut cx.at, open);
    Ok(file)
}
/// For what stays where it is for as long as somebody has it open: in an image, and if it's opened once more by its handle. So the tree needn't look.
fn is_let_in<S: Sys>(
    cx: &mut Cx<'_, S>,
    session: &Session<S>,
    (claims, leaves): (Option<Claim>, Leaves),
    meets: Meets,
) -> Result<IsOpen, Early> {
    let rooms = rooms(&mut cx.at)?;
    let mut opening = Opening::new(claims, leaves, Empties::No, rooms);
    let table = &mut session.table(&mut cx.at);
    let looked = opening.looks(table, meets, &Stands::AtTheTop);
    let damaged = NtStatus::STATUS_FILE_CORRUPT_ERROR;
    let open = opening.done(table).ok_or(damaged)??;
    looked.map_err(|_| damaged)?;
    Ok(open)
}
/// For one more that is open.
pub(super) fn counts<S: Sys>(session: &Session<S>) -> Result<Taken<S>, Full> {
    session.takes(if wrong!(AFileCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })
}
/// What an open of a program is, for the kernel. It [comes into the table](File::comes_in) after this.
#[inline(never)]
pub(super) fn new_file<S: Sys>(
    cx: &mut Cx<'_, S>,
    kind: &'static Nt<S>,
    (session, its, (rights, asked)): (&Ref<Session<S>>, &Here<S>, (FileRights, FileAsked)),
    taken: Taken<S>,
) -> Result<Ref<File<S>>, TakeError> {
    let file = File {
        node: its.node.clone(),
        kind: its.attr.kind,
        #[cfg(carrick_planted)]
        len_then: its.attr.size,
        rights,
        waits: asked.options.has(OpenOptions::WAITS)
            || asked.options.has(OpenOptions::WAITS_ALERTED),
        is_the_drive: its.is_the_drive,
        memory: its.memory.clone(),
        path: its.path,
        listed: its.listed.clone(),
        next: Position::new(),
        handles: Locked::new(Handles {
            count: HandleCount::NEW,
            open: None,
        }),
        keeps: Locked::new(Keep(Keeps::default())),
        listens: Locked::new(Later::NONE),
        entry: its.entry,
        session: session.clone(),
        kernel: cx.kernel(),
        _taken: taken,
    };
    Ref::new(&mut cx.at, &kind.files, file)
}

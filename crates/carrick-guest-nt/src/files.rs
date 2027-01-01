//! The files that somebody has given a program. They lie in the image that comes along, so they never change, and a program can only read them. Those that it makes itself are in a folder in
//! memory ([`made`]), and have no bytes yet.
//!
//! **Nobody waits for another thread here.** An open file has a place where its next read begins, and a hold of a few steps takes the bytes: it reads
//! the place and adds what will be read. They are copied after that. So two threads never get the same bytes, and a long read lets others have
//! their turn.
use crate::{
    budget::{Amount, Taken},
    door::{Early, OnTheStack, has_room, index_of, not_copied, probe_writable, range, says_how},
    life::since_1601,
    mutexes::Session,
    nt::{NtProcess, NtThread},
    objects::{GoesAlong, HandleCount, Object, Room as HandleRoom},
    opens::Which,
    regs::{AskedRegs, Call, NtRegs},
    stops::{Over, Stops},
};
use carrick_arch::Arch;
use carrick_files::{Attr, FileEnd, Finds, Kind, ListedEnd, Mark, Name, Node, ReadEnd};
use carrick_kernel::Cx;
use carrick_mem::{AccessError, Pooled, Ref, Space, Sys, Transfer, UserRange};
use carrick_nt_abi::{
    FileFacts, FileMarks, FileRights, FolderEntry, IoStatusBlock, Lists, NtHandle, NtServiceId,
    NtStatus, Opens,
    file::{FOLDER, READ_ONLY},
};
use carrick_nt_payload::{DRIVE, Kept};
use carrick_nt_user::{Claim, Comes, FileAsked, is_same_name, may_name};
use carrick_sync::{At, Current, Drain, Ended, Law, Level, Locked, ObjectL, PositionL, Top, Until};
use carrick_wire::{Cursor, Racy, bytes_of, index, laid_out, low_half, record, sent, wrong};
use core::{
    iter,
    mem::{self, offset_of},
    ops::ControlFlow,
    str,
};

mod asked;
#[cfg(test)]
mod lists;
mod made;
mod sets;
#[cfg(test)]
mod tests;
pub(crate) use asked::create;
pub(crate) use made::{Folders, TheFolder};
use made::{InMemory, Way, number, us};

/// So many names are looked at before others get a turn, however many folders they are in.
const IN_ONE_STRETCH: u32 = 100;
/// So many bytes are copied before others get a turn.
const BYTES_IN_ONE_STRETCH: usize = 2 << 20;

/// Where the next read of a file begins, or how much of a folder's list has come.
#[derive(Clone, Copy, Default)]
struct Place {
    /// Bare: a count of bytes, or of what a list has.
    next: u64,
    /// The folder's last name as its list began. A name that somebody changes comes again at the end, and isn't listed twice. `None` if no list has begun.
    last: Option<Mark>,
}
impl Law for Place {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// What the kernel keeps of the path by which a program has opened something: how it begins, and how long it is.
#[derive(Clone, Copy, Default)]
pub(crate) struct PathOf {
    /// Bare: a letter in UTF-16, as the program has written it. 0 for the drive's own folder.
    pub(crate) letter: u16,
    /// Bare: how many letters it has, each name with the backslash before it. One at the end doesn't count.
    names: u32,
    /// Bare: how many names it has.
    deep: u32,
}
impl PathOf {
    fn goes_down(&mut self, name: &OneName) {
        if self.names == 0 {
            self.letter = name.units.first().copied().unwrap_or(0)
        }
        let its = low_half(name.len as u64).saturating_add(1);
        self.names = self.names.saturating_add(its);
        self.deep = self.deep.saturating_add(1)
    }
    /// Bare: how many letters it has, from the drive's backslash on.
    pub(crate) fn letters(self) -> u32 {
        self.names.max(1)
    }
}
/// Where a file's name is: its folder, and where it lies there. A folder knows itself what it's called, and a file can have many names.
struct Listed<S: Sys> {
    above: Node<S>,
    place: Lies,
}
/// Where in its folder a file is.
#[derive(Clone, Copy)]
enum Lies {
    /// In the list right behind this mark. In an image that is true for ever, and whoever has looked for the name has been there anyway.
    Behind(Mark),
    /// Where the list has the file's number. In memory one look-up finds a name, and that doesn't say where it lies.
    ///
    /// **This is true for as long as a file stays in its folder and has one name there.** Nobody can rename, link or delete anything yet. If a file has gone, nobody finds the number, and that is
    /// an error. But it says nothing of a file that lies in another folder by then. So whoever builds a rename asks the core for the name of an open file instead, as is done for a folder.
    ByItsNumber,
}
impl<S: Sys> Clone for Listed<S> {
    fn clone(&self) -> Self {
        Listed {
            above: self.above.clone(),
            place: self.place,
        }
    }
}
/// An open file or folder. **It's closed with its last handle, and not with its last use:** a read that is under way then goes on, and keeps nobody else away.
///
/// Closing takes two steps. In the hold in which the last handle goes, the open is closed for good. Then it leaves the table in a hold of that. Nobody has both, and whoever is told "no" between
/// them can't tell: `CloseHandle` hasn't come back.
pub(crate) struct File<S: Sys> {
    node: Node<S>,
    /// As it was opened. Of a file that is true for as long as it's open, because nobody can write. A folder's times change with the names in it, so whoever tells them asks [again](about).
    attr: Attr,
    /// What its handles are good for.
    rights: FileRights,
    /// Whether a read is done when it comes back. If not, each read says from where, and the file has no place of its own.
    waits: bool,
    /// The drive's own folder. A list of any other one begins with `.` and `..`.
    is_the_drive: bool,
    /// The folder in memory, if this is the drive: a list of it goes there too.
    memory: Option<InMemory<S>>,
    path: PathOf,
    /// `None` for a folder.
    listed: Option<Listed<S>>,
    next: Locked<Place, ObjectL, S>,
    handles: Locked<HandleCount, ObjectL, S>,
    /// What it does and shares, in the table of its session, for as long as it has a handle. `None` if it only asks.
    counts: Option<(Which, Claim)>,
    session: Ref<Session<S>>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for File<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        if wrong!(TheLastUseClosesAFile)
            && self.handles.with(at, |its, _| *its) == HandleCount::Closed
        {
            self.leaves(at)
        }
    }
}
impl<S: Sys> File<S> {
    /// For each new handle, before it's there. It's refused if the last one has gone meanwhile.
    pub(crate) fn one_more<H: Level>(&self, at: &mut At<'_, H>) -> Result<(), NtStatus> {
        self.handles.with(at, |its, _| {
            if *its != HandleCount::Closed && wrong!(ASecondHandleOfAFileCountsForNobody) {
                *its = HandleCount::NEW
            }
            its.one_more()
        })
    }
    /// For each handle that has gone.
    pub(crate) fn one_less<H: Level>(&self, at: &mut At<'_, H>) {
        let is_last = self.handles.with(at, |its, _| its.one_less());
        if is_last && !wrong!(TheLastUseClosesAFile) {
            self.leaves(at)
        }
    }
    fn leaves<H: Level>(&self, at: &mut At<'_, H>) {
        if let Some((which, claim)) = self.counts {
            self.session.leaves(at, which, claim)
        }
    }
    /// Whether a read is done when it comes back.
    pub(crate) fn waits(&self) -> bool {
        self.waits
    }
    /// Whoever has it open can read it, and it's no folder.
    pub(crate) fn may_be_a_program(&self) -> bool {
        self.rights.has(FileRights::READ) && self.listed.is_some()
    }
    /// What its handles are good for.
    pub(crate) fn rights(&self) -> FileRights {
        self.rights
    }
    pub(crate) fn path(&self) -> PathOf {
        self.path
    }
    /// Where the next read begins. Nobody reads a folder, so that has none. What it has listed is no place that a program could use.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn place(&self, at: &mut At<'_, Top>) -> u64 {
        if self.is_folder() && !wrong!(AListMovesAFolder) {
            0
        } else {
            self.next.with(at, |place, _| place.next)
        }
    }
    fn is_folder(&self) -> bool {
        self.attr.kind == Kind::Folder
    }
    /// So many bytes are this read's alone, and where they begin.
    ///
    /// Bare: a place in the file, and counts of bytes.
    fn takes(
        &self,
        cx: &mut Cx<'_, S>,
        from: Option<u64>,
        len: usize,
    ) -> Result<(u64, usize), NtStatus> {
        let has_no_place = !self.waits;
        if has_no_place && from.is_none() {
            return Err(NtStatus::STATUS_INVALID_PARAMETER);
        }
        let what = |next: u64| {
            let from = from.unwrap_or(next);
            let left = self.attr.size.saturating_sub(from);
            (from, len.min(index(left)))
        };
        #[cfg(carrick_planted)]
        if wrong!(APlaceIsReadAndThenMoved) {
            let its = what(self.next.with(&mut cx.at, |place, _| place.next));
            cx.turns_for_nothing(3);
            let end = its.0.saturating_add(its.1 as u64);
            self.next.with(&mut cx.at, |place, _| place.next = end);
            return Ok(its);
        }
        Ok(self.next.with(&mut cx.at, |place, _| {
            let (from, some) = what(place.next);
            // A read from behind the end moves nothing.
            if some > 0 && !has_no_place {
                place.next = from.saturating_add(some as u64)
            }
            (from, some)
        }))
    }
}

/// An image answers at once. If one ever has to wait, this is a wait like others.
fn asks<S: Sys, R>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    mut ask: impl FnMut(&mut Cx<'_, S>, Until) -> Result<R, FileEnd>,
) -> Result<R, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let got = mine.waits(cx, Until::default(), |cx, until| match ask(cx, until) {
        Err(FileEnd::Ended(why)) => Err(why),
        done => Ok(done),
    });
    match got {
        Ok(done) => done.map_err(no_file),
        Err(Over::Time | Over::Dying) => Err(Early::Dying),
    }
}
fn no_file(why: FileEnd) -> Early {
    match why {
        // `Stops::waits` has kept these.
        FileEnd::Ended(Ended::Killed(_) | Ended::Attention(_) | Ended::TimedOut) => Early::Dying,
        FileEnd::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
        FileEnd::Damaged => NtStatus::STATUS_FILE_CORRUPT_ERROR.into(),
        FileEnd::OtherKind => NtStatus::STATUS_INVALID_DEVICE_REQUEST.into(),
        // Nothing in an image is like that.
        FileEnd::Perm | FileEnd::Denied => NtStatus::STATUS_ACCESS_DENIED.into(),
        // Nor is there a name that the kernel makes up.
        FileEnd::TooLong => NtStatus::STATUS_NAME_TOO_LONG.into(),
        // Nothing in an image goes away.
        FileEnd::Gone => NtStatus::STATUS_OBJECT_NAME_NOT_FOUND.into(),
    }
}
const BACKSLASH: u16 = b'\\' as u16;

/// A path that a program has written, name by name. Each unit is copied once.
struct Path {
    rest: UserRange,
    /// Bare: UTF-16 that has been copied, and how many bytes of it are used up and there.
    some: [u8; 64],
    used: usize,
    there: usize,
}
/// Bare: one name in UTF-16, and how many units it has.
pub(crate) struct OneName {
    units: [u16; Name::LONGEST],
    len: usize,
    /// Something was behind it, if only a backslash.
    goes_on: bool,
    /// Nothing is behind that backslash.
    is_last: bool,
}
impl OneName {
    /// Before the first one.
    const NONE: OneName = OneName {
        units: [0; Name::LONGEST],
        len: 0,
        goes_on: true,
        is_last: false,
    };
    /// `None` if it's longer than any name of ours.
    ///
    /// Bare: UTF-16.
    fn units(&self) -> Option<&[u16]> {
        self.units.get(..self.len)
    }
}
impl Path {
    fn of(rest: UserRange) -> Path {
        Path {
            rest,
            some: [0; 64],
            used: 0,
            there: 0,
        }
    }
    fn next_unit<S: Sys>(&mut self, cx: &mut Cx<'_, S>) -> Result<Option<u16>, Early> {
        if self.used == self.there {
            self.used = 0;
            self.there = self.rest.len().min(self.some.len());
            let Some((now, later)) = self.rest.split_at(self.there) else {
                return Ok(None);
            };
            self.rest = later;
            let some = self.some.get_mut(..self.there).unwrap_or_default();
            let mut from = Transfer::new(&cx.space, now);
            let got = from.get(&mut cx.at, &cx.me, &Racy::of(some));
            got.map_err(|why| not_copied(cx, why))?
        }
        let rest = self.some.get(self.used..self.there).unwrap_or_default();
        self.used = self.used.saturating_add(size_of::<u16>()).min(self.there);
        Ok(Cursor::new(rest).take())
    }
    /// Up to the next backslash, or to the end. It goes to `name`, because there's room for one of them only on a kernel's stack.
    fn next_name<S: Sys>(&mut self, cx: &mut Cx<'_, S>, name: &mut OneName) -> Result<(), Early> {
        name.len = 0;
        name.goes_on = false;
        while let Some(unit) = self.next_unit(cx)? {
            if unit == BACKSLASH {
                name.goes_on = true;
                break;
            }
            if let Some(to) = name.units.get_mut(name.len) {
                *to = unit
            }
            name.len = name.len.saturating_add(1)
        }
        name.is_last = self.used == self.there && self.rest.is_empty();
        Ok(())
    }
}
/// What has this name in a folder, whatever the size of its letters. So it goes through the whole list, if the folder's tree doesn't know of letters itself.
///
/// Bare: a name in UTF-16, and how many names this call has looked at.
#[inline(never)]
fn inside<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    above: &Node<S>,
    wanted: &[u16],
    looked: &mut u32,
) -> Result<Option<(Node<S>, Lies)>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if above.can().finds == Finds::NamesInAnyLetters {
        let found = made::named(cx, mine, above, wanted)?;
        return Ok(found.map(|its| (its, Lies::ByItsNumber)));
    }
    let mut after = Mark::default();
    loop {
        let got = asks(cx, mine, |cx, until| {
            let by = &us(&cx.me);
            let found = above.list(&mut cx.at, by, after, until, |at, one| {
                let its = str::from_utf8(one.name.bytes()).ok();
                let units = its.into_iter().flat_map(str::encode_utf16);
                if its.is_some() && is_same_name(units, wanted.iter().copied()) {
                    match above.lookup(at, by, one.name, until) {
                        // Somebody has taken the name away since. Maybe it's only written otherwise now, and then it comes again.
                        Ok(None) if !wrong!(AGoneNameEndsASearch) => {}
                        found => return ControlFlow::Break(Some(found)),
                    }
                }
                after = one.mark;
                *looked = looked.saturating_add(1);
                if looked.is_multiple_of(IN_ONE_STRETCH) && !wrong!(ALongFolderIsOneStep) {
                    return ControlFlow::Break(None);
                }
                ControlFlow::Continue(())
            })?;
            Ok(match found {
                ListedEnd::Done => ControlFlow::Break(None),
                ListedEnd::Break(Some(found)) => ControlFlow::Break(found?),
                ListedEnd::Break(None) => ControlFlow::Continue(()),
                ListedEnd::More(mark) => {
                    after = mark;
                    ControlFlow::Continue(())
                }
            })
        })?;
        match got {
            // The place still stands before the name.
            ControlFlow::Break(found) => return Ok(found.map(|its| (its, Lies::Behind(after)))),
            ControlFlow::Continue(()) => cx.breathe().map_err(|_| Early::Dying)?,
        }
    }
}
/// The drive's own folder.
#[inline(never)]
fn drive_of<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<Here<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mine = me.stops();
    let no_drive = NtStatus::STATUS_OBJECT_PATH_NOT_FOUND;
    let image = me.process.image.as_ref().ok_or(no_drive)?;
    let drive = Name::new(DRIVE.as_bytes()).map_err(|_| no_drive)?;
    let drive = asks(cx, mine, |cx, until| {
        image.lookup(&mut cx.at, &us(&cx.me), drive, until)
    })?;
    let memory = me.process.memory(&mut cx.at);
    begins_at(cx, mine, drive.ok_or(no_drive)?, memory)
}
#[inline(never)]
fn about<S: Sys>(cx: &mut Cx<'_, S>, mine: &Stops<S>, node: &Node<S>) -> Result<Attr, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    asks(cx, mine, |cx, until| {
        node.attr(&mut cx.at, &us(&cx.me), until)
    })
}
/// How far a path has gone.
struct Here<S: Sys> {
    node: Node<S>,
    attr: Attr,
    /// It's still the folder where it began.
    is_the_drive: bool,
    path: PathOf,
    listed: Option<Listed<S>>,
    /// The folder in memory, for the step that goes down from the drive.
    memory: Option<InMemory<S>>,
    /// Bare: how many names this call has looked at.
    looked: u32,
}
/// One name further. It changes `here` in place, because each copy of it would lie on the kernel's stack.
#[inline(never)]
fn one_down<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    here: &mut Here<S>,
    name: &OneName,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if here.attr.kind != Kind::Folder {
        return Err(NtStatus::STATUS_OBJECT_PATH_NOT_FOUND.into());
    }
    if wrong!(EachFolderCountsAnew) {
        here.looked = 0
    }
    let next = match name.units() {
        Some(units) => {
            let comes = if name.goes_on {
                Comes::OnTheWay
            } else {
                Comes::AtTheEnd
            };
            may_name(units, comes)?;
            inside(cx, mine, &here.node, units, &mut here.looked)?
        }
        None => None,
    };
    let is_last = name.is_last && !wrong!(ABackslashIsAnotherName);
    let not_there = if !is_last && !wrong!(AnyMissingNameIsTheLast) {
        NtStatus::STATUS_OBJECT_PATH_NOT_FOUND
    } else {
        NtStatus::STATUS_OBJECT_NAME_NOT_FOUND
    };
    let (mut next, place) = next.ok_or(not_there)?;
    if let Some(memory) = &here.memory {
        memory.goes(Way::Down, &mut next);
        here.memory = None
    }
    let above = mem::replace(&mut here.node, next);
    here.attr = about(cx, mine, &here.node)?;
    let is_folder = here.attr.kind == Kind::Folder;
    here.listed = (!is_folder).then_some(Listed { above, place });
    here.is_the_drive = false;
    here.path.goes_down(name);
    Ok(())
}
fn begins_at<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    drive: Node<S>,
    memory: Option<InMemory<S>>,
) -> Result<Here<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    Ok(Here {
        attr: about(cx, mine, &drive)?,
        node: drive,
        is_the_drive: true,
        path: PathOf::default(),
        listed: None,
        memory,
        looked: 0,
    })
}
/// Where a way has ended.
enum Went {
    /// At what has the path.
    ToItsEnd,
    /// Before its last name. Files can be made in this folder, so one question to its tree finds that name or makes it, and nobody comes in between.
    ToTheLastName,
}
/// `refused` is for a path that begins with a backslash. One without letters means the place where it begins, also if that is a file.
#[inline(never)]
fn walks<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    (here, name): (&mut Here<S>, &mut OneName),
    path: UserRange,
    refused: NtStatus,
) -> Result<Went, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut path = Path::of(path);
    let mut is_first = true;
    while name.goes_on {
        path.next_name(cx, name)?;
        if name.len == 0 && mem::take(&mut is_first) {
            let is_right = !name.goes_on;
            return is_right.then_some(Went::ToItsEnd).ok_or(refused.into());
        }
        is_first = false;
        if name.len == 0 && !name.goes_on {
            // A backslash at the end is for folders only.
            let is_right = here.attr.kind == Kind::Folder;
            let not_one = NtStatus::STATUS_NOT_A_DIRECTORY;
            return is_right.then_some(Went::ToItsEnd).ok_or(not_one.into());
        }
        if name.is_last && here.attr.kind == Kind::Folder && here.node.can().makes.files {
            return Ok(Went::ToTheLastName);
        }
        one_down(cx, mine, here, name)?
    }
    Ok(Went::ToItsEnd)
}
/// Where a path is. The program says how long it is, and could say any number. Whoever reads a path never pauses for a long name, so there is a longest one.
///
/// Bare: an address and a count of units, as the program has written them.
fn path_of(path: u64, units: u64) -> Result<UserRange, NtStatus> {
    /// "A maximum total path length of 32,767 characters" ("Maximum Path Length Limitation").
    const LONGEST: usize = 32_767;
    let units = index_of(units);
    if units > LONGEST && !wrong!(APathHasNoEnd) {
        return Err(NtStatus::STATUS_OBJECT_NAME_INVALID);
    }
    let len = units.checked_mul(size_of::<u16>());
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    len.and_then(|len| range(path, len)).ok_or(nowhere)
}
/// Opens what has this path.
pub(crate) fn open<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [path, units, first, second] = call.first;
    let asked = FileAsked::of_words([first, second])?;
    asked.kinds_agree()?;
    let path = path_of(path, units)?;
    let mut here = drive_of(cx, me)?;
    let refused = NtStatus::STATUS_OBJECT_NAME_INVALID;
    let what = (asked, GoesAlong::No);
    let (handle, done) = asked::goes_in(cx, me, &mut here, (path, refused), what)?;
    cx.regs().gives([handle.as_u64(), done as u64]);
    Ok(())
}
/// Opens the device that has nothing and takes everything. It's always there, whatever a program was given.
///
/// Go's `os/exec` opens it for each child that has no input or output of its own.
pub(crate) fn open_nothing<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [how, ..] = call.first;
    let how = Opens::from_u32(low_half(how));
    let room = HandleRoom::new(&mut cx.at, &me.process.session.records)?;
    let all = &me.process.handles;
    let handle = all.with(&mut cx.at, |all, _| all.add(room, Object::Nothing(how)))?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
impl<S: Sys> NtProcess<S> {
    fn file(&self, cx: &mut Cx<'_, S>, handle: u64) -> Result<Ref<File<S>>, NtStatus> {
        let handle = NtHandle::from_raw(handle);
        file_of(self.handles.with(&mut cx.at, |all, _| all.get(handle))?)
    }
}
fn file_of<S: Sys>(its: Object<S>) -> Result<Ref<File<S>>, NtStatus> {
    match its {
        Object::File(its) => Ok(its),
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Job(_)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
    }
}

/// `NtReadFile` for a file. The buffer is looked at first, so a wrong one takes nothing and moves nothing. The end is an error, but for a read of no
/// bytes.
pub(crate) fn read<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    what: OnTheStack,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if !file.rights.has(FileRights::READ) {
        return Err(NtStatus::STATUS_ACCESS_DENIED.into());
    }
    let to = probe_writable(cx, what.block, size_of::<IoStatusBlock>())?;
    if file.is_folder() {
        return Err(NtStatus::STATUS_INVALID_DEVICE_REQUEST.into());
    }
    let from = match what.offset {
        0 => None,
        at => Some(where_from(cx, at)?),
    };
    let len = index_of(what.length);
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let room = range(what.buffer, len).ok_or(nowhere)?;
    if len > 0 && !wrong!(AWrongBufferTakesBytes) {
        has_room(cx, what.buffer, len)?
    }
    let (from, some) = file.takes(cx, from, len)?;
    if some == 0 && len > 0 {
        return Err(NtStatus::STATUS_END_OF_FILE.into());
    }
    let (rest, _) = room.split_at(some).ok_or(nowhere)?;
    copy(cx, me.stops(), &file.node, from, rest)?;
    (me.process.moved).with(&mut cx.at, |moved, _| moved.has_read(some));
    says_how(cx, to, some)
}
/// Bare: a place in the file.
#[inline(never)]
fn copy<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &Node<S>,
    mut from: u64,
    mut rest: UserRange,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    while !rest.is_empty() {
        let stretch = rest.len().min(BYTES_IN_ONE_STRETCH);
        let (now, later) = rest.split_at(stretch).ok_or(nowhere)?;
        copy_some(cx, mine, file, from, now)?;
        from = from.saturating_add(stretch as u64);
        rest = later;
        if !rest.is_empty() && !wrong!(ALongReadIsOneStep) {
            cx.breathe().map_err(|_| Early::Dying)?
        }
    }
    Ok(())
}
/// Bare: an address as the program has written it, and the place in the file that is there.
fn where_from<S: Sys>(cx: &mut Cx<'_, S>, at: u64) -> Result<u64, Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let at = range(at, size_of::<u64>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, at);
    let got = carrick_wire::received(|to| from.get(&mut cx.at, &cx.me, to));
    let place: u64 = got.map_err(|why| not_copied(cx, why))?;
    // It's a signed number, and nothing is before a file's beginning.
    let is_right = i64::try_from(place).is_ok();
    is_right
        .then_some(place)
        .ok_or(NtStatus::STATUS_INVALID_PARAMETER.into())
}
/// Bare: a place in the file.
#[inline(never)]
fn copy_some<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &Node<S>,
    from: u64,
    to: UserRange,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut memory = None;
    let got = asks(cx, mine, |cx, until| {
        let mut to = Transfer::new(&cx.space, to);
        match file.read(&mut cx.at, &cx.me, from, &mut to, until) {
            Ok(_) => Ok(()),
            Err(ReadEnd::File(why)) => Err(why),
            Err(ReadEnd::Memory(why)) => {
                memory = Some(why);
                Ok(())
            }
        }
    });
    got?;
    // Another thread has taken the page away since the look at it.
    memory.map_or(Ok(()), |why| Err(not_copied(cx, why)))
}
/// `SetFilePointerEx`: 0 is from the beginning, 1 from where it is, and 2 from the end. It may go behind the end.
pub(crate) fn moves<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, by, from, _] = call.first;
    let file = me.process.file(cx, handle)?;
    let len = file.attr.size;
    let now = file.next.with(&mut cx.at, |place, _| {
        let base = match low_half(from) {
            0 => Some(0),
            1 => Some(place.next),
            2 => Some(len),
            _ => None,
        };
        let to = base?.checked_add_signed(by.cast_signed())?;
        i64::try_from(to).ok()?;
        place.next = to;
        Some(to)
    });
    let now = now.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    cx.regs().gives([now, 0]);
    Ok(())
}

record! {
    /// [`FileFacts`].
    ///
    /// Bare: as there.
    struct Facts {
        len: u64,
        number: u64,
        made: u64,
        changed: u64,
        attributes: u32,
        links: u32,
    }
    /// The first part of a [`FolderEntry`]. All of it in one would end in a gap.
    ///
    /// Bare: as there.
    struct Entry {
        next: u32,
        place: u32,
        made: u64,
        read: u64,
        changed: u64,
        touched: u64,
        len: u64,
        takes: u64,
    }
    /// The rest of what all kinds of entries have.
    ///
    /// Bare: as there.
    struct EntryEnd {
        attributes: u32,
        name_len: u32,
    }
}
const _: () = {
    laid_out(size_of::<Facts>() == size_of::<FileFacts>());
    laid_out(offset_of!(Facts, changed) == offset_of!(FileFacts, changed));
    laid_out(offset_of!(Facts, links) == offset_of!(FileFacts, links));
    let common = size_of::<Entry>().saturating_add(size_of::<EntryEnd>());
    laid_out(common == Lists::PLAIN.name_at());
    laid_out(common.saturating_add(4) == size_of::<FolderEntry>());
    laid_out(offset_of!(Entry, takes) == offset_of!(FolderEntry, takes));
    laid_out(size_of::<Entry>() == offset_of!(FolderEntry, attributes));
};
/// The marks that somebody has given it. A file of the image has none of its own, and nobody can change it.
///
/// Bare: bits, as a program reads them.
fn attributes(of: &Attr) -> u32 {
    let its = Kept::of(&of.owner).marks;
    if its != 0 {
        its
    } else if of.kind == Kind::Folder {
        FOLDER
    } else {
        READ_ONLY
    }
}
type Answers<S> = fn(&mut Cx<'_, S>, &NtThread<S>, &Call) -> Result<(), Early>;
/// What is said and heard of a file or a folder that is there. A function of its own, because a kernel's stack is short.
#[inline(never)]
pub(crate) fn asked<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let all: [(NtServiceId, Answers<S>); 5] = [
        (NtServiceId::TellsFacts, tell),
        (NtServiceId::NtSetInformationFile, sets::sets),
        (NtServiceId::ListsFolder, list),
        (NtServiceId::KeepsFolder, keep_folder),
        (NtServiceId::TellsFolder, tell_folder),
    ];
    let its = all.into_iter().find(|(its, _)| *its == which);
    let (_, answers) = its.ok_or(Early::Unwritten)?;
    answers(cx, me, call)
}
/// What is known of an open file now.
#[inline(never)]
pub(crate) fn facts<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &File<S>,
) -> Result<FileFacts, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let attr = about(cx, mine, &file.node)?;
    Ok(FileFacts {
        len: attr.size,
        number: number(attr.id),
        made: since_1601(attr.times.made),
        changed: since_1601(attr.times.written),
        attributes: attributes(&attr),
        links: if file.is_folder() { 1 } else { attr.links },
    })
}
/// All that a program can hear of an open file.
fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, to, ..] = call.first;
    let file = me.process.file(cx, handle)?;
    let to = probe_writable(cx, to, size_of::<Facts>())?;
    let its = facts(cx, me.stops(), &file)?;
    let facts = Facts {
        len: its.len,
        number: its.number,
        made: its.made,
        changed: its.changed,
        attributes: its.attributes,
        links: its.links,
    };
    let mut to = Transfer::new(&cx.space, to);
    let done = sent(facts, |from| to.put(&mut cx.at, &cx.me, from));
    done.map_err(|why| not_copied(cx, why))
}

/// How many bytes all files take that somebody has given the program, with their names, and its own one. Everything lies in one image, and there is no smaller part that has a size. It ends with a whole block of 2 MiB.
/// Files in memory have no bytes, and are on the same drive.
///
/// Bare: a count of bytes.
pub(crate) fn whole_len<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<u64, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let no_drive = NtStatus::STATUS_OBJECT_PATH_NOT_FOUND;
    let image = me.process.image.as_ref().ok_or(no_drive)?;
    let its = asks(cx, me.stops(), |cx, until| {
        image.whole_tree(&mut cx.at, &us(&cx.me), until)
    })?;
    Ok(its.bytes)
}
/// `GetFinalPathNameByHandleW`: the path behind `C:`, with the names as they are in their folders and not as the program has written them. It's as long as what the program has written, so nobody
/// has to go there to know that. If there isn't room for all of it, nothing is written. The answer is how many letters it has, always.
pub(crate) fn tell_path<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, to, room, _] = call.first;
    let its = NtHandle::from_raw(handle);
    let file = match (me.process.handles).with(&mut cx.at, |all, _| all.get(its))? {
        // `null_device.json`, `node_spends-path.json`.
        Object::Nothing(_) | Object::Input(None) | Object::Output(None) => {
            return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
        }
        // Nobody has asked Windows what a pipe's path is.
        Object::Input(Some(_))
        | Object::Output(Some(_))
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => return Err(Early::Unwritten),
        its @ (Object::File(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Job(_)) => file_of(its)?,
    };
    let letters = file.path.letters();
    if room >= u64::from(letters) || wrong!(APathNeedsNoRoom) {
        let len = index(letters.into()).saturating_mul(size_of::<u16>());
        let to = range(to, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
        let memory = me.process.memory(&mut cx.at);
        let from = (&file.node, file.listed.as_ref(), memory.as_ref());
        goes_up(cx, me.stops(), from, file.path, to)?
    }
    cx.regs().gives([letters.into(), 0]);
    Ok(())
}
/// Writes a path from its end, name by name, on the way up to the drive. Each name goes to its place at once, so none is kept.
#[inline(never)]
fn goes_up<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    (from, listed, memory): (&Node<S>, Option<&Listed<S>>, Option<&InMemory<S>>),
    path: PathOf,
    mut rest: UserRange,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if path.deep == 0 {
        // The drive's own folder is only a backslash.
        return match before(&mut cx.at.lend(), (&cx.me, &cx.space), rest, "") {
            Ok(_) => Ok(()),
            Err(why) => is_over(cx, why).map(|_| ()),
        };
    }
    let mut node = from.clone();
    for nth in 1..=path.deep {
        let wrote = match listed.filter(|_| nth == 1) {
            Some(its) => {
                let nr = mem::replace(&mut node, its.above.clone()).id().nr;
                a_files_name(cx, mine, (its, nr), rest)?
            }
            None => {
                if let Some(memory) = memory {
                    memory.goes(Way::Up, &mut node)
                }
                a_folders_name(cx, mine, &mut node, rest)?
            }
        };
        rest = match wrote {
            Ok(rest) => rest,
            Err(why) => {
                is_over(cx, why)?;
                return Err(NtStatus::STATUS_FILE_CORRUPT_ERROR.into());
            }
        };
        if nth.is_multiple_of(IN_ONE_STRETCH) && !wrong!(ALongWayUpIsOneStep) {
            cx.breathe().map_err(|_| Early::Dying)?
        }
    }
    // A name is as long as the program has written it (`is_same_name`).
    let is_whole = rest.is_empty();
    is_whole
        .then_some(())
        .ok_or(NtStatus::STATUS_FILE_CORRUPT_ERROR.into())
}
/// What is left before the name.
type Wrote = Result<UserRange, Pause>;
/// Bare: the file's number in its tree.
#[inline(never)]
fn a_files_name<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    (its, nr): (&Listed<S>, u64),
    rest: UserRange,
) -> Result<Wrote, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let (mut from, wanted) = match its.place {
        Lies::Behind(_) | Lies::ByItsNumber if wrong!(AFileHasTheFirstName) => {
            (Mark::default(), None)
        }
        Lies::Behind(mark) => (mark, None),
        Lies::ByItsNumber => (Mark::default(), Some(nr)),
    };
    let mut looked = 0u32;
    loop {
        let ended = asks(cx, mine, |cx, until| {
            let (me, space) = (&cx.me, &*cx.space);
            (its.above).list(&mut cx.at, &us(me), from, until, |at, one| {
                if wanted.is_none_or(|nr| nr == one.nr) {
                    let name = str::from_utf8(one.name.bytes()).unwrap_or_default();
                    return ControlFlow::Break(Some(before(at, (me, space), rest, name)));
                }
                from = one.mark;
                looked = looked.saturating_add(1);
                if looked.is_multiple_of(IN_ONE_STRETCH) && !wrong!(ALongFolderIsOneStep) {
                    return ControlFlow::Break(None);
                }
                ControlFlow::Continue(())
            })
        })?;
        match (ended, its.place) {
            (ListedEnd::Break(Some(wrote)), _) => return Ok(wrote),
            (ListedEnd::Break(None), _) => cx.breathe().map_err(|_| Early::Dying)?,
            (ListedEnd::More(mark), _) => from = mark,
            (ListedEnd::Done, Lies::Behind(_)) => return Err(no_file(FileEnd::Damaged)),
            (ListedEnd::Done, Lies::ByItsNumber) => return Err(no_file(FileEnd::Gone)),
        }
    }
}
/// It goes up to the folder above.
#[inline(never)]
fn a_folders_name<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    node: &mut Node<S>,
    rest: UserRange,
) -> Result<Wrote, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let its = asks(cx, mine, |cx, until| {
        node.called(&mut cx.at, &us(&cx.me), until)
    })?;
    let its = its.ok_or(NtStatus::STATUS_FILE_CORRUPT_ERROR)?;
    let name = str::from_utf8(&its.name).unwrap_or_default();
    let wrote = before(&mut cx.at.lend(), (&cx.me, &cx.space), rest, name);
    *node = its.above;
    Ok(wrote)
}
/// A backslash and this name go to the end of the room.
fn before<S: Sys>(
    at: &mut At<'_, PositionL>,
    (me, space): (&Current<'_, S>, &Space<S>),
    rest: UserRange,
    name: &str,
) -> Wrote {
    let units = iter::once(BACKSLASH).chain(name.encode_utf16());
    let len = units.clone().count().saturating_mul(size_of::<u16>());
    let from = rest.len().checked_sub(len);
    let (rest, to) = from
        .and_then(|from| rest.split_at(from))
        .ok_or(Pause::File(FileEnd::Damaged))?;
    let mut to = Transfer::new(space, to);
    put_name(at, (me, &mut to), units).map_err(Pause::Memory)?;
    Ok(rest)
}

/// Where a program wants a list to go, and how much of it is there.
///
/// Bare: an address, and counts of bytes.
struct Room {
    to: u64,
    len: usize,
    used: usize,
    /// Where the last entry begins.
    last: Option<usize>,
    how: Lists,
}
/// Why a list pauses.
enum Pause {
    /// The next name doesn't fit.
    Full,
    Turn,
    Memory(AccessError),
    File(FileEnd),
}
impl Room {
    /// One more entry, if there is room for all of it.
    ///
    /// Bare: a name in UTF-16.
    fn adds<S: Sys>(
        &mut self,
        at: &mut At<'_, PositionL>,
        (me, space): (&Current<'_, S>, &Space<S>),
        name: impl Iterator<Item = u16> + Clone,
        attr: &Attr,
    ) -> Result<(), Pause> {
        let name_len = name.clone().count().saturating_mul(size_of::<u16>());
        let from = self.used.next_multiple_of(align_of::<u64>());
        let takes = self.how.name_at().saturating_add(name_len);
        let end = from.saturating_add(takes);
        if end > self.len {
            return Err(Pause::Full);
        }
        let part = |from: usize, len| {
            let its = self.to.checked_add(from as u64);
            its.and_then(|at| range(at, len))
                .ok_or(Pause::Memory(AccessError::Fault { done: 0 }))
        };
        let of = &attr.times;
        let [made, read, changed, touched] =
            [of.made, of.read, of.written, of.changed].map(since_1601);
        let entry = Entry {
            next: 0,
            place: 0,
            made,
            read,
            changed,
            touched,
            len: attr.size,
            takes: attr.size,
        };
        let rest = EntryEnd {
            attributes: attributes(attr),
            name_len: low_half(name_len as u64),
        };
        let mut to = Transfer::new(space, part(from, takes)?);
        sent(entry, |from| to.put(at, me, from)).map_err(Pause::Memory)?;
        sent(rest, |from| to.put(at, me, from)).map_err(Pause::Memory)?;
        if !self.how.has(Lists::PLAIN) {
            let more_len = 0u32;
            sent(more_len, |from| to.put(at, me, from)).map_err(Pause::Memory)?
        }
        put_name(at, (me, &mut to), name).map_err(Pause::Memory)?;
        // The one before hears where this one is.
        if let Some(last) = self.last {
            let next = low_half(from.saturating_sub(last) as u64);
            let mut to = Transfer::new(space, part(last, size_of::<u32>())?);
            sent(next, |from| to.put(at, me, from)).map_err(Pause::Memory)?
        }
        self.last = Some(from);
        self.used = end;
        Ok(())
    }
}
/// A few letters at a time, so that they need little of the kernel's stack.
///
/// Bare: a name in UTF-16.
fn put_name<S: Sys>(
    at: &mut At<'_, PositionL>,
    (me, to): (&Current<'_, S>, &mut Transfer<'_, S>),
    mut name: impl Iterator<Item = u16>,
) -> Result<(), AccessError> {
    loop {
        let mut some = [0u16; 32];
        let mut len = 0usize;
        for (to, unit) in some.iter_mut().zip(&mut name) {
            *to = unit;
            len = len.saturating_add(size_of::<u16>())
        }
        if len == 0 {
            return Ok(());
        }
        to.put_bytes(at, me, bytes_of(&some).get(..len).unwrap_or_default())?
    }
}
/// The next names of a folder, as many as there is room for. Two threads that ask for the same list at the same time may both get a name.
fn list<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, to, len, how] = call.first;
    let how = match Lists::from_u32(low_half(how)) {
        how if !wrong!(APlainEntryHasOneNumberMore) => how,
        how if how.has(Lists::ANEW) => Lists::ANEW,
        _ => Lists::ON,
    };
    let its = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(its))?;
    if let Object::Nothing(_) = its {
        // `node_reads-folder.json`.
        return Err(NtStatus::STATUS_INVALID_DEVICE_REQUEST.into());
    }
    let file = file_of(its)?;
    if !file.is_folder() {
        return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
    }
    if !file.rights.has(FileRights::READ) {
        return Err(NtStatus::STATUS_ACCESS_DENIED.into());
    }
    let mut room = Room {
        to,
        len: index_of(len),
        used: 0,
        last: None,
        how,
    };
    let is_full = goes_on(cx, me.stops(), &file, &mut room)?;
    if room.used == 0 {
        return Err(
            if is_full && how.has(Lists::PLAIN) && !wrong!(AFullListSaysNothing) {
                // Windows cuts such a name. Nobody has asked it about this kind of entry, and libuv always has room for one.
                Early::Unwritten
            } else if is_full {
                NtStatus::STATUS_BUFFER_OVERFLOW.into()
            } else {
                NtStatus::STATUS_NO_MORE_FILES.into()
            },
        );
    }
    cx.regs().gives([room.used as u64, 0]);
    Ok(())
}
/// From where the last list has ended, or from the beginning. Whether it's because nothing more fits that it ends here.
#[inline(never)]
fn goes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &File<S>,
    room: &mut Room,
) -> Result<bool, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let Place { mut next, last } = if room.how.has(Lists::ANEW) {
        Place::default()
    } else {
        file.next.with(&mut cx.at, |place, _| *place)
    };
    let last = match last {
        Some(last) => last,
        None => asks(cx, mine, |cx, until| {
            if wrong!(AListGetsWhatComesLater) {
                return Ok(Mark::LAST);
            }
            (file.node).last_mark(&mut cx.at, &us(&cx.me), until)
        })?,
    };
    let mut is_full = false;
    // In `C:\` too there is a count of two for them, so that a place means the same everywhere.
    if file.is_the_drive {
        next = next.max(DOTS)
    }
    while next < DOTS && !is_full {
        let mine = about(cx, mine, &file.node)?;
        let dots = iter::repeat_n(u16::from(b'.'), index(next.saturating_add(1)));
        match room.adds(&mut cx.at.lend(), (&cx.me, &cx.space), dots, &mine) {
            Ok(()) => next = next.saturating_add(1),
            Err(why) => is_full = is_over(cx, why)?,
        }
    }
    while !is_full {
        match some_names(cx, mine, file, room, (&mut next, last))? {
            ControlFlow::Continue(()) => break,
            ControlFlow::Break(why) => is_full = is_over(cx, why)?,
        }
    }
    let last = Some(last);
    (file.next).with(&mut cx.at, |place, _| *place = Place { next, last });
    Ok(is_full)
}
/// `.` and `..`.
const DOTS: u64 = 2;
/// Whether nothing more fits.
fn is_over<S: Sys>(cx: &mut Cx<'_, S>, why: Pause) -> Result<bool, Early> {
    match why {
        Pause::Full => Ok(true),
        Pause::Turn => cx.breathe().map(|()| false).map_err(|_| Early::Dying),
        Pause::Memory(why) => Err(not_copied(cx, why)),
        Pause::File(why) => Err(no_file(why)),
    }
}
/// The names behind `next`, up to `last`. One that has gone meanwhile is left out.
///
/// Bare: how many entries of the list have come.
#[inline(never)]
fn some_names<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &File<S>,
    room: &mut Room,
    (next, last): (&mut u64, Mark),
) -> Result<ControlFlow<Pause>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut looked = 0u32;
    let memory = file.memory.as_ref();
    asks(cx, mine, |cx, until| {
        let (me, space) = (&cx.me, &*cx.space);
        let by = &us(me);
        let after = next.saturating_sub(DOTS);
        // A program can move a folder's place too, and behind the last name there is nothing.
        let after = if wrong!(AnyPlaceIsInAList) {
            Mark::at(after)
        } else {
            match Mark::new(after) {
                Some(after) if after < last => after,
                Some(_) | None => return Ok(ControlFlow::Continue(())),
            }
        };
        let ended = file.node.list(&mut cx.at, by, after, until, |at, one| {
            if one.mark > last {
                return ControlFlow::Break(None);
            }
            let gone = if wrong!(AGoneNameIsDamage) {
                FileEnd::Damaged
            } else {
                FileEnd::Gone
            };
            let its = file.node.lookup(at, by, one.name, until);
            let its = its.and_then(|its| {
                let mut its = its.ok_or(gone)?;
                if let Some(memory) = memory {
                    memory.goes(Way::Down, &mut its)
                }
                its.attr(at, by, until)
            });
            match its {
                Ok(attr) => {
                    let name = str::from_utf8(one.name.bytes()).unwrap_or("?");
                    if let Err(why) = room.adds(at, (me, space), name.encode_utf16(), &attr) {
                        return ControlFlow::Break(Some(why));
                    }
                }
                Err(FileEnd::Gone) => {}
                Err(why) => return ControlFlow::Break(Some(Pause::File(why))),
            }
            *next = one.mark.get().saturating_add(DOTS);
            looked = looked.saturating_add(1);
            if looked == IN_ONE_STRETCH {
                return ControlFlow::Break(Some(Pause::Turn));
            }
            ControlFlow::Continue(())
        })?;
        Ok(match ended {
            ListedEnd::Done | ListedEnd::Break(None) => ControlFlow::Continue(()),
            ListedEnd::Break(Some(why)) => ControlFlow::Break(why),
            ListedEnd::More(mark) => {
                *next = mark.get().saturating_add(DOTS);
                ControlFlow::Break(Pause::Turn)
            }
        })
    })
}

/// The path of the current folder. The kernel only keeps it, so that all threads of a program see the same one. `kernel32` makes whole paths of it.
///
/// Bare: a path below the drive in UTF-16, and how many units it has.
#[derive(Clone, Copy)]
pub(crate) struct CurrentFolder {
    path: [u8; CurrentFolder::BYTES],
    len: usize,
}
impl CurrentFolder {
    const BYTES: usize = 2 * CurrentFolder::LONGEST;
    /// `MAX_PATH`, and `C:\` comes before it.
    const LONGEST: usize = 257;
    /// A program begins in the drive's own folder.
    pub(crate) const FIRST: CurrentFolder = CurrentFolder {
        path: [0; CurrentFolder::BYTES],
        len: 0,
    };
}
impl Law for CurrentFolder {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// The program goes to another folder. `kernel32` has looked whether it's there, and it can't go away.
fn keep_folder<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [from, units, ..] = call.first;
    let len = index_of(units);
    if len > CurrentFolder::LONGEST {
        return Err(NtStatus::STATUS_OBJECT_NAME_INVALID.into());
    }
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let from = range(from, len.saturating_mul(2)).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, from);
    let mut new = CurrentFolder::FIRST;
    new.len = len;
    let some = new
        .path
        .get_mut(..len.saturating_mul(2))
        .unwrap_or_default();
    let got = from.get(&mut cx.at, &cx.me, &Racy::of(some));
    got.map_err(|why| not_copied(cx, why))?;
    me.process.folder.with(&mut cx.at, |its, _| *its = new);
    Ok(())
}
/// Bare: it gives back how many units there are.
fn tell_folder<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [to, ..] = call.first;
    let its = me.process.folder.with(&mut cx.at, |its, _| *its);
    let len = its.len.saturating_mul(2);
    let to = range(to, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut to = Transfer::new(&cx.space, to);
    let path = its.path.get(..len).unwrap_or_default();
    let done = to.put_bytes(&mut cx.at, &cx.me, path);
    done.map_err(|why| not_copied(cx, why))?;
    cx.regs().gives([its.len as u64, 0]);
    Ok(())
}

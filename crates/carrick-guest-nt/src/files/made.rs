//! The folder in memory, in which programs make files and folders: `C:\t`.
//!
//! **Each container has its own, and each of its programs holds it.** So the programs that start each other find the same one, and the last of them takes it away. It goes in parts, and only a
//! thread can finish that. So nothing holds it that may go without one, such as a [`Session`]: a program lets go of it [as it ends](NtProcess::lets_go_of_its_memory).
//! In the image there is an empty folder in its place, so a list of the drive shows it. [`InMemory`] is the only one that knows both: it goes from the one to the other on every way down and up.
//!
//! **Whoever opens or makes something here looks and enters the table of open files in one hold.** The tree finds the name, or makes it, and asks a look in that hold. So of two who make the
//! same name, one makes it and the other one finds it, with whoever has it open already. The tree's own lock is outside of the table's, always.
//!
//! A name here stays as it is, and where it is, until the whole folder goes. Whoever builds renames and deletes reads [`At::ByItsNumber`] first.
use super::{asked::there_is, *};
use crate::{
    load::refused,
    nt::{Nt, NtProcess},
    opens::OpenRoom,
};
use carrick_files::{
    Asker, Change, ChangeEnd, FileId, Keeps, Letter, Limits, Look, Made, New, NewKind, NewTimes,
    NewTree, OwnerBytes, Refused, SameNames, Seen, Stamps, TreeId, Whose,
};
use carrick_kernel::Secret;
use carrick_mem::{TakeError, Vacant};
use carrick_nt_abi::{FileLen, OpenOptions};
use carrick_nt_payload::{IN_MEMORY, Kept, Room};
use carrick_nt_user::{
    FileDone, NewNames,
    changes::{Event, Moments, What, new_marks, touches, written_over},
    first_letter,
};
use carrick_wire::{StartError, WallTime, must};

/// The folder of the image, and the one that is there instead.
pub(crate) struct InMemory<S: Sys> {
    image: Node<S>,
    root: Node<S>,
}
impl<S: Sys> Clone for InMemory<S> {
    fn clone(&self) -> Self {
        InMemory {
            image: self.image.clone(),
            root: self.root.clone(),
        }
    }
}
/// A way through the drive's own folder.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// From it, to what somebody has found there.
    Down,
    /// To it, from a folder that somebody wants to know the name of.
    Up,
}
impl<S: Sys> InMemory<S> {
    /// What is really at this place.
    pub(super) fn goes(&self, way: Way, node: &mut Node<S>) {
        let (from, to) = match way {
            Way::Down if wrong!(TheImagesFolderIsFound) => return,
            Way::Up if wrong!(AFolderInMemoryHasNoName) => return,
            Way::Down => (&self.image, &self.root),
            Way::Up => (&self.root, &self.image),
        };
        if node.same(from) {
            *node = to.clone()
        }
    }
}
/// What a program has of it.
pub(crate) struct TheFolder<S: Sys>(Option<InMemory<S>>);
impl<S: Sys> TheFolder<S> {
    /// Until the first program of a container loads, and for ever if nobody has asked for more.
    pub(crate) const NONE: TheFolder<S> = TheFolder(None);
    /// For a program that this one starts.
    pub(crate) fn along(&self) -> Self {
        TheFolder(self.0.clone())
    }
}
impl<S: Sys> Law for TheFolder<S> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// How many of these folders there have been in this machine, for the number of the next one.
pub(crate) struct Folders(
    /// Bare: a count of folders.
    u64,
);
impl Folders {
    pub(crate) const NONE: Folders = Folders(0);
    /// Images have the numbers up to 8,192, and trees of other kinds small ones of their own.
    ///
    /// Bare: the number of a tree.
    const FIRST: u64 = 1 << 32;
    fn next(&mut self) -> TreeId {
        let nr = self.0;
        self.0 = nr.saturating_add(1);
        TreeId::new(Folders::FIRST.saturating_add(nr))
    }
}
impl Law for Folders {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// The number that a program hears. It tells a file from all others of the drive, so one in memory never has that of a file in the image. Those are 32 bits long, and a program that takes
/// numbers as `f64`, as JavaScript does, has 53 for them.
///
/// Bare: as a program reads it.
pub(super) fn number(of: FileId) -> u64 {
    const IN_MEMORY: u64 = 1 << 40;
    if of.tree.get() >= Folders::FIRST && !wrong!(TwoFilesHaveOneNumber) {
        of.nr | IN_MEMORY
    } else {
        of.nr
    }
}
/// As a tree asks for it.
pub(super) fn letter(rest: &[u8]) -> Letter {
    let (is, long) = first_letter(rest);
    Letter { is, long }
}
impl<S: Sys> NtProcess<S> {
    pub(super) fn memory<H: Level>(&self, at: &mut At<'_, H>) -> Option<InMemory<S>> {
        self.memory.with(at, |its, _| its.0.clone())
    }
    /// **The container's first program does this before it runs,** so nobody has looked for the folder yet. It's empty. `root` is the image's.
    #[inline(never)]
    pub(crate) fn grows(&self, cx: &mut Cx<'_, S>, root: &Node<S>) -> Result<(), StartError> {
        let kind = self.kind;
        let Some((image, most)) = wanted(cx, root)? else {
            return Ok(());
        };
        #[cfg(carrick_planted)]
        if wrong!(AllContainersHaveOneFolder)
            && let Some(its) = (kind.first_memory).with(&mut cx.at, |its, _| its.0.clone())
        {
            let _none = (self.memory).with(&mut cx.at, |to, _| to.0.replace(its));
            return Ok(());
        }
        let root = grown(cx, kind, most)?;
        let its = InMemory { image, root };
        #[cfg(carrick_planted)]
        if wrong!(AllContainersHaveOneFolder) {
            let its = its.clone();
            let _none = (kind.first_memory).with(&mut cx.at, |to, _| to.0.replace(its));
        }
        let _none = (self.memory).with(&mut cx.at, |to, _| to.0.replace(its));
        Ok(())
    }
    /// The last thread of a program does this, and its end goes on until all is gone that has to go with it.
    pub(crate) fn lets_go_of_its_memory(&self, at: &mut At<'_, Drain>) {
        if !wrong!(AFolderGoesWithoutAThread) {
            // The lock is open when it goes.
            drop((self.memory).with(at, |its, _| its.0.take()))
        }
    }
}
/// The image's folder that says so, and how many files and folders there may be in the one that comes in its place.
#[inline(never)]
fn wanted<S: Sys>(
    cx: &mut Cx<'_, S>,
    root: &Node<S>,
) -> Result<Option<(Node<S>, Limits)>, StartError> {
    let Some(drive) = below(cx, root, DRIVE)? else {
        return Ok(None);
    };
    let Some(here) = below(cx, &drive, IN_MEMORY)? else {
        return Ok(None);
    };
    let Some(room) = says_room(cx, &here)? else {
        return Ok(None);
    };
    let files = (!wrong!(AFolderInMemoryHasNoEnd)).then_some(room.files.get().into());
    let bytes = (!wrong!(BytesInMemoryHaveNoEnd)).then_some(room.bytes);
    Ok(Some((here, Limits { files, bytes })))
}
#[inline(never)]
fn says_room<S: Sys>(cx: &mut Cx<'_, S>, folder: &Node<S>) -> Result<Option<Room>, StartError> {
    let by = &us(&cx.me);
    let attr = folder.attr(&mut cx.at, by, Until::default());
    Ok(Kept::of(&attr.map_err(refused)?.owner).room)
}
/// What the image has of this name in a folder.
///
/// Bare: one of our own names.
#[inline(never)]
fn below<S: Sys>(
    cx: &mut Cx<'_, S>,
    above: &Node<S>,
    name: &str,
) -> Result<Option<Node<S>>, StartError> {
    let name = Name::new(name.as_bytes()).map_err(|_| StartError::BadProgram)?;
    let by = &us(&cx.me);
    let found = above.lookup(&mut cx.at, by, name, Until::default());
    found.map_err(refused)
}
#[inline(never)]
fn grown<S: Sys>(
    cx: &mut Cx<'_, S>,
    kind: &'static Nt<S>,
    limits: Limits,
) -> Result<Node<S>, StartError> {
    let id = (kind.folders).with(&mut cx.at, |all, _| all.next());
    let mut bytes = [0; 16];
    cx.kernel().random(&mut cx.at, &mut bytes);
    let secret = Cursor::new(&bytes).take();
    let now = cx.kernel().now().wall;
    let marks = new_marks(What::EmptyFolder, FileMarks::of(0));
    let new = NewTree {
        id,
        limits,
        // Its names and files count as the container's memory, as all else does that the kernel keeps for it.
        by: cx.process().container().tally().clone(),
        secret: Secret::new(must(secret, "as long as both numbers")),
        same: SameNames::Letters(letter),
        owner: (WHOSE, kept(marks)),
        times: are(Moments::ALL, now),
    };
    Ok(kind.trees.grow(&mut cx.at, new)?)
}
/// Two personalities can have bytes of their own at a file. These are ours.
const WHOSE: Whose = Whose::Second;
/// Whoever asks a tree for us. An image has only one owner, and there it makes no difference.
pub(super) fn us<'a, S: Sys>(me: &'a Current<'a, S>) -> Asker<'a, S> {
    static NOBODY: () = ();
    Asker::of(WHOSE, me, &NOBODY)
}
fn kept(marks: FileMarks) -> OwnerBytes {
    let (marks, room) = (marks.as_u32(), None);
    Kept { marks, room }.into()
}
/// These times are now.
pub(super) fn are(which: Moments, now: WallTime) -> NewTimes {
    let its = |one| which.has(one).then_some(now);
    NewTimes {
        made: its(Moments::MADE),
        read: its(Moments::READ),
        written: its(Moments::WRITTEN),
        changed: its(Moments::CHANGED),
    }
}

/// What a look has found or what it lets come, and that counts as open now.
struct Found {
    attr: Attr,
    rights: FileRights,
    done: FileDone,
    claim: Option<Claim>,
    /// What it claims while it empties the file, if it has to.
    empties: Option<Claim>,
}
impl Found {
    /// What it enters the table with.
    fn enters(&self) -> Option<Claim> {
        self.empties.or(self.claim)
    }
}
/// What a program wants under a name.
struct Wants<'a> {
    asked: FileAsked,
    name: &'a OneName,
    /// What it will be if nobody has the name.
    kind: Kind,
    times: Stamps,
    marks: FileMarks,
}
impl Wants<'_> {
    fn of<'a>(asked: FileAsked, name: &'a OneName, now: WallTime) -> Wants<'a> {
        let (kind, what) = if asked.options.has(OpenOptions::A_FOLDER) {
            (Kind::Folder, What::EmptyFolder)
        } else {
            (Kind::File, What::File)
        };
        let of_the_folder = touches(What::FullFolder, Event::ItsNamesChange).times;
        let times = Stamps {
            folder: are(of_the_folder, now),
            node: are(Moments::ALL, now),
        };
        let said = if wrong!(ANewFileForgetsItsMarks) {
            FileMarks::of(0)
        } else {
            asked.marks()
        };
        let marks = new_marks(what, said);
        Wants {
            asked,
            name,
            kind,
            times,
            marks,
        }
    }
    /// What becomes of it. Nobody has asked who shares it.
    fn finds(&self, seen: &Seen<'_>) -> Result<Found, NtStatus> {
        let there = seen.node.as_ref().map(|its| its.attr);
        let attr = match there {
            Some(attr) => *attr,
            None => self.comes(seen)?,
        };
        let there = there.map(there_is).transpose()?;
        if self.name.goes_on && attr.kind != Kind::Folder {
            // A backslash at the end is for folders only.
            return Err(match there {
                Some(_) => NtStatus::STATUS_NOT_A_DIRECTORY,
                None => NtStatus::STATUS_OBJECT_NAME_INVALID,
            });
        }
        let done = self.asked.finds(there)?;
        let rights = self.asked.may_here(done, NewNames::Come)?;
        let claim = Claim::of(rights, self.asked.shares);
        let empties = match done {
            FileDone::Superseded | FileDone::Overwritten => {
                Some(if wrong!(WhoeverEmptiesOnlyReads) {
                    claim.unwrap_or(Claim::until_it_is_emptied(claim))
                } else {
                    Claim::until_it_is_emptied(claim)
                })
            }
            FileDone::Opened | FileDone::Created => None,
        };
        Ok(Found {
            attr,
            rights,
            done,
            claim,
            empties,
        })
    }
    /// All that there is to know of a new one. So nobody has to ask the tree afterwards, which could fail.
    fn comes(&self, seen: &Seen<'_>) -> Result<Attr, NtStatus> {
        let new = seen
            .new
            .as_ref()
            .ok_or(NtStatus::STATUS_FILE_CORRUPT_ERROR)?;
        Ok(Attr {
            id: new.file,
            kind: self.kind,
            size: 0,
            links: 1,
            times: carrick_files::Times::all(WallTime(0)).with(self.times.node),
            runnable: false,
            owner: kept(self.marks),
        })
    }
}
/// What has the last name of a path in this folder, or what comes there: with a handle's rights, and in the table of open files. It has no handle yet, and **nothing may fail between this and
/// its first one** but for that handle. Then it goes as with any last handle, and what has been made stays, as on Windows.
#[inline(never)]
pub(super) fn comes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    here: &mut Here<S>,
    (name, asked): (&OneName, FileAsked),
) -> Result<(Ref<File<S>>, FileDone), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let session = &me.process.session;
    let taken = asked::counts(session)?;
    let mut room = Some(Vacant::new(&mut cx.at)?);
    let (node, found) = is_there(cx, me, &here.node, (name, asked), &mut room)?;
    here.goes_to(node, found.attr, name);
    Ok((opened(cx, me, here, (&found, asked), taken)?, found.done))
}
/// What has the name is in the table, and empty if that is what the program wants.
#[inline(never)]
fn is_there<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    above: &Node<S>,
    (name, asked): (&OneName, FileAsked),
    room: &mut Option<OpenRoom<S>>,
) -> Result<(Node<S>, Found), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let wants = Wants::of(asked, name, cx.kernel().now().wall);
    let (node, found) = looks(cx, me, above, &wants, room)?;
    if let Some(claim) = found.empties {
        let with = (&*me.process.session, me.stops());
        is_written_over(cx, with, &node, (&found, claim), asked)?
    }
    Ok((node, found))
}
/// The file is in the table as one that somebody writes to, and loses its bytes. Then it gets the marks that the program says, and is open for what it has asked for.
///
/// Whoever else has it open may see it between the steps: empty, and with its old marks. If it can't be emptied, or the program ends before, the open leaves the table, and the file is as it was.
#[inline(never)]
fn is_written_over<S: Sys>(
    cx: &mut Cx<'_, S>,
    (session, mine): (&Session<S>, &Stops<S>),
    node: &Node<S>,
    (found, claim): (&Found, Claim),
    asked: FileAsked,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let which = Which::of(found.attr.id);
    // Nobody waits for a free file, so a program that has been ended would still empty it.
    let lives = cx.me.word().alive().map_err(|_| Early::Dying);
    let emptied = lives
        .and_then(|()| bytes::has_length(cx, mine, node, FileLen(0)))
        .and_then(|()| gets_its_marks(cx, mine, node, asked));
    if emptied.is_err() {
        if !wrong!(AFileThatStaysFullStaysOpen) {
            session.leaves(&mut cx.at, which, claim)
        }
        return emptied;
    }
    session.has_emptied(&mut cx.at, which, (claim, found.claim));
    Ok(())
}
#[inline(never)]
fn gets_its_marks<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    node: &Node<S>,
    asked: FileAsked,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let done = mine.waits(cx, Until::default(), |cx, until| {
        let by = &us(&cx.me);
        let changed = node.change(&mut cx.at, by, until, &mut |_, seen| {
            let old = seen.node.as_ref().ok_or(Refused)?.attr;
            let old = FileMarks::of(Kept::of(&old.owner).marks);
            Ok(Change {
                owner: Some(kept(written_over(old, asked))),
                ..Change::default()
            })
        });
        match changed {
            Err(ChangeEnd::File(FileEnd::Ended(why))) => Err(why),
            done => Ok(done),
        }
    });
    done.map_err(|_: Over| Early::Dying)?.map_err(no_change)
}
/// It's in the table already, and leaves that if there is no memory for the rest.
#[inline(never)]
fn opened<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    here: &Here<S>,
    (found, asked): (&Found, FileAsked),
    taken: Taken<S>,
) -> Result<Ref<File<S>>, TakeError> {
    let session = &me.process.session;
    let counts = found.claim.map(|claim| (Which::of(found.attr.id), claim));
    let of = (session, here, (found.rights, asked));
    let file = asked::new_file(cx, me.process.kind, of, (counts, taken));
    if file.is_err()
        && let Some((which, claim)) = counts
    {
        session.leaves(&mut cx.at, which, claim)
    }
    file
}
impl<S: Sys> Here<S> {
    fn goes_to(&mut self, node: Node<S>, attr: Attr, name: &OneName) {
        let above = mem::replace(&mut self.node, node);
        self.attr = attr;
        let is_folder = attr.kind == Kind::Folder;
        let place = Lies::ByItsNumber;
        self.listed = (!is_folder).then_some(Listed { above, place });
        self.is_the_drive = false;
        self.path.goes_down(name)
    }
}
/// One question to the tree, whose look answers the program and enters the table.
#[inline(never)]
fn looks<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    above: &Node<S>,
    wants: &Wants<'_>,
    room: &mut Option<OpenRoom<S>>,
) -> Result<(Node<S>, Found), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let units = wants.name.units();
    units.map_or(Ok(()), |units| may_name(units, Comes::AtTheEnd))?;
    let session = &me.process.session;
    let mut said = Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND);
    let mut look = |at: &mut At<'_, _>, seen: Seen<'_>| {
        said = wants.finds(&seen).and_then(|found| {
            if let Some(claim) = found.enters()
                && !wrong!(ANewFileIsOpenLater)
            {
                session.enters(at, room, Which::of(found.attr.id), claim)?
            }
            Ok(found)
        });
        said.as_ref().map(drop).map_err(|_| Refused)
    };
    let node = asks_about(cx, me.stops(), above, (units, wants), &mut look)?;
    let found = said?;
    #[cfg(carrick_planted)]
    if let Some(claim) = found.enters()
        && wrong!(ANewFileIsOpenLater)
    {
        cx.turns_for_nothing(3);
        session.enters(&mut cx.at, room, Which::of(found.attr.id), claim)?
    }
    // A no of the look is an error already.
    Ok((node.ok_or(NtStatus::STATUS_FILE_CORRUPT_ERROR)?, found))
}
/// `None` if the look has said no.
///
/// Bare: a name in UTF-16, if it isn't longer than any of ours.
#[inline(never)]
fn asks_about<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    above: &Node<S>,
    (units, wants): (Option<&[u16]>, &Wants<'_>),
    look: &mut Look<'_>,
) -> Result<Option<Node<S>>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut bytes = [0; Name::LONGEST];
    let name = match units.and_then(|units| in_bytes(units, &mut bytes)) {
        Some(name) => name,
        // Nobody can have it.
        None if wants.asked.may_make() => return Err(NtStatus::STATUS_OBJECT_NAME_INVALID.into()),
        None => return Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND.into()),
    };
    let kind = match wants.kind {
        Kind::Folder => NewKind::Folder,
        Kind::File | Kind::Link | Kind::Special => NewKind::File,
    };
    let done = asks(cx, mine, |cx, until| {
        let by = &us(&cx.me);
        let done = if wants.asked.may_make() {
            let new = New {
                name,
                kind,
                runnable: false,
                owner: kept(wants.marks),
                stamps: wants.times,
            };
            let made = above.make(&mut cx.at, by, new, until, look);
            made.map(|(Made::New(its) | Made::There(its))| its)
        } else {
            above.ask(&mut cx.at, by, Some(name), Keeps::File, until, look)
        };
        match done {
            Err(ChangeEnd::File(why)) => Err(why),
            done => Ok(done),
        }
    })?;
    match done {
        Ok(node) => Ok(Some(node)),
        Err(ChangeEnd::Refused(_)) => Ok(None),
        Err(why) => Err(no_change(why)),
    }
}
/// Why nothing has changed, if it isn't our own look that has said so.
pub(super) fn no_change(why: ChangeEnd) -> Early {
    let refused = match why {
        ChangeEnd::File(why) => return no_file(why),
        ChangeEnd::Missing => NtStatus::STATUS_OBJECT_NAME_NOT_FOUND,
        ChangeEnd::NoFolder | ChangeEnd::FolderGone => NtStatus::STATUS_OBJECT_PATH_NOT_FOUND,
        ChangeEnd::NoRoom => NtStatus::STATUS_DISK_FULL,
        // These are for other questions, and for other trees.
        ChangeEnd::ReadOnly
        | ChangeEnd::Refused(_)
        | ChangeEnd::Taken
        | ChangeEnd::NotEmpty
        | ChangeEnd::IntoItself
        | ChangeEnd::OtherTree
        | ChangeEnd::NotThisKind => NtStatus::STATUS_ACCESS_DENIED,
        // Not one byte has room before the last place that a file can have. Nobody has asked Windows.
        ChangeEnd::TooLarge => NtStatus::STATUS_DISK_FULL,
    };
    refused.into()
}
/// What has this name, in any letters, by one look-up. It's for the folders on a way.
#[inline(never)]
pub(super) fn named<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    above: &Node<S>,
    units: &[u16],
) -> Result<Option<Node<S>>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut bytes = [0; Name::LONGEST];
    let Some(name) = in_bytes(units, &mut bytes) else {
        return Ok(None);
    };
    asks(cx, mine, |cx, until| {
        above.lookup(&mut cx.at, &us(&cx.me), name, until)
    })
}
/// The name as the core has it. `None` if it's longer there than any, or isn't a text: one half of a letter that takes two units.
///
/// Bare: a name in UTF-16, and room for it in UTF-8.
fn in_bytes<'a>(units: &[u16], to: &'a mut [u8; Name::LONGEST]) -> Option<Name<'a>> {
    let mut len = 0usize;
    for letter in char::decode_utf16(units.iter().copied()) {
        let letter = letter.ok()?;
        let end = len.checked_add(letter.len_utf8())?;
        letter.encode_utf8(to.get_mut(len..end)?);
        len = end
    }
    Name::new(to.get(..len)?).ok()
}
#[cfg(test)]
pub(super) mod tests;

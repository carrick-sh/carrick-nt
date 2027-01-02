//! The folder in memory, in which programs make files and folders: `C:\t`.
//!
//! **Each container has its own, and each of its programs holds it.** So the programs that start each other find the same one, and the last of them takes it away. It goes in parts, and only a
//! thread can finish that. So nothing holds it that may go without one, such as a [`Session`]: a program lets go of it [as it ends](NtProcess::lets_go_of_its_memory).
//! In the image there is an empty folder in its place, so a list of the drive shows it. [`InMemory`] is the only one that knows both: it goes from the one to the other on every way down and up.
//!
//! **Whoever opens or makes something here looks and enters the table of open files in one hold.** The tree finds the name, or makes it, and asks a look in that hold. So of two who make the
//! same name, one makes it and the other one finds it, with whoever has it open already. The tree's own lock is outside of the table's, always.
//!
//! **A name goes with a handle** ([`Session::closes`]). Until then it stays as it is, and where it is. Whoever builds renames reads [`At::ByItsNumber`] first.
use super::{
    asked::there_is,
    news::{Ready, tells},
    *,
};
use crate::{
    load::refused,
    nt::{Nt, NtProcess},
    open_names::{Opening, Ours, meets, name_room, rooms, the_name},
};
use carrick_files::{
    Asker, Change, ChangeEnd, FileId, Keeps, Letter, Limits, Look, Made, New, NewKind, NewTimes,
    NewTree, OwnerBytes, Refused, SameNames, Seen, Stamps, TreeId, Whose,
};
use carrick_kernel::Secret;
use carrick_mem::TakeError;
use carrick_nt_abi::{FileLen, OpenOptions};
use carrick_nt_payload::{IN_MEMORY, Kept, Room};
use carrick_nt_user::{
    FileDone, NewNames,
    changes::{
        Event, Happens, Keeps as TimesKept, Moments, What, new_marks, touches, written_over,
    },
    first_letter,
    open_names::{is_emptied, may_open},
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
    /// Whether that is the folder itself.
    pub(super) fn is_the_root(&self, node: &Node<S>) -> bool {
        node.same(&self.root)
    }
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
pub(crate) const WHOSE: Whose = Whose::Second;
/// Whoever asks a tree for us. An image has only one owner, and there it makes no difference.
pub(super) fn us<'a, S: Sys>(me: &'a Current<'a, S>) -> Asker<'a, S> {
    static NOBODY: () = ();
    Asker::of(WHOSE, me, &NOBODY)
}
pub(super) fn kept(marks: FileMarks) -> OwnerBytes {
    let (marks, room) = (marks.as_u32(), None);
    Kept {
        marks,
        room,
        ..Kept::default()
    }
    .into()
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
    entry: Option<NameEntry>,
}
/// One question: what goes into the table, and what the look has found. It lies with whoever asks, because a kernel's stack is short.
struct Question<S: Sys> {
    opening: Opening<Ours<S>>,
    found: Result<Found, NtStatus>,
}
impl<S: Sys> Question<S> {
    /// All memory that it needs is there.
    #[inline(never)]
    fn of(cx: &mut Cx<'_, S>, asked: FileAsked) -> Result<Question<S>, TakeError> {
        let empties = if wrong!(WhoeverEmptiesOnlyReads) {
            Empties::No
        } else {
            asked.empties()
        };
        let rooms = rooms(&mut cx.at)?;
        Ok(Question {
            opening: Opening::new(asked.claims(), asked.leaves(), empties, rooms),
            found: Err(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND),
        })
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
        self.asked
            .may_go(FileMarks::of(Kept::of(&attr.owner).marks))?;
        Ok(Found {
            attr,
            rights,
            done,
            entry: seen_entry(seen),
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
/// Of what is there, or of what comes.
fn seen_entry(seen: &Seen<'_>) -> Option<NameEntry> {
    let entry = match &seen.node {
        Some(node) => node.entry,
        None => seen.new.as_ref().map(|new| new.entry),
    };
    entry.map(|entry| NameEntry(entry.0))
}
/// The times of a folder that has one name less, and of what had it.
pub(super) fn a_name_goes(now: WallTime) -> Stamps {
    let of = |what, event| are(touches(what, event).times, now);
    Stamps {
        folder: of(What::FullFolder, Event::ItsNamesChange),
        node: of(What::File, Event::HasOneNameLess),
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
    let mut question = Question::of(cx, asked)?;
    let (node, open) = is_there(cx, me, here, (name, asked), &mut question)?;
    let found = question.found.as_ref().map_err(|why| *why)?;
    here.goes_to(node, found, name);
    let file = opened(cx, me, here, (found, asked), (taken, open))?;
    Ok((file, found.done))
}
/// What has the name is in the table, and empty if that is what the program wants.
#[inline(never)]
fn is_there<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    above: &Here<S>,
    (name, asked): (&OneName, FileAsked),
    question: &mut Question<S>,
) -> Result<(Node<S>, IsOpen), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let wants = Wants::of(asked, name, cx.kernel().now().wall);
    let (node, open) = looks(cx, me, above, &wants, question)?;
    let done = question.found.as_ref().map_err(|why| *why)?.done;
    let open = match done {
        FileDone::Superseded | FileDone::Overwritten => {
            let with = (&*me.process.session, me.stops());
            is_written_over(cx, with, &node, open, asked)?
        }
        FileDone::Opened | FileDone::Created => open,
    };
    Ok((node, open))
}
/// The file is in the table as one that somebody writes to, and loses its bytes. Then it gets the marks that the program says, and is open for what it has asked for.
///
/// Whoever else has it open may see it between the steps: empty, and with its old marks. If it can't be emptied, or the program ends before, the open leaves the table, and the file is as it was.
#[inline(never)]
fn is_written_over<S: Sys>(
    cx: &mut Cx<'_, S>,
    (session, mine): (&Session<S>, &Stops<S>),
    node: &Node<S>,
    open: IsOpen,
    asked: FileAsked,
) -> Result<IsOpen, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    // Nobody waits for a free file, so a program that has been ended would still empty it.
    let lives = cx.me.word().alive().map_err(|_| Early::Dying);
    let emptied = lives
        .and_then(|()| bytes::has_length(cx, mine, node, (FileLen(0), TimesKept::default())))
        .and_then(|()| gets_its_marks(cx, mine, node, asked));
    if let Err(why) = emptied {
        if !wrong!(AFileThatStaysFullStaysOpen) {
            let stamps = a_name_goes(cx.kernel().now().wall);
            session.closes(&mut cx.at.lend(), node, open, stamps)
        }
        return Err(why);
    }
    is_emptied(&mut session.table(&mut cx.at), &open);
    Ok(open)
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
    (taken, open): (Taken<S>, IsOpen),
) -> Result<Ref<File<S>>, TakeError> {
    let session = &me.process.session;
    let of = (session, here, (found.rights, asked));
    match asked::new_file(cx, me.process.kind, of, taken) {
        Ok(file) => {
            file.comes_in(&mut cx.at, open);
            Ok(file)
        }
        Err(why) => {
            let stamps = a_name_goes(cx.kernel().now().wall);
            session.closes(&mut cx.at.lend(), &here.node, open, stamps);
            Err(why)
        }
    }
}
impl<S: Sys> Here<S> {
    fn goes_to(&mut self, node: Node<S>, found: &Found, name: &OneName) {
        let above = mem::replace(&mut self.node, node);
        self.attr = found.attr;
        self.entry = found.entry;
        let is_folder = found.attr.kind == Kind::Folder;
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
    above: &Here<S>,
    wants: &Wants<'_>,
    question: &mut Question<S>,
) -> Result<(Node<S>, IsOpen), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let units = wants.name.units();
    units.map_or(Ok(()), |units| may_name(units, Comes::AtTheEnd))?;
    let session = &me.process.session;
    #[cfg(carrick_planted)]
    let mut late = None;
    let what = match wants.kind {
        Kind::Folder => What::EmptyFolder,
        Kind::File | Kind::Link | Kind::Special => What::File,
    };
    let happens = Happens::Comes(what);
    let may_come = units.filter(|_| wants.asked.may_make());
    let mut ready = may_come.and_then(|units| Ready::of(cx, me, &above.stands, (happens, units)));
    let mut written = None;
    let Question { opening, found } = question;
    let mut look = |at: &mut At<'_, _>, seen: Seen<'_>| {
        let meets = meets(&seen);
        *found = wants.finds(&seen);
        if found.is_err() {
            if let Err(why) = may_open(&mut session.table(at), meets, &above.stands)
                && seen.node.is_some()
                && !wrong!(ANameThatGoesIsLikeAnyOther)
            {
                *found = Err(why)
            }
            return Err(Refused);
        }
        #[cfg(carrick_planted)]
        if wrong!(ANewFileIsOpenLater) {
            late = Some(meets);
            return Ok(());
        }
        let table = &mut session.table(at);
        let let_in = opening.looks(table, meets, &above.stands);
        if let_in.is_ok() && (seen.new.is_some() || wrong!(AnOpenIsToldAsNew)) {
            written = ready.take().and_then(|ready| ready.into_log(table))
        }
        let_in.map_err(|_| Refused)
    };
    let node = asks_about(cx, me.stops(), &above.node, (units, wants), &mut look)?;
    if let Err(why) = found {
        return Err((*why).into());
    }
    #[cfg(carrick_planted)]
    if let Some(meets) = late {
        cx.turns_for_nothing(3);
        let _ = opening.looks(&mut session.table(&mut cx.at), meets, &above.stands);
    }
    let open = opening.done(&mut session.table(&mut cx.at));
    // All folders above keep their names from here on, because something in them is open.
    if let Some(written) = written {
        tells(cx, me, &above.node, written)
    }
    // A no of either look is an error already, and after two yeses the tree gives what it has shown.
    let damaged = NtStatus::STATUS_FILE_CORRUPT_ERROR;
    let open = open.ok_or(damaged)??;
    Ok((node.ok_or(damaged)?, open))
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
            above.ask(&mut cx.at, by, Some(name), Keeps::FileAndName, until, look)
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
/// What has this name, in any letters, by one look-up. It's for the folders on a way, and from that look on the table knows that somebody stands in this one.
#[inline(never)]
pub(super) fn goes_on<S: Sys>(
    cx: &mut Cx<'_, S>,
    (session, mine): (&Session<S>, &Stops<S>),
    here: &mut Here<S>,
    units: &[u16],
) -> Result<Option<Node<S>>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut bytes = [0; Name::LONGEST];
    let Some(name) = in_bytes(units, &mut bytes) else {
        return Ok(None);
    };
    let mut room = name_room(&mut cx.at)?;
    let (above, stands) = (&here.node, &mut here.stands);
    let mut said = Ok(());
    let done = asks(cx, mine, |cx, until| {
        let look = &mut |at: &mut At<'_, _>, seen: Seen<'_>| {
            let name = the_name(seen.node.as_ref().ok_or(Refused)?)?;
            said = stands.goes_on(&mut session.table(at), &mut room, name);
            said.map_err(|_| Refused)
        };
        let by = &us(&cx.me);
        match above.ask(&mut cx.at, by, Some(name), Keeps::File, until, look) {
            Err(ChangeEnd::File(why)) => Err(why),
            done => Ok(done),
        }
    })?;
    match done {
        Ok(node) => Ok(Some(node)),
        Err(ChangeEnd::Missing | ChangeEnd::FolderGone) => Ok(None),
        Err(why) => {
            said?;
            Err(no_change(why))
        }
    }
}
/// The name as the core has it. `None` if it's longer there than any, or isn't a text: one half of a letter that takes two units.
///
/// Bare: a name in UTF-16, and room for it in UTF-8.
pub(super) fn in_bytes<'a>(units: &[u16], to: &'a mut [u8; Name::LONGEST]) -> Option<Name<'a>> {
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

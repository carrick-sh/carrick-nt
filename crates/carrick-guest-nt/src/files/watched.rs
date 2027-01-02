//! `NtNotifyChangeDirectoryFile`: a program reads what happens to the names in a folder (`folder_changes.json`). The way to it is in [`news`](super::news).
//!
//! **No program can say this yet.** Only new names are told so far, and `kernel32` doesn't have the call until those that go and those that move are told too.
//!
//! **A read waits at a door of its own:** a pipe in which nobody ever writes, as at a server that waits for somebody. The [watch](Watched) has the writing end, and whoever has news for it lets that go. Then
//! the read is over like any other operation, and only here does it ask the watch how. A read for which something is there already finds its door open.
use super::{
    news::{Above, InCall, Its, Pieces, Watched, a_log, hears, puts},
    *,
};
use crate::{
    door::read_stack,
    going_on::{
        Answer, Does, Record,
        ours::{Hears, Sides, Wants, begin},
    },
    pipe_names::new_door,
    pipes::going::event,
    port::{Bound, Place},
    waits::Waitable,
};
use carrick_kernel::operations::{Here as OpHere, HowItEnds, Side as OpSide, Why};
use carrick_mem::Vacant;
use carrick_nt_abi::UserLength;
use carrick_nt_user::{
    changes::{ReadEnds, Watches, What, Whole},
    open_names::{
        TheName,
        news::{Reader, is_found},
        watch::Asks,
    },
};

/// What a file gets later than its first handle. Nobody gives it any more once the last one has gone.
pub(super) struct Later<T> {
    its: Option<T>,
    has_closed: bool,
}
impl<T> Later<T> {
    pub(super) const NONE: Later<T> = Later {
        its: None,
        has_closed: false,
    };
}
impl<T> Law for Later<T> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<T: Clone> Later<T> {
    fn now(&self) -> Result<Option<T>, NtStatus> {
        if self.has_closed {
            return Err(NtStatus::STATUS_INVALID_HANDLE);
        }
        Ok(self.its.clone())
    }
    /// What counts from here on: this, or what somebody else has given it before. Behind it is what isn't needed.
    fn gets(&mut self, its: T) -> Result<(T, Option<T>), T> {
        if self.has_closed {
            return Err(its);
        }
        match &self.its {
            Some(first) => Ok((first.clone(), Some(its))),
            None => {
                self.its = Some(its.clone());
                Ok((its, None))
            }
        }
    }
    fn closes(&mut self) -> Option<T> {
        self.has_closed = true;
        self.its.take()
    }
}
/// What all handles of an open folder have together about reads that go on.
pub(crate) struct Listens<S: Sys> {
    /// Where a port hears of them.
    pub(crate) bound: Bound<S>,
    pub(crate) hears: Ref<Hears<S>>,
    /// From the first read on.
    watched: Locked<Later<Ref<Watched<S>>>, ObjectL, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Listens<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Listens<S> {
    /// The last handle has gone.
    pub(super) fn closes(&self, at: &mut At<'_, Drain>) {
        if let Some(watched) = self.watched.with(at, |its, _| its.closes()) {
            watched.closes(at)
        }
    }
    /// Where its reads can go on.
    pub(crate) fn sides<H: Level>(&self, at: &mut At<'_, H>) -> Sides<S> {
        let watched = self.watched.with(at, |its, _| its.its.clone());
        let news = watched.and_then(|watched| watched.its.with(at, |its, _| its.side.clone()));
        Sides {
            reads: None,
            writes: None,
            door: None,
            news,
        }
    }
}
impl<S: Sys> File<S> {
    /// Whether anything of it can go on after its call: a folder that was opened for that.
    pub(crate) fn goes_on(&self) -> bool {
        self.is_folder() && !self.waits
    }
    /// What goes on at it, if anybody has ever asked for that.
    pub(crate) fn if_it_listens<H: Level>(&self, at: &mut At<'_, H>) -> Option<Ref<Listens<S>>> {
        self.listens.with(at, |its, _| its.its.clone())
    }
    /// The same, and from here on it's there.
    #[inline(never)]
    pub(crate) fn listens(
        &self,
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
    ) -> Result<Ref<Listens<S>>, Early> {
        if let Some(its) = self.listens.with(&mut cx.at, |its, _| its.now())? {
            return Ok(its);
        }
        let kind = me.process.kind;
        let taken = || self.session.takes(Amount::ONE);
        let hears = Ref::new(&mut cx.at, &kind.pipes.going.hears, Hears::new(taken()?))?;
        let its = Listens {
            bound: Bound::to_none(),
            hears,
            watched: Locked::new(Later::NONE),
            _taken: taken()?,
        };
        let its = Ref::new(&mut cx.at, &kind.news.listens, its)?;
        let got = self.listens.with(&mut cx.at, |to, _| to.gets(its));
        let (its, _not_needed) = got.map_err(|_| NtStatus::STATUS_INVALID_HANDLE)?;
        Ok(its)
    }
    /// The watch of its first read, whoever made that.
    #[inline(never)]
    fn watched(
        &self,
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        listens: &Listens<S>,
        first: First,
    ) -> Result<Ref<Watched<S>>, Early> {
        if let Some(its) = listens.watched.with(&mut cx.at, |its, _| its.now())? {
            return Ok(its);
        }
        let new = self.new_watch(cx, me, first)?;
        match listens.watched.with(&mut cx.at, |to, _| to.gets(new)) {
            Ok((its, not_needed)) => {
                if let Some(other) = not_needed {
                    other.closes(&mut cx.at.lend())
                }
                Ok(its)
            }
            Err(new) => {
                new.closes(&mut cx.at.lend());
                Err(NtStatus::STATUS_INVALID_HANDLE.into())
            }
        }
    }
    /// It hears of everything from here on.
    #[inline(never)]
    fn new_watch(
        &self,
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        (watches, whole, room): First,
    ) -> Result<Ref<Watched<S>>, Early> {
        let session = &self.session;
        let no_memory = NtStatus::STATUS_INSUFFICIENT_RESOURCES;
        let taken = session.takes(Amount::ONE)?;
        let place = Vacant::new(&mut cx.at)?;
        let log = a_log(cx, session).ok_or(no_memory)?;
        let folder = self.entry.map(|entry| TheName {
            file: the_file(self.node.id()),
            entry,
        });
        let above = self.above(cx, me);
        let table = &mut session.table(&mut cx.at);
        let reader = Reader::begins(table, folder, whole, log)?;
        let key = reader.key();
        let new = Watched::new(session, (reader, above), (watches, room), taken);
        let new = Ref::made(&mut cx.at, &me.process.kind.news.watched, || new, |_| ())?;
        let by = &mut InCall { cx, session };
        if let Some(written) = is_found(by, key, place, new.clone()) {
            hears(by, &new, written)
        }
        Ok(new)
    }
    fn above(&self, cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Above {
        let root = me.process.memory(&mut cx.at);
        let is_the_root = root.is_some_and(|root| root.is_the_root(&self.node));
        match (self.entry, is_the_root, self.is_the_drive) {
            (Some(_), ..) | (None, true, _) => Above::Nothing,
            (None, false, true) => Above::TheMemory,
            (None, false, false) => Above::Never,
        }
    }
    /// Its last handle has gone.
    pub(super) fn listens_no_more(&self, at: &mut At<'_, Drain>) {
        if let Some(its) = self.listens.with(at, |its, _| its.closes()) {
            its.closes(at)
        }
    }
}

/// How far a read has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The watch doesn't know it.
    New,
    /// It's in the watch, and whoever finds its end asks there.
    Waits,
    IsOver,
}
impl Law for Stage {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// A read of news, for whoever finds its end. However that comes, also if nobody is told any more, the watch hears of it.
pub(crate) struct Asked<S: Sys> {
    watched: Ref<Watched<S>>,
    to: UserRange,
    stage: Locked<Stage, ObjectL, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Asked<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        if wrong!(ARefusedReadStaysInTheWatch) {
            return;
        }
        // Its program has gone, or it never began. Another one may have the folder too, and its next read hears what this one would have heard.
        let (_how, news) = self.leaves(at, Some(ReadEnds::TakenBack));
        drop(news)
    }
}
impl<S: Sys> Asked<S> {
    /// It's in the watch no more. Only the first one who says so finds an end.
    fn leaves(&self, at: &mut At<'_, Drain>, otherwise: Option<ReadEnds>) -> (ReadEnds, Pieces<S>) {
        let stage = (self.stage).with(at, |its, _| mem::replace(its, Stage::IsOver));
        if stage != Stage::Waits {
            return (ReadEnds::TakenBack, Pieces::default());
        }
        let (side, (end, behind)) = (self.watched.its).with(at, |its, _| {
            let Its { watch, side } = its;
            (side.take(), watch.is_over(otherwise))
        });
        drop(behind);
        if let Some(side) = side {
            // Nobody else ever waits at this door.
            OpSide::the_last_handle_goes(side, at)
        }
        (end.how, end.news)
    }
    /// The core says that it's over, and nobody holds a lock. Its news go to the program before anybody tells it.
    pub(crate) fn is_over(&self, here: &mut OpHere<'_, '_, S>, how: HowItEnds) -> Answer {
        let otherwise = match how.why {
            // Nobody has the door's other end any more, so the watch has let it go.
            Why::NobodyIsThere | Why::Done => None,
            Why::TheLastHandleHasGone => Some(ReadEnds::Closed),
            Why::Cancelled | Why::Failed(_) => Some(ReadEnds::TakenBack),
        };
        let (how, news) = self.leaves(&mut here.at.lend(), otherwise);
        let bytes = index(how.len().0.into());
        match puts(&mut here.at.lend(), (here.me, here.space), self.to, news) {
            Ok(()) => Answer {
                status: how.status(),
                bytes,
            },
            // They are lost, as the bytes of a pipe are then.
            Err(_) => Answer {
                status: NtStatus::STATUS_ACCESS_VIOLATION,
                bytes: 0,
            },
        }
    }
}

record! {
    /// The arguments behind the fourth. "The callee can ignore the upper bits" of one that is shorter.
    ///
    /// Bare: as the program has written them.
    struct More {
        block: u64,
        buffer: u64,
        length: u64,
        kinds: u64,
        whole: u64,
    }
}
/// What a read wants to hear, and how much its program has room for.
type First = (Watches, Whole, UserLength);
fn wanted<S: Sys>(file: &File<S>, more: &More) -> Result<First, NtStatus> {
    let what = if file.is_folder() {
        What::EmptyFolder
    } else {
        What::File
    };
    // A `BOOLEAN` has 8 bits.
    let whole = if more.whole & 0xff != 0 {
        Whole::Yes
    } else {
        Whole::No
    };
    let watches = Watches::of(what, file.rights, low_half(more.kinds), whole)?;
    Ok((watches, whole, UserLength::new(low_half(more.length))))
}
/// Where the program's record is, and where its news go.
#[inline(never)]
fn memory<S: Sys>(
    cx: &mut Cx<'_, S>,
    more: &More,
    room: UserLength,
) -> Result<(UserRange, UserRange), Early> {
    let block = probe_writable(cx, more.block, size_of::<IoStatusBlock>())?;
    if room != UserLength::ZERO {
        has_room(cx, more.buffer, room.as_usize())?
    }
    let to = range(more.buffer, room.as_usize()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    Ok((block, to))
}
/// A program asks for news. The mistakes come in the order of the calls that wait.
#[inline(never)]
pub(super) fn watch<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let more: More = read_stack(cx, call.stack)?;
    let [handle, wants_event, routine, context] = call.first;
    let file = me.process.file(cx, handle)?;
    let first = wanted(&file, &more)?;
    if routine != 0 || !file.goes_on() {
        return Err(Early::Unwritten);
    }
    let (watches, _, room) = first;
    let (block, to) = memory(cx, &more, room)?;
    let event = event(cx, me, wants_event)?;
    let listens = file.listens(cx, me)?;
    let place = match context {
        0 => None,
        _ => listens.bound.promises(cx, me)?,
    };
    let watched = file.watched(cx, me, &listens, first)?;
    // From here on only the program's own handles keep the folder open.
    drop(file);
    let tells = ((Record(more.block), block), event, place);
    begins(cx, me, &listens, (watched, to), (watches, room), tells)
}
/// All that it needs of the program is there.
#[inline(never)]
fn begins<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    listens: &Listens<S>,
    of: (Ref<Watched<S>>, UserRange),
    wants: (Watches, UserLength),
    tells: Tells<S>,
) -> Result<(), Early> {
    let its = waits(cx, me, of, wants)?;
    wakes(cx, me, &listens.hears, its, tells)
}
/// A read in the watch, and its side of the door.
type Waits<S> = (Ref<Asked<S>>, Ref<OpSide<S>>);
/// It's in the watch, and has a door.
#[inline(never)]
fn waits<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (watched, to): (Ref<Watched<S>>, UserRange),
    (watches, room): (Watches, UserLength),
) -> Result<Waits<S>, Early> {
    let (kind, session) = (me.process.kind, &me.process.session);
    let (reader, door) = new_door(cx, &kind.pipes, session)?;
    // Without an operation it may just be dropped, here and below: it has no rows then, and nobody waits at the other end of its pipe.
    let side = OpSide::reads(&mut cx.at, &kind.pipes.going.operations, &reader)?;
    let asked = Asked {
        watched,
        to,
        stage: Locked::new(Stage::New),
        // And its door's side.
        _taken: session.takes(if wrong!(AReadCountsForNobody) {
            Amount::NONE
        } else {
            Amount::of(2)
        })?,
    };
    let asked = Ref::new(&mut cx.at, &kind.news.asked, asked)?;
    let at = asked.watched.its.with(&mut cx.at, |its, _| {
        let found = its.watch.asks(watches, room, door);
        if let Asks::Begins(_) = found {
            its.side = Some(side.clone())
        }
        found
    });
    match at {
        Asks::Begins(behind) => {
            (asked.stage).with(&mut cx.at, |its, _| *its = Stage::Waits);
            drop(behind);
            Ok((asked, side))
        }
        // Windows lets it wait behind the first one, and nobody has asked it how.
        Asks::SomebodyWaits(behind) => {
            drop(behind);
            Err(Early::Unwritten)
        }
    }
}
/// Whom a program wants to hear it from: its block, its event, and its port.
type Tells<S> = (
    (Record, UserRange),
    Option<Ref<Waitable<S>>>,
    Option<Place<S>>,
);
#[inline(never)]
fn wakes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    hears: &Ref<Hears<S>>,
    (asked, side): Waits<S>,
    ((record, block), event, place): Tells<S>,
) -> Result<(), Early> {
    let (nothing, _) = block.split_at(0).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let wants = Wants {
        does: Does::Watches,
        side,
        between: None,
        news: Some(asked),
        memory: nothing,
        record,
        block,
        event,
        place,
    };
    begin(cx, me, hears, wants)
}

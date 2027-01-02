//! News of names, as the kernel has them: what is told, the way to it, and how a program reads it. The rules for who hears what are `open_names::news` and `open_names::watch` of `carrick-nt-user`.
//!
//! **All memory is there before a hold.** News take some for the name, for each folder's log and for each program that hears of them. Where there is none, or the container has as many
//! records as it may, whoever watches hears that something is lost. Nothing else comes of it: the change itself is done by then.
//!
//! **Whoever has made a change takes it up as far as somebody watches,** in the same call. They name all folders above, once, before the first step: none of those gets another name until the news are up.
use super::{made::in_bytes, *};
use crate::{open_names::Ours, pipe_names::Door};
use carrick_kernel::operations::Side as OpSide;
use carrick_mem::{Array, Bytes, Pool, TakeError};
use carrick_nt_abi::{NewsHead, UserLength};
use carrick_nt_payload::IN_MEMORY;
use carrick_nt_user::{
    changes::{Action, Called, Happens, News as Says, NewsLen, Stands as Where, Watches, says},
    open_names::{
        OpenNames, Table, TheName,
        news::{self, Log, Reader, Written},
        watch::{HasWatch, IN_A_RECORD, Spelt, Watch, Watching, brings},
    },
};
use carrick_sync::MayAllocate;
use carrick_wire::{check, must};
use core::{
    marker::PhantomData,
    ops::{Deref, DerefMut},
};

#[cfg(test)]
mod tests;

/// One value in memory of its own.
pub(crate) struct One<T, S: Sys>(Array<T, S>);
impl<T, S: Sys> One<T, S> {
    fn new<H: MayAllocate>(at: &mut At<'_, H>, its: T) -> Result<One<T, S>, TakeError> {
        let mut room = Array::new();
        room.reserve(at, 1)?;
        must(room.push(its).ok(), "there is room for one");
        Ok(One(room))
    }
}
impl<T, S: Sys> Deref for One<T, S> {
    type Target = T;
    fn deref(&self) -> &T {
        must(self.0.first(), "there is always one")
    }
}
impl<T, S: Sys> DerefMut for One<T, S> {
    fn deref_mut(&mut self) -> &mut T {
        must(self.0.first_mut(), "there is always one")
    }
}

/// The last news of a folder. It's a record of its container.
pub(crate) struct OurLog<S: Sys> {
    log: One<Log<Tale<S>>, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Deref for OurLog<S> {
    type Target = Log<Tale<S>>;
    fn deref(&self) -> &Log<Tale<S>> {
        &self.log
    }
}
impl<S: Sys> DerefMut for OurLog<S> {
    fn deref_mut(&mut self) -> &mut Log<Tale<S>> {
        &mut self.log
    }
}
/// `None` if there is no memory, or no more records for the container.
#[inline(never)]
pub(super) fn a_log<S: Sys>(cx: &mut Cx<'_, S>, session: &Session<S>) -> Option<OurLog<S>> {
    let taken = session.takes(Amount::ONE).ok()?;
    let log = One::new(&mut cx.at, Log::default()).ok()?;
    let _taken = taken;
    Some(OurLog { log, _taken })
}

/// What has happened to one name.
pub(crate) struct Story<S: Sys> {
    happens: Happens,
    /// Bare: a name in UTF-8.
    its: Bytes<S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Story<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
/// The names of a folder and of all above it, its own first. The drive's own folder has none.
pub(crate) struct Names<S: Sys> {
    /// Bare: each in UTF-8.
    all: Array<Bytes<S>, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Names<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Names<S> {
    /// They count by their length, because whoever goes down one folder at a time has no longest path.
    ///
    /// Bare: as in the record.
    fn new(all: Array<Bytes<S>, S>, session: &Session<S>) -> Option<Names<S>> {
        let bytes = all.iter().map(|name| name.len());
        let bytes = bytes.fold(0, usize::saturating_add);
        let _taken = session.takes(Amount::of_bytes(bytes)).ok()?;
        Some(Names { all, _taken })
    }
}
/// The same, from one of those folders on.
pub(crate) struct WayTo<S: Sys> {
    names: Ref<Names<S>>,
    /// Bare: a place in them.
    from: usize,
}
impl<S: Sys> Clone for WayTo<S> {
    fn clone(&self) -> Self {
        WayTo {
            names: self.names.clone(),
            from: self.from,
        }
    }
}
/// What is in a log.
pub(crate) struct Tale<S: Sys> {
    /// `None` if there was no memory for it.
    story: Option<Ref<Story<S>>>,
    /// Bare: how many folders it has come up.
    up: usize,
    /// The way to the folder in which it has happened. Whoever takes it up from there says it.
    way: Option<WayTo<S>>,
}
impl<S: Sys> Clone for Tale<S> {
    fn clone(&self) -> Self {
        Tale {
            story: self.story.clone(),
            up: self.up,
            way: self.way.clone(),
        }
    }
}
impl<S: Sys> news::Tale for Tale<S> {
    /// The way to the folder that it leaves.
    type Link = WayTo<S>;
    fn inside(mut self, folder: WayTo<S>) -> Tale<S> {
        // Further up the way is the same one.
        if self.up == 0 {
            self.way = Some(folder)
        }
        self.up = self.up.saturating_add(1);
        self
    }
}
impl<S: Sys> Tale<S> {
    /// Somebody begins to watch, and only then is there something to tell.
    fn without_memory() -> Tale<S> {
        Tale {
            story: None,
            up: 0,
            way: None,
        }
    }
    /// All names on the way from a folder that is so far up, the last one first. `None` if nobody knows one of them.
    ///
    /// Bare: names.
    fn path(&self, called: Called, above: Above) -> Option<impl Iterator<Item = &str> + Clone> {
        let folders: &[Bytes<S>] = match (&self.way, self.up) {
            (_, 0) => &[],
            (None, _) => return None,
            (Some(WayTo { names, from }), up) => names.all.get(*from..from.checked_add(up)?)?,
        };
        let its = match called {
            Called::Its => Some(&self.story.as_ref()?.its),
            Called::ItsFolder => None,
            // Only what moves has these.
            Called::AnotherName | Called::AnotherFolder | Called::WhatWasThere => return None,
        };
        let all = its.into_iter().chain(folders);
        let all = all.map(|name| str::from_utf8(name).unwrap_or("?"));
        let has_it = above == Above::TheMemory && !wrong!(AWayLeavesOutTheMemory);
        let root = has_it.then_some(IN_MEMORY);
        Some(all.chain(root))
    }
}

/// One of the news as a program reads it, and all that lie before it.
pub(crate) struct Entry<S: Sys> {
    action: Action,
    /// Bare: the way in UTF-16, from its end to its beginning.
    name: Array<u16, S>,
    /// The one right before it.
    older: Option<Piece<S>>,
    /// The last one of those that [came back](Watching::puts_before). They lie before all that this one leads to.
    before: Option<Piece<S>>,
    _taken: Taken<S>,
}
/// The same, in memory of its own.
pub(crate) struct Piece<S: Sys>(One<Entry<S>, S>);
/// News that are kept, or that are for one read. Each has its own memory, and they are put together without any.
pub(crate) struct Pieces<S: Sys>(Option<Piece<S>>);
impl<S: Sys> Default for Pieces<S> {
    fn default() -> Self {
        Pieces(None)
    }
}
impl<S: Sys> Pieces<S> {
    fn puts(&mut self, mut piece: Piece<S>) {
        piece.0.older = self.0.take();
        self.0 = Some(piece)
    }
    fn puts_before(&mut self, mut first: Pieces<S>) {
        let Some(last) = &mut self.0 else {
            self.0 = first.0.take();
            return;
        };
        check(
            last.0.before.is_none(),
            "news come back before others that came back",
        );
        last.0.before = first.0.take()
    }
    /// The last one goes out of them.
    fn pop(&mut self) -> Option<Piece<S>> {
        let mut last = self.0.take()?;
        let (older, before) = (last.0.older.take(), last.0.before.take());
        self.0 = match older {
            None => before,
            Some(mut older) => {
                if before.is_some() {
                    older.0.before = before
                }
                Some(older)
            }
        };
        Some(last)
    }
    /// Bare: what comes first is the last one of these.
    fn turned_round(mut self) -> Pieces<S> {
        let mut all = Pieces::default();
        while let Some(piece) = self.pop() {
            all.puts(piece)
        }
        all
    }
}
impl<S: Sys> Drop for Pieces<S> {
    /// One after the other. Each of them has the one before it, and a kernel's stack is short.
    fn drop(&mut self) {
        while self.pop().is_some() {}
    }
}
/// How doors and news are in this kernel.
pub(crate) struct Kinds<S>(PhantomData<fn() -> S>);
impl<S: Sys> Watching for Kinds<S> {
    type Door = Ref<Door<S>>;
    type Piece = Piece<S>;
    type Pieces = Pieces<S>;
    fn puts(all: &mut Pieces<S>, piece: Piece<S>) {
        all.puts(piece)
    }
    fn puts_before(all: &mut Pieces<S>, first: Pieces<S>) {
        all.puts_before(first)
    }
}
/// Where the folder that somebody watches is, for news from the folder in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Above {
    /// In there.
    Nothing,
    /// It's the drive's own folder, and has that one in it.
    TheMemory,
    /// It's another folder of the image. Nothing ever happens in it.
    Never,
}
/// What is there to read at a folder that somebody watches, and for whom.
pub(crate) struct Watched<S: Sys> {
    pub(super) its: Locked<Its<S>, ObjectL, S>,
    above: Above,
    /// Of the container whose program watches. Its news count there.
    session: Ref<Session<S>>,
    _taken: Taken<S>,
}
pub(super) struct Its<S: Sys> {
    pub(super) watch: Watch<Kinds<S>>,
    /// The reading side of the door at which a read waits.
    pub(super) side: Option<Ref<OpSide<S>>>,
}
impl<S: Sys> Law for Its<S> {
    /// Whoever waits does so at a door.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Pooled for Watched<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> Watched<S> {
    /// With its first read, and the handle's last one ends it. Nobody brings it anything until it's [found](news::is_found).
    pub(super) fn new(
        session: &Ref<Session<S>>,
        (reader, above): (Reader, Above),
        (watches, room): (Watches, UserLength),
        taken: Taken<S>,
    ) -> Watched<S> {
        let watch = Watch::new(reader, watches, room);
        Watched {
            its: Locked::new(Its { watch, side: None }),
            above,
            session: session.clone(),
            _taken: taken,
        }
    }
    /// The last handle has gone. Whoever waits hears it.
    pub(super) fn closes(&self, at: &mut At<'_, Drain>) {
        let (side, (reader, news)) =
            (self.its).with(at, |its, _| (its.side.take(), its.watch.closes()));
        drop(news);
        if let Some(reader) = reader {
            reader.ends(&mut self.session.table(at))
        }
        if let Some(side) = side {
            OpSide::the_last_handle_goes(side, at)
        }
    }
    /// What one record says here. Nobody holds a lock.
    fn spells<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        tale: &Tale<S>,
        watches: Watches,
    ) -> Spelt<Kinds<S>> {
        let mut all = [const { None }; IN_A_RECORD];
        match self.fills(at, tale, watches, &mut all) {
            Some(()) => Spelt::These(all),
            None => Spelt::SomeAreLost,
        }
    }
    /// `None` if something is missing.
    #[inline(never)]
    fn fills<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        tale: &Tale<S>,
        watches: Watches,
        all: &mut [Option<(NewsLen, Piece<S>)>],
    ) -> Option<()> {
        let up = match self.above {
            Above::Nothing => tale.up,
            Above::TheMemory => tale.up.saturating_add(1),
            Above::Never => return Some(()),
        };
        let story = tale.story.as_ref()?;
        let hears = says(story.happens).filter(|news| watches.hears(*news, stands(*news, up)));
        for (to, news) in all.iter_mut().zip(hears) {
            self.piece(at, tale, news, to)?
        }
        Some(())
    }
    /// `None` if somebody's name or memory is missing.
    #[inline(never)]
    fn piece<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        tale: &Tale<S>,
        news: Says,
        to: &mut Option<(NewsLen, Piece<S>)>,
    ) -> Option<()> {
        let (len, name) = self.way(at, tale, news.called)?;
        let amount = if wrong!(NewsCountForNobody) {
            Amount::NONE
        } else {
            Amount::of_bytes(name.len().saturating_mul(size_of::<u16>()))
        };
        let entry = Entry {
            action: news.action,
            name,
            older: None,
            before: None,
            _taken: self.session.takes(amount).ok()?,
        };
        *to = Some((len, Piece(One::new(at, entry).ok()?)));
        Some(())
    }
    /// Bare: as in [`Entry::name`].
    #[inline(never)]
    fn way<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        tale: &Tale<S>,
        called: Called,
    ) -> Option<(NewsLen, Array<u16, S>)> {
        let path = tale.path(called, self.above)?;
        let letters = |name: &str| name.encode_utf16().count().saturating_add(1);
        // There is no backslash at the end.
        let len = path.clone().map(letters).fold(0, usize::saturating_add);
        let len = len.saturating_sub(1);
        let mut name = Array::new();
        name.reserve(at, len).ok()?;
        for its in path {
            if !name.is_empty() {
                name.push(BACKSLASH).ok()?
            }
            for letter in its.chars().rev() {
                let mut units = [0; 2];
                for unit in letter.encode_utf16(&mut units).iter().rev() {
                    name.push(*unit).ok()?
                }
            }
        }
        Some((NewsLen::of(len), name))
    }
}
/// Where the folder of a name is, for somebody who watches so far above the one in which it has happened.
fn stands(news: Says, up: usize) -> Where {
    match (news.called, up) {
        (Called::Its, 0) | (Called::ItsFolder, 1) => Where::Here,
        (Called::ItsFolder, 0) => Where::Elsewhere,
        (Called::Its | Called::ItsFolder, _) => Where::Below,
        // Only what moves has these.
        (Called::AnotherName | Called::AnotherFolder | Called::WhatWasThere, _) => Where::Elsewhere,
    }
}

/// A call, for the table and for each watch. It has one of them at a time.
pub(super) struct InCall<'a, 'c, S: Sys> {
    pub(super) cx: &'a mut Cx<'c, S>,
    pub(super) session: &'a Session<S>,
}
impl<S: Sys> Table for InCall<'_, '_, S> {
    type Lists = Ours<S>;
    fn with<R>(&mut self, does: impl FnOnce(&mut OpenNames<Ours<S>>) -> R) -> R {
        self.session.table(&mut self.cx.at).with(does)
    }
}
impl<S: Sys> HasWatch<InCall<'_, '_, S>> for Watched<S> {
    type Kind = Kinds<S>;
    fn with<R>(
        &self,
        by: &mut InCall<'_, '_, S>,
        run: impl FnOnce(&mut Watch<Kinds<S>>) -> R,
    ) -> R {
        self.its.with(&mut by.cx.at, |its, _| run(&mut its.watch))
    }
}
/// Somebody's news are in the log of a folder that this one watches.
#[inline(never)]
pub(super) fn hears<S: Sys>(by: &mut InCall<'_, '_, S>, watched: &Watched<S>, its: Written) {
    brings(watched, by, its, |by, tale, watches| {
        watched.spells(&mut by.cx.at, tale, watches)
    })
}

/// News of a change that isn't made yet, and room for them in its folder's log.
pub(super) struct Ready<S: Sys> {
    folder: Option<TheName>,
    tale: Tale<S>,
    log: Option<OurLog<S>>,
}
impl<S: Sys> Ready<S> {
    /// `None` if nobody watches anything. That is almost always so, and costs one look.
    ///
    /// Bare: a name in UTF-16.
    #[inline(never)]
    pub(super) fn of(
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        stands: &Stands,
        (happens, units): (Happens, &[u16]),
    ) -> Option<Ready<S>> {
        let session = &me.process.session;
        let table = &mut session.table(&mut cx.at);
        if !news::anybody_watches(table) {
            return None;
        }
        // If another thread has closed the folder's handle meanwhile, the change says so.
        let folder = stands.is_in(table).ok()?;
        let story = a_story(cx, me, happens, units);
        let tale = Tale {
            story,
            ..Tale::without_memory()
        };
        let log = a_log(cx, session);
        Some(Ready { folder, tale, log })
    }
    /// The change is made, and this is the tree's hold.
    pub(super) fn into_log(self, table: &mut impl Table<Lists = Ours<S>>) -> Option<Written> {
        let Ready { folder, tale, log } = self;
        let [written, _] = news::writes(table, [log, None], [Some((folder, tale)), None]);
        written
    }
}
#[inline(never)]
fn a_story<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    happens: Happens,
    units: &[u16],
) -> Option<Ref<Story<S>>> {
    let mut bytes = [0; Name::LONGEST];
    let name = in_bytes(units, &mut bytes)?;
    let story = Story {
        happens,
        its: Bytes::new(&mut cx.at, name.bytes()).ok()?,
        _taken: me.process.session.takes(Amount::ONE).ok()?,
    };
    Ref::new(&mut cx.at, &me.process.kind.news.stories, story).ok()
}
/// Nobody holds a lock. `folder` is where it has happened.
#[inline(never)]
pub(super) fn tells<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    folder: &Node<S>,
    written: Written,
) where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let names = written
        .goes_further()
        .then(|| names_from(cx, me, folder))
        .flatten();
    let session = &me.process.session;
    climbs(&mut InCall { cx, session }, names.as_ref(), written)
}
/// `names` are those of the folder in whose log the news are.
#[inline(never)]
fn climbs<S: Sys>(by: &mut InCall<'_, '_, S>, names: Option<&Ref<Names<S>>>, written: Written) {
    let (mut last, mut from) = (None, 0usize);
    let session = by.session;
    news::goes_up(
        by,
        written,
        |_, folder| {
            let is_further = last.replace(folder).is_some_and(|last| last != folder);
            if is_further && !wrong!(TheWayBeginsAtTheFile) {
                from = from.saturating_add(1)
            }
            let names = names?.clone();
            Some(WayTo { names, from })
        },
        |by| a_log(by.cx, session),
        |by, watched: Ref<Watched<S>>, its| hears(by, &watched, its),
    )
}
/// So many folders are named at most, and whoever watches from further up hears that something is lost. A path of Windows' old length has fewer.
///
/// Bare: a count.
const DEEPEST: usize = 256;
/// `None` if there are more, or if memory is missing, or if the program is ended.
#[inline(never)]
fn names_from<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    folder: &Node<S>,
) -> Option<Ref<Names<S>>>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let root = me.process.memory(&mut cx.at)?;
    let mut node = folder.clone();
    let mut all = Array::new();
    while !root.is_the_root(&node) {
        if all.len() >= DEEPEST {
            return None;
        }
        if all.len().is_multiple_of(16) {
            all.reserve(&mut cx.at, 16).ok()?
        }
        let its = called(cx, me, &node)?;
        all.push(its.name).ok()?;
        node = its.above
    }
    let names = Names::new(all, &me.process.session)?;
    Ref::new(&mut cx.at, &me.process.kind.news.names, names).ok()
}
#[inline(never)]
fn called<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    node: &Node<S>,
) -> Option<carrick_files::Called<S>>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let its = asks(cx, me.stops(), |cx, until| {
        node.called(&mut cx.at, &us(&cx.me), until)
    });
    its.ok()?
}

/// A read's news go where its program wants them.
pub(super) fn puts<S: Sys>(
    at: &mut At<'_, PositionL>,
    (me, space): (&Current<'_, S>, &Space<S>),
    to: UserRange,
    news: Pieces<S>,
) -> Result<(), AccessError> {
    let nowhere = || AccessError::Fault { done: 0 };
    let mut rest = to;
    let mut news = news.turned_round();
    while let Some(Piece(one)) = news.pop() {
        let len = index(NewsLen::of(one.name.len()).0.into());
        let to_the_next = if wrong!(NewsLieWithoutGaps) {
            len
        } else {
            len.next_multiple_of(align_of::<u32>())
        };
        let (its, next) = if news.0.is_some() {
            let (its, behind) = rest.split_at(to_the_next).ok_or_else(nowhere)?;
            rest = behind;
            (its, to_the_next)
        } else {
            (rest.split_at(len).ok_or_else(nowhere)?.0, 0)
        };
        let name_len = one.name.len().saturating_mul(size_of::<u16>());
        let head = NewsHead {
            next: low_half(next as u64),
            action: one.action as u32,
            len: low_half(name_len as u64),
        };
        let mut to = Transfer::new(space, its);
        sent(head, |from| to.put(at, me, from))?;
        put_name(at, (me, &mut to), one.name.iter().rev().copied())?
    }
    Ok(())
}
/// Where the records of all this come from.
pub(crate) struct AllNews<S: Sys> {
    stories: Pool<Story<S>>,
    names: Pool<Names<S>>,
    pub(super) watched: Pool<Watched<S>>,
    pub(super) listens: Pool<Listens<S>>,
    pub(super) asked: Pool<Asked<S>>,
}
impl<S: Sys> AllNews<S> {
    pub(crate) const fn new() -> Self {
        AllNews {
            stories: const { Pool::new::<S>() },
            names: const { Pool::new::<S>() },
            watched: const { Pool::new::<S>() },
            listens: const { Pool::new::<S>() },
            asked: const { Pool::new::<S>() },
        }
    }
}

//! What a program does with its addresses: `VirtualAlloc`, `VirtualFree`, `VirtualProtect` and `VirtualQuery`.
//!
//! **A region belongs to the process, and its pages to the core.** A region begins with one call and ends whole with another, and nothing
//! between them changes it. What a page allows changes, and only the core's list knows that: a mapping's [`Mark`] has the protection as the
//! program has said it. So nothing is said twice but which addresses are taken, and both lists change in one [`Space::change`]. A planted
//! build compares them after each.
//!
//! **To give a region back needs no memory.** Neighbours have marks that differ, so no mapping ever reaches from one region into the next, and
//! nothing has to be cut.
//!
//! What Windows says to all of this, `memory_rules.json` has.
//!
//! [`Space::change`]: carrick_mem::Space::change
use crate::{
    budget::{Amount, Budget, NoRecord, Taken},
    door::{self, Early},
    nt::NtThread,
    regs::{Call, NtRegs},
};
use carrick_arch::{Access, Arch, PAGE, Pages, Rights, UserVa, VaRange};
use carrick_kernel::Cx;
use carrick_mem::{
    AccessError, Allowed, Map, MapError, Mapped, Mappings, Mark, NewMapping, Ref, Shows, Sys,
    Transfer, Vacant,
};
use carrick_nt_abi::{
    BadProtection, MemoryInformation, NtStatus, PageKind, Protection, WhoseImage,
};
use carrick_sync::{At, ChangeL, Current, Law, Level, Locked, MayAllocate, ObjectL};
use carrick_wire::{check, index, laid_out, low_half, record, sent, wrong};
use core::{mem::offset_of, ops::ControlFlow};

/// Whose memory it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A program's file, or a library.
    File,
    /// A library that the program has loaded as it runs. It's like the one above, but our `ntdll` can give it back.
    LateFile,
    /// The program has it from us, or it was there from the beginning.
    Own,
    /// A thread's stack and block. They go with the thread.
    Thread,
    /// Nobody may touch it, and the program can't change that. It goes with the process.
    Nobody,
    /// The page with the time. It stays as it is until the program ends.
    Clock,
}
/// Two regions that touch have different ones, so their mappings never become one. A new region has two neighbours at most, so there is always
/// one left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colour(u8);
impl Colour {
    const ALL: [Colour; 3] = [Colour(0), Colour(1), Colour(2)];
    /// Behind the four bits of a protection.
    const SHIFT: u32 = 4;
    fn mark(self, its: Protection) -> Mark {
        Mark(self.0 << Self::SHIFT | its.bits())
    }
}
/// What a mapping's mark says of a page.
fn protection(mark: Mark) -> Protection {
    Protection::from_bits(mark.0)
}
/// The same with another protection.
fn becomes(mark: Mark, its: Protection) -> Mark {
    Mark(mark.0 & !0xf | its.bits())
}
/// What the CPU allows. Nobody touches a guard page without us.
///
/// "Read" is in all of them, because no CPU of ours has pages that can only be run.
fn rights(its: Protection) -> Option<Rights> {
    let (write, execute) = match its.kind {
        PageKind::Nothing => return None,
        PageKind::Read | PageKind::Copy => (false, false),
        PageKind::Write => (true, false),
        PageKind::Run | PageKind::RunRead | PageKind::RunCopy => (false, true),
        PageKind::RunWrite => (true, true),
    };
    (!its.is_guard || wrong!(AGuardIsAPage)).then_some(Rights { write, execute })
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Region {
    pages: Pages,
    made_with: Protection,
    kind: Kind,
    colour: Colour,
}
/// A region in its process's list.
struct Entry<S: Sys> {
    region: Region,
    _taken: Taken<S>,
}
type All<S> = Map<UserVa, Entry<S>, S>;
/// Room for one more.
pub(crate) struct Room<S: Sys> {
    memory: Vacant<UserVa, Entry<S>, S>,
    taken: Taken<S>,
}
impl<S: Sys> Room<S> {
    pub(crate) fn new<H: MayAllocate>(
        at: &mut At<'_, H>,
        regions: &Kept<S>,
    ) -> Result<Room<S>, NoRecord> {
        let taken = Budget::takes(
            &regions.among,
            if wrong!(ARegionCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            },
        )?;
        let memory = Vacant::new(at)?;
        Ok(Room { memory, taken })
    }
}
/// What a region has left behind. It goes after the change.
#[expect(dead_code, reason = "it's dropped")]
pub(crate) struct Gone<S: Sys>(Vacant<UserVa, Entry<S>, S>, Entry<S>);
/// A process's regions, by their first page. Nobody changes them but in the [`Space::change`](carrick_mem::Space::change) that changes the
/// pages too.
pub(crate) struct Regions<S: Sys>(All<S>);
impl<S: Sys> Law for Regions<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// The same, for whoever may change them.
pub(crate) struct Kept<S: Sys> {
    all: Locked<Regions<S>, ObjectL, S>,
    /// Each of them counts here.
    among: Ref<Budget<S>>,
}
impl<S: Sys> Kept<S> {
    /// None yet.
    pub(crate) fn new(among: Ref<Budget<S>>) -> Kept<S> {
        let all = Locked::new(Regions::none());
        Kept { all, among }
    }
    pub(crate) fn with<H: Level, R>(
        &self,
        at: &mut At<'_, H>,
        what: impl FnOnce(&mut Regions<S>, &mut At<'_, ObjectL>) -> R,
    ) -> R {
        self.all.with(at, what)
    }
}
impl<S: Sys> Regions<S> {
    pub(crate) fn none() -> Self {
        Regions(Map::default())
    }
    /// The region that has this page.
    fn of(&self, page: UserVa) -> Option<(VaRange, Region)> {
        let (start, entry) = self.0.up_to(&page)?;
        let region = entry.region;
        let (start, pages) = (*start, region.pages);
        let all = VaRange { start, pages };
        (page.get() < all.end()).then_some((all, region))
    }
    /// The region that has all of these.
    fn with_all(&self, pages: VaRange) -> Result<(VaRange, Region), NtStatus> {
        let its = self.of(pages.start);
        let its = its.ok_or(NtStatus::STATUS_MEMORY_NOT_ALLOCATED)?;
        if pages.end() > its.0.end() && !wrong!(ACallReachesTheNextRegion) {
            return Err(NtStatus::STATUS_CONFLICTING_ADDRESSES);
        }
        Ok(its)
    }
    /// What was there before.
    fn adds(&mut self, room: Room<S>, start: UserVa, region: Region) -> Option<Entry<S>> {
        let Room { memory, taken } = room;
        let its = Entry {
            region,
            _taken: taken,
        };
        self.0.insert(memory, start, its)
    }
    /// One that neither neighbour has.
    fn colour(&self, new: VaRange) -> Colour {
        let [mut free, ..] = Colour::ALL;
        if wrong!(NeighboursLookAlike) {
            return free;
        }
        let before = new.start.get().checked_sub(PAGE as u64);
        let before = before.and_then(UserVa::new).and_then(|at| self.of(at));
        let behind = UserVa::new(new.end()).and_then(|at| self.of(at));
        let taken = [before, behind].map(|its| its.map(|(_, its)| its.colour));
        for one in Colour::ALL {
            if !taken.contains(&Some(one)) {
                free = one
            }
        }
        free
    }
    /// All of them, one after the other, as the process ends.
    pub(crate) fn apart(self) -> impl Iterator {
        self.0.apart()
    }
}

/// How a new region begins.
#[derive(Clone, Copy, Debug)]
pub(crate) struct New {
    pub(crate) at: VaRange,
    pub(crate) kind: Kind,
    pub(crate) made_with: Protection,
    /// It has pages, and not only addresses.
    pub(crate) has_pages: bool,
}
pub(crate) type In<'a, 'b, S> = (&'a mut Mappings<'b, S>, &'a Kept<S>);
/// A region comes. Nothing may be there yet. If it can't, nothing has changed.
pub(crate) fn comes<S: Sys>(
    (all, regions): In<'_, '_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    room: Room<S>,
    new: New,
) -> Result<(), MapError> {
    let New {
        at: pages,
        kind,
        made_with,
        has_pages,
    } = new;
    let colour = regions.with(at, |its, _| its.colour(pages));
    let mapping = if has_pages {
        some_pages(colour.mark(made_with), rights(made_with))
    } else {
        only_addresses(colour.mark(Protection::NOTHING))
    };
    all.map(at, me, pages, mapping)?;
    let region = Region {
        pages: pages.pages,
        made_with,
        kind,
        colour,
    };
    if !wrong!(ARegionIsForgotten) || kind != Kind::Own {
        let before = regions.with(at, |its, _| its.adds(room, pages.start, region));
        check(before.is_none(), "two regions begin at the same page");
    }
    Ok(())
}
/// The region that begins there goes, with all that is in it. The memory of its entry goes after the change.
pub(crate) fn goes<S: Sys>(
    (all, regions): In<'_, '_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    pages: VaRange,
) -> Result<Option<Gone<S>>, MapError> {
    all.unmap(at, me, pages)?;
    if wrong!(ARegionStays) {
        return Ok(None);
    }
    let entry = regions.with(at, |its, _| its.0.take(&pages.start));
    Ok(entry.map(|(memory, entry)| Gone(memory, entry)))
}
/// A part of the program has its own protection, now that its bytes are there.
pub(crate) fn becomes_ready<S: Sys>(
    cx: &mut Cx<'_, S>,
    pages: VaRange,
    its: Protection,
) -> Result<(), MapError> {
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space
        .change(at, me, |all, at| allow(all, at, me, pages, its))
}
/// For a program that begins: it can't.
fn no_room(why: NoRecord) -> MapError {
    match why {
        NoRecord::Full => MapError::NoMemory,
        NoRecord::Take(why) => why.into(),
    }
}
/// A part of the program as it begins: the first of a region, or the next.
pub(crate) fn put<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    (pages, its): (VaRange, Protection),
    begins: Option<Kind>,
) -> Result<(), MapError> {
    // Only the next part of one needs no room.
    let room = match begins {
        Some(_) => Some(Room::new(&mut cx.at, regions).map_err(no_room)?),
        None => None,
    };
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space.change(at, me, |all, at| {
        let (Some(kind), Some(room)) = (begins, room) else {
            return goes_on((all, regions), at, me, pages, its);
        };
        let made_with = match kind {
            Kind::File => OF_A_FILE,
            Kind::Own | Kind::LateFile | Kind::Thread | Kind::Nobody | Kind::Clock => its,
        };
        let new = New {
            at: pages,
            kind,
            made_with,
            has_pages: true,
        };
        comes((all, regions), at, me, room, new)?;
        allow(all, at, me, pages, its)
    })
}
/// One page that the kernel has already, and the program only sees.
pub(crate) fn shows<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    page: UserVa,
    mapping: impl FnOnce(Mark) -> NewMapping<S>,
) -> Result<(), MapError> {
    let made_with = Protection::of(PageKind::Read);
    let [colour, ..] = Colour::ALL;
    let new = mapping(colour.mark(made_with));
    let room = Room::new(&mut cx.at, regions).map_err(no_room)?;
    let pages = Pages(1);
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space.change(at, me, |all, at| {
        all.map(at, me, VaRange { start: page, pages }, new)?;
        let region = Region {
            pages,
            made_with,
            kind: Kind::Clock,
            colour,
        };
        let before = regions.with(at, |its, _| its.adds(room, page, region));
        check(before.is_none(), "the program is empty");
        Ok(())
    })
}
/// The region that ends there is longer from now on.
fn goes_on<S: Sys>(
    (all, regions): In<'_, '_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    pages: VaRange,
    its: Protection,
) -> Result<(), MapError> {
    let last = pages.start.get().checked_sub(PAGE as u64);
    let last = last.and_then(UserVa::new).ok_or(MapError::Refused)?;
    let before = regions.with(at, |all, _| all.of(last));
    let (before, region) = before.ok_or(MapError::Refused)?;
    all.map(
        at,
        me,
        pages,
        some_pages(region.colour.mark(its), rights(its)),
    )?;
    regions.with(at, |all, _| {
        if let Some(entry) = all.0.get_mut(&before.start) {
            entry.region.pages.0 = entry.region.pages.0.saturating_add(pages.pages.0)
        }
    });
    Ok(())
}
/// New pages, all of them zero.
fn some_pages<S: Sys>(mark: Mark, rights: Option<Rights>) -> NewMapping<S> {
    NewMapping {
        rights,
        mark,
        what: Mapped::Private(None),
    }
}
/// Nobody else can have them, and there is nothing.
fn only_addresses<S: Sys>(mark: Mark) -> NewMapping<S> {
    NewMapping {
        rights: None,
        mark,
        what: Mapped::Reserved,
    }
}
/// All of these pages have this protection from now on.
fn allow<S: Sys>(
    all: &mut Mappings<'_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    pages: VaRange,
    its: Protection,
) -> Result<(), MapError> {
    all.protect(at, me, pages, |part| {
        let mark = becomes(part.mark, its);
        let rights = rights(its);
        Some(Allowed { rights, mark })
    })
}

/// Why a change wasn't made.
enum Why {
    Said(NtStatus),
    Map(MapError),
}
impl From<NtStatus> for Why {
    fn from(why: NtStatus) -> Self {
        Why::Said(why)
    }
}
impl From<MapError> for Why {
    fn from(why: MapError) -> Self {
        Why::Map(why)
    }
}
impl From<carrick_sync::Killed> for Why {
    fn from(why: carrick_sync::Killed) -> Self {
        Why::Map(why.into())
    }
}
impl From<Why> for Early {
    fn from(why: Why) -> Self {
        match why {
            Why::Said(why) => why.into(),
            Why::Map(MapError::Killed(_)) => Early::Dying,
            Why::Map(MapError::NoMemory | MapError::Refused) => NtStatus::STATUS_NO_MEMORY.into(),
        }
    }
}

/// What Windows says of every file's memory as it came. Nobody can ask for it.
const OF_A_FILE: Protection = Protection::of(PageKind::RunCopy);
const INVALID: NtStatus = NtStatus::STATUS_INVALID_PARAMETER;
/// Every region begins at a multiple of it ("allocation granularity").
pub(crate) const STEP: Pages = Pages(16);
/// Behind the last address that a program can have (`memory_rules.json`, "highest"). The core has a few pages more.
///
/// Bare: no program can have it.
const END: u64 = 0x7fff_ffff_0000;
/// Bare: an address, as the program has said it.
fn down_to_a_multiple(of: u64, step: Pages) -> Option<u64> {
    of.checked_div(step.bytes())?.checked_mul(step.bytes())
}
/// Every page that has one of these bytes. `None` if there is none, or if no program can have it.
///
/// Bare: as the program has said it.
pub(crate) fn pages_of(from: u64, bytes: u64) -> Option<VaRange> {
    const PAGE: u64 = Pages(1).bytes();
    let start = UserVa::new(down_to_a_multiple(from, Pages(1))?)?;
    let end = from
        .checked_add(bytes)?
        .checked_next_multiple_of(PAGE)
        .filter(|end| *end <= END)?;
    let len = end.checked_sub(start.get()).filter(|_| bytes != 0)?;
    let pages = Pages(index(len.checked_div(PAGE)?));
    Some(VaRange { start, pages })
}

/// How a program wants memory.
#[derive(Clone, Copy, Debug)]
enum How {
    /// New addresses.
    Reserves(Begins),
    /// Pages for addresses that are there. Without a place, for new ones.
    Commits,
    /// "The data in the memory range is no longer of interest".
    Forgets,
}
/// What new addresses have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Begins {
    /// Nobody can touch them yet.
    Empty,
    WithPages,
}
impl How {
    const COMMIT: u32 = 0x1000;
    const RESERVE: u32 = 0x2000;
    /// "Allocates memory at the highest possible address": ours is there anyway.
    const TOP_DOWN: u32 = 0x10_0000;
    /// `MEM_WRITE_WATCH`. Nobody can ask which pages were written, because `GetWriteWatch` isn't there.
    const WATCHED: u32 = 0x20_0000;
    /// `MEM_RESET`, which comes alone.
    const RESET: u32 = 0x8_0000;
    /// `MEM_RESET_UNDO`, which does too.
    const RESET_UNDO: u32 = 0x100_0000;
    /// Not on Microsoft's page, and Windows doesn't mind them (`memory_pages.json`).
    const MEANS_NOTHING: u32 = 0x3f | 0x80_0000;
    /// Bare: as the program has said it.
    fn from_raw(raw: u32) -> Result<How, Early> {
        let has = |bit| raw & bit != 0;
        if raw == Self::RESET {
            return Ok(How::Forgets);
        }
        if raw == Self::RESET_UNDO {
            return Err(Early::Unwritten);
        }
        let known = Self::COMMIT | Self::RESERVE | Self::TOP_DOWN;
        let known = known | Self::WATCHED | Self::MEANS_NOTHING;
        if raw & !known != 0 && !wrong!(AnyFlagWillDo) {
            return Err(INVALID.into());
        }
        match (has(Self::RESERVE), has(Self::COMMIT)) {
            (true, true) => Ok(How::Reserves(Begins::WithPages)),
            (true, false) => Ok(How::Reserves(Begins::Empty)),
            (false, true) => Ok(How::Commits),
            (false, false) => Err(INVALID.into()),
        }
    }
}
/// `VirtualAlloc`: where, how many bytes, how, and a protection. The first is 0 if any place will do.
pub(crate) fn allocate<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [place, bytes, how, its] = call.first;
    let how = How::from_raw(low_half(how))?;
    let its = Protection::asked(low_half(its)).ok();
    let its = its.filter(|its| is_for_own(*its));
    let its = its.ok_or(NtStatus::STATUS_INVALID_PAGE_PROTECTION)?;
    // It's a question of its own, because a place may lie in the middle of a page, and then 0 bytes from there seem to have that page.
    if bytes == 0 && !wrong!(NothingHasAPage) {
        return Err(INVALID.into());
    }
    let regions = &me.process.regions;
    let start = match how {
        How::Reserves(begins) => reserve(cx, regions, (place, bytes), (Kind::Own, begins), its)?,
        How::Commits if place == 0 => {
            let new = (Kind::Own, Begins::WithPages);
            reserve(cx, regions, (place, bytes), new, its)?
        }
        How::Commits => commit(cx, regions, pages_of(place, bytes).ok_or(INVALID)?, its)?,
        How::Forgets => forget(cx, me, place, bytes)?,
    };
    compared(cx, me)?;
    cx.regs().gives([start.get(), 0]);
    Ok(())
}
/// "This flag is not supported by the VirtualAlloc": write-copy is only for what comes from a file.
fn is_for_own(its: Protection) -> bool {
    match its.kind {
        PageKind::Copy | PageKind::RunCopy => false,
        PageKind::Nothing
        | PageKind::Read
        | PageKind::Write
        | PageKind::Run
        | PageKind::RunRead
        | PageKind::RunWrite => true,
    }
}
#[inline(never)]
fn reserve<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    (place, bytes): (u64, u64),
    (kind, begins): (Kind, Begins),
    made_with: Protection,
) -> Result<UserVa, Early> {
    let its = if place == 0 {
        pages_of(UserVa::LOWEST.get(), bytes)
    } else {
        // From the multiple below, and to the end of its last page.
        let from = down_to_a_multiple(place, STEP).filter(|from| *from != 0);
        from.and_then(|from| pages_of(from, bytes.checked_add(place.checked_sub(from)?)?))
    };
    let its = its.ok_or(INVALID)?;
    let room = Room::new(&mut cx.at, regions)?;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let its = if place == 0 {
            anywhere(all, at, me, its.pages).ok_or(NtStatus::STATUS_NO_MEMORY)?
        } else if all.first_in(at, me, its).is_some() {
            return Err(NtStatus::STATUS_CONFLICTING_ADDRESSES.into());
        } else {
            its
        };
        // A file may say any length, and most of that is often empty. So it's never refused for this.
        let is_asked = kind == Kind::Own || wrong!(AFileIsRefusedForItsLength);
        if is_asked && begins == Begins::WithPages && is_too_much::<S>(its.pages) {
            return Err(NtStatus::STATUS_COMMITMENT_LIMIT.into());
        }
        let new = New {
            at: its,
            kind,
            made_with,
            has_pages: begins == Begins::WithPages,
        };
        comes((all, regions), at, me, room, new)?;
        if matches!(kind, Kind::File | Kind::LateFile) {
            // Until its bytes are there.
            allow(all, at, me, its, Protection::of(PageKind::Write))?
        }
        Ok(its.start)
    });
    done.map_err(|why: Why| why.into())
}
/// A high place at a multiple of 64 KiB, and the same one in each run. It isn't always the highest that is free: the core is asked for some pages
/// more, so that a multiple is among them, and a smaller hole is passed over. If the space is nearly full, it may say no to the last one that
/// there is.
pub(crate) fn anywhere<S: Sys>(
    all: &Mappings<'_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    pages: Pages,
) -> Option<VaRange> {
    let to_a_multiple = STEP.0.saturating_sub(1);
    // Right below the end of the core's addresses there are some that no program can have, and it takes one step more.
    let mut more = [to_a_multiple, to_a_multiple.saturating_add(STEP.0)].into_iter();
    more.find_map(|more| {
        let gap = all.gap(at, me, Pages(pages.0.saturating_add(more)))?;
        let start = gap.start.get().checked_next_multiple_of(STEP.bytes())?;
        let start = UserVa::new(start)?;
        let there = VaRange { start, pages };
        (there.end() <= END).then_some(there)
    })
}
/// `MEM_RESET`: the program doesn't need what is in these pages any more, and says so. **Nothing happens:** it may find its bytes there afterwards or something else, and here it finds its bytes. All of it
/// has to be whole pages of one region, whether they are there or not, and neither the pages nor their protection change (`node_prints.json`).
fn forget<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    place: u64,
    bytes: u64,
) -> Result<UserVa, Early> {
    let whole = |its: u64| its.is_multiple_of(PAGE as u64) || wrong!(HalfAPageIsForgotten);
    let pages = pages_of(place, bytes).filter(|_| whole(place) && whole(bytes));
    let pages = pages.ok_or(NtStatus::STATUS_CONFLICTING_ADDRESSES)?;
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |_, at| {
        let (_, region) = regions.with(at, |its, _| its.with_all(pages))?;
        may_change(region)?;
        Ok(pages.start)
    });
    done.map_err(|why: Why| why.into())
}
/// Whether the whole machine has fewer pages, whoever has them now. Each request is looked at by itself (`memory_limits.json`).
fn is_too_much<S: Sys>(Pages(wanted): Pages) -> bool {
    let Pages(all) = S::memory().frames.all();
    wanted > all && !wrong!(WhatNeverFitsIsCommitted)
}
/// So many pages would be new there. It stops as soon as they are too many.
///
/// There may be very many parts, and the others have a turn in between ([`Mappings::each_in`]).
fn new_ones<S: Sys>(
    all: &mut Mappings<'_, S>,
    at: &mut At<'_, ChangeL>,
    me: &Current<'_, S>,
    pages: VaRange,
) -> Result<Pages, MapError> {
    let mut new = Pages(0);
    all.each_in(at, me, pages, |_, _, part| {
        if part.shows == Shows::Nothing || wrong!(WhatIsThereIsNewAgain) {
            new.0 = new.0.saturating_add(part.range.pages.0)
        }
        Ok(if is_too_much::<S>(new) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        })
    })?;
    Ok(new)
}
/// Pages come where there are only addresses. Those that are there already stay, with their bytes, and have the new protection.
///
/// If there can never be so many, nothing changes. Without memory some of them may be there and others not. A program can ask again, as often as it wants.
#[inline(never)]
fn commit<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    pages: VaRange,
    its: Protection,
) -> Result<UserVa, Early> {
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (_, region) = regions.with(at, |its, _| its.with_all(pages))?;
        may_change(region)?;
        // A stack's pages are there already, and may get another protection. Those below it aren't, and come. A file's have theirs from the file.
        if is_a_file(region) && !wrong!(AFilesPageIsOrdinary) {
            return Err(NtStatus::STATUS_ACCESS_DENIED.into());
        }
        if region.kind == Kind::Clock {
            // Nobody has asked Windows.
            return Ok(Err(Early::Unwritten));
        }
        if is_too_much::<S>(pages.pages) && is_too_much::<S>(new_ones(all, at, me, pages)?) {
            return Err(NtStatus::STATUS_COMMITMENT_LIMIT.into());
        }
        all.each_in(at, me, pages, |all, at, part| {
            if part.shows == Shows::Nothing || wrong!(ACommitTakesTheBytes) {
                let mark = becomes(part.mark, its);
                all.map(at, me, part.range, some_pages(mark, rights(its)))?
            }
            Ok(ControlFlow::Continue(()))
        })?;
        allow(all, at, me, pages, its)?;
        Ok(Ok(pages.start))
    });
    done.map_err(|why: Why| Early::from(why))?
}

/// `VirtualFree`: where, how many bytes, and how.
pub(crate) fn free<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    /// `MEM_DECOMMIT`.
    const DECOMMIT: u32 = 0x4000;
    /// `MEM_RELEASE`.
    const RELEASE: u32 = 0x8000;
    let [place, bytes, how, _] = call.first;
    match low_half(how) {
        RELEASE if bytes == 0 => release(cx, me, place)?,
        DECOMMIT => decommit(cx, me, place, bytes)?,
        _ => return Err(INVALID.into()),
    }
    compared(cx, me)
}
/// "This must be the base address returned by the VirtualAlloc", down to its page.
fn begins_at(its: VaRange, page: UserVa) -> Result<(), NtStatus> {
    let is_it = its.start == page || wrong!(ARegionGoesFromItsMiddle);
    is_it
        .then_some(())
        .ok_or(NtStatus::STATUS_FREE_VM_NOT_AT_BASE)
}
/// Nothing changes where nobody may touch anything. Otherwise a program could open such a page, and find zeros in it.
fn may_change(region: Region) -> Result<(), NtStatus> {
    let is_nobodys = region.kind == Kind::Nobody && !wrong!(NobodysPagesCanBeOpened);
    if is_nobodys {
        Err(NtStatus::STATUS_ACCESS_DENIED)
    } else {
        Ok(())
    }
}
/// What lies there came from a file, whenever that was.
fn is_a_file(region: Region) -> bool {
    matches!(region.kind, Kind::File | Kind::LateFile)
}
/// What a thread has goes with the thread, and the clock stays. Nobody has asked Windows what a program can take away of them.
fn is_no_threads(region: Region) -> Result<(), Early> {
    match region.kind {
        Kind::Own | Kind::File | Kind::LateFile | Kind::Nobody => Ok(()),
        Kind::Clock if wrong!(TheClockGoes) => Ok(()),
        Kind::Thread | Kind::Clock => Err(Early::Unwritten),
    }
}
#[inline(never)]
fn release<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, place: u64) -> Result<(), Early> {
    let page = pages_of(place, 1).ok_or(INVALID)?;
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (its, region) = regions.with(at, |its, _| its.with_all(page))?;
        begins_at(its, page.start)?;
        may_change(region)?;
        if is_a_file(region) {
            return Err(NtStatus::STATUS_UNABLE_TO_FREE_VM.into());
        }
        if let Err(why) = is_no_threads(region) {
            return Ok(Err(why));
        }
        Ok(Ok(goes((all, regions), at, me, its)?))
    });
    done.map_err(|why: Why| Early::from(why))?.map(drop)
}
/// Memory for a library that comes late, or for a new program's own file: how many bytes, where, or 0, and [which of the two](WhoseImage). It counts like any other region of the program's, and it's one. The
/// program's own stays as long as the program does.
pub(crate) fn take_image<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [bytes, place, whose, _] = call.first;
    let kind = match WhoseImage::from_raw(whose).ok_or(INVALID)? {
        WhoseImage::ThePrograms if !wrong!(TheProgramsOwnImageCanGo) => Kind::File,
        WhoseImage::ThePrograms | WhoseImage::ALibrarys => Kind::LateFile,
    };
    let new = (kind, Begins::WithPages);
    let regions = &me.process.regions;
    let start = reserve(cx, regions, (place, bytes), new, OF_A_FILE)?;
    compared(cx, me)?;
    cx.regs().gives([start.get(), 0]);
    Ok(())
}
/// Such a library goes: the first byte of what [`take_image`] has given. All of it goes at once, or nothing.
pub(crate) fn free_image<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [place, ..] = call.first;
    let page = pages_of(place, 1).ok_or(INVALID)?;
    let regions = &me.process.regions;
    let (at, user) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, user, |all, at| {
        let (its, region) = regions.with(at, |its, _| its.with_all(page))?;
        if region.kind != Kind::LateFile && !wrong!(AnyImageCanGo) {
            return Err(NtStatus::STATUS_UNABLE_TO_FREE_VM.into());
        }
        if its.start.get() != place {
            return Err(NtStatus::STATUS_FREE_VM_NOT_AT_BASE.into());
        }
        if wrong!(ALateLibraryStays) {
            return Ok(None);
        }
        Ok(goes((all, regions), at, user, its)?)
    });
    done.map_err(|why: Why| Early::from(why)).map(drop)?;
    compared(cx, me)
}
#[inline(never)]
fn decommit<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    place: u64,
    bytes: u64,
) -> Result<(), Early> {
    let first = pages_of(place, 1).ok_or(INVALID)?;
    let pages = if bytes == 0 {
        None
    } else {
        Some(pages_of(place, bytes).ok_or(INVALID)?)
    };
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (its, region) = regions.with(at, |its, _| its.with_all(first))?;
        may_change(region)?;
        let pages = match pages {
            Some(pages) => pages,
            None => {
                begins_at(its, first.start)?;
                its
            }
        };
        if pages.end() > its.end() {
            return Err(NtStatus::STATUS_UNABLE_TO_FREE_VM.into());
        }
        if is_a_file(region) {
            // Nobody has asked Windows.
            return Ok(Err(Early::Unwritten));
        }
        if let Err(why) = is_no_threads(region) {
            return Ok(Err(why));
        }
        let mark = region.colour.mark(Protection::NOTHING);
        all.map(at, me, pages, only_addresses(mark))?;
        Ok(Ok(()))
    });
    done.map_err(|why: Why| Early::from(why))?
}

/// `VirtualProtect`: where, how many bytes, the new protection, and where the old one goes.
///
/// If these pages can't have it, none has changed, and the old one is "nothing", as on Windows (`memory_pages.json`). If the question makes no
/// sense, nobody writes anything there.
///
/// The place for the old one is looked at before anything changes. If these are the pages that change, it may be gone afterwards. Then the call has
/// worked, and nobody hears the old one. If it's a guard page by then, the guard is used up.
pub(crate) fn protect<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [pages_from, bytes, its, place] = call.first;
    let to = door::probe_writable(cx, place, size_of::<u32>())?;
    let its = Protection::asked(low_half(its));
    if its == Err(BadProtection::Unknown) {
        return Err(NtStatus::STATUS_INVALID_PAGE_PROTECTION.into());
    }
    if bytes == 0 {
        return Err(INVALID.into());
    }
    let done = match (its, pages_of(pages_from, bytes)) {
        (Ok(its), Some(pages)) => protect_pages(cx, me, pages, its),
        (Err(_), _) => Err(NtStatus::STATUS_INVALID_PAGE_PROTECTION.into()),
        (Ok(_), None) => Err(NtStatus::STATUS_CONFLICTING_ADDRESSES.into()),
    };
    let (old, done) = match done {
        Ok(old) => (old, compared(cx, me)),
        Err(Early::Refused(why)) => (Protection::NOTHING, Err(why.into())),
        Err(why) => return Err(why),
    };
    let mut to = Transfer::new(&cx.space, to);
    let old = old.as_u32();
    let told = sent(old, |from| to.put(&mut cx.at, &cx.me, from));
    match told {
        Ok(()) => {}
        Err(AccessError::Fault { .. }) if !wrong!(AnAnswerHasToArrive) => {
            match door::probe_writable(cx, place, size_of::<u32>()) {
                Ok(_) | Err(Early::Refused(_)) => {}
                Err(why) => return Err(why),
            }
        }
        Err(why) => return Err(door::not_copied(cx, why)),
    }
    done
}
#[inline(never)]
fn protect_pages<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    pages: VaRange,
    its: Protection,
) -> Result<Protection, Early> {
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (_, region) = regions.with(at, |its, _| its.with_all(pages))?;
        may_change(region)?;
        if region.kind == Kind::Clock {
            // Nobody has asked Windows.
            return Ok(Err(Early::Unwritten));
        }
        if !is_for_own(its) {
            return match region.kind {
                Kind::File | Kind::LateFile => Ok(Err(Early::Unwritten)),
                Kind::Own | Kind::Thread | Kind::Nobody | Kind::Clock => {
                    Err(NtStatus::STATUS_INVALID_PAGE_PROTECTION.into())
                }
            };
        }
        let (mut old, mut has_gap) = (None, false);
        all.each_in(at, me, pages, |_, _, part| {
            old.get_or_insert(protection(part.mark));
            has_gap |= part.shows == Shows::Nothing;
            Ok(ControlFlow::Continue(()))
        })?;
        let old = old.filter(|_| !has_gap || wrong!(AGapIsNoticedLate));
        let old = old.ok_or(NtStatus::STATUS_NOT_COMMITTED)?;
        allow(all, at, me, pages, its)?;
        if has_gap {
            return Err(NtStatus::STATUS_NOT_COMMITTED.into());
        }
        Ok(Ok(old))
    });
    done.map_err(|why: Why| Early::from(why))?
}

record! {
    /// `MEMORY_BASIC_INFORMATION`, as it goes into the program's memory.
    ///
    /// Bare: [`MemoryInformation`] says what they are.
    struct Told {
        base: u64,
        region: u64,
        made_with: u64,
        len: u64,
        state: u32,
        protection: u32,
        kind: u32,
        nothing: u32,
    }
}
const _: () = {
    laid_out(size_of::<Told>() == size_of::<MemoryInformation>());
    laid_out(offset_of!(Told, made_with) == offset_of!(MemoryInformation, made_with));
    laid_out(offset_of!(Told, len) == offset_of!(MemoryInformation, len));
    laid_out(offset_of!(Told, state) == offset_of!(MemoryInformation, state));
    laid_out(offset_of!(Told, protection) == offset_of!(MemoryInformation, protection));
    laid_out(offset_of!(Told, kind) == offset_of!(MemoryInformation, kind));
};
/// `VirtualQuery`: a page, and as many behind it as are like it.
pub(crate) fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [place, to, ..] = call.first;
    let page = pages_of(place, 1).ok_or(INVALID)?.start;
    let told = look(cx, me, page)?;
    let to = door::probe_writable(cx, to, size_of::<Told>())?;
    let mut to = Transfer::new(&cx.space, to);
    let done = sent(told, |from| to.put(&mut cx.at, &cx.me, from));
    done.map_err(|why| door::not_copied(cx, why))
}
#[inline(never)]
fn look<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, page: UserVa) -> Result<Told, Early> {
    use MemoryInformation as Is;
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (region, next) = regions.with(at, |its, _| {
            let next = its.0.starting_at(&page).map(|(start, _)| start.get());
            (its.of(page), next)
        });
        let mut told = Told {
            base: page.get(),
            region: 0,
            made_with: 0,
            len: 0,
            state: Is::FREE,
            protection: Protection::NOTHING.as_u32(),
            kind: 0,
            nothing: 0,
        };
        let from_here = |end: u64| end.saturating_sub(page.get());
        let Some((whole, region)) = region else {
            told.len = from_here(next.unwrap_or(END));
            return Ok(told);
        };
        told.region = whole.start.get();
        told.made_with = region.made_with.as_u32().into();
        told.kind = match region.kind {
            Kind::File => Is::IMAGE,
            Kind::LateFile if !wrong!(ALateLibraryIsOwnMemory) => Is::IMAGE,
            Kind::Own | Kind::LateFile | Kind::Thread | Kind::Nobody | Kind::Clock => Is::PRIVATE,
        };
        let behind = page.get().saturating_sub(whole.start.get()) >> PAGE.ilog2();
        let pages = Pages(region.pages.0.saturating_sub(index(behind)));
        let (mut first, mut end) = (None, page.get());
        all.each_in(at, me, VaRange { start: page, pages }, |_, _, part| {
            let its = (part.shows == Shows::Nothing, protection(part.mark));
            if *first.get_or_insert(its) != its {
                return Ok(ControlFlow::Break(()));
            }
            end = part.range.end();
            Ok(ControlFlow::Continue(()))
        })?;
        told.len = from_here(end);
        (told.state, told.protection) = match first {
            Some((false, its)) => (Is::COMMITTED, its.as_u32()),
            Some((true, _)) | None => (Is::RESERVED, 0),
        };
        Ok(told)
    });
    done.map_err(|why: Why| why.into())
}

/// Why a program's instruction couldn't have a page.
pub(crate) enum Touched {
    /// It was a guard, and now it's a page like others.
    AGuard,
    /// Another thread has changed it since. It may go on.
    ItMayNow,
    /// It may not.
    Never,
}
/// Looks at a page that somebody couldn't touch. Of two threads that touch a guard page, one finds the guard.
pub(crate) fn touched<S: Sys>(
    cx: &mut Cx<'_, S>,
    va: UserVa,
    access: Access,
) -> Result<Touched, MapError> {
    let Some(page) = pages_of(va.get(), 1) else {
        return Ok(Touched::Never);
    };
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space.change(at, me, |all, at| {
        let part = all.first_in(at, me, page);
        let Some(part) = part.filter(|part| part.shows != Shows::Nothing) else {
            return Ok(Touched::Never);
        };
        let mut its = protection(part.mark);
        if its.is_guard {
            its.is_guard = wrong!(AGuardStays);
            allow(all, at, me, page, its)?;
            return Ok(Touched::AGuard);
        }
        let may = part.rights.is_some_and(|its| match access {
            Access::Read => true,
            Access::Write => its.write,
            Access::Execute => its.execute,
        });
        Ok(if may && !wrong!(ALateFaultIsATouch) {
            Touched::ItMayNow
        } else {
            Touched::Never
        })
    })
}

/// The first of these pages where nothing may be written without more ado. It only looks at what is mapped. If there is a lot of that, others have a
/// turn in between.
pub(crate) fn first_without_room<S: Sys>(
    cx: &mut Cx<'_, S>,
    pages: VaRange,
) -> Result<Option<UserVa>, MapError> {
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space.change(at, me, |all, at| {
        let mut next = pages.start.get();
        all.each_in(at, me, pages, |_, _, part| {
            let may = part.shows != Shows::Nothing && part.rights.is_some_and(|its| its.write);
            let follows = part.range.start.get() == next || wrong!(AGapHasRoom);
            if !may || !follows {
                return Ok(ControlFlow::Break(()));
            }
            next = part.range.end();
            Ok(ControlFlow::Continue(()))
        })?;
        Ok((next < pages.end()).then(|| UserVa::new(next)).flatten())
    })
}

/// Both lists have the same addresses, and no mapping has pages of two regions.
#[cfg(not(carrick_planted))]
pub(crate) fn compared<S: Sys>(_: &mut Cx<'_, S>, _: &NtThread<S>) -> Result<(), Early> {
    Ok(())
}
#[cfg(carrick_planted)]
#[inline(never)]
pub(crate) fn compared<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<(), Early> {
    let regions = &me.process.regions;
    let (at, me) = (&mut cx.at, &cx.me);
    let done = cx.space.change(at, me, |all, at| {
        let (mut mapped, mut next) = (0usize, UserVa::new(0));
        while let Some(from) = next {
            let pages = Pages(index((UserVa::END - from.get()) / PAGE as u64));
            let Some(part) = all.first_in(at, me, VaRange { start: from, pages }) else {
                break;
            };
            let whole = regions.with(at, |its, _| its.of(part.range.start));
            let is_in = whole.is_some_and(|(its, _)| part.range.end() <= its.end());
            check(is_in, "a mapping isn't in one region");
            mapped = mapped.saturating_add(part.range.pages.0);
            next = UserVa::new(part.range.end())
        }
        let (mut taken, mut next) = (0usize, UserVa::new(0));
        while let Some(from) = next {
            let region = regions.with(at, |its, _| {
                its.0
                    .starting_at(&from)
                    .map(|(start, its)| (*start, its.region.pages))
            });
            let Some((start, pages)) = region else { break };
            taken = taken.saturating_add(pages.0);
            next = UserVa::new(VaRange { start, pages }.end())
        }
        check(
            mapped == taken,
            "a region has addresses that nobody has mapped",
        );
        Ok(())
    });
    done.map_err(|why: Why| why.into())
}

#[cfg(test)]
mod tests;

//! How a thread comes, and how it goes.
//!
//! The kernel gives a new thread its memory, and puts all that it has to know into its registers. It knows nothing of the block that a thread
//! has for Windows' programs: our `ntdll` fills it, as the thread's first step.
//!
//! **Nobody knows of a thread that never comes.** Everything that can fail comes first. Then, in one hold of the process's list of handles, the
//! thread is there and has its handle. The handle and the thread's number go back in registers, so nothing can fail after that.
use crate::{
    budget::{Amount, Budget, NoRecord},
    door::{Early, not_copied, probe_writable},
    life::ThreadLife,
    memory::{self, Kept, Kind, New},
    mutexes::Itself,
    nt::{Nt, NtThread},
    objects::{Allows, Object, Right, Room},
    regs::{AskedRegs, Call, NtRegs},
    stops::Starts,
    waits::{Came, Code, Limit, Waitable, waits},
};
use carrick_arch::{Arch, Pages, UserVa, VaRange};
use carrick_kernel::{Cx, ThreadRole};
use carrick_mem::{Map, MapError, Ref, Row, Sys, Transfer, Vacant, as_dyn};
use carrick_nt_abi::{NtHandle, NtStatus, PageKind, Protection, ThreadSlots, ThreadTimes};
use carrick_nt_user::ThreadPriority;
use carrick_sync::{
    At, ChangeL, Current, Killed, Law, Level, Locked, MayWaitForever, ObjectL, Top,
};
use carrick_wire::{End, How, InARow, bytes_of, check, index, low_half, must, stop, wrong};

/// Which thread of this kernel it is. A program sees four times that, as on Windows, where each is a multiple of 4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ThreadNr(u32);
impl ThreadNr {
    pub(crate) const FIRST: ThreadNr = ThreadNr(1);
    const LAST: ThreadNr = ThreadNr((1 << 30) - 1);
    /// The other way round. `None` if no thread or program can have it.
    ///
    /// Bare: as a program says it.
    pub(crate) fn of(id: u32) -> Option<ThreadNr> {
        (id != 0 && id.is_multiple_of(4)).then_some(ThreadNr(id >> 2))
    }
    /// Bare: as a program sees it. It's never 0.
    pub const fn id(self) -> u32 {
        self.0 << 2
    }
}
impl InARow for ThreadNr {
    fn after(self) -> Option<ThreadNr> {
        (self < ThreadNr::LAST).then(|| ThreadNr(self.0.saturating_add(1)))
    }
}
type NumberRoom<S> = Vacant<ThreadNr, (), S, Row<ThreadNr>>;
/// Which numbers have a thread. A number that has just become free is given out as late as possible.
pub(crate) struct Numbers<S: Sys> {
    taken: Map<ThreadNr, (), S, Row<ThreadNr>>,
    next: ThreadNr,
}
impl<S: Sys> Law for Numbers<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Numbers<S> {
    pub(crate) fn none() -> Self {
        Numbers {
            taken: Map::default(),
            next: ThreadNr::FIRST,
        }
    }
    /// `None` if all of them have a thread.
    pub(crate) fn take(&mut self, room: NumberRoom<S>) -> Option<ThreadNr> {
        let free = self.taken.lowest_free(self.next);
        let its = free.or_else(|| self.taken.lowest_free(ThreadNr::FIRST))?;
        let before = self.taken.insert(room, its, ());
        check(before.is_none(), "two threads have the same number");
        self.next = its.after().unwrap_or(ThreadNr::FIRST);
        Some(its)
    }
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.taken.up_to(&ThreadNr::LAST).is_none()
    }
    /// Whether somebody has it, for a mistake that tells.
    ///
    /// Bare: a number, as a program says it.
    pub(crate) fn has(&self, number: u32) -> bool {
        ThreadNr::of(number).is_some_and(|its| self.taken.get(&its).is_some())
    }
    /// Its memory goes after the hold.
    #[must_use = "it's dropped after the hold"]
    pub(crate) fn back(&mut self, number: ThreadNr) -> Option<NumberRoom<S>> {
        self.taken.take(&number).map(|(room, ())| room)
    }
}
/// The code of a program that is ending, once all its threads but one have gone. The first one that somebody says is right, and stays.
///
/// Only the last thread sets it, asks for it or could still make a thread. So nobody can come in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ending(pub(crate) Option<NtStatus>);
impl Law for Ending {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl Ending {
    pub(crate) const NOT_YET: Ending = Ending(None);
    /// Whether this is the first one, and which code counts.
    pub(crate) fn begins(&mut self, code: NtStatus) -> (bool, NtStatus) {
        let is_first = self.0.is_none();
        if wrong!(TheLastCodeCounts) {
            self.0 = Some(code)
        }
        (is_first, *self.0.get_or_insert(code))
    }
}
/// So many of a program's threads can still run something of it. Only one of them can count another one in, so nobody comes after the last has gone.
///
/// Bare: a count of threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Busy(u64);
impl Law for Busy {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl Busy {
    pub(crate) const FIRST: Busy = Busy(1);
    /// Before it can run.
    fn comes(&mut self) {
        self.0 = self.0.saturating_add(1)
    }
    /// Whether it was the last. A program that says it too often hears that once only, and harms nobody else.
    fn goes(&mut self) -> bool {
        let is_last = self.0 == 1;
        self.0 = self.0.saturating_sub(1);
        is_last
    }
}
impl<S: Sys> Nt<S> {
    /// The object of a thread that isn't there yet.
    pub(crate) fn new_thread<H: MayWaitForever>(
        &'static self,
        at: &mut At<'_, H>,
        starts: Starts,
        program: &Ref<Waitable<S>>,
        among: &Ref<Budget<S>>,
    ) -> Result<(Ref<Waitable<S>>, ThreadNr), NoRecord> {
        let taken = Budget::takes(
            among,
            if wrong!(AThreadCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            },
        )?;
        let (number, share) = self.new_number(at)?;
        let its = Waitable::thread(number, share, starts, program.clone(), taken);
        let object = Ref::new(at, &self.waitables, its)?;
        Ok((object, number))
    }
}

/// Where a new thread begins, and what is in its registers.
#[derive(Clone, Copy, Debug)]
pub struct Begins {
    pub pc: UserVa,
    pub sp: UserVa,
    /// Bare: whatever its maker wants to tell it.
    pub words: [u64; 2],
    pub number: ThreadNr,
    /// Its own block, right behind its stack. The thread pointer has this too.
    pub block: UserVa,
    /// The lowest address of its stack.
    pub lowest: UserVa,
}

/// The memory of one thread, from the lowest page on: pages that nobody may touch, the stack, and its block.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ItsMemory {
    guard: VaRange,
    stack: VaRange,
    block: VaRange,
}
const _: () = check(
    ItsMemory::BLOCK.bytes() >= ThreadSlots::BLOCK_LEN as u64,
    "a thread's block is too short",
);
impl ItsMemory {
    /// Each part begins at a multiple of 64 KiB, as every place on Windows does ("allocation granularity").
    const STEP: Pages = memory::STEP;
    /// Whoever runs over the end of the stack ends there.
    const GUARD: Pages = Self::STEP;
    /// All that `ThreadSlots` counts.
    const BLOCK: Pages = Pages(5);
    /// Bare: a count of bytes, as the program has said it. `None` if no stack can have it.
    fn stack_of(bytes: u64) -> Option<Pages> {
        const PAGE: u64 = Pages(1).bytes();
        let is_whole = bytes != 0 && bytes.is_multiple_of(Self::STEP.bytes());
        is_whole.then(|| Pages(index(bytes / PAGE)))
    }
    /// All pages for this stack.
    fn with_room(stack: Pages) -> Pages {
        let more = [Self::GUARD, Self::BLOCK].map(|its| its.0);
        Pages(more.into_iter().fold(stack.0, usize::saturating_add))
    }
    /// From the first of `all` on, which is at a multiple.
    fn within(all: VaRange, stack: Pages) -> Option<ItsMemory> {
        let part = |from, pages| {
            let start = UserVa::new(from)?;
            Some(VaRange { start, pages })
        };
        let guard = part(all.start.get(), Self::GUARD)?;
        let stack = part(guard.end(), stack)?;
        let block = part(stack.end(), Self::BLOCK)?;
        (block.end() <= all.end()).then_some(ItsMemory {
            guard,
            stack,
            block,
        })
    }
    /// Room at the highest place that has enough. Each part is a region of its own: so a program that asks where its stack begins hears the lowest
    /// address that it may use.
    fn new<S: Sys>(
        cx: &mut Cx<'_, S>,
        regions: &Kept<S>,
        stack: Pages,
    ) -> Result<ItsMemory, Early> {
        let room = |at: &mut At<'_, Top>| memory::Room::new(at, regions);
        let first = room(&mut cx.at)?;
        let second = room(&mut cx.at)?;
        let third = room(&mut cx.at)?;
        let (at, me) = (&mut cx.at, &cx.me);
        let done = cx.space.change(at, me, |all, at| {
            let there = memory::anywhere(all, at, me, Self::with_room(stack));
            let its = there.and_then(|there| ItsMemory::within(there, stack));
            let its = its.ok_or(MapError::NoMemory)?;
            let write = Protection::of(PageKind::Write);
            let mut next = |room, pages, made_with| {
                let new = New {
                    at: pages,
                    kind: Kind::Thread,
                    made_with,
                    has_pages: true,
                };
                memory::comes((all, regions), at, me, room, new).inspect_err(|_| {
                    // Those that came first go again.
                    let (Ok(()) | Err(_)) = its.leaves((all, regions), at, me);
                })
            };
            next(first, its.guard, Protection::NOTHING)?;
            next(second, its.stack, write)?;
            next(third, its.block, write)?;
            Ok(its)
        });
        done.map_err(|why| match why {
            MapError::Killed(_) => Early::Dying,
            MapError::NoMemory | MapError::Refused => NtStatus::STATUS_NO_MEMORY.into(),
        })
    }
    /// The memory of the three entries goes here too: nobody waits for that.
    fn leaves<S: Sys>(
        self,
        (all, regions): memory::In<'_, '_, S>,
        at: &mut At<'_, ChangeL>,
        me: &Current<'_, S>,
    ) -> Result<(), MapError> {
        for one in [self.guard, self.stack, self.block] {
            memory::goes((all, regions), at, me, one)?;
        }
        Ok(())
    }
    /// Nobody uses it any more.
    fn goes<S: Sys>(self, cx: &mut Cx<'_, S>, regions: &Kept<S>) {
        let (at, me) = (&mut cx.at, &cx.me);
        if wrong!(AStackStays) {
            return;
        }
        // After a kill it stays until the process ends.
        let (Ok(()) | Err(_)) = cx
            .space
            .change(at, me, |all, at| self.leaves((all, regions), at, me));
    }
}

/// A new thread: where it begins, two words for it, and how long its stack is. Its maker gets a handle and the number.
pub(crate) fn make<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    starts: Starts,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    // On Windows nobody comes any more either (`last_words-makes.json`).
    let Ending(ending) = me.process.ending(&mut cx.at);
    if ending.is_some() && !wrong!(AThreadComesAtTheEnd) {
        return Err(NtStatus::STATUS_PROCESS_IS_TERMINATING.into());
    }
    let [pc, first, second, stack] = call.first;
    let pc = UserVa::new(pc).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let stack = ItsMemory::stack_of(stack).ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    let regions = &me.process.regions;
    let memory = ItsMemory::new(cx, regions, stack)?;
    let made = comes(cx, me, (pc, [first, second]), memory, starts);
    let (handle, number) = made.inspect_err(|_| {
        if !wrong!(AFailedThreadKeepsItsStack) {
            memory.goes(cx, regions)
        }
    })?;
    memory::compared(cx, me)?;
    cx.regs().gives([handle.as_u64(), number.id().into()]);
    Ok(())
}
#[inline(never)]
fn comes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (pc, words): (UserVa, [u64; 2]),
    memory: ItsMemory,
    starts: Starts,
) -> Result<(NtHandle, ThreadNr), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let kind = me.process.kind;
    let among = &me.process.session.records;
    let room = Room::new(&mut cx.at, among)?;
    let (object, number) = kind.new_thread(&mut cx.at, starts, &me.process.object, among)?;
    let role = NtThread {
        process: me.process.clone(),
        object: object.clone(),
        number,
        memory: Some(memory),
        #[cfg(carrick_planted)]
        maker: Some(me.object.clone()),
    };
    let role = Ref::new(&mut cx.at, &kind.threads, role)?;
    let block = memory.block.start;
    let begins = Begins {
        pc,
        sp: <S::A as Arch>::Regs::first_sp(block),
        words,
        number,
        block,
        lowest: memory.stack.start,
    };
    let ready = cx.sibling(as_dyn!(role, dyn ThreadRole<S>), |regs, extra| {
        if wrong!(ANewThreadIsACopy) {
            #[cfg(carrick_planted)]
            regs.moves(begins);
            <S::A as Arch>::Regs::begins_with(extra, block);
            return;
        }
        *extra = Default::default();
        *regs = NtRegs::thread_begins(begins);
        <S::A as Arch>::Regs::begins_with(extra, block)
    });
    let ready = ready?;
    #[cfg(carrick_planted)]
    if words == [late::NO_MEMORY; 2] {
        return Err(carrick_mem::TakeError::NoMemory.into());
    }
    #[cfg(carrick_planted)]
    let free = late::stays(cx, me, words);
    let its = &me.process.handles;
    let kernel = cx.kernel();
    let done = its.with(&mut cx.at, |all, at| {
        let free = all.free()?;
        #[cfg(carrick_planted)]
        if wrong!(AHandleForNobody) {
            let handle = all.put(room, free, Object::Thread(object, Allows::ALL));
            let thread = ready.commit(at, |_| Ok::<_, Killed>(()));
            thread.map(drop).map_err(|_: Killed| Early::Dying)?;
            return Ok((handle, number));
        }
        // It counts before it has begun, also if it never does. Whoever makes it is busy too, so that one can't be the last meanwhile.
        if starts == Starts::AtOnce || !wrong!(WhoeverHasNotBegunIsForgotten) {
            (me.process.busy).with(at, |its, _| its.comes())
        }
        // It fails only if this process is ending.
        let thread = ready.commit(at, |_| Ok::<_, Killed>(()));
        let thread = thread.map_err(|_: Killed| Early::Dying)?;
        let itself = object.itself()?;
        itself.stops.runs(at, &thread);
        let life = ThreadLife::of(kernel, thread);
        itself.life.with(at, |its, _| *its = life);
        Ok((
            all.put(room, free, Object::Thread(object, Allows::ALL)),
            number,
        ))
    });
    #[cfg(carrick_planted)]
    if let Some(free) = free {
        late::left_nothing(cx, me, free, done.is_err())
    }
    done
}

/// A maker that is ended when its thread has everything and isn't there yet, or that has no memory for the last bit of it. No program can make
/// that happen, so in these builds one can ask for it.
#[cfg(carrick_planted)]
pub mod late {
    use super::*;
    use crate::{door, objects::Slot, waits};
    use carrick_mem::Transfer;
    use carrick_wire::sent;

    /// Bare: if a new thread's second word is this, its maker stays where it is until its process ends.
    pub const MAKER: u64 = 0x6d61_6b65_725f_6c61;

    /// Bare: if both words are this, there's no memory left just before the thread would come.
    pub const NO_MEMORY: u64 = 0x6e6f_5f6d_656d_6f72;

    /// Bare: if the third word of `EndsOthers` is this, the caller stays where it is until another one ends it, and only then wants to be alone.
    pub const SECOND: u64 = 0x7365_636f_6e64_5f31;

    /// Bare: the same, but then it ends the process with the code in its first word.
    pub const ENDS: u64 = 0x656e_6473_5f69_7421;

    /// It writes something to the address in the first word, so whoever ends the process can wait until the maker is here. Gives back the
    /// handle that is free.
    pub(super) fn stays<S: Sys>(
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        [here, asks]: [u64; 2],
    ) -> Option<Slot>
    where
        <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
    {
        if asks != MAKER {
            return None;
        }
        until_it_is_ended(cx, me, here);
        free(cx, me)
    }
    fn until_it_is_ended<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, here: u64)
    where
        <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
    {
        let here = must(door::range(here, size_of::<u64>()), "a place for the word");
        let mut to = Transfer::new(&cx.space, here);
        let written = sent(1u64, |from| to.put(&mut cx.at, &cx.me, from));
        check(written.is_ok(), "nobody can hear that this thread is here");
        let ended = waits::waits(cx, me.itself(), &[], waits::Limit::Never);
        check(
            ended.is_err(),
            "the thread goes on, and nobody has ended it",
        )
    }
    /// Another thread wants to be alone meanwhile, and waits for this one. So the order is always the same.
    pub(super) fn is_second<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call)
    where
        <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
    {
        let [code, here, asks, _] = call.first;
        if ![SECOND, ENDS].contains(&asks) {
            return;
        }
        until_it_is_ended(cx, me, here);
        if asks == ENDS {
            let (how, code) = (How::Exited, low_half(code));
            cx.end_process(End { how, code })
        }
    }
    fn free<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Option<Slot> {
        me.process
            .handles
            .with(&mut cx.at, |all, _| all.free().ok())
    }
    pub(super) fn left_nothing<S: Sys>(
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        before: Slot,
        refused: bool,
    ) {
        check(refused, "a thread came to a process that has ended");
        check(
            free(cx, me) == Some(before),
            "a handle for a thread that never was",
        );
    }
}

/// `ExitThread`: a code, and the process ends with it if this was the last thread (`last_one.json`). A program that is ending has its code already. The thread's
/// memory goes while it's still there, so whoever hears of its end finds that gone. That it has ended, only [`ending`](ThreadRole::ending) says.
pub(crate) fn end<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Early
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [its, ..] = call.first;
    let its = low_half(its);
    let mut code = its;
    if wrong!(TheLastThreadsCodeIsLost) {
        code = 0
    }
    (me.object).will_end(&mut cx.at, NtStatus::from_raw(its));
    if let Ending(Some(its)) = me.process.ending(&mut cx.at)
        && !wrong!(TheLastOneLeaves)
    {
        code = its.as_u32()
    }
    #[cfg(carrick_planted)]
    if wrong!(AnEndIsToldTooEarly)
        && let Some(maker) = &me.maker
    {
        me.object
            .has_ended(&mut cx.at, crate::mutexes::OwnsNothing::UNSEEN);
        // Its maker hears that and ends, and only then does this one.
        let maker = core::slice::from_ref(maker);
        let (Ok(_) | Err(_)) =
            crate::waits::waits(cx, me.itself(), maker, crate::waits::Limit::Never);
    }
    if let Some(memory) = me.memory {
        memory.goes(cx, &me.process.regions)
    }
    let how = How::Exited;
    cx.end_thread(End { how, code });
    Early::Dying
}
/// This thread runs nothing of the program's any more, and hears whether it's the last one. If two say so at once, one of them is the later one.
pub(crate) fn has_done<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let is_last = me.process.busy.with(&mut cx.at, |its, _| its.goes());
    let is_last = is_last && !wrong!(NobodyIsTheLast);
    cx.regs().gives([is_last.into(), 0])
}
/// `ExitProcess`, before the program's file hears of it. All other threads have gone when this comes back, and whoever waits for one of them hears
/// that. The caller says the program's code, and gets back whether it's the first one to do so, and the code that counts.
///
/// **Who waits for whom.** The caller waits until the others have left the process, and nothing else. The core has told each of them that it has
/// to go. That ends every wait of theirs, also the one of a suspended thread, and of one that waits for the caller itself. So none of them needs
/// anything from the caller, and there is no circle.
/// - One case never ends by itself: another thread has suspended the caller. That thread is ended here, the caller stands still on its way back to
///   its program, and nobody is left who could let it go on. Only an end from outside helps then.
/// - If two want this at once, the first one stays, and the second is one of the others. It hears that here, and never comes back to its program.
/// - If somebody ends the process meanwhile, the caller has to go too, and that end counts.
/// - The core would let new threads in again afterwards. Nobody makes one, because [`make`] sees that the program is ending.
pub(crate) fn end_others<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    if wrong!(TheOthersGoOn) {
        return Ok(());
    }
    #[cfg(carrick_planted)]
    late::is_second(cx, me, call);
    let alone = match cx.narrow() {
        Ok(alone) => alone,
        Err(_) => {
            if wrong!(TheSecondOneEndsItToo) {
                let code = low_half(call.first[0]);
                let how = How::Exited;
                cx.end_process(End { how, code })
            }
            return Err(Early::Dying);
        }
    };
    cx.reopen(alone);
    let [code, ..] = call.first;
    let code = NtStatus::from_raw(low_half(code));
    let its = &me.process.ending;
    let (is_first, code) = its.with(&mut cx.at, |its, _| its.begins(code));
    cx.regs().gives([is_first.into(), code.as_u32().into()]);
    Ok(())
}
/// What a thread has ended with.
///
/// If the program is ending and nobody knows its code yet, the thread that asks is one of those that have to go. The core tells only a few at
/// once, so this one may not have heard. Then there is no answer for it, and it waits here until it hears. Whoever leaves tells the next few, so
/// it will, and it has nothing that they wait for. The one that stays never comes here so early: it sets the code before it goes back to its
/// program.
pub(crate) fn code_of<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Itself<S>,
    its: &Waitable<S>,
    ending: &Locked<Ending, ObjectL, S>,
) -> Result<NtStatus, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    match its.code(&mut cx.at) {
        // "STILL_ACTIVE" is the same number.
        Code::Runs => return Ok(NtStatus::STATUS_PENDING),
        Code::Its(code) => return Ok(code),
        Code::ItsProgram => {}
    }
    let Ending(code) = ending.with(&mut cx.at, |its, _| *its);
    match code {
        Some(_) if wrong!(AnEndedThreadHasNoCode) => Ok(NtStatus::STATUS_UNSUCCESSFUL),
        Some(code) => Ok(code),
        None if wrong!(WhoAsksTooEarlyHearsAnError) => Ok(NtStatus::STATUS_UNSUCCESSFUL),
        None => match waits(cx, mine, &[], Limit::Never) {
            Err(why) => Err(why),
            Ok(Came::Object(_) | Came::Left(_) | Came::TimeOver) => {
                stop("a wait for nothing has ended")
            }
        },
    }
}
/// The same for a thread of another program. If that one takes its code from its program, it's on its way out with it. Whoever asks waits until
/// the program is over, which needs nothing from here.
fn code_elsewhere<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Itself<S>,
    its: &Waitable<S>,
    program: &Ref<Waitable<S>>,
) -> Result<NtStatus, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    match its.code(&mut cx.at) {
        Code::Runs => return Ok(NtStatus::STATUS_PENDING),
        Code::Its(code) => return Ok(code),
        Code::ItsProgram if wrong!(AThreadElsewhereRunsOn) => return Ok(NtStatus::STATUS_PENDING),
        Code::ItsProgram => {}
    }
    waits(cx, mine, core::slice::from_ref(program), Limit::Never)?;
    let code = program.program_code(&mut cx.at);
    Ok(must(code, "a program is over and has no code"))
}
/// `GetExitCodeThread`, and the thread's number.
pub(crate) fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let number = its.number()?;
    let program = its.program()?;
    let is_ours = program.process_number()? == me.process.number;
    let code = if is_ours {
        code_of(cx, me.itself(), &its, &me.process.ending)?
    } else {
        code_elsewhere(cx, me.itself(), &its, program)?
    };
    let more = [code.as_u32(), number.id()];
    cx.regs().gives(more.map(u64::from));
    Ok(())
}
#[cfg(test)]
mod tests;
/// `GetThreadTimes` and `QueryThreadCycleTime`: when a thread began and ended, and how long it has had a CPU.
pub(crate) fn tell_times<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, to, ..] = call.first;
    let to = probe_writable(cx, to, size_of::<ThreadTimes>())?;
    let its = me.waitable(&mut cx.at, NtHandle::from_raw(handle))?;
    let mut its = its.itself()?;
    if wrong!(TheAskersThreadIsEverybodys) {
        its = me.itself()
    }
    let until_now = its.used(&mut cx.at.lend());
    let times = (its.life).with(&mut cx.at, |its, _| its.times(until_now))?;
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&times));
    done.map_err(|why| not_copied(cx, why))
}
/// `GetThreadPriority`: a handle of a thread. The answer is the number, as the program says it.
pub(crate) fn tell_priority<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let (its, may) = me.thread(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::AsksAThread)?;
    let its = (its.itself()?.urgency).with(&mut cx.at, |its, _| its.0);
    cx.regs().gives([its.number().cast_unsigned().into(), 0]);
    Ok(())
}
/// `SetThreadPriority`: a handle of a thread, and the number. **It's only remembered,** as a program's class is ([`programs`](crate::programs)).
///
/// A wrong handle is named first, and then a number that no thread can have (`node_more.json`).
pub(crate) fn set_priority<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, to, ..] = call.first;
    let to = ThreadPriority::of(low_half(to).cast_signed());
    let good = to.ok_or(NtStatus::STATUS_INVALID_PARAMETER);
    if wrong!(ThePriorityIsLookedAtFirst) {
        good?;
    }
    let (its, may) = me.thread(&mut cx.at, NtHandle::from_raw(handle))?;
    may.allows(Right::SetsAThread)?;
    let to = good?;
    let its = if wrong!(APriorityGoesToTheAsker) {
        me.itself()
    } else {
        its.itself()?
    };
    its.urgency.with(&mut cx.at, |its, _| its.0 = to);
    Ok(())
}

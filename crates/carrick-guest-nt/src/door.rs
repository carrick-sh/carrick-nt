//! What each call does. Every number that isn't here is counted and refused.
use crate::{
    about,
    budget::{Full, NoRecord},
    children, exception, files,
    going_on::Does,
    handlers, jobs,
    memory::{self, Touched},
    mutexes,
    nt::{NtThread, Writable},
    objects::{self, Right},
    pipe_names,
    pipes::{
        self,
        by_thread::{Where, is_at},
        going,
    },
    port, programs, reads,
    regs::{AskedRegs, Call, NtRegs},
    sockets,
    stops::{self, Over, Starts, Stops, Wish},
    tables, threads, timers, turns, waits, watches,
};
use carrick_arch::{Access, Arch, PAGE, Pages, UserVa, VaRange};
use carrick_kernel::{Cx, Kill, NoThread, Stream, StreamEnd};
use carrick_mem::{AccessError, MapError, NoFork, Sys, TakeError, TouchError, Transfer, UserRange};
use carrick_nt_abi::{IoStatusBlock, NtHandle, NtServiceId, NtStatus};
use carrick_sync::{Ended, Until};
use carrick_wire::{
    Count, Doing, End, How, Record, index, laid_out, low_half, must, received, record, sent, wrong,
};
use core::mem::offset_of;

/// Why a call has no result.
pub enum Early {
    Refused(NtStatus),
    /// Nobody has written this call yet, or this case of it. It's counted, and never looks as if it had worked.
    Unwritten,
    /// The thread gets no answer, because nobody will read it.
    Dying,
    /// Nor here: it has registers of its own choice now.
    Moved,
}
/// Whoever is killed while it stands in line for memory hears nothing of whether there would have been any.
impl From<TakeError> for Early {
    fn from(why: TakeError) -> Self {
        match why {
            TakeError::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
            TakeError::Killed(_) => Early::Dying,
        }
    }
}
impl From<NoThread> for Early {
    fn from(why: NoThread) -> Self {
        match why {
            NoThread::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
            NoThread::TooMany => NtStatus::STATUS_QUOTA_EXCEEDED.into(),
            NoThread::Killed(_) => Early::Dying,
        }
    }
}
impl From<NoFork> for Early {
    fn from(why: NoFork) -> Self {
        match why {
            NoFork::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
            // `CreateProcessW` says 1816 to that, as in a job that is full.
            NoFork::TooMany => NtStatus::STATUS_QUOTA_EXCEEDED.into(),
            NoFork::Killed(_) => Early::Dying,
        }
    }
}
impl From<Full> for Early {
    /// The program hears of it, and goes on.
    fn from(_: Full) -> Self {
        NtStatus::STATUS_INSUFFICIENT_RESOURCES.into()
    }
}
impl From<NoRecord> for Early {
    fn from(why: NoRecord) -> Self {
        match why {
            NoRecord::Full => Full.into(),
            NoRecord::Take(why) => why.into(),
        }
    }
}
impl From<NtStatus> for Early {
    fn from(why: NtStatus) -> Self {
        Early::Refused(why)
    }
}

pub(crate) fn enter<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let call = &cx.regs().call();
    S::is_about(Doing::Call(call.number));
    let done = match NtServiceId::from_u32(call.number) {
        Some(NtServiceId::NtTerminateProcess) => terminate_process(cx, me, call),
        Some(NtServiceId::NtWriteFile) => write_file(cx, me, call),
        Some(NtServiceId::NtReadFile) => reads::read_file(cx, me, call),
        Some(NtServiceId::TellsFile) => about::tell_file(cx, me, call),
        Some(NtServiceId::TellsVolume) => about::tell_volume(cx, me, call),
        Some(NtServiceId::GoesOn) => exception::goes_on(cx, call.first),
        Some(NtServiceId::NobodyTookIt) => Err(exception::nobody_took_it(cx, me, call.first)),
        Some(NtServiceId::NtClose) => close(cx, me, call),
        Some(NtServiceId::AddsHandler) => handlers::add(cx, me, call),
        Some(NtServiceId::RemovesHandler) => handlers::remove(cx, me, call),
        Some(NtServiceId::NextHandler) => handlers::next(cx, me, call),
        Some(NtServiceId::AddsTable) => tables::add(cx, me, call),
        Some(NtServiceId::RemovesTable) => tables::remove(cx, me, call),
        Some(NtServiceId::FindsTable) => tables::find(cx, me, call),
        Some(NtServiceId::SetsFilter) => handlers::set_filter(cx, me, call),
        Some(NtServiceId::TellsFilter) => handlers::tell_filter(cx, me),
        Some(NtServiceId::MakesThread) => threads::make(cx, me, call, Starts::AtOnce),
        Some(NtServiceId::MakesStoppedThread) => threads::make(cx, me, call, Starts::Later),
        Some(NtServiceId::StopsThread) => stops::stop(cx, me, call),
        Some(NtServiceId::LetsThreadGo) => stops::let_go(cx, me, call),
        Some(NtServiceId::TellsRegisters) => stops::registers(cx, me, call, Wish::Tell),
        Some(NtServiceId::SetsRegisters) => stops::registers(cx, me, call, Wish::Take),
        Some(NtServiceId::EndsThread) => Err(threads::end(cx, me, call)),
        Some(NtServiceId::EndsOthers) => threads::end_others(cx, me, call),
        Some(NtServiceId::TellsThread) => threads::tell(cx, me, call),
        Some(NtServiceId::WaitsForOne) => waits::wait_for_one(cx, me, call),
        Some(NtServiceId::Sleeps) => waits::sleep(cx, me, call),
        Some(NtServiceId::MakesEvent) => waits::make_event(cx, me, call),
        Some(NtServiceId::MakesSemaphore) => waits::make_semaphore(cx, me, call),
        Some(NtServiceId::LetsMoreThrough) => waits::lets_more_through(cx, me, call),
        Some(NtServiceId::SetsEvent) => waits::set_event(cx, me, call),
        Some(NtServiceId::WaitsForAny) => waits::wait_for_any(cx, me, call),
        Some(NtServiceId::MakesMutex) => mutexes::make(cx, me, call),
        Some(NtServiceId::LetsMutexGo) => mutexes::let_go(cx, me, call),
        Some(NtServiceId::TakesTurn) => turns::take(cx, me),
        Some(NtServiceId::GivesTurn) => turns::give_on(cx, me),
        Some(NtServiceId::MakesTimer) => waits::make_timer(cx, me, call),
        Some(NtServiceId::SetsTimer) => waits::set_timer(cx, me, call),
        Some(NtServiceId::StopsTimer) => waits::stop_timer(cx, me, call),
        Some(NtServiceId::TellsTime) => {
            timers::tell(cx);
            Ok(())
        }
        Some(NtServiceId::TellsMachine) => {
            about::tell_machine(cx, me);
            Ok(())
        }
        Some(NtServiceId::TellsFreeMemory) => {
            about::tell_free_memory(cx);
            Ok(())
        }
        Some(NtServiceId::MakesPipe) => pipes::make(cx, me, call),
        Some(
            which @ (NtServiceId::MakesNamedPipe
            | NtServiceId::OpensNamedPipe
            | NtServiceId::MeetsAtPipe
            | NtServiceId::SetsModes
            | NtServiceId::CancelsCall
            | NtServiceId::CancelsThread
            | NtServiceId::Flushes
            | NtServiceId::WaitsForPipe
            | NtServiceId::TellsPipe
            | NtServiceId::LooksIntoPipe),
        ) => pipe_names::asked(cx, me, call, which),
        Some(
            which @ (NtServiceId::MakesJob
            | NtServiceId::LimitsJob
            | NtServiceId::TellsJob
            | NtServiceId::JoinsJob
            | NtServiceId::IsInJob),
        ) => jobs::asked(cx, me, call, which),
        Some(
            which @ (NtServiceId::MakesSocket
            | NtServiceId::ClosesSocket
            | NtServiceId::BindsSocket
            | NtServiceId::TellsSocketAddress
            | NtServiceId::TellsSocket
            | NtServiceId::SetsSocket
            | NtServiceId::ListensSocket
            | NtServiceId::BeginsToListen
            | NtServiceId::ConnectsSocket
            | NtServiceId::AcceptsSocket
            | NtServiceId::ReceivesFromSocket
            | NtServiceId::SendsToSocket
            | NtServiceId::ShutsSocket),
        ) => sockets::asked(cx, me, call, which),
        Some(NtServiceId::TellsUse) => about::tell_use(cx, me, call),
        Some(NtServiceId::TellsHandle) => about::tell_handle(cx, me, call),
        Some(NtServiceId::CopiesHandle) => about::copy_handle(cx, me, call),
        Some(which @ (NtServiceId::MarksHandle | NtServiceId::TellsMark)) => {
            about::mark(cx, me, call, which)
        }
        Some(NtServiceId::TellsProcess) => about::tell_process(cx, me, call),
        Some(NtServiceId::AllocatesMemory) => memory::allocate(cx, me, call),
        Some(NtServiceId::FreesMemory) => memory::free(cx, me, call),
        Some(NtServiceId::ProtectsMemory) => memory::protect(cx, me, call),
        Some(NtServiceId::TakesImage) => memory::take_image(cx, me, call),
        Some(NtServiceId::FreesImage) => memory::free_image(cx, me, call),
        Some(NtServiceId::TellsMemory) => memory::tell(cx, me, call),
        Some(NtServiceId::GivesRandom) => {
            about::gives_random(cx);
            Ok(())
        }
        Some(NtServiceId::MakesPort) => port::make(cx, me),
        Some(NtServiceId::BindsToPort) => port::bind(cx, me, call),
        Some(NtServiceId::PutsPacket) => port::put(cx, me, call),
        Some(NtServiceId::TakesPackets) => port::take(cx, me, call),
        Some(NtServiceId::OpensFile) => files::open(cx, me, call),
        Some(NtServiceId::NtCreateFile) => files::create(cx, me, call),
        Some(NtServiceId::OpensNothing) => files::open_nothing(cx, me, call),
        Some(NtServiceId::HasDone) => {
            threads::has_done(cx, me);
            Ok(())
        }
        Some(NtServiceId::MovesInFile) => files::moves(cx, me, call),
        Some(
            which @ (NtServiceId::TellsFacts
            | NtServiceId::NtSetInformationFile
            | NtServiceId::ListsFolder
            | NtServiceId::KeepsFolder
            | NtServiceId::NtNotifyChangeDirectoryFile
            | NtServiceId::NtLockFile
            | NtServiceId::NtUnlockFile
            | NtServiceId::TellsFolder),
        ) => files::asked(cx, me, call, which),
        Some(NtServiceId::TellsTimes) => about::tell_times(cx, me, call),
        Some(NtServiceId::TellsThreadTimes) => threads::tell_times(cx, me, call),
        Some(
            which @ (NtServiceId::OpensProcess
            | NtServiceId::TellsPriority
            | NtServiceId::SetsPriority
            | NtServiceId::SeesProgram
            | NtServiceId::TellsMaker),
        ) => programs::asked(cx, me, call, which),
        Some(NtServiceId::TellsThreadPriority) => threads::tell_priority(cx, me, call),
        Some(NtServiceId::SetsThreadPriority) => threads::set_priority(cx, me, call),
        Some(NtServiceId::TellsPath) => files::tell_path(cx, me, call),
        Some(NtServiceId::TellsSystem) => about::tell_system(cx, call),
        Some(NtServiceId::StartsProgram) => children::starts(cx, me, call),
        Some(NtServiceId::WatchesValue) => watches::watch(cx, me, call),
        Some(NtServiceId::WakesWatchers) => {
            watches::wake(cx, me, call);
            Ok(())
        }
        None => Err(Early::Unwritten),
    };
    answers(cx, done)
}
/// What the program hears of its call.
fn answers<S: Sys>(cx: &mut Cx<'_, S>, done: Result<(), Early>)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let status = match done {
        Ok(()) => NtStatus::STATUS_SUCCESS,
        Err(Early::Refused(why)) => why,
        Err(Early::Unwritten) => {
            S::count(Count::UnknownCall);
            if wrong!(UnknownCallsPass) {
                NtStatus::STATUS_SUCCESS
            } else {
                NtStatus::STATUS_NOT_IMPLEMENTED
            }
        }
        Err(Early::Dying | Early::Moved) => return,
    };
    #[cfg(carrick_planted)]
    if wrong!(SwitchKeepsLastGs) {
        cx.extra(<S::A as Arch>::Regs::keep_last_gs);
    }
    cx.regs().answer(status)
}

/// `ZwTerminateProcess`: "The NTSTATUS value that the operating system uses as the final status for the process". A program knows itself
/// as the handle -1. Another one hears of it, and whoever wants to know when it's over waits for that. One that is over keeps its code
/// (`child_rules.json`).
fn terminate_process<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [process, status, ..] = call.first;
    let (its, may) = me.program(&mut cx.at, NtHandle::from_raw(process))?;
    may.allows(Right::Ends)?;
    let mut code = low_half(status);
    if wrong!(ACodeHas8Bits) {
        code &= 0xff
    }
    let end = End {
        how: How::Exited,
        code,
    };
    if its.process_number()? != me.process.number && !wrong!(WhoeverEndsAnotherEndsItself) {
        let other = its.runs(&mut cx.at);
        let other = other.ok_or(NtStatus::STATUS_ACCESS_DENIED)?;
        other.end_as(&mut cx.at, end);
        return Ok(());
    }
    cx.end_process(end);
    Err(Early::Dying)
}

/// `NtClose`. "Closing" this process itself, or this thread, "has no effect" (`GetCurrentProcess`, `GetCurrentThread`).
fn close<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    if [NtHandle::CURRENT_PROCESS, NtHandle::CURRENT_THREAD].contains(&handle) {
        return Ok(());
    }
    let object = pipes::close(cx, me, handle)?;
    objects::let_go(cx, object)
}

record! {
    /// What `NtWriteFile` and `NtReadFile` find on the stack, one behind the other. "The callee can ignore the upper bits" of one that is
    /// shorter.
    ///
    /// Bare: addresses and a count of bytes, as the program has written them.
    pub(crate) struct OnTheStack {
        pub(crate) block: u64,
        pub(crate) buffer: u64,
        pub(crate) length: u64,
        /// Where the number is that says from where to read, or nothing.
        pub(crate) offset: u64,
        key: u64,
    }
    /// `IO_STATUS_BLOCK`: how it went, and how many bytes.
    ///
    /// Bare: a status in the low half, and a count of bytes.
    struct StatusBlock {
        status: u64,
        information: u64,
    }
}
const _: () = {
    laid_out(size_of::<StatusBlock>() == size_of::<IoStatusBlock>());
    laid_out(offset_of!(StatusBlock, information) == offset_of!(IoStatusBlock, information));
};
/// The return address, and the 32 bytes that belong to the function ("x64 calling convention").
const BEFORE_THE_FIFTH: u64 = 8 + 32;
/// Page offset mask for page-aligning user addresses without arithmetic side effects.
const PAGE_MASK: u64 = (PAGE as u64).wrapping_sub(1);
/// How many pages `probe` resolves before pausing so other threads get a turn and a
/// kill is noticed, matching `carrick-mem`'s 512-page (2 MiB) turn (`SLOTS`).
const PROBE_PAGES_PER_TURN: usize = 512;

/// `NtWriteFile`: all of the bytes, or why not.
///
/// Order of checks, matching real Windows Server 2025 (`write_edges.json`, `write_to_pipes.json`,
/// `write_partial.json`):
/// 1. Stack arguments and unsupported parameters.
/// 2. Handle validity and write access (`STATUS_INVALID_HANDLE`, `STATUS_ACCESS_DENIED`).
/// 3. `IO_STATUS_BLOCK` address and writability (`STATUS_ACCESS_VIOLATION` before any bytes are written).
/// 4. Stream state (`STATUS_PIPE_CLOSING` on a closed pipe before buffer, even on a zero-length write).
/// 5. Whole buffer readability (`STATUS_ACCESS_VIOLATION` before any bytes are written).
/// 6. Write `IO_STATUS_BLOCK` only on success; on failure it is left untouched.
fn write_file<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    if going::is_asked(call) {
        return going::read_or_write(cx, me, call, Does::Writes);
    }
    let what = OnTheStack::of(cx, call)?;
    let OnTheStack {
        block,
        buffer,
        length,
        offset,
        ..
    } = what;
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let out = match me.process.writable(&mut cx.at, handle)? {
        Writable::File(file) => return files::write(cx, me, &file, what),
        out @ (Writable::Output(_) | Writable::Pipe(_)) => {
            // These have no places, so it means nothing what the call says of one. But it has to say it in a place that is there.
            if offset != 0 {
                files::said_place(cx, offset)?;
            }
            out
        }
    };
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let to = if wrong!(StatusBlockCheckedLate) {
        range(block, size_of::<StatusBlock>()).ok_or(nowhere)?
    } else {
        probe_writable(cx, block, size_of::<StatusBlock>())?
    };

    let len = if wrong!(TheUpperHalfCounts) {
        index(length)
    } else {
        index_of(length)
    };
    let data = range(buffer, len).ok_or(Early::Refused(nowhere))?;
    // For a non-empty write, check whether the stream is already broken before probing the buffer
    // so a closed pipe still reports `STATUS_PIPE_CLOSING` even for a bad buffer
    // (`write_to_pipes.json`), while zero-length writes still enter `send_all`.
    if len > 0 {
        let is_broken = match &out {
            Writable::Output(Some(out)) => out.look(&mut cx.at).broken,
            Writable::Output(None) | Writable::File(_) => false,
            Writable::Pipe(end) => end.is_broken(&mut cx.at),
        };
        if is_broken {
            return Err(NtStatus::STATUS_PIPE_CLOSING.into());
        }
        probe(cx, buffer, len)?;
    }
    match &out {
        Writable::Output(Some(out)) => is_at(cx, me, Where::Elsewhere, |cx| {
            send_all(cx, me.stops(), out, data)
        })?,
        // Nobody wants it, and all of it has gone.
        Writable::Output(None) | Writable::File(_) => {}
        Writable::Pipe(end) => is_at(cx, me, Where::Writes(end.clone()), |cx| {
            pipes::write(cx, me, end, handle, data)
        })?,
    }
    (me.process.moved).with(&mut cx.at, |moved, _| moved.has_written(len));
    says_how(cx, to, len)
}

/// Bare: the 8 bytes of a length on the stack, and a count of bytes. Only four of the 8 mean something.
pub(crate) fn index_of(length: u64) -> usize {
    index(low_half(length).into())
}
impl OnTheStack {
    /// For one that may go on after its call too.
    pub(crate) fn of_any<S: Sys>(cx: &mut Cx<'_, S>, call: &Call) -> Result<OnTheStack, Early> {
        let what = read_stack_args(cx, call.stack)?;
        if what.key != 0 {
            return Err(Early::Unwritten);
        }
        Ok(what)
    }
    /// For a read or a write that is done when it comes back.
    pub(crate) fn of<S: Sys>(cx: &mut Cx<'_, S>, call: &Call) -> Result<OnTheStack, Early> {
        let what = Self::of_any(cx, call)?;
        let [_, event, routine, context] = call.first;
        if [event, routine, context] != [0; 3] {
            return Err(Early::Unwritten);
        }
        Ok(what)
    }
}
/// The fifth argument, which lies on the stack.
///
/// Bare: a word, as the program has written it.
pub(crate) fn fifth<S: Sys>(cx: &mut Cx<'_, S>, call: &Call) -> Result<u64, Early> {
    read_stack(cx, call.stack)
}
fn read_stack_args<S: Sys>(cx: &mut Cx<'_, S>, stack: Option<UserVa>) -> Result<OnTheStack, Early> {
    read_stack(cx, stack)
}
#[inline(never)]
pub(crate) fn read_stack<S: Sys, T: Record>(
    cx: &mut Cx<'_, S>,
    stack: Option<UserVa>,
) -> Result<T, Early> {
    let more = stack.and_then(|sp| sp.get().checked_add(BEFORE_THE_FIFTH));
    let more = more.and_then(|at| range(at, size_of::<T>()));
    let more = more.ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, more);
    let more: Result<T, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    more.map_err(|why| not_copied(cx, why))
}

/// It's done, and this many bytes have gone or come.
///
/// Bare: a count of bytes.
#[inline(never)]
pub(crate) fn says_how<S: Sys>(cx: &mut Cx<'_, S>, to: UserRange, len: usize) -> Result<(), Early> {
    says_status(cx, to, NtStatus::STATUS_SUCCESS, len)
}
/// The same with another end that still counts as an answer.
pub(crate) fn says_status<S: Sys>(
    cx: &mut Cx<'_, S>,
    to: UserRange,
    status: NtStatus,
    len: usize,
) -> Result<(), Early> {
    let mut to = Transfer::new(&cx.space, to);
    let done = StatusBlock {
        status: status.as_u32().into(),
        information: len as u64,
    };
    sent(done, |from| to.put(&mut cx.at, &cx.me, from)).map_err(|why| not_copied(cx, why))
}

/// Looks at every page of a non-empty user buffer without copying any bytes, so a
/// partially mapped buffer fails with `STATUS_ACCESS_VIOLATION` before the first byte goes out
/// (`write_partial.json`).
///
/// Each page is resolved once, releasing the address-space lock on every page, and every
/// [`PROBE_PAGES_PER_TURN`] pages (2 MiB) this pauses via [`Cx::breathe`] so a very long buffer
/// cannot hold the machine up or ignore a kill.
///
/// Concurrent changes between this look and the subsequent write: another thread may unmap or revoke read access on a page after this probe and
/// before `send_all` copies it; `send_all` then faults and returns `STATUS_ACCESS_VIOLATION`
/// without touching `IO_STATUS_BLOCK`, though bytes from earlier pages may already have reached
/// the stream (and concurrent writes to mapped pages may be observed). That race is the
/// program's own doing.
///
/// Bare: an address and a count of bytes, as the program has written them.
#[inline(never)]
pub(crate) fn probe<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: usize) -> Result<(), Early> {
    let access = Access::Read;
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let last_byte = at
        .checked_add(len.saturating_sub(1) as u64)
        .ok_or(nowhere)?;
    let last_page = last_byte & !PAGE_MASK;
    let mut page = at & !PAGE_MASK;
    let mut probed: usize = 0;
    loop {
        let va = UserVa::new(page).ok_or(nowhere)?;
        if let Err(why) = cx.space.resolve(&mut cx.at, &cx.me, va, access) {
            may_try_again(cx, va, access, why)?;
            continue;
        }
        if page == last_page || wrong!(BufferProbeStopsAtFirstPage) {
            return Ok(());
        }
        probed = probed.saturating_add(1);
        if probed == PROBE_PAGES_PER_TURN {
            probed = 0;
            cx.breathe().map_err(|_| Early::Dying)?;
        }
        page = page.checked_add(PAGE as u64).ok_or(nowhere)?;
    }
}

/// Whether something can go into all of a buffer that isn't empty. How much will come, nobody knows yet, so no page is touched: only those that
/// get bytes need memory.
///
/// A place where something goes has the same rule for guard pages as [`probe_writable`].
///
/// Bare: an address and a count of bytes, as the program has written them.
#[inline(never)]
pub(crate) fn has_room<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: usize) -> Result<(), Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    range(at, len).ok_or(nowhere)?;
    let bytes = u64::try_from(len).map_err(|_| nowhere)?;
    let mut next = Some(memory::pages_of(at, bytes).ok_or(nowhere)?);
    while let Some(pages) = next {
        if wrong!(AReadTouchesItsWholeBuffer) {
            has_place(cx, pages.start)?;
            next = behind(pages, pages.start);
            continue;
        }
        let odd = memory::first_without_room(cx, pages).map_err(not_changed)?;
        let Some(odd) = odd else { return Ok(()) };
        // It says why. If it's fine by now, another thread has changed it.
        match has_place(cx, odd) {
            Err(Early::Refused(NtStatus::STATUS_GUARD_PAGE_VIOLATION))
                if wrong!(AnAnswersPagesHaveNoGuard) => {}
            other => other?,
        }
        next = behind(pages, odd)
    }
    Ok(())
}
/// What is left of these pages behind that one.
fn behind(pages: VaRange, page: UserVa) -> Option<VaRange> {
    let start = UserVa::new(page.get().checked_add(PAGE as u64)?)?;
    let left = pages.end().checked_sub(start.get())?;
    let left = Pages(index(left.checked_div(PAGE as u64)?));
    (left.0 > 0).then_some(VaRange { start, pages: left })
}

/// A guard page that is only read is used up, and nobody hears of it (`memory_rules.json`). Whatever else has gone wrong would go wrong again.
fn may_try_again<S: Sys>(
    cx: &mut Cx<'_, S>,
    va: UserVa,
    access: Access,
    why: TouchError,
) -> Result<(), Early> {
    let is_refused = matches!(why, TouchError::Fault(_)) || wrong!(NoMemoryIsAGuard);
    let is_read = is_refused && access == Access::Read;
    if !is_read || !was_guarded(cx, va)? || wrong!(AGuardStopsAWrite) {
        return Err(not_touched(cx, why));
    }
    // Another thread can put a guard there each time, so this may take as long as that one likes.
    if wrong!(ARoundIsDeaf) {
        return Ok(());
    }
    cx.breathe().map_err(|_| Early::Dying)
}
/// Whether it was a guard page until now.
fn was_guarded<S: Sys>(cx: &mut Cx<'_, S>, va: UserVa) -> Result<bool, Early> {
    match memory::touched(cx, va, Access::Read) {
        Ok(Touched::AGuard | Touched::ItMayNow) => Ok(true),
        Ok(Touched::Never) => Ok(false),
        Err(why) => Err(not_changed(why)),
    }
}
fn not_changed(why: MapError) -> Early {
    match why {
        MapError::Killed(_) => Early::Dying,
        MapError::NoMemory | MapError::Refused => NtStatus::STATUS_NO_MEMORY.into(),
    }
}

/// Probes the place for an answer (spanning at most two pages) for writability without modifying it,
/// so an unmapped or read-only `IO_STATUS_BLOCK` fails before any bytes are written to the stream.
///
/// If it's a guard page, the program hears of that as an error, and the guard is used up (`memory_pages.json`).
///
/// Bare: an address and a count of bytes, as the program has written them.
#[inline(never)]
pub(crate) fn probe_writable<S: Sys>(
    cx: &mut Cx<'_, S>,
    at: u64,
    len: usize,
) -> Result<UserRange, Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let span = range(at, len).ok_or(nowhere)?;
    let first = UserVa::new(at).ok_or(nowhere)?;
    let last = at
        .checked_add(len.saturating_sub(1) as u64)
        .and_then(UserVa::new)
        .ok_or(nowhere)?;
    has_place(cx, first)?;
    if first.get() ^ last.get() >= PAGE as u64 {
        has_place(cx, last)?
    }
    Ok(span)
}
fn has_place<S: Sys>(cx: &mut Cx<'_, S>, va: UserVa) -> Result<(), Early> {
    loop {
        let there = cx.space.resolve(&mut cx.at, &cx.me, va, Access::Write);
        let why = match there {
            Ok(_) => return Ok(()),
            Err(why) => why,
        };
        if !matches!(why, TouchError::Fault(_)) {
            return Err(not_touched(cx, why));
        }
        match memory::touched(cx, va, Access::Write) {
            Ok(Touched::AGuard) if !wrong!(AnAnswerHitsNoGuard) => {
                return Err(NtStatus::STATUS_GUARD_PAGE_VIOLATION.into());
            }
            Ok(Touched::AGuard | Touched::ItMayNow) => {
                cx.breathe().map_err(|_| Early::Dying)?;
            }
            Ok(Touched::Never) => return Err(not_touched(cx, why)),
            Err(why) => return Err(not_changed(why)),
        }
    }
}
/// The stream takes some of them at a time. Even a zero-length write enters `Stream::write` once
/// so a closed pipe still reports `STATUS_PIPE_CLOSING` (`write_to_pipes.json`).
#[inline(never)]
fn send_all<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    out: &Stream<S>,
    data: UserRange,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut rest = data;
    if wrong!(ZeroWriteSkipsClosedPipe) && rest.is_empty() {
        return Ok(());
    }
    loop {
        let left = mine.waits(cx, Until::default(), |cx, until| {
            let mut from = Transfer::new(&cx.space, rest);
            match out.write(&mut cx.at, &cx.me, &mut from, until) {
                // It has waited, and nothing has gone out.
                Err(StreamEnd::Ended(why)) => {
                    if wrong!(AStoppedWriteBeginsAgain) {
                        rest = data
                    }
                    Err(why)
                }
                done => Ok(done.map(|_| from.left())),
            }
        });
        let left = match left {
            Ok(Ok(left)) => left,
            Ok(Err(why)) => return Err(not_sent(cx, why)),
            Err(Over::Time | Over::Dying) => return Err(Early::Dying),
        };
        let gone = rest.len().saturating_sub(left);
        rest = must(rest.split_at(gone), "no more goes out than there was").1;
        if rest.is_empty() || wrong!(OnePieceIsEnough) {
            return Ok(());
        }
    }
}
/// Bytes of a program. `None` if they aren't all in its half.
///
/// Bare: an address and a count of bytes, as the program or the host has written them.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place here where numbers become a range: `arguments!` is Linux's"
)]
pub(crate) fn range(at: u64, len: usize) -> Option<UserRange> {
    UserRange::new(at, len)
}
/// Why a program's own bytes weren't copied. If the program can't go on, it has been ended.
pub(crate) fn not_copied<S: Sys>(cx: &mut Cx<'_, S>, why: AccessError) -> Early {
    match why {
        AccessError::Fault { .. } => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        AccessError::Killed(_) => Early::Dying,
        AccessError::NoMemory => out_of_memory(cx),
    }
}
fn not_touched<S: Sys>(cx: &mut Cx<'_, S>, why: TouchError) -> Early {
    match why {
        TouchError::Fault(_) | TouchError::PastTheEnd => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        // Only a mapped file that grows by being touched can say so, and nobody here can map one yet.
        TouchError::NoRoom => NtStatus::STATUS_DISK_FULL.into(),
        TouchError::Killed(_) => Early::Dying,
        TouchError::NoMemory => out_of_memory(cx),
    }
}
pub(crate) fn not_sent<S: Sys>(cx: &mut Cx<'_, S>, why: StreamEnd) -> Early {
    match why {
        // `Stops::waits` has kept these.
        StreamEnd::Ended(Ended::Killed(_) | Ended::Attention(_) | Ended::TimedOut) => Early::Dying,
        StreamEnd::Fault => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        StreamEnd::NoMemory => out_of_memory(cx),
        // Real Windows (`write_to_pipes.json`) returns `STATUS_PIPE_CLOSING` (0xC00000B1) when
        // nobody reads the other end of a pipe.
        StreamEnd::Host(_) => NtStatus::STATUS_PIPE_CLOSING.into(),
    }
}
/// A page of the program's has no memory, and there's no answer that would help it.
pub(crate) fn out_of_memory<S: Sys>(cx: &mut Cx<'_, S>) -> Early {
    cx.process().end(&mut cx.at, Kill::OutOfMemory);
    Early::Dying
}
#[cfg(test)]
mod tests;

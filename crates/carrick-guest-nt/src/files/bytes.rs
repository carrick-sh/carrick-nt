//! Where a handle is in its file, and the bytes that come from there.
//!
//! **An open has one place, for all its handles together, and a [turn](Position) for it.** Whoever wants to know the place or to move it waits for the turn, and nothing but the end of its
//! program ends that wait. Nobody stands still in a turn that others wait for: a thread that somebody suspends stops before it or after it.
//!
//! **Nobody keeps how long a file is.** Another program can make it longer or shorter at any time, so each call asks the file.
//!
//! **A read has the turn only until it knows where it begins and how much is there.** It copies after that. So two threads never get the same bytes, and nobody waits for a long read of somebody
//! else. If the file gets shorter between the two, fewer bytes come than the handle has moved.
//!
//! **A write has the turn from the place where it begins to the one where the handle is then,** and the file's own turn inside of that. All that a program writes with one call is one write there. So
//! two threads lose no byte, with one handle or with one each, and no line comes into the middle of another one. What [`Writes`] says decides where the bytes go.
//!
//! **What is in stays in.** If a program ends in the middle of a write, the file has the first part of it, and the handle is behind that, for whoever else has it.
#[cfg(test)]
use super::made;
use super::{
    made::{are, no_change},
    *,
};
use crate::door::probe;
use carrick_files::{ChangeEnd, Gives, SaysTimes, SyncLevel, WriteAt, WriteEnd, WriteTo};
use carrick_nt_abi::FileLen;
use carrick_nt_user::changes::{
    Came, Event, FilePlace, Keeps, Mapped, SaidPlace, Waits, What, Writes, cuts, may_flush,
    new_length, touches, written,
};
use carrick_nt_user::file_locks::{Part, Uses, Whose};
use carrick_sync::{Mutex, SizeL};

/// So many bytes are copied before others get a turn.
pub(super) const BYTES_IN_ONE_STRETCH: usize = 2 << 20;

/// Where the next read of a file begins, or how much of a folder's list has come.
#[derive(Clone, Copy, Default)]
pub(super) struct Place {
    /// Bare: a count of bytes, or of what a list has.
    pub(super) next: u64,
    /// The folder's last name as its list began. A name that somebody changes comes again at the end, and isn't listed twice. `None` if no list has begun.
    pub(super) last: Option<Mark>,
}
/// The place of an open, for one thread at a time.
pub(super) struct Position<S: Sys>(Mutex<Place, PositionL, S>);
impl<S: Sys> Position<S> {
    pub(super) fn new() -> Self {
        Position(Mutex::new(Place::default()))
    }
    /// `does` has the place to itself. **In there only the end of the program ends a wait,** because a thread that leaves a turn half done would have to begin again.
    #[inline(never)]
    pub(super) fn in_turn<R>(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        mut does: impl FnMut(&mut Place, &mut InTurn<'_, '_, S>) -> R,
    ) -> Result<R, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let done = mine.waits(cx, Until::default(), |cx, until| {
            let (me, space) = (&cx.me, &*cx.space);
            (self.0).with(&mut cx.at, me, until, |place, at| {
                does(place, &mut InTurn { at, me, space })
            })
        });
        done.map_err(|_: Over| Early::Dying)
    }
}
/// What a thread has in its turn.
pub(super) struct InTurn<'a, 'c, S: Sys> {
    at: &'a mut At<'c, PositionL>,
    me: &'a Current<'a, S>,
    space: &'a Space<S>,
}
impl<S: Sys> InTurn<'_, '_, S> {
    /// How long the file is now.
    ///
    /// Bare: a count of bytes.
    fn len(&mut self, file: &Node<S>) -> Result<u64, Early> {
        let its = file.attr(self.at, &us(self.me), Until::default());
        its.map(|its| its.size).map_err(no_file)
    }
}
impl<S: Sys> File<S> {
    /// Where the next read begins. Nobody reads a folder, so that has none. What it has listed is no place that a program could use.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn place(&self, cx: &mut Cx<'_, S>, mine: &Stops<S>) -> Result<u64, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        if self.is_folder() && !wrong!(AListMovesAFolder) {
            return Ok(0);
        }
        self.next.in_turn(cx, mine, |place, _| place.next)
    }
    /// So many bytes are this read's alone, and where they begin.
    ///
    /// Bare: a place in the file, and counts of bytes.
    pub(super) fn takes(
        &self,
        cx: &mut Cx<'_, S>,
        mine: &Stops<S>,
        whose: Option<Whose>,
        (from, len): (Option<u64>, usize),
    ) -> Result<(u64, usize), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let some = |all: u64, from: u64| len.min(index(all.saturating_sub(from)));
        if !self.waits {
            let from = from.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
            self.may(&mut cx.at, Part::moved(from, len), (whose, Uses::Reads))?;
            return Ok((from, some(about(cx, mine, &self.node)?.size, from)));
        }
        #[cfg(carrick_planted)]
        if wrong!(APlaceIsReadAndThenMoved) {
            let from = from.unwrap_or(self.place(cx, mine)?);
            let some = some(about(cx, mine, &self.node)?.size, from);
            cx.turns_for_nothing(3);
            let end = from.saturating_add(some as u64);
            self.next.in_turn(cx, mine, |place, _| place.next = end)?;
            return Ok((from, some));
        }
        self.next.in_turn(cx, mine, |place, turn| {
            let from = from.unwrap_or(place.next);
            self.may(turn.at, Part::moved(from, len), (whose, Uses::Reads))?;
            let all = turn.len(&self.node)?;
            #[cfg(carrick_planted)]
            let all = if wrong!(AFileStaysAsLongAsItWas) {
                self.len_then
            } else {
                all
            };
            let some = some(all, from);
            // A read from behind the end moves nothing.
            if some > 0 {
                place.next = from.saturating_add(some as u64)
            }
            Ok((from, some))
        })?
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
    let whose = file.whose(&mut cx.at, me);
    let (from, some) = file.takes(cx, me.stops(), whose, (from, len))?;
    let (rest, _) = room.split_at(some).ok_or(nowhere)?;
    let some = copy(cx, me.stops(), &file.node, from, rest)?;
    if some == 0 && len > 0 {
        return Err(NtStatus::STATUS_END_OF_FILE.into());
    }
    (me.process.moved).with(&mut cx.at, |moved, _| moved.has_read(some));
    says_how(cx, to, some)
}
/// How many have come. That's all of them, unless somebody makes the file shorter meanwhile.
///
/// Bare: a place in the file, and a count of bytes.
#[inline(never)]
pub(super) fn copy<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &Node<S>,
    mut from: u64,
    mut rest: UserRange,
) -> Result<usize, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let mut done = 0usize;
    while !rest.is_empty() {
        let stretch = rest.len().min(BYTES_IN_ONE_STRETCH);
        let (now, later) = rest.split_at(stretch).ok_or(nowhere)?;
        let some = copy_some(cx, mine, file, from, now)?;
        done = done.saturating_add(if wrong!(AShortReadIsAWholeOne) {
            stretch
        } else {
            some
        });
        if some < stretch {
            break;
        }
        from = from.saturating_add(stretch as u64);
        rest = later;
        if !rest.is_empty() && !wrong!(ALongReadIsOneStep) {
            cx.breathe().map_err(|_| Early::Dying)?
        }
    }
    Ok(done)
}
/// Bare: an address as the program has written it, and the number that is there.
pub(crate) fn said_place<S: Sys>(cx: &mut Cx<'_, S>, at: u64) -> Result<i64, Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let at = range(at, size_of::<u64>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, at);
    let got = carrick_wire::received(|to| from.get(&mut cx.at, &cx.me, to));
    let place: u64 = got.map_err(|why| not_copied(cx, why))?;
    Ok(place.cast_signed())
}
/// Bare: an address as the program has written it, and the place in the file that is there.
fn where_from<S: Sys>(cx: &mut Cx<'_, S>, at: u64) -> Result<u64, Early> {
    // Nothing is before a file's beginning.
    let place = u64::try_from(said_place(cx, at)?);
    place.map_err(|_| NtStatus::STATUS_INVALID_PARAMETER.into())
}
/// Bare: a place in the file, and a count of bytes.
#[inline(never)]
fn copy_some<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &Node<S>,
    from: u64,
    to: UserRange,
) -> Result<usize, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut memory = None;
    let got = asks(cx, mine, |cx, until| {
        let mut to = Transfer::new(&cx.space, to);
        match file.read(&mut cx.at, &cx.me, from, &mut to, until) {
            Ok(some) => Ok(some),
            Err(ReadEnd::File(why)) => Err(why),
            Err(ReadEnd::Memory(why)) => {
                memory = Some(why);
                Ok(0)
            }
        }
    });
    let some = got?;
    // Another thread has taken the page away since the look at it.
    memory.map_or(Ok(some), |why| Err(not_copied(cx, why)))
}
/// `SetFilePointerEx`: 0 is from the beginning, 1 from where it is, and 2 from the end. It may go behind the end.
pub(crate) fn moves<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, by, from, _] = call.first;
    let file = me.process.file(cx, handle)?;
    let now = file.next.in_turn(cx, me.stops(), |place, turn| {
        let base = match low_half(from) {
            0 => Some(0),
            1 => Some(place.next),
            2 => Some(turn.len(&file.node)?),
            _ => None,
        };
        let to = base.and_then(|base| base.checked_add_signed(by.cast_signed()));
        let to = to.filter(|to| i64::try_from(*to).is_ok());
        place.next = to.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
        Ok::<_, Early>(place.next)
    })??;
    cx.regs().gives([now, 0]);
    Ok(())
}

/// What a program's bytes are for a file. If some of them aren't there, it says so, because a write hears only that no more have come.
struct Theirs<'a, S: Sys> {
    from: Transfer<'a, S>,
    came: Result<Came, Early>,
}
impl<S: Sys> Theirs<'_, S> {
    fn page(
        &mut self,
        at: &mut At<'_, SizeL>,
        me: &Current<'_, S>,
        to: &Racy<'_>,
    ) -> Result<(), AccessError> {
        #[cfg(test)]
        made::tests::ends_before_a_page(at, me)?;
        self.from.get(at, me, to)
    }
}
impl<S: Sys> Gives<S> for Theirs<'_, S> {
    fn left(&self) -> usize {
        self.from.left()
    }
    fn gives(
        &mut self,
        at: &mut At<'_, SizeL>,
        me: &Current<'_, S>,
        to: &Racy<'_>,
    ) -> Result<(), AccessError> {
        let got = self.page(at, me, to);
        if let Err(why) = &got {
            self.came = match why {
                AccessError::Fault { .. } => Ok(Came::InPart),
                AccessError::Killed(_) => Err(Early::Dying),
                AccessError::NoMemory => Err(NtStatus::STATUS_NO_MEMORY.into()),
            }
        }
        #[cfg(test)]
        made::tests::ends_after_a_page(at);
        got
    }
}
/// One write of a program, for the moment at which it has all turns that it needs.
pub(super) struct OneWrite<'a, S: Sys> {
    pub(super) file: &'a File<S>,
    pub(super) what: Writes,
    /// For whom the locks of the file are asked. `None` once the last handle has gone.
    pub(super) whose: Option<Whose>,
    pub(super) from: UserRange,
    /// Asked while it has the file's turn. So the last write has the last time.
    pub(super) times: &'a SaysTimes<'a>,
}
/// What is in the file after a write.
struct IsIn {
    /// Bare: a count of bytes.
    count: usize,
    /// Where the handle is then, if it moves.
    ///
    /// Bare: a place in the file.
    now: Option<u64>,
    /// Whether the program has been ended as its next bytes should come. What is in is in all the same, and so the handle moves before anybody asks this.
    goes_on: Result<(), Early>,
}
impl<S: Sys> OneWrite<'_, S> {
    /// Whether nobody has locked the place. This is asked once, as the write begins: a lock that comes later waits for no write, and finds some of the bytes there (`docs/windows.md`).
    #[inline(never)]
    fn may_go_in<H: carrick_sync::MayWaitForever>(
        &self,
        at: &mut At<'_, H>,
        me: &Current<'_, S>,
        (to, until): (WriteAt, Until),
    ) -> Result<(), Early> {
        let from = match to {
            WriteAt::Place(from) => from,
            WriteAt::End => {
                let its = self.file.node.attr(at, &us(me), until);
                its.map_err(no_file)?.size
            }
        };
        let part = Part::moved(from, self.from.len());
        Ok(self.file.may(at, part, (self.whose, Uses::Writes))?)
    }
    /// `place` is the handle's. A kill ends it between two pages, and nothing else does, so it's never done by halves because somebody suspends the thread.
    ///
    /// Bare: a place in the file.
    #[inline(never)]
    fn goes_in<H: carrick_sync::MayWaitForever>(
        &self,
        at: &mut At<'_, H>,
        (me, space): (&Current<'_, S>, &Space<S>),
        place: u64,
        until: Until,
    ) -> Result<IsIn, Early> {
        let at_place = match self.what {
            Writes::Nothing => {
                return Ok(IsIn {
                    count: 0,
                    now: None,
                    goes_on: Ok(()),
                });
            }
            Writes::AtTheHandle => WriteAt::Place(place),
            Writes::At(FilePlace(place)) => WriteAt::Place(place),
            Writes::AtTheEnd => WriteAt::End,
        };
        self.may_go_in(at, me, (at_place, until))?;
        let to = WriteTo {
            at: at_place,
            most: u64::MAX,
            times: self.times,
        };
        let mut from = Theirs {
            from: Transfer::new(space, self.from),
            came: Ok(Came::Whole),
        };
        let done = (self.file.node).write(at, &us(me), to, &mut from, until);
        let (end, count) = match done {
            Ok(its) => (its.end, its.count),
            Err(WriteEnd::Change(why)) => return Err(no_change(why)),
            Err(WriteEnd::Memory(_)) => (place, 0),
        };
        let waits = self.file.waits_or_not();
        let (came, goes_on) = match from.came {
            Err(Early::Dying) if !wrong!(WhoeverEndsMovesNoHandle) => {
                (Came::Whole, Err(Early::Dying))
            }
            came => (came?, Ok(())),
        };
        let now = written(waits, came, FilePlace(end))?;
        Ok(IsIn {
            count,
            now: now.map(|FilePlace(now)| now),
            goes_on,
        })
    }
}
impl<S: Sys> File<S> {
    fn waits_or_not(&self) -> Waits {
        if self.waits { Waits::Yes } else { Waits::No }
    }
}
/// All of it in one turn of the handle, if it has a place.
///
/// Bare: a count of bytes.
#[inline(never)]
pub(super) fn writes<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    its: &OneWrite<'_, S>,
) -> Result<usize, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if its.what == Writes::Nothing {
        return Ok(0);
    }
    if !its.file.waits {
        let with = (&cx.me, &*cx.space);
        let is_in = its.goes_in(&mut cx.at, with, 0, Until::default())?;
        return is_in.goes_on.map(|()| is_in.count);
    }
    #[cfg(carrick_planted)]
    if wrong!(APlaceIsReadAndThenWritten) {
        let place = its.file.place(cx, mine)?;
        cx.turns_for_nothing(3);
        let with = (&cx.me, &*cx.space);
        let is_in = its.goes_in(&mut cx.at, with, place, Until::default())?;
        if let Some(now) = is_in.now {
            (its.file.next).in_turn(cx, mine, |place, _| place.next = now)?
        }
        return Ok(is_in.count);
    }
    its.file.next.in_turn(cx, mine, |place, turn| {
        let with = (turn.me, turn.space);
        let is_in = its.goes_in(turn.at, with, place.next, Until::default())?;
        if let Some(now) = is_in.now.filter(|_| !wrong!(AWriteMovesNoHandle)) {
            place.next = now
        }
        is_in.goes_on.map(|()| is_in.count)
    })?
}
/// `NtWriteFile` for a file. All of the program's bytes are looked at first, so if some aren't there, nothing has changed. Whoever takes them away meanwhile hears the same, and the file keeps
/// what was in by then.
pub(crate) fn write<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    what: OnTheStack,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    // The right is the same for both, and comes before all else.
    may_flush(file.rights)?;
    let block = probe_writable(cx, what.block, size_of::<IoStatusBlock>())?;
    if file.is_folder() {
        return Err(NtStatus::STATUS_INVALID_DEVICE_REQUEST.into());
    }
    let says = match what.offset {
        0 => None,
        at => Some(SaidPlace(said_place(cx, at)?)),
    };
    let len = index_of(what.length);
    let does = Writes::of(file.rights, file.waits_or_not(), says, FileLen(len as u64))?;
    let from = is_all_there(cx, what.buffer, len)?;
    let kernel = cx.kernel();
    let times = touches(What::File, Event::Wrote(FileLen(len as u64))).times;
    let keeps = file.keeps(&mut cx.at);
    let times = if wrong!(AWriteForgetsWhatIsSet) {
        times
    } else {
        keeps.of(times)
    };
    let its = OneWrite {
        file,
        what: does,
        whose: file.whose(&mut cx.at, me),
        from,
        times: &|| are(times, kernel.now().wall),
    };
    let count = writes(cx, me.stops(), &its)?;
    (me.process.moved).with(&mut cx.at, |moved, _| moved.has_written(count));
    says_how(cx, block, count)
}
/// "Invalid user buffer", and not an address that is wrong (`write_rules.json`). Of no bytes at all nobody asks where they are.
///
/// Bare: an address and a count of bytes, as the program has said them.
#[inline(never)]
fn is_all_there<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: usize) -> Result<UserRange, Early> {
    let nowhere = NtStatus::STATUS_INVALID_USER_BUFFER;
    if len == 0 {
        return range(0, 0).ok_or(nowhere.into());
    }
    let its = range(at, len).ok_or(nowhere)?;
    if !wrong!(AWriteTakesWhatIsThere) {
        probe(cx, at, len).map_err(|why| match why {
            Early::Refused(NtStatus::STATUS_ACCESS_VIOLATION) => nowhere.into(),
            other @ (Early::Refused(_) | Early::Unwritten | Early::Dying | Early::Moved) => other,
        })?
    }
    Ok(its)
}
/// Makes a file so long, shorter or longer. What is new is zeros. No handle moves, so one may be behind the end afterwards.
#[inline(never)]
pub(super) fn has_length<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &Node<S>,
    (said, keeps): (FileLen, Keeps),
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let FileLen(len) = new_length(said)?;
    let kernel = cx.kernel();
    let which = keeps.of(touches(What::File, Event::HasALength).times);
    // Asked while this has the file's turn. So the last change has the last time.
    let times: &SaysTimes<'_> = &|| are(which, kernel.now().wall);
    let mut refused = None;
    let done = mine.waits(cx, Until::default(), |cx, until| {
        let by = &us(&cx.me);
        let cut = file.cut(&mut cx.at, by, (len, times), until, &mut |_, seen| {
            let mapped = match seen.mapped {
                carrick_files::Mapped::Yes => Mapped::Yes,
                carrick_files::Mapped::No => Mapped::No,
            };
            cuts(FileLen(seen.to), FileLen(seen.from), mapped).map_err(|why| {
                refused = Some(why);
                carrick_files::Refused
            })
        });
        match cut {
            Err(ChangeEnd::File(FileEnd::Ended(why))) => Err(why),
            done => Ok(done),
        }
    });
    let done = done.map_err(|_: Over| Early::Dying)?;
    if let Some(why) = refused {
        return Err(why.into());
    }
    done.map_err(no_change)
}
/// `FlushFileBuffers`. What is in memory has no other place to go to.
pub(crate) fn flush<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    may_flush(file.rights)?;
    let done = me.stops().waits(cx, Until::default(), |cx, until| {
        let all = SyncLevel::DataAndAttributes;
        match (file.node).sync(&mut cx.at, &us(&cx.me), all, until) {
            Err(ChangeEnd::File(FileEnd::Ended(why))) => Err(why),
            done => Ok(done),
        }
    });
    done.map_err(|_: Over| Early::Dying)?.map_err(no_change)
}

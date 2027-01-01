//! Where a handle is in its file, and the bytes that come from there.
//!
//! **An open has one place, for all its handles together, and a [turn](Position) for it.** Whoever wants to know the place or to move it waits for the turn, and nothing but the end of its
//! program ends that wait. Nobody stands still in a turn that others wait for: a thread that somebody suspends stops before it or after it.
//!
//! **Nobody keeps how long a file is.** Another program can make it longer or shorter at any time, so each call asks the file.
//!
//! **A read has the turn only until it knows where it begins and how much is there.** It copies after that. So two threads never get the same bytes, and nobody waits for a long read of somebody
//! else. If the file gets shorter between the two, fewer bytes come than the handle has moved.
use super::*;
use crate::stops::Stops;
use carrick_sync::Mutex;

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
            let me = &cx.me;
            (self.0).with(&mut cx.at, me, until, |place, at| {
                does(place, &mut InTurn { at, me })
            })
        });
        done.map_err(|_: Over| Early::Dying)
    }
}
/// What a thread has in its turn.
pub(super) struct InTurn<'a, 'c, S: Sys> {
    at: &'a mut At<'c, PositionL>,
    me: &'a Current<'a, S>,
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
        from: Option<u64>,
        len: usize,
    ) -> Result<(u64, usize), Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        let some = |all: u64, from: u64| len.min(index(all.saturating_sub(from)));
        if !self.waits {
            let from = from.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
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
    let (from, some) = file.takes(cx, me.stops(), from, len)?;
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

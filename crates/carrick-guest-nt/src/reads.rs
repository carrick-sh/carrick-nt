//! `NtReadFile`: a program reads its input. The wait for bytes is the core's own, and only [`Stops::waits`](crate::stops::Stops) knows that it can
//! be interrupted.
use crate::{
    door::{Early, OnTheStack, has_room, index_of, not_copied, probe_writable, range, says_how},
    files,
    going_on::Does,
    nt::{NtThread, Readable},
    pipes::{
        self,
        by_thread::{Where, is_at},
        going,
    },
    regs::{AskedRegs, Call, NtRegs},
    stops::{Over, Stops},
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, Found, Stream, StreamEnd};
use carrick_mem::{AccessError, Sys, Transfer, UserRange};
use carrick_nt_abi::{IoStatusBlock, NtHandle, NtStatus};
use carrick_sync::{Ended, Until};
use carrick_wire::wrong;

/// All that is there, but no more than there is room for. If nothing is there, it waits, also if there is no room for any. The checks come in the
/// order of `NtWriteFile`, and the program's buffer is looked at before a byte is taken: whoever has given a wrong one can read the bytes later.
pub(crate) fn read_file<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    if going::is_asked(call) {
        return going::read_or_write(cx, me, call, Does::Reads);
    }
    let what = OnTheStack::of(cx, call)?;
    let [handle, ..] = call.first;
    let input = match (me.process).readable(&mut cx.at, NtHandle::from_raw(handle))? {
        Readable::File(file) => return files::read(cx, me, &file, what),
        its @ (Readable::Input(_) | Readable::Pipe(_)) => its,
    };
    if what.offset != 0 {
        return Err(Early::Unwritten);
    }
    let to = probe_writable(cx, what.block, size_of::<IoStatusBlock>())?;
    let len = index_of(what.length);
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let room = range(what.buffer, len).ok_or(nowhere)?;
    if len > 0 && !wrong!(AReadLooksAtNothing) {
        has_room(cx, what.buffer, len)?
    }
    let got = match input {
        Readable::Pipe(end) => is_at(cx, me, Where::Reads(end.clone()), |cx| {
            pipes::read(cx, me, &end, NtHandle::from_raw(handle), room)
        })?,
        Readable::Input(Some(input)) => {
            let mut got = is_at(cx, me, Where::Elsewhere, |cx| {
                take(cx, me.stops(), &input, room)
            })?;
            if wrong!(TheEndIsEmpty) {
                got = got.or(Some(0))
            }
            got.ok_or(NtStatus::STATUS_PIPE_BROKEN)?
        }
        // Nothing ever comes from nowhere, and that isn't an error of a pipe.
        Readable::Input(None) | Readable::File(_) => {
            return Err(NtStatus::STATUS_END_OF_FILE.into());
        }
    };
    (me.process.moved).with(&mut cx.at, |moved, _| moved.has_read(got));
    says_how(cx, to, got)
}
/// `None` is the end.
///
/// Bare: a count of bytes.
fn take<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    input: &Stream<S>,
    room: UserRange,
) -> Result<Option<usize>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let got = mine.waits(cx, Until::default(), |cx, until| {
        if room.is_empty() {
            if wrong!(NoBytesNeedNoLook) {
                return Ok(Ok(Some(0)));
            }
            let found = input.wait_for_bytes(&mut cx.at, &cx.me, until)?;
            let is_over = matches!(found, Found::Over | Found::Broken(_));
            return Ok(Ok((!is_over).then_some(0)));
        }
        let mut to = Transfer::new(&cx.space, room);
        match input.read(&mut cx.at, &cx.me, &mut to, until) {
            // It has waited, and nothing was taken.
            Err(StreamEnd::Ended(Ended::Attention(_))) if wrong!(AStoppedReadIsOver) => {
                Ok(Ok(Some(0)))
            }
            Err(StreamEnd::Ended(why)) => Err(why),
            // There was room, so nothing is the end.
            done => Ok(done.map(|got| (got > 0).then_some(got))),
        }
    });
    let why = match got {
        Ok(Ok(got)) => return Ok(got),
        Ok(Err(why)) => why,
        Err(Over::Time | Over::Dying) => return Err(Early::Dying),
    };
    Err(match why {
        StreamEnd::Ended(Ended::Killed(_) | Ended::Attention(_) | Ended::TimedOut) => Early::Dying,
        // Another thread has taken the page away since the look at it.
        StreamEnd::Fault => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        StreamEnd::NoMemory => not_copied(cx, AccessError::NoMemory),
        StreamEnd::Host(_) => NtStatus::STATUS_PIPE_BROKEN.into(),
    })
}

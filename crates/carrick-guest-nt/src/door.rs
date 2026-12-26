//! What each call does. There are two, and every other is counted and refused.
use crate::{
    nt::NtThread,
    regs::{Call, NtRegs},
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, Kill, Stream, StreamEnd};
use carrick_mem::{AccessError, Sys, Transfer, UserRange};
use carrick_nt_abi::{IoStatusBlock, NtHandle, NtServiceId, NtStatus};
use carrick_sync::{Ended, Until};
use carrick_wire::{
    Count, Doing, End, How, index, laid_out, low_half, received, record, sent, wrong,
};
use core::mem::offset_of;

/// Why a call has no result.
pub(crate) enum Early {
    Refused(NtStatus),
    /// Nobody has written this call yet, or this case of it. It's counted, and never looks as if it had worked.
    Unwritten,
    /// The thread gets no answer, because nobody will read it.
    Dying,
}
impl From<NtStatus> for Early {
    fn from(why: NtStatus) -> Self {
        Early::Refused(why)
    }
}

pub(crate) fn enter<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>)
where
    <S::A as Arch>::Regs: NtRegs,
{
    let call = cx.regs().call();
    S::is_about(Doing::Call(call.number));
    let done = match NtServiceId::from_u32(call.number) {
        Some(NtServiceId::NtTerminateProcess) => terminate_process(cx, call),
        Some(NtServiceId::NtWriteFile) => write_file(cx, me, call),
        Some(NtServiceId::NtClose) | None => Err(Early::Unwritten),
    };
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
        Err(Early::Dying) => return,
    };
    cx.regs().answer(status)
}

/// `ZwTerminateProcess`: "The NTSTATUS value that the operating system uses as the final status for the process". A program knows itself
/// as the handle -1.
fn terminate_process<S: Sys>(cx: &mut Cx<'_, S>, call: Call) -> Result<(), Early> {
    let [process, status, ..] = call.first;
    if NtHandle::from_raw(process) != NtHandle::CURRENT_PROCESS {
        return Err(Early::Unwritten);
    }
    let mut code = low_half(status);
    if wrong!(ACodeHas8Bits) {
        code &= 0xff
    }
    let how = How::Exited;
    cx.end_process(End { how, code });
    Err(Early::Dying)
}

record! {
    /// What `NtWriteFile` finds on the stack, one behind the other. "The callee can ignore the upper bits" of one that is shorter.
    ///
    /// Bare: addresses and a count of bytes, as the program has written them.
    struct OnTheStack {
        block: u64,
        buffer: u64,
        length: u64,
        offset: u64,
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

/// `NtWriteFile`: all of the bytes, or why not.
///
/// The order of the checks is ours: the arguments, the handle, the bytes. So is the rule that the status block is only written if all bytes
/// went out. Microsoft's page doesn't say either, and nobody has asked Windows yet.
fn write_file<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: Call) -> Result<(), Early> {
    let [handle, event, routine, context] = call.first;
    let more = call
        .stack
        .and_then(|sp| sp.get().checked_add(BEFORE_THE_FIFTH));
    let more = more.and_then(|at| range(at, size_of::<OnTheStack>()));
    let more = more.ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, more);
    let more: Result<OnTheStack, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let OnTheStack {
        block,
        buffer,
        length,
        offset,
        key,
    } = more.map_err(|why| not_copied(cx, why))?;
    if [event, routine, context, offset, key] != [0; 5] {
        return Err(Early::Unwritten);
    }

    let out = me.process.output(&mut cx.at, NtHandle::from_raw(handle))?;
    let len = if wrong!(TheUpperHalfCounts) {
        index(length)
    } else {
        index(low_half(length).into())
    };
    let nowhere = Early::Refused(NtStatus::STATUS_ACCESS_VIOLATION);
    let data = range(buffer, len).ok_or(nowhere)?;
    // Without an output, nobody wants it, and all of it has gone.
    if let Some(out) = &out {
        send_all(cx, out, data).map_err(|why| not_sent(cx, why))?
    }

    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let to = range(block, size_of::<StatusBlock>()).ok_or(nowhere)?;
    let mut to = Transfer::new(&cx.space, to);
    let done = StatusBlock {
        status: NtStatus::STATUS_SUCCESS.as_u32().into(),
        information: len as u64,
    };
    sent(done, |from| to.put(&mut cx.at, &cx.me, from)).map_err(|why| not_copied(cx, why))
}

/// The stream takes some of them at a time.
fn send_all<S: Sys>(cx: &mut Cx<'_, S>, out: &Stream<S>, data: UserRange) -> Result<(), StreamEnd> {
    let mut from = Transfer::new(&cx.space, data);
    while from.left() > 0 {
        out.write(&mut cx.at, &cx.me, &mut from, Until::default())?;
        if wrong!(OnePieceIsEnough) {
            break;
        }
    }
    Ok(())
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
fn not_copied<S: Sys>(cx: &mut Cx<'_, S>, why: AccessError) -> Early {
    match why {
        AccessError::Fault { .. } => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        AccessError::Killed(_) => Early::Dying,
        AccessError::NoMemory => out_of_memory(cx),
    }
}
fn not_sent<S: Sys>(cx: &mut Cx<'_, S>, why: StreamEnd) -> Early {
    match why {
        // It waits for no alert, and sets no deadline.
        StreamEnd::Ended(Ended::Killed(_) | Ended::Attention(_) | Ended::TimedOut) => Early::Dying,
        StreamEnd::Fault => NtStatus::STATUS_ACCESS_VIOLATION.into(),
        StreamEnd::NoMemory => out_of_memory(cx),
        // `WriteFile` says "broken pipe" for it. Which status is behind that, nobody has asked Windows yet.
        StreamEnd::Host(_) => NtStatus::STATUS_PIPE_BROKEN.into(),
    }
}
/// A page of the program's has no memory, and there's no answer that would help it.
fn out_of_memory<S: Sys>(cx: &mut Cx<'_, S>) -> Early {
    cx.process().end(&mut cx.at, Kill::OutOfMemory);
    Early::Dying
}

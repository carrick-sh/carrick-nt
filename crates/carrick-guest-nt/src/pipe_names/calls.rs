//! What a program asks of pipes with a name. Which way of writing means which pipe, and what is an ordinary mistake, our `kernel32` knows.
use super::{
    Asks, Direction, Most, NotCome, NotFree, NotMet, Patience, Wants, begins_to_wait,
    ours::{
        AThread, Called, Handled, Inside, NoServer, PipeName, ROOM, Sided, Wanted, comes_to,
        new_server, waits_at_the_door,
    },
    waits,
};
use crate::{
    door::{Early, index_of, not_copied, probe_writable, range, says_status},
    nt::NtThread,
    objects::{Object, Room},
    pipes::{
        self, Size,
        by_thread::{self, Where, is_at},
        going,
    },
    regs::{AskedRegs, Call, NtRegs},
    stops::Over,
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Sys, Transfer, UserRange};
use carrick_nt_abi::{GuestVa, NewNamedPipe, NtHandle, NtServiceId, NtStatus, PipeRights};
use carrick_wire::{Racy, bytes_of, low_half, must, received, record, wrong};
use core::{num::NonZeroU32, time::Duration};

impl<S: Sys> Called<S> {
    /// Bare: where the name is, and how many units it has.
    #[inline(never)]
    fn read(cx: &mut Cx<'_, S>, from: u64, units: usize) -> Result<Called<S>, Early> {
        let len = units.saturating_mul(size_of::<u16>());
        let mut bytes = [0; ROOM];
        let to = bytes.get_mut(..len).ok_or(NtStatus::STATUS_NAME_TOO_LONG)?;
        let from = range(from, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
        let mut from = Transfer::new(&cx.space, from);
        let got = from.get(&mut cx.at, &cx.me, &Racy::of(to));
        got.map_err(|why| not_copied(cx, why))?;
        Ok(Called::new(&mut cx.at, to)?)
    }
}
/// Which way the bytes go for a server with these rights. They are its handle's, and it needs one of the two.
fn direction_of(rights: PipeRights) -> Option<Direction> {
    match (rights.reads(), rights.writes()) {
        (true, true) => Some(Direction::Both),
        (true, false) => Some(Direction::ToTheServer),
        (false, true) => Some(Direction::FromTheServer),
        (false, false) => None,
    }
}
fn wants_of(rights: PipeRights) -> Option<Wants> {
    match (rights.reads(), rights.writes()) {
        (true, true) => Some(Wants::Both),
        (true, false) => Some(Wants::ToRead),
        (false, true) => Some(Wants::ToWrite),
        (false, false) => None,
    }
}
impl Patience {
    /// Bare: as a program says it.
    fn of(milliseconds: u32) -> Patience {
        match milliseconds {
            u32::MAX => Patience::ForEver,
            some => Patience::For(Duration::from_millis(some.into())),
        }
    }
}
impl NoServer {
    fn said(self) -> Early {
        match self {
            NoServer::NotMade(why) => NtStatus::from(why).into(),
            NoServer::Early(why) => why,
        }
    }
}
impl From<NotCome> for Early {
    fn from(why: NotCome) -> Early {
        NtStatus::from(why).into()
    }
}
/// What Windows says to these is in `named_pipes.json`, and in `named_pipes_more.json`.
impl From<NotMet<Over>> for Early {
    fn from(why: NotMet<Over>) -> Early {
        let why = match why {
            NotMet::IsThere => NtStatus::STATUS_PIPE_CONNECTED,
            NotMet::HasGone => NtStatus::STATUS_PIPE_CLOSING,
            NotMet::Over => NtStatus::STATUS_PIPE_BROKEN,
            NotMet::Ends(Over::Time | Over::Dying) => return Early::Dying,
        };
        why.into()
    }
}
impl From<NotFree<Over>> for Early {
    fn from(why: NotFree<Over>) -> Early {
        let why = match why {
            NotFree::Nobody => NtStatus::STATUS_OBJECT_NAME_NOT_FOUND,
            NotFree::Ends(Over::Time) => NtStatus::STATUS_IO_TIMEOUT,
            NotFree::Ends(Over::Dying) => return Early::Dying,
        };
        why.into()
    }
}

type Answers<S> = fn(&mut Cx<'_, S>, &NtThread<S>, &Call) -> Result<(), Early>;
/// The calls that are only for pipes, most of them for those with a name. A function of its own, because a kernel's stack is short.
#[inline(never)]
pub(crate) fn asked<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let all: [(NtServiceId, Answers<S>); 10] = [
        (NtServiceId::MakesNamedPipe, make),
        (NtServiceId::OpensNamedPipe, open),
        (NtServiceId::MeetsAtPipe, meet),
        (NtServiceId::SetsModes, going::has_modes),
        (NtServiceId::CancelsCall, pipes::cancel),
        (NtServiceId::CancelsThread, by_thread::cancel),
        (NtServiceId::Flushes, pipes::flush),
        (NtServiceId::WaitsForPipe, wait_for),
        (NtServiceId::TellsPipe, tell),
        (NtServiceId::LooksIntoPipe, look_into),
    ];
    let its = all.into_iter().find(|(its, _)| *its == which);
    let (_, answers) = its.ok_or(Early::Unwritten)?;
    answers(cx, me, call)
}
/// `CreateNamedPipeW`: a [`NewNamedPipe`]. It gives back a handle, and whether the name was there already.
fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let session = &me.process.session;
    let wanted = wanted(cx, me, call)?;
    let room = Room::new(&mut cx.at, &session.records)?;
    let made = new_server(cx, &me.process.kind.pipes, session, wanted);
    let (server, was_there) = made.map_err(NoServer::said)?;
    let its = Object::Named(Sided::Server(server));
    let handles = &me.process.handles;
    let handle = handles.with(&mut cx.at, |all, _| all.add(room, its))?;
    cx.regs().gives([handle.as_u64(), was_there.into()]);
    Ok(())
}
#[inline(never)]
fn wanted<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<Wanted<S>, Early> {
    let [from, ..] = call.first;
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let from = range(from, size_of::<NewNamedPipe>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, from);
    let new: Result<NewNamedPipe, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let new = new.map_err(|why| not_copied(cx, why))?;
    let direction = direction_of(new.rights).ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    // As with `CreatePipe`, a room that is too large is refused.
    let size = |bytes: u32| Size::of(bytes.into()).ok_or(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
    let sizes = [size(new.to_server)?, size(new.from_server)?];
    let called = Called::read(cx, new.name.as_u64(), index_of(new.units))?;
    Ok(Wanted {
        name: PipeName::of(&mut cx.at, &called)?,
        called,
        asks: Asks {
            most: NonZeroU32::new(new.most).map_or(Most::Any, Most::Of),
            patience: Patience::of(new.patience),
            direction,
            is_first: new.is_first != 0,
        },
        sizes,
        handled: Handled {
            rights: new.rights,
            goes_on: new.goes_on != 0,
        },
        server: me.process.number,
    })
}
/// `CreateFileW` with a pipe's name. It gives back a handle.
fn open<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [from, units, rights, goes_on] = call.first;
    let handled = Handled {
        rights: PipeRights::from_u32(low_half(rights)),
        goes_on: low_half(goes_on) != 0,
    };
    // Nobody has asked Windows whether somebody who does neither takes a pipe.
    let wants = wants_of(handled.rights).ok_or(Early::Unwritten)?;
    let called = Called::read(cx, from, index_of(units))?;
    let name = PipeName::of(&mut cx.at, &called)?;
    let (session, handles) = (&me.process.session, &me.process.handles);
    let mut is_promised = false;
    let mut list = AThread::new(cx, me.stops(), session);
    let came = comes_to(&mut list, me.process.number, &name, wants, |list| {
        let room = Room::new(&mut list.cx.at, &session.records)?;
        handles.with(&mut list.cx.at, |all, _| all.promises::<1>())?;
        is_promised = true;
        Ok::<_, Early>(room)
    });
    let handle = handles.with(&mut cx.at, |all, _| match came {
        Ok((side, room)) => {
            let [handle] = all.keeps([(room, Object::Named(Sided::Comer(side, handled)))]);
            Ok(handle)
        }
        Err(why) => {
            if is_promised {
                all.drops::<1>()
            }
            Err(why)
        }
    })?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// A handle of either side.
fn named<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, handle: u64) -> Result<Sided<S>, NtStatus> {
    let handle = NtHandle::from_raw(handle);
    match (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))? {
        Object::Named(its) => Ok(its),
        Object::Input(_)
        | Object::Output(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_)
        | Object::File(_)
        | Object::Nothing(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
    }
}
/// `ConnectNamedPipe`: until somebody has come. With the address of a record, an event and what comes with the packet, it goes on after the call.
fn meet<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, record, ..] = call.first;
    match named(cx, me, handle)? {
        its @ Sided::Server(_) if record != 0 && its.listens(&mut cx.at) => {
            going::meet(cx, me, its, call)
        }
        Sided::Server(server) if record != 0 && !server.handled().goes_on => Err(Early::Unwritten),
        Sided::Server(server) => Ok(is_at(cx, me, Where::Elsewhere, |cx| {
            waits_at_the_door(cx, me.stops(), server)
        })?),
        // Nobody has asked Windows.
        Sided::Comer(..) => Err(Early::Unwritten),
    }
}
/// `WaitNamedPipeW`: until a pipe of this name is free. It takes nothing.
fn wait_for<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [from, units, milliseconds, _] = call.first;
    let called = Called::read(cx, from, index_of(units))?;
    let name = PipeName::of(&mut cx.at, &called)?;
    let patience = match low_half(milliseconds) {
        // `NMPWAIT_USE_DEFAULT_WAIT`.
        0 => None,
        some => Some(Patience::of(some)),
    };
    let mut list = AThread::new(cx, me.stops(), &me.process.session);
    match begins_to_wait(&mut list, &name, patience)? {
        None => Ok(()),
        Some(its) => Ok(waits(&mut list, its)?),
    }
}
/// `GetNamedPipeClientProcessId` and `GetNamedPipeServerProcessId`.
fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let its = named(cx, me, handle)?;
    let (comer, server) = (its.inside().comer(&mut cx.at), its.inside().server);
    let both = if wrong!(TheTwoProgramsChangePlaces) {
        [server.id(), comer.map_or(0, |its| its.id())]
    } else {
        [comer.map_or(0, |its| its.id()), server.id()]
    };
    cx.regs().gives(both.map(u64::from));
    Ok(())
}
/// `PeekNamedPipe`: how many bytes a handle could read now.
fn look_into<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    let end = match its {
        Object::ReadEnd(end) => Some(end),
        Object::Named(its) => {
            if its.listens(&mut cx.at) {
                return Err(NtStatus::STATUS_INVALID_PIPE_STATE.into());
            }
            its.reads().cloned()
        }
        Object::WriteEnd(_) => None,
        // What comes to a program from outside of the machine nobody can look into yet. Of the others nobody has asked Windows.
        Object::Input(_) | Object::Output(_) | Object::File(_) | Object::Nothing(_) => {
            return Err(Early::Unwritten);
        }
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into());
        }
    };
    let end = end.ok_or(NtStatus::STATUS_ACCESS_DENIED)?;
    // This comes first: bytes that are there before the other side goes are there for whoever looks later.
    let is_broken = end.is_broken(&mut cx.at);
    let bytes = end.bytes(cx, me.stops())?;
    if bytes == 0 && is_broken {
        return Err(NtStatus::STATUS_PIPE_BROKEN.into());
    }
    cx.regs().gives([bytes, 0]);
    Ok(())
}

record! {
    /// `FILE_PIPE_LOCAL_INFORMATION`.
    ///
    /// Bare: numbers for programs, as the page has them. Those of bytes are counts.
    pub(crate) struct Local {
        /// Bytes, and no messages.
        kind: u32,
        configuration: u32,
        most: u32,
        now: u32,
        in_room: u32,
        there: u32,
        out_room: u32,
        left: u32,
        state: u32,
        end: u32,
    }
}
impl<S: Sys> Inside<S> {
    /// Bare: `configuration` and `most` in a [`Local`].
    fn as_made(&self) -> (u32, u32) {
        let configuration = match self.asks.direction {
            Direction::ToTheServer => 0,
            Direction::FromTheServer => 1,
            Direction::Both => 2,
        };
        let most = match self.asks.most {
            Most::Of(most) => most.get(),
            Most::Any => u32::MAX,
        };
        (configuration, most)
    }
}
impl<S: Sys> Sided<S> {
    /// `FilePipeLocalInformation`. "In" is what this side reads, and "out" what it writes.
    ///
    /// `left` is the room for the pipe's bytes. On Windows a read that waits takes some of it (`docs/windows.md`).
    ///
    /// Whoever counts bytes may have to wait. This side has gone by then, so that nobody misses the end of its last handle.
    pub(crate) fn local(self, cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<Local, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        const LISTENS: u32 = 2;
        const IS_CONNECTED: u32 = 3;
        const IS_CLOSING: u32 = 4;
        let inside = self.inside().clone();
        let (_, now) = inside.how_is(&mut cx.at);
        let state = if self.listens(&mut cx.at) {
            LISTENS
        } else if self.others_gone(&mut cx.at) {
            IS_CLOSING
        } else {
            IS_CONNECTED
        };
        let ([incoming, outgoing], end) = match (&self, inside.sizes) {
            (Sided::Server(_), [to, from]) => ([to, from], 1),
            (Sided::Comer(..), [to, from]) => ([from, to], 0),
        };
        let (reads, writes) = self.ends();
        let (reads, writes) = (reads.cloned(), writes.cloned());
        drop(self);
        let there = match reads {
            Some(end) => end.bytes(cx, me.stops())?,
            None => 0,
        };
        let unread = match writes {
            Some(end) if !wrong!(APipeIsAlwaysEmpty) => end.bytes(cx, me.stops())?,
            Some(_) | None => 0,
        };
        // A write that waits has more in the pipe than its size.
        let left = outgoing.bytes().saturating_sub(unread);
        let number = |bytes: u64| u32::try_from(bytes).unwrap_or(u32::MAX);
        let (configuration, most) = inside.as_made();
        Ok(Local {
            kind: 0,
            configuration,
            most,
            now,
            in_room: number(incoming.bytes()),
            there: number(there),
            out_room: number(outgoing.bytes()),
            left: number(left),
            state,
            end,
        })
    }
}
/// `FileNameInformation`: how many bytes the name has, and the name with a backslash before it, as its server has written it. A name that doesn't fit is cut.
/// `at` is where the answer goes, and `block` where the call says how long it is.
///
/// Bare: `room` counts bytes.
pub(crate) fn tell_name<S: Sys>(
    cx: &mut Cx<'_, S>,
    inside: &Inside<S>,
    (at, room): (GuestVa, usize),
    block: UserRange,
) -> Result<(), Early> {
    const BACKSLASH: u16 = 0x5c;
    let called = inside.called.bytes();
    let before = size_of::<u32>().saturating_add(size_of::<u16>());
    let len = called.len().saturating_add(size_of::<u16>());
    let fits = room.saturating_sub(before).min(called.len());
    // No half of a unit.
    let fits = fits & !1;
    let all = before.saturating_add(fits);
    let to = probe_writable(cx, at.as_u64(), all)?;
    let mut to = Transfer::new(&cx.space, to);
    let len = u32::try_from(len).unwrap_or(u32::MAX);
    let some = must(called.get(..fits), "no more than there is");
    let done = (to.put_bytes(&mut cx.at, &cx.me, bytes_of(&len)))
        .and_then(|()| to.put_bytes(&mut cx.at, &cx.me, bytes_of(&BACKSLASH)))
        .and_then(|()| to.put_bytes(&mut cx.at, &cx.me, some));
    done.map_err(|why| not_copied(cx, why))?;
    let is_cut = fits < called.len() && !wrong!(ACutPipesNameLooksWhole);
    if is_cut {
        says_status(cx, block, NtStatus::STATUS_BUFFER_OVERFLOW, all)?;
        return Err(NtStatus::STATUS_BUFFER_OVERFLOW.into());
    }
    says_status(cx, block, NtStatus::STATUS_SUCCESS, all)
}

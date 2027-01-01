//! Sockets that listen, connect, and move bytes. **Each of these calls answers at once,** and no library of ours asks for one yet: Node and Go wait for a connection with a record and a port, and that
//! comes with the next piece.
//!
//! **The core has the queue, both ends and their bytes** (`carrick_net`). What an answer means for a program of Windows is in [`socket_rules`](carrick_nt_user::socket_rules).
//!
//! **Each connect and each `listen` has a face of its own here.** The core shows there what becomes of it, and nobody watches one before there are operations.
use super::{
    Has, Here, Holds, Inside, Listened, ListensThere, No, Socket, connects, lets, listens, written,
};
use crate::{
    door::{self, Early},
    nt::NtThread,
    regs::{AskedRegs, Call, NtRegs},
    stops::Over,
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, StreamEnd, half::Begins, lookout::There};
use carrick_mem::{Ref, Sys, Transfer, UserRange};
use carrick_net::{
    BeforeABreak, Began, By, CantListen, Connected, Direction, IfFull, ItsClaim, Listening, Most,
    Moved, No as NoWay, NotOurs, Ours, ROOM, Ready, Shows, Why,
};
use carrick_nt_abi::{NtHandle, NtStatus, Win32Error};
use carrick_nt_user::socket_rules::{
    self as rules, Ends, Finds, Going, Heard, Left, Reads, Side, Stands, Wish,
};
use carrick_sync::{At, Ended, MayAllocate, Until};
use carrick_wire::{low_half, must, stop, wrong};

/// Somebody who listens, and how many its program wants in the queue.
impl<S: Sys, L: MayAllocate> ListensThere for Here<'_, '_, S, L, Most> {
    fn listens(&mut self, its: &Ref<Listening<S>>, claim: ItsClaim<S>) -> Listened<ItsClaim<S>> {
        // What a socket of ours lets stand beside it is the same with each wish.
        match its.listens(self.at, (claim, lets(Wish::Nothing))) {
            Ok(Began::Listens) => Listened::Well,
            Ok(Began::Closed) => Listened::Closed,
            Ok(Began::Stopped(_)) => stop("a listener of Windows only ends with its socket"),
            Err((CantListen::Taken, claim)) => Listened::Taken(claim),
            Err((CantListen::Already(_), _)) => stop("each `listen` has a new face"),
        }
    }
    fn has_another_length(&mut self, its: &Ref<Listening<S>>) {
        its.has_room_for(self.at, self.brings)
    }
}
/// `listen`: a socket, and how many may stand in its queue.
pub(super) fn listen<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, many, ..] = call.first;
    let socket = me.process.socket(&mut cx.at, NtHandle::from_raw(handle))?;
    let most = Most::new(rules::queue(low_half(many).cast_signed()));
    let most = must(most, "the shortest queue has one place");
    let kind = me.process.kind;
    let bytes = cx.process().container().tally().clone();
    let by = By {
        bytes: &bytes,
        itself: &socket.net.purse,
    };
    // All the memory comes before the turn.
    let face = kind.faces.new_one(&mut cx.at)?;
    let new = (kind.listeners).new_one(&mut cx.at, &face, most, by)?;
    let done = socket.in_its_turn(cx, me, |at| {
        let (socket, brings) = (&*socket, most);
        listens(&mut Here { socket, at, brings }, &new)
    })?;
    Ok(done?)
}

/// `ConnectEx`, as far as it's over at once: a socket, where the address is, and how many bytes that has.
pub(super) fn connect<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, at, len, _] = call.first;
    let socket = me.process.socket(&mut cx.at, NtHandle::from_raw(handle))?;
    let to = match written(cx, at, len)? {
        None => None,
        // Nobody has asked Windows about port 0, and there is no other machine yet.
        Some((_, None)) => return Err(Early::Unwritten),
        Some((ip, Some(port))) => {
            let ours = Ours::new(ip.into());
            Some((ours.map_err(|NotOurs| Early::Unwritten)?, port))
        }
    };
    let (kind, net) = (me.process.kind, &socket.net);
    let bytes = cx.process().container().tally().clone();
    let face = kind.faces.new_one(&mut cx.at)?;
    let may = |its: &mut Inside<Socket<S>>| Ok(its.stands.connects()?);
    let goes = |here: &mut Here<'_, '_, S, _, ()>| {
        let to = to.ok_or_else(|| ends(Ends::NoSuchAddress))?;
        let from = here.with(|its| its.has.address().map(|its| its.end));
        let from = must(from, "a bound socket knows its address");
        let its = carrick_net::connects(
            &net.ports,
            here.at,
            &face,
            (from, to),
            IfFull::SaysSo,
            |at, client, server| {
                let by = By {
                    bytes: &bytes,
                    itself: &net.purse,
                };
                let both = kind.ways.connects(at, client, ROOM, [by, server])?;
                Ready::new(at, both, &net.purse)
            },
        );
        let (finds, end) = match its {
            Ok(its) => (Finds::Room, Some(its.end())),
            Err(NoWay::Full) => (Finds::AFullQueue, None),
            Err(NoWay::NobodyListens) => (Finds::Nobody, None),
            Err(NoWay::OutOfMemory(why)) => return Err(why.into()),
            Err(NoWay::Already(_) | NoWay::Stopped | NoWay::Ended(_)) => {
                stop("a connect has a new face, and never waits")
            }
        };
        rules::comes(finds).map_err(ends)?;
        Ok(must(end, "whoever comes has an end"))
    };
    let stands = Stands::after_a_connect(Ok(()));
    socket.in_its_turn(cx, me, |at| {
        let (socket, brings) = (&*socket, ());
        connects(&mut Here { socket, at, brings }, may, goes, stands)
    })?
}
fn ends(why: Ends) -> Early {
    rules::status(Going::Connect, why).into()
}

/// `AcceptEx`, as far as it's over at once: a socket that listens, and a new one that gets the first connection in the queue. If there is none, the program hears that it would wait.
pub(super) fn accept<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [at, into, ..] = call.first.map(NtHandle::from_raw);
    let listener = me.process.socket(&mut cx.at, at)?;
    let into = me.process.socket(&mut cx.at, into)?;
    let (stands, listening) = (listener.inside).with(&mut cx.at, |its, _| {
        its.is_there()?;
        let listening = match &its.has {
            Has::Listens(its, _) => Some(its.clone()),
            Has::Nothing | Has::Port(_) | Has::Joined(..) => None,
        };
        Ok::<_, No>((its.stands, listening))
    })?;
    let may = |its: &mut Inside<Socket<S>>| Ok(stands.accepts(its.stands)?);
    let comes = |here: &mut Here<'_, '_, S, _, ()>| {
        let listening = must(listening, "whoever listens has a listener");
        first_of(here.at, &listener, &listening)
    };
    let done = into.in_its_turn(cx, me, |at| {
        let (socket, brings) = (&*into, ());
        connects(
            &mut Here { socket, at, brings },
            may,
            comes,
            Stands::Accepted,
        )
    })?;
    Ok(done?)
}

/// The first one in the queue of this socket.
pub(super) fn first_of<S: Sys, L: MayAllocate>(
    at: &mut At<'_, L>,
    listener: &Socket<S>,
    its: &Listening<S>,
) -> Result<Ref<Connected<S>>, No> {
    match its.accepts_at_once(at) {
        Ok(Some(its)) => Ok(its.end),
        Ok(None) => Err(No::Because(Win32Error::SOCKETS_WOULD_WAIT)),
        // Its last handle has gone. Or another thread is in the middle of its `listen`, and then this hears what it would have heard before that.
        Err(NoWay::Stopped) => {
            listener.inside.with(at, |its, _| its.is_there())?;
            Err(No::Because(Win32Error::SOCKETS_INVALID))
        }
        Err(
            NoWay::Already(_)
            | NoWay::NobodyListens
            | NoWay::Full
            | NoWay::Ended(_)
            | NoWay::OutOfMemory(_),
        ) => stop("an accept that doesn't wait hears of nothing else"),
    }
}

/// A socket's end of a connection.
fn joined<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    handle: u64,
) -> Result<Ref<Connected<S>>, Early> {
    let socket = me.process.socket(&mut cx.at, NtHandle::from_raw(handle))?;
    let end = (socket.inside).with(&mut cx.at, |its, _| {
        its.is_there()?;
        match &its.has {
            Has::Joined(end, _) => Ok(end.clone()),
            // "The socket is not connected" (`WSARecv`).
            Has::Nothing | Has::Port(_) | Has::Listens(..) => {
                Err(No::Because(Win32Error::SOCKETS_NOT_CONNECTED))
            }
        }
    });
    Ok(end?)
}
/// What our rules say of an end that shows this.
fn side(shows: &Shows) -> Side {
    let heard = |direction| match direction {
        Direction::Open => Heard::Open,
        Direction::Ended => Heard::Ended,
        Direction::Broken => Heard::Broken,
    };
    Side::of(heard(shows.comes), heard(shows.goes))
}
/// The bytes of a call: where they are, and how many.
fn bytes_at(at: u64, len: u64) -> Result<UserRange, Early> {
    // A buffer's length is an `ULONG`.
    let len = door::index_of(len);
    Ok(door::range(at, len).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?)
}
/// Why nothing has moved.
enum Nothing {
    /// It would wait.
    Waits,
    /// This end or the other one has ended it. The face says how.
    Over,
}
/// How many bytes have moved. If there are some, whatever has stopped the call is for the next one to hear.
///
/// Bare: a count of bytes.
fn moved<S: Sys>(cx: &mut Cx<'_, S>, moved: Moved) -> Result<Result<usize, Nothing>, Early> {
    match moved.why {
        _ if moved.bytes > 0 => Ok(Ok(moved.bytes)),
        Why::Done => Ok(Ok(0)),
        Why::WouldWait => Ok(Err(Nothing::Waits)),
        Why::Ended | Why::Broken => Ok(Err(Nothing::Over)),
        Why::NoPage => Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES.into()),
        Why::Stopped(why) => Err(door::not_sent(cx, why)),
        Why::Pause | Why::Closed => stop("only a call that waits hears that"),
    }
}
/// Lets a thread be stopped while it stands in line for its turn at the bytes. Nothing has moved then.
fn in_line(moved: Moved) -> Result<Moved, Ended> {
    if moved.bytes == 0
        && let Why::Stopped(StreamEnd::Ended(why)) = moved.why
    {
        return Err(why);
    }
    Ok(moved)
}
fn is_dying(_: Over) -> Early {
    Early::Dying
}

/// `WSARecv` without a record, for a socket that never waits. It gives back how many bytes have come. 0 is the end, but for a call that wants none.
pub(super) fn receive<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs:
        AskedRegs<Extra = <S::A as Arch>::Extra> + NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, at, len, _] = call.first;
    let end = joined(cx, me, handle)?;
    let to = bytes_at(at, len)?;
    let shows = end.looks(&mut cx.at);
    let left = |there| match there {
        There::Something => Left::Some,
        There::Nothing => Left::Nothing,
    };
    // A break is said before any byte that came before it. It never goes away, so what this says still holds below.
    let hears = if wrong!(ABreakIsReadLater) {
        Reads::Bytes
    } else {
        reads(&shows, left(shows.bytes))?
    };
    let count = if to.is_empty() {
        match hears {
            Reads::Bytes | Reads::TheEnd => Ok(0),
            Reads::Waits => Err(Nothing::Waits),
        }
    } else {
        let before = if wrong!(ABreakIsReadLater) {
            BeforeABreak::CanBeRead
        } else {
            BeforeABreak::AreLost
        };
        let all = me.stops().waits(cx, Until::default(), |cx, _| {
            let mut to = Transfer::new(&cx.space, to);
            let begins = (Begins::New, before);
            in_line(end.reads(&mut cx.at, &cx.me, &mut to, begins, |_| None))
        });
        moved(cx, all.map_err(is_dying)?)?
    };
    let count = match count {
        Ok(count) => count,
        Err(Nothing::Waits) => return Err(no(Win32Error::SOCKETS_WOULD_WAIT)),
        // The core has just said that nothing more comes, and why is there now.
        Err(Nothing::Over) => {
            let shows = end.looks(&mut cx.at);
            reads(&shows, Left::Nothing)?;
            0
        }
    };
    cx.regs().gives([count as u64, 0]);
    Ok(())
}
fn reads(shows: &Shows, unread: Left) -> Result<Reads, Early> {
    side(shows).reads(unread).map_err(no)
}
fn no(why: Win32Error) -> Early {
    why.as_status().into()
}
/// `WSASend` without a record, for a socket that never waits. It gives back how many bytes have gone. That can be a part of them: what there is room for.
pub(super) fn send<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs:
        AskedRegs<Extra = <S::A as Arch>::Extra> + NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, at, len, _] = call.first;
    let end = joined(cx, me, handle)?;
    let from = bytes_at(at, len)?;
    let may = |cx: &mut Cx<'_, S>| {
        let shows = end.looks(&mut cx.at);
        side(&shows).sends(Left::Some).map(drop).map_err(no)
    };
    may(cx)?;
    let all = me.stops().waits(cx, Until::default(), |cx, _| {
        let mut from = Transfer::new(&cx.space, from);
        in_line(end.writes(&mut cx.at, &cx.me, &mut from, Begins::New, |_| None))
    });
    let count = match moved(cx, all.map_err(is_dying)?)? {
        Ok(count) => count,
        Err(Nothing::Waits) => return Err(no(Win32Error::SOCKETS_WOULD_WAIT)),
        Err(Nothing::Over) => {
            may(cx)?;
            stop("nothing can be sent, and nobody says why")
        }
    };
    cx.regs().gives([count as u64, 0]);
    Ok(())
}
/// `shutdown` of the sending. What has gone before is read first. It never fails at a connection, whatever the other side has done.
pub(super) fn shut<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first;
    let end = joined(cx, me, handle)?;
    let done = me.stops().waits(cx, Until::default(), |cx, _| {
        end.ends_sending(&mut cx.at, &cx.me)
    });
    done.map_err(is_dying)
}

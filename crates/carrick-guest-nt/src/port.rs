//! A completion port: packets that some threads put in, and others wait for and take out, the oldest first ("I/O Completion Ports").
//!
//! **One gate has them, and whoever puts one in lets the first waiter go in the same hold.** So a packet never lies there while somebody sleeps.
//!
//! No file is bound to one yet, so all packets come from `PostQueuedCompletionStatus`. And nobody counts how many threads run, so the limit
//! that a program gives has no effect. `docs/windows.md` says both.
use crate::{
    budget::{Amount, Budget, Full, Taken},
    door::{self, Early},
    nt::NtThread,
    objects::{Object, Room},
    regs::{AskedRegs, Call, NtRegs},
    stops::{Over, Stops},
    waits::Limit,
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, LastOut};
use carrick_mem::{Apart, Map, Pooled, Ref, Sys, TakeError, Transfer, Vacant};
use carrick_nt_abi::{NtHandle, NtStatus, OverlappedEntry};
use carrick_sync::{At, Drain, Gate, Level, MayAllocate, ObjectL, State};
use carrick_wire::{check, index, laid_out, low_half, record, sent, wrong};
use core::{mem, mem::offset_of};

/// What a program has put in. The kernel only passes it on.
///
/// Bare: only the program knows what they are. The second is called an address, and nobody looks there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Packet {
    pub(crate) key: u64,
    pub(crate) overlapped: u64,
    pub(crate) bytes: u32,
}
/// Each packet of a port has its own, and a later one has a higher one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Nth(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Open,
    /// Its handle has gone, so no packet comes any more. Of those who wait, so many more may go now.
    ///
    /// Bare: a count.
    Closing(u32),
    /// Nobody waits any more, and nobody will.
    Closed,
}
/// A packet that nobody has taken yet.
pub(crate) struct Waits<S: Sys> {
    packet: Packet,
    taken: Taken<S>,
}
/// How full a port is, and whether anybody still takes packets there.
pub(crate) struct Fill {
    /// Bare: how many packets there are, and how many more have a place.
    count: u32,
    is: Is,
}
impl Fill {
    pub(crate) const NONE: Fill = Fill {
        count: 0,
        is: Is::Open,
    };
    pub(crate) fn is_open(&self) -> bool {
        self.is == Is::Open
    }
    /// Bare: a count, and so many there may be.
    pub(crate) fn takes_a_place(&mut self, most: u32) -> Result<(), Refused> {
        if !self.is_open() {
            return Err(Refused::Closed);
        }
        if self.count == most && !wrong!(APortHasNoLimit) {
            return Err(Refused::Full);
        }
        self.count = self.count.saturating_add(1);
        Ok(())
    }
    /// A port that is closed counts nobody any more.
    pub(crate) fn gives_a_place_back(&mut self) {
        self.count = self.count.saturating_sub(1)
    }
    pub(crate) fn closes(&mut self) {
        *self = Fill {
            count: 0,
            is: Is::Closing(0),
        }
    }
    #[cfg(test)]
    pub(crate) fn count(&self) -> u32 {
        self.count
    }
}
struct Packets<S: Sys> {
    all: Map<Nth, Waits<S>, S>,
    fill: Fill,
    next: Nth,
}
/// What a thread gets that has waited.
pub(crate) enum Got<S: Sys> {
    /// The memory that it lay in goes only after the hold, and doesn't count any more then.
    Packet(
        Packet,
        #[expect(dead_code, reason = "it's dropped")] (Vacant<Nth, Waits<S>, S>, Taken<S>),
    ),
    /// None, and there will be none.
    Closed,
}
impl<S: Sys> State for Packets<S> {
    type Shared = ();
    type Want = ();
    type Got = Got<S>;
    const NAME: &'static str = "a completion port";
    /// All of them want the same. So whoever puts a packet in looks no further than to the first one who can't go.
    const FIFO: bool = true;
    fn ready(&self, _: &(), _: &()) -> bool {
        let hears_the_end = match self.fill.is {
            Is::Open => false,
            Is::Closing(more) => more > 0,
            Is::Closed => true,
        };
        hears_the_end && !wrong!(AClosedPortTellsNobody) || self.first().is_some()
    }
    fn take(&mut self, _: &(), _: &()) -> Got<S> {
        if let Is::Closing(more) = &mut self.fill.is {
            *more = more.saturating_sub(1)
        }
        let its = self.first().and_then(|first| self.all.take(&first));
        if its.is_some() && !wrong!(APacketsPlaceIsLost) {
            self.fill.gives_a_place_back()
        }
        its.map_or(Got::Closed, |(room, its)| {
            Got::Packet(its.packet, (room, its.taken))
        })
    }
}
impl<S: Sys> Packets<S> {
    fn first(&self) -> Option<Nth> {
        if wrong!(TheNewestPacketComesFirst) {
            return self.all.up_to(&Nth(u64::MAX)).map(|(last, _)| *last);
        }
        self.all.starting_at(&Nth(0)).map(|(first, _)| *first)
    }
}

pub(crate) struct Port<S: Sys> {
    packets: Gate<Packets<S>, ObjectL, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Port<S> {
    /// It was closed before, and whoever came later has found it so. So it's empty.
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let left = self.packets.with(at, |packets, _| packets.first());
        check(left.is_none(), "a completion port went away with packets")
    }
}
/// Why a packet stays out.
pub(crate) enum Refused {
    Closed,
    /// It has [`Port::MOST`], or its container has as many as it may.
    Full,
    NoMemory,
    /// Somebody has ended the thread that brings it.
    Dying,
}
impl From<Full> for Refused {
    fn from(_: Full) -> Self {
        Refused::Full
    }
}
impl From<TakeError> for Refused {
    fn from(why: TakeError) -> Self {
        match why {
            TakeError::NoMemory => Refused::NoMemory,
            TakeError::Killed(_) => Refused::Dying,
        }
    }
}
impl<S: Sys> Port<S> {
    /// How many packets one port holds at most. Microsoft names no limit, and the number is our own.
    ///
    /// Bare: a count.
    const MOST: u32 = 65_536;
    pub(crate) fn new(taken: Taken<S>) -> Port<S> {
        let none = Packets {
            all: Map::default(),
            fill: Fill::NONE,
            next: Nth(0),
        };
        Port {
            packets: Gate::new(none),
            _taken: taken,
        }
    }
    /// Its memory is there before the hold. `all` counts the packets of all ports that belong together.
    pub(crate) fn put<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        all: &Ref<Budget<S>>,
        packet: Packet,
    ) -> Result<(), Refused> {
        let taken = Budget::takes(
            all,
            if wrong!(APacketCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            },
        )?;
        let room = Vacant::new(at)?;
        self.packets.with(at, |packets, _| {
            packets.fill.takes_a_place(Self::MOST)?;
            let nth = packets.next;
            packets.next = Nth(nth.0.saturating_add(1));
            let before = packets.all.insert(room, nth, Waits { packet, taken });
            check(before.is_none(), "two packets are the same one");
            Ok(())
        })
    }
    /// Nobody gets a packet from now on. Whoever waits hears of it, and what is left goes, both a stretch at a time.
    fn close<H: Level>(&self, at: &mut At<'_, H>) -> Closing<'_, S> {
        let packets = self.packets.with(at, |packets, _| {
            packets.fill.closes();
            mem::take(&mut packets.all)
        });
        let left = packets.apart();
        Closing { port: self, left }
    }
}
/// A port whose handle has gone. Whoever has this goes on until it's done, also if they are killed meanwhile.
struct Closing<'p, S: Sys> {
    port: &'p Port<S>,
    /// Packets that nobody gets.
    left: Apart<Nth, Waits<S>, S>,
}
impl<S: Sys> Closing<'_, S> {
    const IN_ONE_STRETCH: u8 = 64;
    /// If there may be more, the caller has to pause before the next stretch.
    fn goes_on<H: Level>(&mut self, at: &mut At<'_, H>) -> bool {
        let more = if wrong!(AllHearOfItAtOnce) {
            u32::MAX
        } else {
            Self::IN_ONE_STRETCH.into()
        };
        let somebody_waits = self.port.packets.with(at, |packets, _| {
            let is = &mut packets.fill.is;
            *is = match *is {
                Is::Closing(0) => Is::Closing(more),
                // The last stretch was longer than the queue.
                Is::Open | Is::Closing(_) | Is::Closed => Is::Closed,
            };
            *is != Is::Closed
        });
        let most = Self::IN_ONE_STRETCH.into();
        self.left.by_ref().take(most).count() == most || somebody_waits
    }
}

/// One whose handle has been closed. A program goes on while it's at it, and is killed only after that.
pub(crate) fn let_go<S: Sys>(cx: &mut Cx<'_, S>, port: &Port<S>) -> Result<(), Early> {
    let mut end = Ok(());
    let mut its = port.close(&mut cx.at);
    while its.goes_on(&mut cx.at) {
        end = end.and(cx.breathe().map_err(|_| Early::Dying))
    }
    end
}
/// The same as the process ends.
pub(crate) fn let_go_at_the_end<S: Sys>(last: &mut LastOut<'_, S>, port: &Port<S>) {
    let mut its = port.close(&mut last.at());
    while its.goes_on(&mut last.at()) {
        last.pauses()
    }
}

record! {
    /// `OVERLAPPED_ENTRY`.
    ///
    /// Bare: whatever the program has put in. Nothing says what `internal` is, and ours is 0.
    struct Entry {
        key: u64,
        overlapped: u64,
        internal: u64,
        bytes: u32,
        zero: u32,
    }
}
const ENTRY: u64 = size_of::<Entry>() as u64;
const _: () = {
    laid_out(size_of::<Entry>() == size_of::<OverlappedEntry>());
    laid_out(offset_of!(Entry, overlapped) == offset_of!(OverlappedEntry, overlapped));
    laid_out(offset_of!(Entry, bytes) == offset_of!(OverlappedEntry, bytes));
};

/// A new port. Its maker gets a handle.
pub(crate) fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let session = &me.process.session;
    let room = Room::new(&mut cx.at, &session.records)?;
    let taken = session.takes(if wrong!(APortCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let port = Ref::new(&mut cx.at, &me.process.kind.ports, Port::new(taken))?;
    let its = &me.process.handles;
    let handle = its.with(&mut cx.at, |all, _| all.add(room, Object::Port(port)))?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// Puts one packet in.
pub(crate) fn put<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [port, bytes, key, overlapped] = call.first;
    let port = me.process.port(&mut cx.at, NtHandle::from_raw(port))?;
    let packet = Packet {
        key,
        overlapped,
        bytes: low_half(bytes),
    };
    let refused = match port.put(&mut cx.at, &me.process.session.packets, packet) {
        Ok(()) => return Ok(()),
        Err(Refused::Dying) => return Err(Early::Dying),
        Err(Refused::Closed) => NtStatus::STATUS_INVALID_HANDLE,
        Err(Refused::Full | Refused::NoMemory) => NtStatus::STATUS_INSUFFICIENT_RESOURCES,
    };
    Err(refused.into())
}
/// Waits for a packet, and takes all that are there then, up to as many as there is room for. It looks at the whole room before it takes
/// one, so none is lost because a program has given a wrong address.
pub(crate) fn take<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [port, entries, room, milliseconds] = call.first;
    let port = me.process.port(&mut cx.at, NtHandle::from_raw(port))?;
    let room = low_half(room);
    if room == 0 {
        return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
    }
    if !wrong!(APacketIsTakenForNowhere) {
        let len = u64::from(room).saturating_mul(ENTRY);
        door::has_room(cx, entries, index(len))?
    }
    let limit = if wrong!(ACallLosesItsTime) {
        Limit::Now
    } else {
        Limit::of(low_half(milliseconds))
    };
    let mut got = Some(waits(cx, me.stops(), &port, limit)?);
    let mut to = entries;
    let mut count = 0u32;
    while let Some(Got::Packet(packet, _)) = got {
        give(cx, to, packet)?;
        count = count.saturating_add(1);
        if count == room || wrong!(OnlyOneComesOut) {
            break;
        }
        to = to.saturating_add(ENTRY);
        if count.is_multiple_of(IN_ONE_STRETCH) {
            cx.breathe().map_err(|_| Early::Dying)?
        }
        got = port.packets.try_now(&mut cx.at, &());
    }
    if count == 0 {
        return Err(NtStatus::STATUS_ABANDONED_WAIT_0.into());
    }
    cx.regs().gives([count.into(), 0]);
    Ok(())
}
/// So many packets go out before others get a turn.
const IN_ONE_STRETCH: u32 = 64;
#[inline(never)]
fn waits<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    port: &Port<S>,
    limit: Limit,
) -> Result<Got<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let nothing = Early::Refused(NtStatus::STATUS_TIMEOUT);
    if limit == Limit::Now || wrong!(NobodyWaits) {
        return port.packets.try_now(&mut cx.at, &()).ok_or(nothing);
    }
    let until = limit.until(cx);
    let got = mine.waits(cx, until, |cx, until| {
        port.packets.wait(&mut cx.at, &cx.me, (), until)
    });
    got.map_err(|why| match why {
        Over::Time => nothing,
        Over::Dying => Early::Dying,
    })
}
/// One packet, to its place.
#[inline(never)]
fn give<S: Sys>(cx: &mut Cx<'_, S>, to: u64, packet: Packet) -> Result<(), Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let to = door::range(to, size_of::<Entry>()).ok_or(nowhere)?;
    let mut to = Transfer::new(&cx.space, to);
    let entry = Entry {
        key: packet.key,
        overlapped: packet.overlapped,
        internal: 0,
        bytes: packet.bytes,
        zero: 0,
    };
    sent(entry, |from| to.put(&mut cx.at, &cx.me, from)).map_err(|why| door::not_copied(cx, why))
}

#[cfg(test)]
mod tests;

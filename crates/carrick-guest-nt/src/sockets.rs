//! Sockets, before anybody connects: one is made, gets an address, remembers what its program has asked for, and goes.
//!
//! **Who owns what.** Who has which port is in the core's table, one for all programs that were started together. Everything else is in the [`Socket`]: how far it has come, its options, how many
//! handles it has, and its claim on a port. All copies of its handle share that, also in other programs.
//!
//! **A bind takes more than one hold,** because the socket and the table each have a short lock, and nobody has both. So a socket has a turn too, which may sleep: two binds of one socket come one
//! after the other, and the second one hears what has become of the first.
//!
//! **Its last handle can go in the middle of a bind.** A close never waits for the turn. It marks the socket as closed and takes the claim out, if there is one. The bind sees the mark as it puts its
//! claim in, and closes that itself. So each claim is closed once, and by a call. The port is free when the call comes back.
//!
//! **Nobody waits for news here,** so nobody has to be woken, but for whoever is next in the turn.
//!
//! The rules are written once, for any lock: [`binds`] and [`goes`]. The kernel runs them with its own, and `model` with loom's.
use crate::{
    budget::{Amount, Taken},
    door::{self, Early},
    nt::{Nt, NtThread},
    objects::{self, GoesAlong, HandleCount, Object, Room, adds},
    regs::{AskedRegs, Call, NtRegs},
    stops::Over,
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, LastOut};
use carrick_mem::{Pooled, Purse, Ref, Sys, Transfer};
use carrick_net::{
    Claim, Host, Ipv4Addr, Lets, Listens, Network, NoPort, NotOurs, Pass, Port, PortRange,
    Room as PortRoom, Takes, Wants, Which,
};
use carrick_nt_abi::{NtHandle, NtServiceId, NtStatus, SocketAddress4, SocketOptions, Win32Error};
use carrick_nt_user::socket_rules::{Family, Meets, Stands, Wish, stand_beside};
use carrick_sync::{At, Drain, Law, Level, Locked, Mutex, NameL, ObjectL, Until};
use carrick_wire::{check, low_half, must, received, wrong};

#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;

/// Whoever listens. Nobody can yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nobody {}
impl Listens for Nobody {}

/// Who has which port, and who counts for the memory of that.
pub(crate) struct Net<S: Sys> {
    ports: Ref<Network<Nobody, S>>,
    purse: Ref<Purse<S>>,
}
impl<S: Sys> Clone for Net<S> {
    fn clone(&self) -> Self {
        Net {
            ports: self.ports.clone(),
            purse: self.purse.clone(),
        }
    }
}
/// The one of some programs that were started together. It comes with their first socket.
pub(crate) struct TheNet<S: Sys>(Option<Net<S>>);
impl<S: Sys> Law for TheNet<S> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> TheNet<S> {
    pub(crate) const NONE: TheNet<S> = TheNet(None);
}
impl<S: Sys> Net<S> {
    fn of(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<Net<S>, Early> {
        let the = &me.process.session.net;
        if let Some(its) = the.with(&mut cx.at, |the, _| the.0.clone()) {
            return Ok(its);
        }
        let new = Self::new(cx, me.process.kind)?;
        // Another thread may have been faster, and then its one counts. Ours goes after the hold.
        Ok(the.with(&mut cx.at, |the, _| {
            the.0.get_or_insert(new.clone()).clone()
        }))
    }
    fn new(cx: &mut Cx<'_, S>, kind: &'static Nt<S>) -> Result<Net<S>, Early> {
        let by = cx.process().container().tally().clone();
        Ok(Net {
            ports: Ref::new(&mut cx.at, &kind.networks, Network::default())?,
            purse: Ref::new(&mut cx.at, &kind.purses, Purse::new(by))?,
        })
    }
}

/// Why a socket says no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum No {
    /// Its last handle has gone.
    Closed,
    Because(Win32Error),
}
impl From<Win32Error> for No {
    fn from(why: Win32Error) -> No {
        No::Because(why)
    }
}
impl From<No> for NtStatus {
    fn from(why: No) -> NtStatus {
        match why {
            No::Closed => NtStatus::STATUS_INVALID_HANDLE,
            No::Because(why) => why.as_status(),
        }
    }
}
impl From<No> for Early {
    fn from(why: No) -> Early {
        NtStatus::from(why).into()
    }
}
/// What becomes of an option.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turns {
    On,
    Off,
}
/// What is in a socket, with any claim on a port.
pub(crate) struct Inside<C> {
    handles: HandleCount,
    stands: Stands,
    options: SocketOptions,
    /// There is one exactly as long as the socket has an address and a handle.
    claim: Option<C>,
}
impl<C> Inside<C> {
    fn new() -> Self {
        Inside {
            handles: HandleCount::NEW,
            stands: Stands::New,
            options: SocketOptions::NONE,
            claim: None,
        }
    }
    fn is_there(&self) -> Result<(), No> {
        match self.handles {
            HandleCount::Open(_) => Ok(()),
            HandleCount::Closed => Err(No::Closed),
        }
    }
    fn wish(&self) -> Wish {
        if self.options.has(SocketOptions::TOGETHER) {
            Wish::Together
        } else if self.options.has(SocketOptions::ALONE) {
            Wish::Alone
        } else {
            Wish::Nothing
        }
    }
    /// A bind begins. It has the turn, so what is said here still holds as the claim comes, but for a close.
    fn may_bind(&self, family: Family) -> Result<Wish, No> {
        self.is_there()?;
        self.stands.binds(family)?;
        Ok(self.wish())
    }
    /// The claim comes. If the last handle has gone meanwhile, whoever brings it gets it back.
    fn is_bound(&mut self, claim: C) -> Result<(), C> {
        if self.is_there().is_err() && !wrong!(NobodyLooksForAClose) {
            return Err(claim);
        }
        self.stands = Stands::Bound;
        let before = self.claim.replace(claim);
        check(before.is_none(), "a socket has two addresses");
        Ok(())
    }
    /// For each handle that has gone. With the last one goes the claim.
    fn one_less(&mut self) -> Option<C> {
        let is_last = self.handles.one_less();
        if !is_last && !wrong!(TheFirstCloseFreesAPort) {
            return None;
        }
        self.claim.take()
    }
    /// The first of two wishes stays, and the second one is refused. Each can come after the address too (`socket_options.json`). Then it's only remembered: what a claim lets pass was said as it came.
    fn sets(&mut self, one: SocketOptions, to: Turns) -> Result<(), Early> {
        self.is_there()?;
        let other = match one {
            SocketOptions::TOGETHER => SocketOptions::ALONE,
            SocketOptions::ALONE => SocketOptions::TOGETHER,
            _ => SocketOptions::NONE,
        };
        let has_the_other = other != SocketOptions::NONE && self.options.has(other);
        self.options = match to {
            Turns::On if has_the_other && !wrong!(ASocketHasTwoWishes) => {
                return Err(No::Because(Win32Error::SOCKETS_INVALID).into());
            }
            Turns::On => self.options.and(one),
            // Nobody has asked Windows about that.
            Turns::Off if has_the_other => return Err(Early::Unwritten),
            Turns::Off => self.options.without(one),
        };
        Ok(())
    }
}
impl<C> Law for Inside<C> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}

/// A socket and the table of ports, for one thread. Each of these is one hold of one lock.
pub(crate) trait Holds {
    type Claim;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Self::Claim>) -> R) -> R;
    fn claims(&mut self, wish: Wish) -> Result<Self::Claim, Win32Error>;
    /// The port is free when this comes back.
    fn closes(&mut self, claim: Self::Claim);
}
/// A socket gets an address. **Whoever calls this has the socket's turn.**
pub(crate) fn binds<H: Holds>(its: &mut H, family: Family) -> Result<(), No> {
    let wish = its.with(|its| its.may_bind(family))?;
    let claim = its.claims(wish)?;
    if let Err(claim) = its.with(|its| its.is_bound(claim)) {
        its.closes(claim);
        return Err(No::Closed);
    }
    Ok(())
}
/// A handle has gone.
pub(crate) fn goes<H: Holds>(its: &mut H) {
    if let Some(claim) = its.with(Inside::one_less) {
        its.closes(claim)
    }
}

/// A claim of ours, and its record.
pub(crate) struct Bound<S: Sys> {
    claim: Claim<Nobody, S>,
    _taken: Taken<S>,
}
pub(crate) struct Socket<S: Sys> {
    /// Whoever binds it. First this one, and then the lock of `inside` or the one of the table.
    turn: Mutex<(), NameL, S>,
    inside: Locked<Inside<Bound<S>>, ObjectL, S>,
    net: Net<S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Socket<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let has_none = self.inside.with(at, |its, _| its.claim.is_none());
        check(has_none, "a socket has gone, and still has a port")
    }
}
impl<S: Sys> Socket<S> {
    fn new(net: Net<S>, taken: Taken<S>) -> Socket<S> {
        Socket {
            turn: Mutex::new(()),
            inside: Locked::new(Inside::new()),
            net,
            _taken: taken,
        }
    }
    /// For each new handle, before it's there. It's refused if the last one has gone meanwhile.
    pub(crate) fn one_more<H: Level>(&self, at: &mut At<'_, H>) -> Result<(), NtStatus> {
        self.inside.with(at, |its, _| its.handles.one_more())
    }
    /// For each handle that has gone.
    pub(crate) fn one_less<H: Level>(&self, at: &mut At<'_, H>) {
        goes(&mut Here {
            socket: self,
            at,
            brings: None,
        })
    }
}
/// What a bind brings: where it wants to, and all the memory for that.
struct Brings<S: Sys> {
    to: (Host, Which),
    room: PortRoom<Nobody, S>,
    taken: Taken<S>,
}
/// The kernel's own locks.
struct Here<'a, 'c, S: Sys, L: Level> {
    socket: &'a Socket<S>,
    at: &'a mut At<'c, L>,
    brings: Option<Brings<S>>,
}
impl<S: Sys, L: Level> Holds for Here<'_, '_, S, L> {
    type Claim = Bound<S>;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Bound<S>>) -> R) -> R {
        self.socket.inside.with(self.at, |its, _| run(its))
    }
    fn claims(&mut self, wish: Wish) -> Result<Bound<S>, Win32Error> {
        let its = must(self.brings.take(), "a bind brings its memory");
        let (host, which) = its.to;
        let lets = lets(wish);
        let wants = Wants { host, which, lets };
        match Network::claims(&self.socket.net.ports, self.at, wants, its.room) {
            Ok(claim) => Ok(Bound {
                claim,
                _taken: its.taken,
            }),
            // "WSAENOBUFS: not enough ephemeral ports allocated for the bind" (`bind`).
            Err(NoPort::NoneLeft) => Err(Win32Error::SOCKETS_NO_ROOM),
            Err(NoPort::Taken) => Err(match stand_beside(Meets::TheSame, wish) {
                Err(why) => why,
                // Ours would have let it pass, and whoever is there doesn't.
                Ok(()) => Win32Error::SOCKETS_ADDRESS_IN_USE,
            }),
        }
    }
    fn closes(&mut self, its: Bound<S>) {
        match its.claim.closes(self.at) {
            None => {}
        }
    }
}
/// What a socket lets stand beside it (`socket_meets.json`).
fn lets(wish: Wish) -> Lets {
    let pass = |how| match stand_beside(how, wish) {
        Ok(()) => Pass::Passes,
        Err(_) => Pass::Refused,
    };
    Lets {
        same_address: pass(Meets::TheSame),
        one_beside_all: pass(Meets::AllBesideOne),
        other_family: pass(Meets::AnotherFamily),
    }
}

/// From where Windows takes a port if a program wants any: "The default dynamic port range" ("Service overview and network port requirements for Windows").
const ANY: PortRange = {
    let [first, last] = [Port::new(49_152), Port::new(65_535)];
    match (first, last) {
        (Some(first), Some(last)) => match PortRange::new(first, last) {
            Some(range) => range,
            None => panic!("the last comes before the first"),
        },
        _ => panic!("0 is no port"),
    }
};
/// Where a bind wants to. `None` is an address of another family, and then nobody looks at the rest.
type Goal = Option<(Host, Which)>;
/// Reads the address that a program has written. More bytes than it has are fine, and so is every family, but it's another one (`socket_options.json`). Too few bytes are "not a valid part of the user address space" (`bind`).
#[inline(never)]
fn goal<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: u64) -> Result<Goal, Early> {
    const LEN: usize = size_of::<SocketAddress4>();
    // It's an `int`, and less than none is too few.
    let len = usize::try_from(low_half(len).cast_signed()).unwrap_or(0);
    if len < LEN {
        return Err(Win32Error::SOCKETS_FAULT.as_status().into());
    }
    let from = door::range(at, LEN).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let said: Result<SocketAddress4, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let said = said.map_err(|why| door::not_copied(cx, why))?;
    if said.family != SocketAddress4::FAMILY {
        return Ok(None);
    }
    let ip = Ipv4Addr::from(u32::from_be(said.address));
    let host = Host::new(ip.into(), Takes::ItsFamily);
    let host = host.map_err(|NotOurs| Early::from(Win32Error::SOCKETS_NO_ADDRESS.as_status()))?;
    let which = Port::new(u16::from_be(said.port)).map_or(Which::AnyOf(ANY), Which::This);
    Ok(Some((host, which)))
}

type Answers<S> = fn(&mut Cx<'_, S>, &NtThread<S>, &Call) -> Result<(), Early>;
/// The calls that are only for sockets. A function of its own, because a kernel's stack is short.
#[inline(never)]
pub(crate) fn asked<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs:
        AskedRegs<Extra = <S::A as Arch>::Extra> + NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let all: [(NtServiceId, Answers<S>); 7] = [
        (NtServiceId::MakesSocket, make),
        (NtServiceId::ClosesSocket, close),
        (NtServiceId::BindsSocket, bind),
        (NtServiceId::TellsSocketAddress, tell_address),
        (NtServiceId::TellsSocket, tell),
        (NtServiceId::SetsSocket, set),
        (NtServiceId::ListensSocket, listen),
    ];
    let its = all.into_iter().find(|(its, _)| *its == which);
    let (_, answers) = its.ok_or(Early::Unwritten)?;
    answers(cx, me, call)
}
/// `socket`, for a stream over IPv4. It gives back a handle.
fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [along, ..] = call.first;
    let session = &me.process.session;
    let room = Room::new(&mut cx.at, &session.records)?;
    let taken = session.takes(if wrong!(ASocketCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let net = Net::of(cx, me)?;
    let socket = Ref::new(
        &mut cx.at,
        &me.process.kind.sockets,
        Socket::new(net, taken),
    )?;
    let along = GoesAlong::of(low_half(along));
    let handle = adds(cx, me, room, Object::Socket(socket), along)?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}
/// `closesocket`. Whatever isn't a socket stays open.
fn close<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, ..] = call.first.map(NtHandle::from_raw);
    let its = (me.process.handles).with(&mut cx.at, |all, _| {
        let is_socket = matches!(all.get(handle)?, Object::Socket(_));
        if !is_socket && !wrong!(ASocketsCloseTakesAnything) {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH);
        }
        all.take(handle)
    })?;
    objects::let_go(cx, its)
}
/// `bind`: a socket, where the address is, and how many bytes that has.
fn bind<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, at, len, _] = call.first;
    let socket = me.process.socket(&mut cx.at, NtHandle::from_raw(handle))?;
    let goal = goal(cx, at, len)?;
    let family = goal.map_or(Family::Another, |_| Family::Own);
    let mut brings = match goal {
        None => None,
        Some(to) => Some(Brings {
            to,
            room: PortRoom::new(&mut cx.at, &socket.net.purse)?,
            taken: me
                .process
                .session
                .takes(if wrong!(ATakenPortCountsForNobody) {
                    Amount::NONE
                } else {
                    Amount::ONE
                })?,
        }),
    };
    if wrong!(NobodyHasTheTurnOfABind) {
        let (socket, at) = (&*socket, &mut cx.at);
        return Ok(binds(&mut Here { socket, at, brings }, family)?);
    }
    // It brings all of it once, when it has the turn.
    let done = me.stops().waits(cx, Until::default(), |cx, until| {
        (socket.turn).with(&mut cx.at, &cx.me, until, |(), at| {
            let (socket, brings) = (&*socket, brings.take());
            binds(&mut Here { socket, at, brings }, family)
        })
    });
    match done {
        Ok(done) => Ok(done?),
        Err(Over::Time | Over::Dying) => Err(Early::Dying),
    }
}
/// `getsockname`. It gives back the address and the port.
fn tell_address<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first.map(NtHandle::from_raw);
    let socket = me.process.socket(&mut cx.at, handle)?;
    let end = (socket.inside).with(&mut cx.at, |its, _| {
        its.is_there()?;
        its.stands.knows_its_address()?;
        let claim = must(its.claim.as_ref(), "a socket with an address has a claim");
        Ok::<_, No>(claim.claim.end())
    })?;
    let carrick_net::IpAddr::V4(ip) = end.ip else {
        return Err(Early::Unwritten);
    };
    cx.regs()
        .gives([u32::from(ip).to_be().into(), end.port.nr().into()]);
    Ok(())
}
/// What a socket remembers.
fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first.map(NtHandle::from_raw);
    let socket = me.process.socket(&mut cx.at, handle)?;
    let options = socket.inside.with(&mut cx.at, |its, _| its.options);
    cx.regs().gives([options.as_u32().into(), 0]);
    Ok(())
}
/// One option of it: its handle, which one, and whether it's there from now on.
fn set<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, one, to, _] = call.first;
    let socket = me.process.socket(&mut cx.at, NtHandle::from_raw(handle))?;
    let all = [
        SocketOptions::NEVER_WAITS,
        SocketOptions::TOGETHER,
        SocketOptions::ALONE,
    ];
    let one = SocketOptions::from_raw(low_half(one));
    if !all.contains(&one) {
        return Err(Early::Unwritten);
    }
    let to = match low_half(to) {
        0 => Turns::Off,
        _ => Turns::On,
    };
    (socket.inside).with(&mut cx.at, |its, _| its.sets(one, to))
}
/// `listen`. Whoever may gets no further yet: nobody could come.
fn listen<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, ..] = call.first.map(NtHandle::from_raw);
    let socket = me.process.socket(&mut cx.at, handle)?;
    let listens = socket.inside.with(&mut cx.at, |its, _| {
        its.is_there()?;
        its.stands.listens().map_err(No::from)
    });
    match listens? {
        Stands::Listens
        | Stands::New
        | Stands::Bound
        | Stands::Accepted
        | Stands::HasCome
        | Stands::Connected => Err(Early::Unwritten),
    }
}
/// The same as its program ends.
pub(crate) fn let_go_at_the_end<S: Sys>(last: &mut LastOut<'_, S>, socket: &Socket<S>) {
    if !wrong!(AnEndedProgramKeepsItsPorts) {
        socket.one_less(&mut last.at())
    }
}

//! Sockets: one is made, gets an address, remembers what its program has asked for, and goes. It can listen or connect too, and then it's in [`connected`]. No library of ours asks for that yet.
//!
//! **Who owns what.** Who has which port is in the core's table, one for all programs that were started together. Everything else is in the [`Socket`]: how far it has come, its options, how many
//! handles it has, and its claim on a port. Once it listens, its [`Listening`] has the claim. A connection is the core's, and the socket has one end of it. All copies of its handle share that, also in other programs.
//!
//! **A bind takes more than one hold,** because the socket and the table each have a short lock, and nobody has both. So a socket has a turn too, which may sleep: two binds of one socket come one
//! after the other, and the second one hears what has become of the first. Whoever makes a socket listen, connects it or gives it a connection has the same turn.
//!
//! **Its last handle can go in the middle of each of them.** A close never waits for the turn. It marks the socket as closed and takes out what is in it. Whoever has the turn sees the mark as it puts
//! something in, and closes that itself. A `listen` puts its [`Listening`] in before that listens, in the hold that takes the claim out. So the close finds it, and ends it, and the `listen` hears
//! that from the core. So each claim has one owner at each moment, and is closed once, and by a call. The port is free when the last of the two calls comes back.
//!
//! **Nobody waits for news here,** so nobody has to be woken, but for whoever is next in the turn. Each call answers at once.
//!
//! The rules are written once, for any lock: [`binds`], [`listens`], [`connects`] and [`goes`]. The kernel runs them with its own, and `model` with loom's.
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
    Connected, End, Host, Ipv4Addr, Its, ItsClaim, Lets, Listening, Network, NoPort, NotOurs, Pass,
    Port, PortRange, Room as PortRoom, Takes, Wants, Which,
};
use carrick_nt_abi::{NtHandle, NtServiceId, NtStatus, SocketAddress4, SocketOptions, Win32Error};
use carrick_nt_user::socket_rules::{Family, Meets, Stands, Wish, stand_beside};
use carrick_sync::{At, Drain, Law, Level, Locked, MayAllocate, Mutex, NameL, ObjectL, Until};
use carrick_wire::{check, low_half, must, received, stop, wrong};
use core::mem::replace;

mod connected;
#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;

/// Who has which port, and who counts for the memory of that.
pub(crate) struct Net<S: Sys> {
    ports: Ref<carrick_net::Net<S>>,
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
/// What a socket is made of: the kernel's own, or a model's.
pub(crate) trait Parts {
    /// On a port. Whoever has it closes it.
    type Claim;
    /// What it knows of its address. It stays as long as the socket.
    type Address;
    /// A reference to whoever listens. It has the claim.
    type Listening: Clone;
    /// One end of a connection.
    type Joined;
}
/// A claim, and what the socket knows of its address. Nobody has one of them without the other, so whoever asks for the address never comes between the two.
pub(crate) struct Bound<P: Parts> {
    claim: P::Claim,
    address: P::Address,
}
/// What goes with the last handle.
pub(crate) enum Has<P: Parts> {
    Nothing,
    Port(Bound<P>),
    /// Whoever listens has the claim.
    Listens(P::Listening, P::Address),
    /// The port is that of its bind. One that an accept has given to this socket has none: others can have the address once the listener has gone ([`Meets::Accepted`]).
    Joined(P::Joined, Option<Bound<P>>),
}
impl<P: Parts> Has<P> {
    fn address(&self) -> Option<&P::Address> {
        match self {
            Has::Port(its) | Has::Joined(_, Some(its)) => Some(&its.address),
            Has::Listens(_, address) => Some(address),
            Has::Nothing | Has::Joined(_, None) => None,
        }
    }
}
/// What is in a socket.
pub(crate) struct Inside<P: Parts> {
    handles: HandleCount,
    stands: Stands,
    options: SocketOptions,
    /// It always fits to `stands`, and is nothing as soon as the last handle has gone.
    has: Has<P>,
}
/// How a `listen` begins.
enum Begins<P: Parts> {
    /// The new one is in the socket now, and gets the claim.
    Anew(P::Claim),
    /// It listens already.
    Again(P::Listening),
}
impl<P: Parts> Inside<P> {
    fn new() -> Self {
        Inside {
            handles: HandleCount::NEW,
            stands: Stands::New,
            options: SocketOptions::NONE,
            has: Has::Nothing,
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
    /// `getsockname`. Nobody who asks has the turn.
    fn knows(&self) -> Result<&P::Address, No> {
        self.is_there()?;
        self.stands.knows_its_address()?;
        let address = self.has.address();
        Ok(must(address, "a socket with an address knows it"))
    }
    /// It gets a port. If the last handle has gone meanwhile, whoever brings that has it back.
    fn gets(&mut self, port: Bound<P>) -> Result<(), Bound<P>> {
        if self.is_there().is_err() && !wrong!(NobodyLooksForAClose) {
            return Err(port);
        }
        self.stands = Stands::Bound;
        match replace(&mut self.has, Has::Port(port)) {
            Has::Nothing => Ok(()),
            Has::Port(_) | Has::Listens(..) | Has::Joined(..) => stop("a socket has two addresses"),
        }
    }
    /// A `listen` begins. It has the turn. From this hold on a close finds `new`, and no claim.
    fn begins_to_listen(&mut self, new: &P::Listening) -> Result<Begins<P>, No> {
        self.is_there()?;
        let stands = self.stands.listens()?;
        match replace(&mut self.has, Has::Nothing) {
            Has::Port(Bound { claim, address }) => {
                self.has = Has::Listens(new.clone(), address);
                self.stands = stands;
                Ok(Begins::Anew(claim))
            }
            Has::Listens(its, address) => {
                self.has = Has::Listens(its.clone(), address);
                Ok(Begins::Again(its))
            }
            Has::Nothing | Has::Joined(..) => stop("a socket that may listen has a port"),
        }
    }
    /// A `listen` has come to nothing, and its claim comes back. Whoever calls this drops what has never listened, after the hold.
    fn doesnt_listen(&mut self, claim: P::Claim) -> Result<P::Listening, P::Claim> {
        if self.is_there().is_err() && !wrong!(NobodyLooksForAClose) {
            return Err(claim);
        }
        match replace(&mut self.has, Has::Nothing) {
            Has::Listens(its, address) => {
                self.has = Has::Port(Bound { claim, address });
                self.stands = Stands::Bound;
                Ok(its)
            }
            Has::Nothing | Has::Port(_) | Has::Joined(..) => {
                stop("a `listen` comes to nothing, and nobody has begun one")
            }
        }
    }
    /// A connect or an accept is over. A port of the socket's own stays where it is.
    fn is_joined(&mut self, its: P::Joined, stands: Stands) -> Result<(), P::Joined> {
        if self.is_there().is_err() && !wrong!(NobodyLooksForAClose) {
            return Err(its);
        }
        let port = match replace(&mut self.has, Has::Nothing) {
            Has::Port(port) => Some(port),
            Has::Nothing => None,
            Has::Listens(..) | Has::Joined(..) => stop("a socket that connects is something else"),
        };
        self.has = Has::Joined(its, port);
        self.stands = stands;
        Ok(())
    }
    /// For each handle that has gone. With the last one goes all that it has.
    fn one_less(&mut self) -> Has<P> {
        let is_last = self.handles.one_less();
        if !is_last && !wrong!(TheFirstCloseFreesAPort) {
            return Has::Nothing;
        }
        replace(&mut self.has, Has::Nothing)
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
impl<P: Parts> Law for Inside<P> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}

/// A socket and the table of ports, for one thread. Each of these is one hold of one lock.
pub(crate) trait Holds {
    type Its: Parts;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Self::Its>) -> R) -> R;
    /// The port is free when this comes back.
    fn closes(&mut self, claim: <Self::Its as Parts>::Claim);
}
/// The same for a bind, which brings its memory.
pub(crate) trait Claims: Holds {
    fn claims(&mut self, wish: Wish) -> Result<Bound<Self::Its>, Win32Error>;
}
/// The same for a `listen`. Each of these is more than one hold, and has none as it begins.
pub(crate) trait ListensThere: Holds {
    fn listens(
        &mut self,
        its: &<Self::Its as Parts>::Listening,
        claim: <Self::Its as Parts>::Claim,
    ) -> Listened<<Self::Its as Parts>::Claim>;
    fn has_another_length(&mut self, its: &<Self::Its as Parts>::Listening);
}
/// What has become of it.
pub(crate) enum Listened<C> {
    Well,
    /// The last handle has gone meanwhile, and the port is free.
    Closed,
    /// Another one listens there.
    Taken(C),
}
/// A socket gets an address. **Whoever calls this has the socket's turn,** and so does whoever calls one of the next two.
pub(crate) fn binds<H: Claims>(its: &mut H, family: Family) -> Result<(), No> {
    let wish = its.with(|its| its.may_bind(family))?;
    let port = its.claims(wish)?;
    if wrong!(ASocketIsBoundBeforeItHasAnAddress) {
        its.with(|its| its.stands = Stands::Bound)
    }
    match its.with(|its| its.gets(port)) {
        Ok(()) => Ok(()),
        Err(port) => {
            its.closes(port.claim);
            Err(No::Closed)
        }
    }
}
/// Others can come to a socket, or more or fewer of them than before. `new` is for the first time.
pub(crate) fn listens<H: ListensThere>(
    its: &mut H,
    new: &<H::Its as Parts>::Listening,
) -> Result<(), No> {
    let claim = match its.with(|its| its.begins_to_listen(new))? {
        Begins::Anew(claim) => claim,
        Begins::Again(old) => {
            if !wrong!(ASecondListenChangesNothing) {
                its.has_another_length(&old)
            }
            return Ok(());
        }
    };
    match its.listens(new, claim) {
        Listened::Well => Ok(()),
        Listened::Closed => Err(No::Closed),
        Listened::Taken(claim) => match its.with(|its| its.doesnt_listen(claim)) {
            Ok(_) => Err(Win32Error::SOCKETS_ADDRESS_IN_USE.into()),
            Err(claim) => {
                its.closes(claim);
                Err(No::Closed)
            }
        },
    }
}
/// A socket gets its end of a connection: `may` looks whether it can have one, `comes` brings it, and the socket stands so afterwards. If its last handle has gone meanwhile, nobody is at that end.
pub(crate) fn connects<H: Holds, E: From<No>>(
    its: &mut H,
    may: impl FnOnce(&mut Inside<H::Its>) -> Result<(), No>,
    comes: impl FnOnce(&mut H) -> Result<<H::Its as Parts>::Joined, E>,
    stands: Stands,
) -> Result<(), E> {
    its.with(|its| {
        its.is_there()?;
        may(its)
    })?;
    let joined = comes(its)?;
    let end = its.with(|its| its.is_joined(joined, stands));
    end.map_err(|_: <H::Its as Parts>::Joined| No::Closed.into())
}
/// A handle has gone. If nobody can come to the socket any more, the caller gets whoever listened, and ends that.
pub(crate) fn goes<H: Holds>(its: &mut H) -> Option<<H::Its as Parts>::Listening> {
    match its.with(Inside::one_less) {
        Has::Nothing => {}
        Has::Port(port) => its.closes(port.claim),
        Has::Listens(its, _) => return Some(its),
        Has::Joined(end, port) => {
            drop(end);
            if let Some(port) = port {
                its.closes(port.claim)
            }
        }
    }
    None
}

/// Where a socket is, and the record of that. It counts for as long as the socket has a handle.
pub(crate) struct Address<S: Sys> {
    end: End,
    _taken: Taken<S>,
}
pub(crate) struct Socket<S: Sys> {
    /// Whoever binds or connects it, or makes it listen. First this one, and then the lock of `inside` or one of the core's.
    turn: Mutex<(), NameL, S>,
    inside: Locked<Inside<Socket<S>>, ObjectL, S>,
    net: Net<S>,
    _taken: Taken<S>,
}
impl<S: Sys> Parts for Socket<S> {
    type Claim = ItsClaim<S>;
    type Address = Address<S>;
    type Listening = Ref<Listening<S>>;
    type Joined = Ref<Connected<S>>;
}
impl<S: Sys> Pooled for Socket<S> {
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let has_nothing = self
            .inside
            .with(at, |its, _| matches!(its.has, Has::Nothing));
        check(has_nothing, "a socket has gone, and still has a port")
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
    /// For each handle that has gone. Whoever is in a call of a listener holds that, so it's ended here, and not only dropped.
    pub(crate) fn one_less<H: MayAllocate>(&self, at: &mut At<'_, H>) {
        if let Some(listening) = self.loses_one(at)
            && !wrong!(AClosedListenerIsLeft)
        {
            listening.ends_waits(at)
        }
    }
    /// The same wherever it is, and whoever has listened goes with its last reference.
    fn loses_one<H: Level>(&self, at: &mut At<'_, H>) -> Option<Ref<Listening<S>>> {
        goes(&mut Here {
            socket: self,
            at,
            brings: (),
        })
    }
    /// Runs this in the socket's turn. Nobody has two turns at once.
    fn in_its_turn<R>(
        &self,
        cx: &mut Cx<'_, S>,
        me: &NtThread<S>,
        run: impl FnOnce(&mut At<'_, NameL>) -> R,
    ) -> Result<R, Early>
    where
        <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
    {
        if wrong!(NobodyHasASocketsTurn) {
            return Ok(run(&mut cx.at.lend()));
        }
        let mut run = Some(run);
        let done = me.stops().waits(cx, Until::default(), |cx, until| {
            (self.turn).with(&mut cx.at, &cx.me, until, |(), at| {
                run.take().map(|run| run(at))
            })
        });
        match done {
            Ok(done) => Ok(must(done, "it has the turn once")),
            Err(Over::Time | Over::Dying) => Err(Early::Dying),
        }
    }
}
/// What a bind brings: where it wants to, and all the memory for that.
struct Brings<S: Sys> {
    to: (Host, Which),
    room: PortRoom<Its<S>, S>,
    taken: Taken<S>,
}
/// The kernel's own locks.
struct Here<'a, 'c, S: Sys, L: Level, B> {
    socket: &'a Socket<S>,
    at: &'a mut At<'c, L>,
    /// What this call has with it.
    brings: B,
}
impl<S: Sys, L: Level, B> Holds for Here<'_, '_, S, L, B> {
    type Its = Socket<S>;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Socket<S>>) -> R) -> R {
        self.socket.inside.with(self.at, |its, _| run(its))
    }
    fn closes(&mut self, its: ItsClaim<S>) {
        check(
            its.closes(self.at).is_none(),
            "a socket that doesn't listen has a listener",
        )
    }
}
impl<S: Sys, L: Level> Claims for Here<'_, '_, S, L, Option<Brings<S>>> {
    fn claims(&mut self, wish: Wish) -> Result<Bound<Socket<S>>, Win32Error> {
        let its = must(self.brings.take(), "a bind brings its memory");
        let (host, which) = its.to;
        let lets = lets(wish);
        let wants = Wants { host, which, lets };
        match Network::claims(&self.socket.net.ports, self.at, wants, its.room) {
            Ok(claim) => {
                let address = Address {
                    end: claim.end(),
                    _taken: its.taken,
                };
                Ok(Bound { claim, address })
            }
            // "WSAENOBUFS: not enough ephemeral ports allocated for the bind" (`bind`).
            Err(NoPort::NoneLeft) => Err(Win32Error::SOCKETS_NO_ROOM),
            Err(NoPort::Taken) => Err(match stand_beside(Meets::TheSame, wish) {
                Err(why) => why,
                // Ours would have let it pass, and whoever is there doesn't.
                Ok(()) => Win32Error::SOCKETS_ADDRESS_IN_USE,
            }),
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
/// Where a bind wants to, as its program says it.
fn goal<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: u64) -> Result<Goal, Early> {
    let Some((ip, port)) = written(cx, at, len)? else {
        return Ok(None);
    };
    let host = Host::new(ip.into(), Takes::ItsFamily);
    let host = host.map_err(|NotOurs| Early::from(Win32Error::SOCKETS_NO_ADDRESS.as_status()))?;
    Ok(Some((host, port.map_or(Which::AnyOf(ANY), Which::This))))
}
/// An address and a port, or none for 0. `None` is one of another family.
type Written = Option<(Ipv4Addr, Option<Port>)>;
/// Reads the address that a program has written. More bytes than it has are fine, and so is every family, but it's another one (`socket_options.json`). Too few bytes are "not a valid part of the user address space" (`bind`).
#[inline(never)]
fn written<S: Sys>(cx: &mut Cx<'_, S>, at: u64, len: u64) -> Result<Written, Early> {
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
    Ok(Some((ip, Port::new(u16::from_be(said.port)))))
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
    let all: [(NtServiceId, Answers<S>); 13] = [
        (NtServiceId::MakesSocket, make),
        (NtServiceId::ClosesSocket, close),
        (NtServiceId::BindsSocket, bind),
        (NtServiceId::TellsSocketAddress, tell_address),
        (NtServiceId::TellsSocket, tell),
        (NtServiceId::SetsSocket, set),
        (NtServiceId::ListensSocket, listen),
        (NtServiceId::BeginsToListen, connected::listen),
        (NtServiceId::ConnectsSocket, connected::connect),
        (NtServiceId::AcceptsSocket, connected::accept),
        (NtServiceId::ReceivesFromSocket, connected::receive),
        (NtServiceId::SendsToSocket, connected::send),
        (NtServiceId::ShutsSocket, connected::shut),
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
    let brings = match goal {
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
    let done = socket.in_its_turn(cx, me, |at| {
        let socket = &*socket;
        binds(&mut Here { socket, at, brings }, family)
    })?;
    Ok(done?)
}
/// `getsockname`. It gives back the address and the port.
fn tell_address<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, ..] = call.first.map(NtHandle::from_raw);
    let socket = me.process.socket(&mut cx.at, handle)?;
    let end = (socket.inside).with(&mut cx.at, |its, _| its.knows().map(|its| its.end))?;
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
/// `listen`, as the library asks it. Whoever may gets no further yet: no call of the library brings anybody.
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
        // Nobody can end a listener here yet. It goes as the last reference does.
        drop(socket.loses_one(&mut last.at()))
    }
}

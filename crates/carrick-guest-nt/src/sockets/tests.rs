//! What no program can make happen for certain: a socket is closed while its bind has the port already, and hasn't told the socket. It's held there, with the kernel's own locks.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, one_of_plenty};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_net::{By, Most};
use carrick_sync::Top;
use carrick_wire::StartError;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// A word for what the program does.
const LISTENS: &[u8] = b"listens";
static DONE: AtomicU32 = AtomicU32::new(0);

/// The kernel's own, but the last handle goes once the port is taken.
struct Meanwhile<'a, 'c>(Here<'a, 'c, S, Top, Option<Brings<S>>>);
impl Holds for Meanwhile<'_, '_> {
    type Its = Socket<S>;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Socket<S>>) -> R) -> R {
        self.0.with(run)
    }
    fn closes(&mut self, claim: ItsClaim<S>) {
        self.0.closes(claim)
    }
}
impl Claims for Meanwhile<'_, '_> {
    fn claims(&mut self, wish: Wish) -> Result<Bound<Socket<S>>, Win32Error> {
        let its = self.0.claims(wish)?;
        self.0.socket.one_less(self.0.at);
        Ok(its)
    }
}
/// The same for a `listen`: another thread wants the first one of the queue before anybody can come.
struct AcceptsMeanwhile<'a, 'c>(Here<'a, 'c, S, Top, Most>);
impl Holds for AcceptsMeanwhile<'_, '_> {
    type Its = Socket<S>;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Socket<S>>) -> R) -> R {
        self.0.with(run)
    }
    fn closes(&mut self, claim: ItsClaim<S>) {
        self.0.closes(claim)
    }
}
impl ListensThere for AcceptsMeanwhile<'_, '_> {
    fn listens(&mut self, its: &Ref<Listening<S>>, claim: ItsClaim<S>) -> Listened<ItsClaim<S>> {
        let early = connected::first_of(self.0.at, self.0.socket, its);
        let why = No::Because(Win32Error::SOCKETS_INVALID);
        assert_eq!(early.err(), Some(why), "an accept before anybody listens");
        self.0.listens(its, claim)
    }
    fn has_another_length(&mut self, its: &Ref<Listening<S>>) {
        self.0.has_another_length(its)
    }
}
struct Sockets(Nt<S>);
impl Sockets {
    fn socket(
        &'static self,
        cx: &mut Cx<'_, S>,
        net: &Net<S>,
    ) -> Result<Ref<Socket<S>>, StartError> {
        let taken = one_of_plenty(&mut cx.at)?;
        let socket = Ref::new(&mut cx.at, &self.0.sockets, Socket::new(net.clone(), taken))?;
        socket.one_more(&mut cx.at).expect("it's open");
        Ok(socket)
    }
}
impl Sockets {
    /// The last handle of a listener goes while somebody is in a call of it, and so still has it.
    fn a_listener_goes(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        let net = Net::new(cx, &self.0).unwrap_or_else(|_| panic!("there is memory"));
        let bytes = cx.process().container().tally().clone();
        let by = By {
            bytes: &bytes,
            itself: &net.purse,
        };
        let face = self.0.faces.new_one(&mut cx.at)?;
        let most = Most::new(1).expect("one place");
        let its = (self.0.listeners).new_one(&mut cx.at, &face, most, by)?;
        for nth in 0..2 {
            let socket = self.socket(cx, &net)?;
            let (socket, brings) = (&*socket, brings(cx, &net)?);
            let at = &mut cx.at;
            let done = binds(&mut Here { socket, at, brings }, Family::Own);
            assert_eq!(done, Ok(()), "a closed listener has its port");
            if nth == 0 {
                let (at, brings) = (&mut cx.at, most);
                let here = Here { socket, at, brings };
                let done = listens(&mut AcceptsMeanwhile(here), &its);
                assert_eq!(done, Ok(()), "nobody else listens")
            }
            socket.one_less(&mut cx.at);
            if nth == 1 {
                // The first one is closed too, and so is whoever listened there.
                let late = connected::first_of(&mut cx.at, socket, &its);
                assert_eq!(late.err(), Some(No::Closed), "an accept after the close")
            }
        }
        drop(its);
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
fn brings(cx: &mut Cx<'_, S>, net: &Net<S>) -> Result<Option<Brings<S>>, StartError> {
    let host = Host::new(Ipv4Addr::LOCALHOST.into(), Takes::ItsFamily).expect("it's ours");
    Ok(Some(Brings {
        to: (host, Which::This(Port::new(7000).expect("a port"))),
        room: PortRoom::new(&mut cx.at, &net.purse)?,
        taken: one_of_plenty(&mut cx.at)?,
    }))
}
impl Shared for Sockets {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Sockets(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        if what == LISTENS {
            return self.a_listener_goes(cx);
        }
        let net = Net::new(cx, &self.0).unwrap_or_else(|_| panic!("there is memory"));
        let first = self.socket(cx, &net)?;
        let brings_it = brings(cx, &net)?;
        let done = binds(
            &mut Meanwhile(Here {
                socket: &first,
                at: &mut cx.at,
                brings: brings_it,
            }),
            Family::Own,
        );
        assert_eq!(done, Err(No::Closed), "a closed socket is bound");
        // So the port is free.
        let second = self.socket(cx, &net)?;
        let brings = brings(cx, &net)?;
        let done = binds(
            &mut Here {
                socket: &second,
                at: &mut cx.at,
                brings,
            },
            Family::Own,
        );
        assert_eq!(done, Ok(()), "nobody has the port");
        second.one_less(&mut cx.at);
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
fn goes_well(what: &'static [u8]) {
    let mut all = Processes::of::<Sockets>(1);
    all.start(what);
    assert_eq!(DONE.load(SeqCst), 1, "it hasn't come to its end");
    all.stop()
}
#[test]
fn a_close_while_the_port_is_taken() {
    alone("sockets::tests::a_close_while_the_port_is_taken", || {
        goes_well(&[])
    })
}
#[test]
fn a_closed_listener_has_no_port() {
    alone("sockets::tests::a_closed_listener_has_no_port", || {
        goes_well(LISTENS)
    })
}

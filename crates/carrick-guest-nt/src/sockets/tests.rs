//! What no program can make happen for certain: a socket is closed while its bind has the port already, and hasn't told the socket. It's held there, with the kernel's own locks.
extern crate std;
use super::*;
use crate::fake::{Processes, S, Shared, one_of_plenty};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_sync::Top;
use carrick_wire::StartError;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

static DONE: AtomicU32 = AtomicU32::new(0);

/// The kernel's own, but the last handle goes once the port is taken.
struct Meanwhile<'a, 'c>(Here<'a, 'c, S, Top>);
impl Holds for Meanwhile<'_, '_> {
    type Claim = Bound<S>;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Bound<S>>) -> R) -> R {
        self.0.with(run)
    }
    fn claims(&mut self, wish: Wish) -> Result<Bound<S>, Win32Error> {
        let claim = self.0.claims(wish)?;
        self.0.socket.one_less(self.0.at);
        Ok(claim)
    }
    fn closes(&mut self, claim: Bound<S>) {
        self.0.closes(claim)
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
    fn does(&'static self, cx: &mut Cx<'_, S>, _: &[u8]) -> Result<(), StartError> {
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
#[test]
fn a_close_while_the_port_is_taken() {
    alone("sockets::tests::a_close_while_the_port_is_taken", || {
        let mut all = Processes::of::<Sockets>(1);
        all.start(&[]);
        assert_eq!(DONE.load(SeqCst), 1, "it hasn't come to its end");
        all.stop()
    })
}

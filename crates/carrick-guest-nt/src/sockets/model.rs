//! Binds, closes, listens and connects of one socket, taken through every order of a few threads, by loom. The locks are loom's, and the threads run [`binds`], [`listens`], [`connects`] and [`goes`], as the kernel does.
//!
//! The core's table has a model of its own, and so has whoever listens there. Here the table only knows who has a port, so a claim that nobody closes is seen at the end. A listener has the claim, or
//! hears that it was closed before it had that.
extern crate std;
use super::*;
use loom::{
    sync::{Arc, Mutex as Lock},
    thread,
};
use std::{collections::BTreeSet, vec::Vec};

/// The port that it's for. Whoever has it closes it.
#[derive(Debug)]
struct ItsClaim(u16);
/// What the core's listener does with its claim.
enum Listener {
    HasNone,
    IsClosed,
    Has(ItsClaim),
    Gone,
}
struct Shared {
    turn: Lock<()>,
    inside: Lock<Inside<Model>>,
    table: Lock<BTreeSet<u16>>,
}
/// One thread, and which port it wants.
struct Thread<'a> {
    its: &'a Shared,
    wants: u16,
}
struct Model;
impl Parts for Model {
    type Claim = ItsClaim;
    type Address = u16;
    type Listening = Arc<Lock<Listener>>;
    type Joined = ();
}
impl Holds for Thread<'_> {
    type Its = Model;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Model>) -> R) -> R {
        run(&mut self.its.inside.lock().expect("nobody fails"))
    }
    fn closes(&mut self, claim: ItsClaim) {
        let was_there = (self.its.table.lock().expect("nobody fails")).remove(&claim.0);
        assert!(was_there, "a claim is closed twice")
    }
}
impl Claims for Thread<'_> {
    fn claims(&mut self, _: Wish) -> Result<Bound<Model>, Win32Error> {
        let is_free = (self.its.table.lock().expect("nobody fails")).insert(self.wants);
        is_free
            .then_some(Bound {
                claim: ItsClaim(self.wants),
                address: self.wants,
            })
            .ok_or(Win32Error::SOCKETS_ADDRESS_IN_USE)
    }
}
/// A thread that listens, and whether another one does there already.
struct Listens<'a>(Thread<'a>, bool);
impl Holds for Listens<'_> {
    type Its = Model;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<Model>) -> R) -> R {
        self.0.with(run)
    }
    fn closes(&mut self, claim: ItsClaim) {
        self.0.closes(claim)
    }
}
impl ListensThere for Listens<'_> {
    fn listens(&mut self, its: &Arc<Lock<Listener>>, claim: ItsClaim) -> Listened<ItsClaim> {
        if self.1 {
            return Listened::Taken(claim);
        }
        let mut its = its.lock().expect("nobody fails");
        match replace(&mut *its, Listener::Gone) {
            Listener::HasNone => {
                *its = Listener::Has(claim);
                Listened::Well
            }
            Listener::IsClosed => {
                drop(its);
                self.closes(claim);
                Listened::Closed
            }
            Listener::Has(_) | Listener::Gone => panic!("a listener listens once"),
        }
    }
    fn has_another_length(&mut self, _: &Arc<Lock<Listener>>) {}
}
impl Shared {
    fn with_handles(count: usize) -> Arc<Shared> {
        let mut inside = Inside::new();
        for _ in 0..count {
            inside.handles.one_more().expect("it's open")
        }
        Arc::new(Shared {
            turn: Lock::new(()),
            inside: Lock::new(inside),
            table: Lock::new(BTreeSet::new()),
        })
    }
    fn binds(&self, wants: u16) -> Result<(), No> {
        let mut thread = Thread { its: self, wants };
        self.in_its_turn(|| binds(&mut thread, Family::Own))
    }
    fn in_its_turn<R>(&self, run: impl FnOnce() -> R) -> R {
        if wrong!(NobodyHasASocketsTurn) {
            return run();
        }
        let _turn = self.turn.lock().expect("nobody fails");
        run()
    }
    fn itself(&self) -> Thread<'_> {
        Thread {
            its: self,
            wants: 0,
        }
    }
    fn listens(&self, is_taken: bool) -> Result<(), No> {
        let new = Arc::new(Lock::new(Listener::HasNone));
        self.in_its_turn(|| listens(&mut Listens(self.itself(), is_taken), &new))
    }
    fn connects(&self) -> Result<(), No> {
        let may = |its: &mut Inside<Model>| Ok(its.stands.connects()?);
        self.in_its_turn(|| connects(&mut self.itself(), may, |_| Ok(()), Stands::HasCome))
    }
    /// As the kernel's close: it ends whoever listens.
    fn closes(&self) {
        let Some(its) = goes(&mut self.itself()) else {
            return;
        };
        let was = {
            let mut its = its.lock().expect("nobody fails");
            let now = match &*its {
                Listener::HasNone => Listener::IsClosed,
                Listener::Has(_) | Listener::IsClosed | Listener::Gone => Listener::Gone,
            };
            replace(&mut *its, now)
        };
        if let Listener::Has(claim) = was {
            self.itself().closes(claim)
        }
    }
    fn ports(&self) -> Vec<u16> {
        let all = self.table.lock().expect("nobody fails");
        all.iter().copied().collect()
    }
}
const NOBODY: [u16; 0] = [];
const AGAIN: No = No::Because(Win32Error::SOCKETS_INVALID);

/// The last handle goes while a thread binds the socket.
#[test]
fn a_close_in_the_middle_of_a_bind() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        let other = its.clone();
        let other = thread::spawn(move || other.closes());
        let done = its.binds(1);
        other.join().expect("it closes");
        assert!([Ok(()), Err(No::Closed)].contains(&done), "{done:?}");
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port");
        assert_eq!(its.binds(2), Err(No::Closed), "a closed socket is bound")
    })
}
/// Two threads bind one socket, to two ports.
#[test]
fn two_binds_of_one_socket() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        let other = its.clone();
        let other = thread::spawn(move || other.binds(2));
        let first = its.binds(1);
        let second = other.join().expect("it binds");
        match (first, second) {
            (Ok(()), Err(AGAIN)) => assert_eq!(its.ports(), [1], "who has won"),
            (Err(AGAIN), Ok(())) => assert_eq!(its.ports(), [2], "who has won"),
            both => panic!("what two binds hear: {both:?}"),
        }
        its.closes();
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// The same, and the last handle goes meanwhile.
#[test]
fn two_binds_and_a_close() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        let others = [(); 2].map(|()| its.clone());
        let [binds, closes] = others;
        let binds = thread::spawn(move || binds.binds(2));
        let closes = thread::spawn(move || closes.closes());
        let both = [its.binds(1), binds.join().expect("it binds")];
        closes.join().expect("it closes");
        let good = both.iter().filter(|its| its.is_ok()).count();
        assert!(good < 2, "both binds are good");
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// One of two handles goes while a thread binds the socket.
#[test]
fn a_copy_keeps_the_port() {
    loom::model(|| {
        let its = Shared::with_handles(2);
        let other = its.clone();
        let other = thread::spawn(move || other.closes());
        assert_eq!(its.binds(1), Ok(()), "a bind beside a close of a copy");
        other.join().expect("it closes");
        assert_eq!(its.ports(), [1], "the other handle is there");
        its.closes();
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// The last handle goes while a thread makes the socket listen. `is_taken`: another one listens there.
fn a_close_beside_a_listen_that(is_taken: bool) {
    loom::model(move || {
        let its = Shared::with_handles(1);
        assert_eq!(its.binds(1), Ok(()), "it's bound");
        let other = its.clone();
        let other = thread::spawn(move || other.closes());
        let done = its.listens(is_taken);
        other.join().expect("it closes");
        let good = match is_taken {
            false => Ok(()),
            true => Err(No::Because(Win32Error::SOCKETS_ADDRESS_IN_USE)),
        };
        assert!([good, Err(No::Closed)].contains(&done), "{done:?}");
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port");
        assert_eq!(its.listens(is_taken), Err(No::Closed), "it listens")
    })
}
#[test]
fn a_close_beside_a_listen() {
    a_close_beside_a_listen_that(false)
}
/// The claim comes back to the socket, or to nobody.
#[test]
fn a_close_beside_a_listen_that_comes_to_nothing() {
    a_close_beside_a_listen_that(true)
}
/// One thread binds the socket, and the other one makes it listen.
#[test]
fn a_listen_beside_a_bind() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        let other = its.clone();
        let other = thread::spawn(move || other.listens(false));
        assert_eq!(its.binds(1), Ok(()), "nobody else binds it");
        let listens = other.join().expect("it listens");
        assert!([Ok(()), Err(AGAIN)].contains(&listens), "{listens:?}");
        assert_eq!(its.ports(), [1], "it has its port");
        its.closes();
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// One thread connects the socket, and the other one makes it listen. Only one of them can.
#[test]
fn a_listen_beside_a_connect() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        assert_eq!(its.binds(1), Ok(()), "it's bound");
        let other = its.clone();
        let other = thread::spawn(move || other.listens(false));
        let connects = its.connects();
        let listens = other.join().expect("it listens");
        let is_connected = No::Because(Win32Error::SOCKETS_CONNECTED);
        let good = [(Ok(()), Err(is_connected)), (Err(AGAIN), Ok(()))];
        assert!(
            good.contains(&(connects, listens)),
            "{connects:?}, {listens:?}"
        );
        assert_eq!(its.ports(), [1], "it has its port");
        its.closes();
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// The last handle goes while a thread connects the socket.
#[test]
fn a_close_beside_a_connect() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        assert_eq!(its.binds(1), Ok(()), "it's bound");
        let other = its.clone();
        let other = thread::spawn(move || other.closes());
        let done = its.connects();
        other.join().expect("it closes");
        assert!([Ok(()), Err(No::Closed)].contains(&done), "{done:?}");
        assert_eq!(its.ports(), NOBODY, "a closed socket has a port")
    })
}
/// One thread binds the socket, and the other one asks where it is, before the bind is over or after it.
#[test]
fn a_question_for_the_address_beside_a_bind() {
    loom::model(|| {
        let its = Shared::with_handles(1);
        let other = its.clone();
        let other = thread::spawn(move || other.itself().with(|its| its.knows().copied()));
        assert_eq!(its.binds(1), Ok(()), "nobody else binds it");
        let said = other.join().expect("it asks");
        assert!([Ok(1), Err(AGAIN)].contains(&said), "{said:?}");
        its.closes()
    })
}

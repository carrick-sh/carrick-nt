//! Binds and closes of one socket, taken through every order of a few threads, by loom. The locks are loom's, and the threads run [`binds`] and [`goes`], as the kernel does.
//!
//! The core's table has a model of its own. Here it only knows who has a port, so a claim that nobody closes is seen at the end.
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
struct Shared {
    turn: Lock<()>,
    inside: Lock<Inside<ItsClaim>>,
    table: Lock<BTreeSet<u16>>,
}
/// One thread, and which port it wants.
struct Thread<'a> {
    its: &'a Shared,
    wants: u16,
}
impl Holds for Thread<'_> {
    type Claim = ItsClaim;
    fn with<R>(&mut self, run: impl FnOnce(&mut Inside<ItsClaim>) -> R) -> R {
        run(&mut self.its.inside.lock().expect("nobody fails"))
    }
    fn claims(&mut self, _: Wish) -> Result<ItsClaim, Win32Error> {
        let is_free = (self.its.table.lock().expect("nobody fails")).insert(self.wants);
        is_free
            .then_some(ItsClaim(self.wants))
            .ok_or(Win32Error::SOCKETS_ADDRESS_IN_USE)
    }
    fn closes(&mut self, claim: ItsClaim) {
        let was_there = (self.its.table.lock().expect("nobody fails")).remove(&claim.0);
        assert!(was_there, "a claim is closed twice")
    }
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
        if wrong!(NobodyHasTheTurnOfABind) {
            return binds(&mut thread, Family::Own);
        }
        let _turn = self.turn.lock().expect("nobody fails");
        binds(&mut thread, Family::Own)
    }
    fn closes(&self) {
        goes(&mut Thread {
            its: self,
            wants: 0,
        })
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

//! The list itself, taken through the orders in which a few threads can use it, by loom. Its lock is loom's, and so are the words that say which ends are
//! open. The threads run [`makes`], [`comes`] and [`goes`], as the kernel does.
//!
//! The core's pipes can't be used under loom from outside carrick. So a pipe is here what the list knows of it: ends that somebody closes. Before and
//! after each hold [`Shared::is_right`] looks at the whole list.
extern crate std;
use super::*;
use loom::{
    model::Builder,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
};
use std::{collections::BTreeMap, vec::Vec};

/// Which ends of a pipe are open.
struct Pipe {
    server: AtomicBool,
    other: AtomicBool,
    door: AtomicBool,
}
/// What whoever comes has.
struct Side(Arc<Pipe>);
impl Drop for Side {
    fn drop(&mut self) {
        assert!(self.0.other.swap(false, SeqCst), "a side is closed twice")
    }
}
struct Door(Arc<Pipe>);
impl Drop for Door {
    fn drop(&mut self) {
        assert!(self.0.door.swap(false, SeqCst), "a door is closed twice")
    }
}

impl<K: Ord, V> Entries<K, V> for BTreeMap<K, V> {
    type Room = ();
    fn find(&mut self, key: &K) -> Option<&mut V> {
        self.get_mut(key)
    }
    fn put(&mut self, (): (), key: K, value: V) {
        assert!(self.insert(key, value).is_none(), "its place is taken")
    }
    fn take(&mut self, key: &K) -> Option<((), V)> {
        self.remove(key).map(|its| ((), its))
    }
    fn starting_at(&self, key: &K) -> Option<&K> {
        self.range(key..).next().map(|(key, _)| key)
    }
}
struct Model;
type Name = &'static str;
impl Kinds for Model {
    type Name = Name;
    type Side = Side;
    type Door = Door;
    type Names = BTreeMap<Name, Named<Model>>;
    type Free = BTreeMap<Nth, Free<Model>>;
    type Taken = BTreeMap<Nth, ()>;
}
struct Shared(Mutex<PipeNames<Model>>);
impl Holds<Model> for &Shared {
    fn with<R>(&mut self, run: impl FnOnce(&mut PipeNames<Model>) -> R) -> R {
        let mut all = self.0.lock().expect("nobody fails");
        // Whoever has the lock now may take a pipe. What somebody has changed without the lock shows here, and not behind the hold: then it's taken.
        Shared::is_right(&all);
        let its = run(&mut all);
        Shared::is_right(&all);
        its
    }
}
/// A server and its pipe.
struct Server {
    pipe: Arc<Pipe>,
    nth: Nth,
    was_there: bool,
}
const NAME: Name = "a pipe";
const ASKS: Asks = Asks {
    most: Most::Any,
    direction: Direction::Both,
    is_first: false,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    NotCome(NotCome),
    NoRoom,
}
impl From<NotCome> for Why {
    fn from(why: NotCome) -> Why {
        Why::NotCome(why)
    }
}
impl Shared {
    fn new() -> Arc<Shared> {
        Arc::new(Shared(Mutex::new(PipeNames::default())))
    }
    /// What holds whenever nobody has the lock.
    fn is_right(all: &PipeNames<Model>) {
        for named in all.names.values() {
            let count = named.free.len() + named.taken.len();
            assert_eq!(named.count as usize, count, "how many there are");
            for free in named.free.values() {
                let pipe = &free.side.0;
                assert!(pipe.server.load(SeqCst), "a free pipe has no server");
                assert!(
                    pipe.door.load(SeqCst),
                    "a free pipe says that somebody came"
                )
            }
        }
    }
    fn asks(&self, asks: Asks) -> Result<Server, NotMade> {
        let open = || AtomicBool::new(true);
        let pipe = Arc::new(Pipe {
            server: open(),
            other: open(),
            door: open(),
        });
        let new = New {
            name_room: (),
            free_room: (),
            taken_room: (),
            side: Side(pipe.clone()),
            door: Door(pipe.clone()),
        };
        let made = makes(&mut &*self, &NAME, asks, new)?;
        let (nth, was_there) = (made.nth, made.was_there());
        Ok(Server {
            pipe,
            nth,
            was_there,
        })
    }
    fn makes(&self) -> Server {
        self.asks(ASKS).expect("there may be many")
    }
    fn goes(&self, its: Server) {
        let closes = || its.pipe.server.store(false, SeqCst);
        goes(&mut &*self, &NAME, its.nth, closes)
    }
    fn wants(&self, wants: Wants) -> Result<Side, NotCome> {
        let come = comes(&mut &*self, &NAME, wants, || Ok::<_, NotCome>(()));
        come.map(|(side, ())| side)
    }
    fn comes(&self) -> Result<Side, NotCome> {
        self.wants(Wants::Both)
    }
    fn is_empty(&self) {
        let all = self.0.lock().expect("nobody fails");
        assert!(all.names.is_empty(), "a name is left")
    }
}
fn is_of(side: &Side, server: &Server) -> bool {
    Arc::ptr_eq(&side.0, &server.pipe)
}
/// With so many switches between threads at most. The threads have two or three holds each.
fn in_every_order(run: impl Fn() + Send + Sync + 'static) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(4);
    builder.check(run)
}

#[test]
fn two_come_to_one_free_pipe() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let other = thread::spawn({
            let all = all.clone();
            move || all.comes()
        });
        let both = [all.comes(), other.join().expect("it hasn't failed")];
        let has = both.iter().filter(|one| one.is_ok()).count();
        assert_eq!(has, 1, "one of them has it");
        for one in both {
            assert_eq!(one.err().unwrap_or(NotCome::NoneFree), NotCome::NoneFree)
        }
        all.goes(server);
        all.is_empty()
    })
}
/// The one that was made first goes, and there is another one. So whoever comes gets one of the two, and never hears that nobody has the name.
#[test]
fn one_comes_while_a_server_goes() {
    for has_another in [false, true] {
        in_every_order(move || {
            let all = Shared::new();
            let goes = all.makes();
            let pipe = goes.pipe.clone();
            let stays = has_another.then(|| all.makes());
            let other = thread::spawn({
                let all = all.clone();
                move || all.goes(goes)
            });
            let came = all.comes();
            other.join().expect("it hasn't failed");
            match (came, &stays) {
                (Ok(side), Some(stays)) if is_of(&side, stays) => {}
                (Ok(side), _) => {
                    let is_over = Arc::ptr_eq(&side.0, &pipe) && !pipe.server.load(SeqCst);
                    assert!(is_over, "the other side is still there")
                }
                (Err(why), _) => {
                    assert_eq!(why, NotCome::Nobody);
                    assert!(!has_another, "nobody has found the second one")
                }
            }
            if let Some(stays) = stays {
                all.goes(stays)
            }
            all.is_empty()
        })
    }
}
/// The last server of a name goes, and another one makes a pipe of that name. Whoever is second, the new one is found.
#[test]
fn a_name_goes_while_somebody_makes_it() {
    in_every_order(|| {
        let all = Shared::new();
        let goes = all.makes();
        let other = thread::spawn({
            let all = all.clone();
            move || all.goes(goes)
        });
        let new = all.makes();
        other.join().expect("it hasn't failed");
        let came = all.comes();
        let is_it = came.is_ok_and(|side| is_of(&side, &new));
        assert!(is_it, "nobody finds the new one");
        all.goes(new);
        all.is_empty()
    })
}
/// One of two that come has no room for a handle. The other one gets the pipe all the same.
#[test]
fn who_has_no_room_takes_nothing() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let other = thread::spawn({
            let all = all.clone();
            move || {
                let no_room = || Err::<(), _>(Why::NoRoom);
                let came = comes(&mut &*all, &NAME, Wants::Both, no_room);
                came.err()
            }
        });
        let came = all.comes();
        let heard = other.join().expect("it hasn't failed");
        assert!(came.is_ok(), "who has no room has taken the pipe");
        assert_eq!(
            heard,
            Some(Why::NoRoom),
            "who has no room has looked for a pipe first"
        );
        drop(came);
        all.goes(server);
        all.is_empty()
    })
}
/// Somebody is killed right after they have come. The server finds that somebody has come, and that nobody is there.
#[test]
fn who_is_killed_has_come() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let other = thread::spawn({
            let all = all.clone();
            move || drop(all.comes())
        });
        other.join().expect("it hasn't failed");
        let is_open = server.pipe.door.load(SeqCst);
        assert!(!is_open, "nobody tells the server");
        assert!(!server.pipe.other.load(SeqCst), "somebody is still there");
        all.goes(server);
        all.is_empty()
    })
}

/// The answers are in `named_pipes.json`, and that a full name says so before all else. Nobody has asked what comes first if none is free and the direction is
/// wrong too.
#[test]
fn who_may_make_and_who_may_come() {
    loom::model(|| {
        let all = Shared::new();
        let two = Most::Of(NonZeroU32::new(2).expect("two"));
        let first = Asks {
            is_first: true,
            ..ASKS
        };
        let refused = |asks| all.asks(asks).err();
        let one = all.asks(first).expect("nobody has the name");
        assert!(!one.was_there, "a new name");
        assert_eq!(
            refused(first),
            Some(NotMade::NotTheFirst),
            "a second first one"
        );
        let reads = Asks {
            direction: Direction::ToTheServer,
            ..ASKS
        };
        assert_eq!(
            refused(reads),
            Some(NotMade::AnotherDirection),
            "another way"
        );
        // The first one has said how many there may be.
        let more: Vec<_> = (0..3)
            .map(|_| all.asks(Asks { most: two, ..ASKS }))
            .collect();
        for its in more {
            let its = its.expect("there may be many");
            assert!(its.was_there, "the name was there");
            all.goes(its)
        }
        // Its side is taken, and then the second one is next.
        let next = all.makes();
        let sides = [all.comes(), all.comes()].map(|side| side.expect("both are free"));
        assert!(
            is_of(&sides[0], &one) && is_of(&sides[1], &next),
            "not in line"
        );
        assert_eq!(all.comes().err(), Some(NotCome::NoneFree));
        drop(sides);
        assert_eq!(
            all.comes().err(),
            Some(NotCome::NoneFree),
            "it's never free again"
        );
        all.goes(one);
        assert_eq!(refused(first), Some(NotMade::NotTheFirst), "one is left");
        all.goes(next);
        assert_eq!(all.comes().err(), Some(NotCome::Nobody));

        let full = all
            .asks(Asks { most: two, ..first })
            .expect("nobody has it");
        let last = all.makes();
        for asks in [ASKS, first, reads] {
            assert_eq!(refused(asks), Some(NotMade::TooMany), "a third of two");
        }
        all.goes(full);
        all.goes(last);
        for (direction, right, wrong) in [
            (Direction::ToTheServer, Wants::ToWrite, Wants::ToRead),
            (Direction::FromTheServer, Wants::ToRead, Wants::ToWrite),
        ] {
            let server = all.asks(Asks { direction, ..ASKS }).expect("a new name");
            for wants in [Wants::Both, wrong] {
                let why = all.wants(wants).err();
                assert_eq!(why, Some(NotCome::WrongDirection), "the wrong way");
            }
            assert!(all.wants(right).is_ok(), "it was still free");
            all.goes(server)
        }
        all.is_empty()
    })
}

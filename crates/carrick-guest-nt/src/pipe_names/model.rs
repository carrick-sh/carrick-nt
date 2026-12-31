//! The list itself, taken through the orders in which a few threads can use it, by loom. Its lock is loom's, and so are the words that say which ends are
//! open, and the places where somebody sleeps. The threads run [`makes`], [`comes`], [`goes`], [`meets`] and [`waits`], as the kernel does.
//!
//! The core's pipes can't be used under loom from outside carrick. So a pipe is here what the list knows of it: ends that somebody closes. Before and
//! after each hold [`Shared::is_right`] looks at the whole list.
extern crate std;
use super::*;
use loom::{
    model::Builder,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread,
};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    thread::panicking,
    vec::Vec,
};

/// Which ends of a pipe are open.
struct Pipe {
    server: AtomicBool,
    other: AtomicBool,
    door: Closes,
}
/// Something that is open, and somebody sleeps until it's closed.
struct Closes(Mutex<bool>, Condvar);
impl Closes {
    fn new() -> Closes {
        Closes(Mutex::new(true), Condvar::new())
    }
    fn is_open(&self) -> bool {
        *self.0.lock().expect("nobody fails")
    }
    fn closes(&self) {
        let was = core::mem::replace(&mut *self.0.lock().expect("nobody fails"), false);
        assert!(was, "a door is closed twice");
        self.1.notify_all()
    }
    fn sleeps(&self) {
        let mut is_open = self.0.lock().expect("nobody fails");
        while *is_open {
            is_open = self.1.wait(is_open).expect("nobody fails")
        }
    }
}
/// A gate as the core's: whoever comes first goes first, and whoever may go does so in the hold that lets them.
struct Gate {
    its: Mutex<Line>,
    wakes: Condvar,
}
struct Line {
    news: News,
    /// Who sleeps, by a number of their own, and which news they have heard.
    sleep: VecDeque<(u32, Heard)>,
    awake: BTreeMap<u32, Then>,
    next: u32,
}
impl Gate {
    fn new() -> Arc<Gate> {
        let its = Line {
            news: News::NONE,
            sleep: VecDeque::new(),
            awake: BTreeMap::new(),
            next: 0,
        };
        Arc::new(Gate {
            its: Mutex::new(its),
            wakes: Condvar::new(),
        })
    }
    fn hold<R>(&self, run: impl FnOnce(&mut News) -> R) -> R {
        let mut line = self.its.lock().expect("nobody fails");
        let its = run(&mut line.news);
        let mut woken = 0;
        while let Some((who, heard)) = line.sleep.front().copied()
            && line.news.is_new(heard)
        {
            let then = line.news.is_heard();
            line.sleep.pop_front();
            line.awake.insert(who, then);
            woken += 1
        }
        assert!(woken <= News::IN_ONE_HOLD, "too many wake in one hold");
        self.wakes.notify_all();
        its
    }
    fn sleeps(&self, heard: Heard) -> Then {
        let mut line = self.its.lock().expect("nobody fails");
        if line.sleep.is_empty() && line.news.is_new(heard) {
            return line.news.is_heard();
        }
        let me = line.next;
        line.next += 1;
        line.sleep.push_back((me, heard));
        loop {
            if let Some(then) = line.awake.remove(&me) {
                return then;
            }
            line = self.wakes.wait(line).expect("nobody fails")
        }
    }
}
/// What whoever comes has.
///
/// If nobody can go on, loom says so and takes the threads apart. It knows nothing of them by then, so nothing of its own may be touched.
struct Side(Arc<Pipe>);
impl Drop for Side {
    fn drop(&mut self) {
        assert!(
            panicking() || self.0.other.swap(false, SeqCst),
            "a side is closed twice"
        )
    }
}
struct Door(Arc<Pipe>);
impl Drop for Door {
    fn drop(&mut self) {
        if !panicking() {
            self.0.door.closes()
        }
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
    type Gate = Arc<Gate>;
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
    fn news<R>(&mut self, gate: &Arc<Gate>, run: impl FnOnce(&mut News) -> R) -> R {
        gate.hold(run)
    }
}
impl Sleeps<Model> for &Shared {
    /// Here a time is never over, and nobody is killed.
    type Ends = core::convert::Infallible;
    fn begins(&mut self, _: Patience) {}
    fn sleeps(&mut self, gate: &Arc<Gate>, heard: Heard) -> Result<Then, Self::Ends> {
        Ok(gate.sleeps(heard))
    }
}
/// A server that looks at its own pipe.
struct Waiting<'a>(&'a Pipe);
type Never = core::convert::Infallible;
impl AtTheDoor<&Shared, Never> for Waiting<'_> {
    fn is_closed(&mut self, _: &mut &Shared) -> bool {
        !self.0.door.is_open()
    }
    fn others_gone(&mut self, _: &mut &Shared) -> bool {
        !self.0.other.load(SeqCst)
    }
    fn sleeps(&mut self, _: &mut &Shared) -> Result<(), Never> {
        self.0.door.sleeps();
        Ok(())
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
    patience: Patience::ForEver,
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
                assert!(pipe.door.is_open(), "a free pipe says that somebody came")
            }
        }
    }
    fn asks(&self, asks: Asks) -> Result<Server, NotMade> {
        let open = || AtomicBool::new(true);
        let pipe = Arc::new(Pipe {
            server: open(),
            other: open(),
            door: Closes::new(),
        });
        let new = New {
            name_room: (),
            free_room: (),
            taken_room: (),
            side: Side(pipe.clone()),
            door: Door(pipe.clone()),
            gate: Gate::new(),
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
        let come = comes(
            &mut &*self,
            &NAME,
            wants,
            |_| Ok::<_, NotCome>(()),
            |_, _| (),
        );
        come.map(|(side, ())| side)
    }
    fn comes(&self) -> Result<Side, NotCome> {
        self.wants(Wants::Both)
    }
    /// `ConnectNamedPipe`, by whoever has this pipe and its place in the list.
    fn meets(&self, pipe: &Pipe, nth: Nth) -> Result<(), NotMet<Never>> {
        meets(&mut &*self, &NAME, nth, Waiting(pipe))
    }
    /// Somebody who has found every pipe taken, and waits for the name.
    fn begins_to_wait(&self) -> Waits<'static, Model> {
        let its = begins_to_wait(&mut &*self, &NAME, None);
        its.expect("the name is there").expect("none is free")
    }
    fn waits(&self, its: Waits<'static, Model>) -> Result<(), NotFree<Never>> {
        waits(&mut &*self, its)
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
                let no_room = |_: &mut &Shared| Err::<(), _>(Why::NoRoom);
                let came = comes(&mut &*all, &NAME, Wants::Both, no_room, |_, _| ());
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
        let is_open = server.pipe.door.is_open();
        assert!(!is_open, "nobody tells the server");
        assert!(!server.pipe.other.load(SeqCst), "somebody is still there");
        all.goes(server);
        all.is_empty()
    })
}

/// Somebody comes beside a server that waits for them. It hears so once, or that they had come before.
#[test]
fn one_comes_beside_a_server_that_waits() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let (pipe, nth) = (server.pipe.clone(), server.nth);
        let other = thread::spawn({
            let all = all.clone();
            move || all.meets(&pipe, nth)
        });
        let came = all.comes().expect("it's free");
        let heard = other.join().expect("it hasn't failed");
        assert!(
            matches!(heard, Ok(()) | Err(NotMet::IsThere)),
            "the server hears {heard:?}"
        );
        drop(came);
        all.goes(server);
        all.is_empty()
    })
}
/// The last handle of a server goes while a call waits for somebody. The call hears that, and never that somebody has come.
#[test]
fn a_server_goes_beside_its_own_wait() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let (pipe, nth) = (server.pipe.clone(), server.nth);
        let other = thread::spawn({
            let all = all.clone();
            move || all.meets(&pipe, nth)
        });
        all.goes(server);
        let heard = other.join().expect("it hasn't failed");
        assert_eq!(
            heard,
            Err(NotMet::Over),
            "somebody has come to a server that went"
        );
        all.is_empty()
    })
}
/// The same, and somebody comes too. The call says yes only if they have.
#[test]
fn a_server_goes_beside_its_own_wait_and_somebody_comes() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let (pipe, nth) = (server.pipe.clone(), server.nth);
        let waits = thread::spawn({
            let (all, pipe) = (all.clone(), pipe.clone());
            move || all.meets(&pipe, nth)
        });
        let comes = thread::spawn({
            let all = all.clone();
            move || all.comes().map(drop)
        });
        all.goes(server);
        let heard = waits.join().expect("it hasn't failed");
        let came = comes.join().expect("it hasn't failed");
        if came.is_err() {
            assert_eq!(heard, Err(NotMet::Over), "nobody has come")
        }
        all.is_empty()
    })
}
/// Whoever has come has gone again before the server waits.
#[test]
fn who_has_come_and_gone_is_no_longer_there() {
    loom::model(|| {
        let all = Shared::new();
        let server = all.makes();
        let side = all.comes().expect("it's free");
        let heard = |all: &Shared| all.meets(&server.pipe, server.nth);
        assert_eq!(heard(&all), Err(NotMet::IsThere));
        drop(side);
        for _ in 0..2 {
            assert_eq!(heard(&all), Err(NotMet::HasGone), "nobody is there")
        }
        all.goes(server);
        all.is_empty()
    })
}

/// Every pipe of a name is taken, and somebody waits. Then there's a new one.
#[test]
fn a_new_pipe_wakes_who_waits_for_the_name() {
    in_every_order(|| {
        let all = Shared::new();
        let first = all.makes();
        let _side = all.comes().expect("it's free");
        let its = all.begins_to_wait();
        let other = thread::spawn({
            let all = all.clone();
            move || all.waits(its)
        });
        let second = all.makes();
        let heard = other.join().expect("it hasn't failed");
        assert_eq!(heard, Ok(()), "a pipe is free");
        all.goes(first);
        all.goes(second);
        all.is_empty()
    })
}
/// Two wait for a name, one more than wake in one hold. Its last server goes, and a new one comes that has the same letters. Both hear that theirs has gone,
/// whenever they look.
#[test]
fn a_name_goes_and_comes_while_many_wait() {
    in_every_order(|| {
        let all = Shared::new();
        let server = all.makes();
        let _side = all.comes().expect("it's free");
        let others = [(); 2].map(|()| {
            let (all, its) = (all.clone(), all.begins_to_wait());
            thread::spawn(move || all.waits(its))
        });
        all.goes(server);
        let new = all.makes();
        for other in others {
            let heard = other.join().expect("it hasn't failed");
            assert_eq!(heard, Err(NotFree::Nobody), "that is another name")
        }
        all.goes(new);
        all.is_empty()
    })
}
/// Two wait, and one pipe comes. Both hear of it, because a wait takes nothing.
#[test]
fn all_who_wait_hear_of_one_pipe() {
    in_every_order(|| {
        let all = Shared::new();
        let first = all.makes();
        let _side = all.comes().expect("it's free");
        let others = [(); 2].map(|()| {
            let (all, its) = (all.clone(), all.begins_to_wait());
            thread::spawn(move || all.waits(its))
        });
        let second = all.makes();
        for other in others {
            let heard = other.join().expect("it hasn't failed");
            assert_eq!(heard, Ok(()), "a pipe is free")
        }
        all.goes(first);
        all.goes(second);
        all.is_empty()
    })
}

/// The answers are in `named_pipes.json`, and that a full name says so before all else. What comes first if none is free and the direction is wrong too is in
/// `named_pipes_more.json`.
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
            assert_eq!(all.wants(right).err(), Some(NotCome::NoneFree));
            for wants in [Wants::Both, wrong] {
                let why = all.wants(wants).err();
                let expected = Some(NotCome::WrongDirection);
                assert_eq!(why, expected, "all are taken, and it's the wrong way too");
            }
            all.goes(server)
        }
        all.is_empty()
    })
}

//! Waits are registered, taken back and called at the same time, in many orders, by loom. The lock, the condition and the kernel's waits are loom's.
extern crate std;
use super::*;
use loom::{
    model::Builder,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    thread,
};
use std::{sync::Arc, vec, vec::Vec};

const N: usize = 2;
type Id = Mutex<Option<WaitId>>;
/// An object of the kernel's: an event that one wait uses up, unless it stays set.
#[derive(Clone, Copy, Default)]
struct Object {
    is_set: bool,
    stays: bool,
    is_closed: bool,
}
#[derive(Default)]
struct Kernel {
    objects: Vec<Object>,
    /// The thread's own event.
    is_told: bool,
    now: u64,
}
struct World {
    list: Mutex<Waits<usize, usize, N>>,
    changed: Condvar,
    kernel: Mutex<Kernel>,
    comes: Condvar,
    /// How often the function was called, and in how many it is now.
    called: AtomicU32,
    runs: AtomicU32,
    threads: AtomicU32,
    /// The thread ends with the next round.
    ends: AtomicU32,
    /// What the function does.
    does: fn(&World, &Calls),
    id: Id,
}
impl World {
    fn new(objects: usize, does: fn(&World, &Calls)) -> World {
        World {
            list: Mutex::new(Waits::new()),
            changed: Condvar::new(),
            kernel: Mutex::new(Kernel {
                objects: vec![Object::default(); objects],
                ..Kernel::default()
            }),
            comes: Condvar::new(),
            called: AtomicU32::new(0),
            runs: AtomicU32::new(0),
            threads: AtomicU32::new(0),
            ends: AtomicU32::new(0),
            does,
            id: Mutex::new(None),
        }
    }
    fn asks<R>(&self, does: impl FnOnce(&mut Kernel) -> R) -> R {
        let answer = does(&mut self.kernel.lock().expect("nobody fails"));
        self.comes.notify_all();
        answer
    }
    fn object(&self, which: usize) -> Object {
        self.asks(|kernel| kernel.objects[which])
    }
    fn registers(&self, object: usize, patience: Patience, once: bool) -> Option<WaitId> {
        let wait = Wait {
            object,
            function: GuestVa::new(0x1000),
            data: object as u64,
            patience,
            once,
        };
        let whose = OneOf { list: 1, lists: 4 };
        registers(self, wait, whose, || {
            self.threads.fetch_add(1, SeqCst);
            Ok::<(), ()>(())
        })
        .expect("the thread is made")
    }
    /// The list's thread, until somebody says that it ends.
    fn is_its_thread(&self) {
        while self.ends.load(SeqCst) == 0 {
            goes_round(self)
        }
    }
    fn ends(&self) {
        self.ends.store(1, SeqCst);
        self.tells_the_thread()
    }
}
impl Around<N> for World {
    type Object = usize;
    type Event = usize;
    fn with<R>(&self, does: impl FnOnce(&mut Waits<usize, usize, N>) -> R) -> R {
        does(&mut self.list.lock().expect("nobody fails"))
    }
    fn until<R>(&self, mut does: impl FnMut(&mut Waits<usize, usize, N>) -> Option<R>) -> R {
        let mut list = self.list.lock().expect("nobody fails");
        loop {
            if let Some(answer) = does(&mut list) {
                return answer;
            }
            list = self.changed.wait(list).expect("nobody fails")
        }
    }
    fn has_changed(&self) {
        self.changed.notify_all()
    }
    fn tells_the_thread(&self) {
        self.asks(|kernel| kernel.is_told = true)
    }
    fn now(&self) -> Moment {
        Moment::of(self.asks(|kernel| kernel.now))
    }
    fn waits(&self, round: &Round<usize, N>) -> CameOut {
        let mut kernel = self.kernel.lock().expect("nobody fails");
        // As ours: it looks at all handles before it looks whether anything is set.
        for which in round.objects() {
            let is_closed = kernel.objects[which].is_closed;
            assert!(!is_closed, "it waits at a handle that is closed")
        }
        loop {
            if core::mem::take(&mut kernel.is_told) {
                return CameOut::IsTold;
            }
            for (at, which) in round.objects().enumerate() {
                let object = &mut kernel.objects[which];
                if object.is_set {
                    object.is_set = object.stays;
                    return CameOut::Object(at);
                }
            }
            if round.patience != Patience::FOR_EVER {
                kernel.now += u64::from(round.patience.as_u32());
                return CameOut::IsLate;
            }
            kernel = self.comes.wait(kernel).expect("nobody fails")
        }
    }
    fn closes(&self, object: usize) {
        self.asks(|kernel| {
            let its = &mut kernel.objects[object];
            assert!(!its.is_closed, "a copy is closed twice");
            its.is_closed = true
        })
    }
    fn sets(&self, event: usize) {
        self.asks(|kernel| kernel.objects[event].is_set = true)
    }
    fn calls(&self, what: &Calls) {
        self.runs.fetch_add(1, SeqCst);
        self.called.fetch_add(1, SeqCst);
        (self.does)(self, what);
        self.runs.fetch_sub(1, SeqCst);
    }
}
fn nothing(_: &World, _: &Calls) {}
/// The first thread makes `world`, and does `first`. The list's thread is there from the beginning.
fn models(world: fn() -> World, others: &'static [fn(&World)], first: fn(&World)) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(3);
    builder.check(move || {
        let world = Arc::new(world());
        let begins = |does: fn(&World)| {
            let world = world.clone();
            thread::spawn(move || does(&world))
        };
        let others: Vec<_> = others.iter().copied().map(begins).collect();
        first(&world);
        for other in others {
            other.join().expect("it ends")
        }
    })
}
/// One wait, its number is written down, and the object comes at any moment.
fn one_wait(does: fn(&World, &Calls)) -> World {
    let world = World::new(2, does);
    let id = world.registers(0, Patience::FOR_EVER, true);
    *world.id.lock().expect("nobody fails") = id;
    world
}
fn object_comes(world: &World) {
    world.sets(0)
}
fn takes_it_back(world: &World, how: Back<usize>, by: By) -> Result<(), Win32Error> {
    let id = world.id.lock().expect("nobody fails").expect("it's there");
    takes_back(world, id, how, by)
}
/// If the function was never called, the object is still there for whoever wants it. The copy is closed.
fn nothing_is_lost(world: &World) {
    let called = world.called.load(SeqCst);
    assert_eq!(
        world.runs.load(SeqCst),
        0,
        "the function runs, and it's over"
    );
    assert!(called <= 1, "it's called twice");
    assert!(world.object(0).is_closed, "the copy stays");
}
/// Whoever takes a wait back and waits comes back when the function is over, and it never begins after that.
#[test]
fn whoever_waits_comes_back_after_the_function() {
    models(
        || one_wait(nothing),
        &[World::is_its_thread, object_comes],
        |world| {
            let said = takes_it_back(world, Back::Waits, By::Another);
            assert_eq!(said, Ok(()), "it hasn't waited");
            let called = world.called.load(SeqCst);
            nothing_is_lost(world);
            thread::yield_now();
            assert_eq!(world.called.load(SeqCst), called, "it's called afterwards");
            world.ends()
        },
    )
}
/// Whoever doesn't wait hears whether the function runs. If the answer is yes, it isn't called any more. A signal that came has either called the function, or is still there.
#[test]
fn a_signal_calls_or_stays() {
    models(
        || {
            let world = one_wait(nothing);
            world.sets(0);
            world
        },
        &[World::is_its_thread],
        |world| {
            let said = takes_it_back(world, Back::Alone, By::Another);
            let called = world.called.load(SeqCst);
            let is_left = world.object(0).is_set;
            match said {
                Ok(()) => assert_eq!(called == 0, is_left, "a signal is lost"),
                Err(why) => assert_eq!(why, Win32Error::IO_PENDING),
            }
            world.ends()
        },
    )
}
/// An event is set when the wait is gone, and not while the function runs.
#[test]
fn an_event_is_set_after_the_function() {
    models(
        || one_wait(nothing),
        &[World::is_its_thread, object_comes],
        |world| {
            let _: Result<(), Win32Error> = takes_it_back(world, Back::Sets(1), By::Another);
            let mut kernel = world.kernel.lock().expect("nobody fails");
            while !kernel.objects[1].is_set {
                kernel = world.comes.wait(kernel).expect("nobody fails")
            }
            drop(kernel);
            nothing_is_lost(world);
            world.ends()
        },
    )
}
/// Two take the same wait back. Only one does it.
#[test]
fn one_of_two_takes_it_back() {
    fn tries(world: &World) {
        if takes_it_back(world, Back::Waits, By::Another).is_ok() {
            world.threads.fetch_add(1, SeqCst);
        }
    }
    models(
        || one_wait(nothing),
        &[tries],
        |world| {
            tries(world);
            // The list's own is the first.
            while world.threads.load(SeqCst) < 2 {
                thread::yield_now()
            }
            nothing_is_lost(world)
        },
    )
}
/// A function takes its own wait back in each way, and registers another one. It doesn't stand still, and the other one is called afterwards.
#[test]
fn a_function_takes_its_own_wait_back() {
    fn does(world: &World, what: &Calls) {
        if what.data == 1 {
            return world.ends();
        }
        let said = takes_it_back(world, Back::Waits, By::ItsThread);
        assert_eq!(
            said,
            Err(Win32Error::IO_PENDING),
            "it can't wait for itself"
        );
        let again = takes_it_back(world, Back::Alone, By::ItsThread);
        assert_eq!(
            again,
            Err(Win32Error::INVALID_HANDLE),
            "it's taken back twice"
        );
        assert!(!world.object(0).is_closed, "it's gone in its own function");
        world.sets(1);
        assert!(world.registers(1, Patience::FOR_EVER, true).is_some())
    }
    models(
        || one_wait(does),
        &[object_comes],
        |world| {
            world.is_its_thread();
            assert_eq!(world.called.load(SeqCst), 2);
            assert!(world.object(0).is_closed, "the copy stays")
        },
    )
}
/// Two register at the same time, and one thread is made. It hears of both.
#[test]
fn two_first_waits_make_one_thread() {
    fn new() -> World {
        let world = World::new(2, |world, _| {
            if world.called.load(SeqCst) == 2 {
                world.ends()
            }
        });
        world.sets(0);
        world.sets(1);
        world
    }
    models(
        new,
        &[
            |world| {
                world.registers(0, Patience::FOR_EVER, true);
            },
            World::is_its_thread,
        ],
        |world| {
            world.registers(1, Patience::FOR_EVER, true);
            assert_eq!(world.threads.load(SeqCst), 1, "so many threads were made");
        },
    )
}
/// The thread can't be made. Nothing stays, and the next one tries again, also if it has come meanwhile.
#[test]
fn a_thread_that_cannot_be_made_is_tried_again() {
    models(
        || World::new(1, nothing),
        &[|world| {
            world.registers(0, Patience::FOR_EVER, true);
        }],
        |world| {
            let wait = Wait {
                object: 0,
                function: GuestVa::NULL,
                data: 0,
                patience: Patience::FOR_EVER,
                once: true,
            };
            let whose = OneOf { list: 0, lists: 1 };
            let said = registers(world, wait, whose, || Err(7));
            assert!(said == Err(7) || matches!(said, Ok(Some(_))), "{said:?}")
        },
    )
}
/// These need no other threads, but the lock is loom's.
fn alone(does: fn()) {
    loom::model(does)
}
/// Two objects are always there, and both are called in turn.
#[test]
fn everybody_has_a_turn() {
    alone(|| {
        let world = World::new(2, |world, what| {
            *world.id.lock().expect("nobody fails") = Some(WaitId::of(what.data))
        });
        for which in 0..2 {
            world.asks(|kernel| {
                kernel.objects[which].is_set = true;
                kernel.objects[which].stays = true
            });
            assert!(world.registers(which, Patience::FOR_EVER, false).is_some())
        }
        assert_eq!(
            world.registers(0, Patience::FOR_EVER, false),
            None,
            "it's full"
        );
        goes_round(&world);
        let turns = [0, 1, 0, 1].map(|_| {
            goes_round(&world);
            world
                .id
                .lock()
                .expect("nobody fails")
                .take()
                .map(WaitId::as_u64)
        });
        assert_eq!(turns, [0, 1, 0, 1].map(Some), "in another order")
    })
}
/// One object is always there. Another one never comes, and its function hears of that in time.
#[test]
fn a_late_one_has_a_turn() {
    alone(|| {
        let world = World::new(2, |world, what| {
            world.asks(|kernel| kernel.now += 60);
            if what.is_late {
                world.ends()
            }
        });
        world.asks(|kernel| {
            kernel.objects[0].is_set = true;
            kernel.objects[0].stays = true
        });
        world.registers(0, Patience::FOR_EVER, false);
        world.registers(1, Patience::of(100), true);
        for _ in 0..6 {
            goes_round(&world)
        }
        assert_eq!(world.ends.load(SeqCst), 1, "it never hears that it's late")
    })
}
/// The time is counted from the moment at which a wait was registered, and it doesn't begin anew when the thread hears of something else.
#[test]
fn a_time_begins_once() {
    alone(|| {
        let world = World::new(1, |world, what| {
            assert!(what.is_late);
            world.ends()
        });
        world.registers(0, Patience::of(100), true);
        for _ in 0..2 {
            world.asks(|kernel| kernel.now += 60);
            world.tells_the_thread();
            goes_round(&world)
        }
        goes_round(&world);
        let now = world.asks(|kernel| kernel.now);
        assert_eq!((world.ends.load(SeqCst), now), (1, 120), "late, and when")
    })
}

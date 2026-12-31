//! Items are queued while threads come and go, in many orders, by loom. The lock and the threads are loom's.
extern crate std;
use super::*;
use loom::{
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    thread::{self, JoinHandle},
};
use std::{sync::Arc, vec::Vec};

const ITEMS: usize = 4;
struct World {
    items: Mutex<Items<usize>>,
    /// Which one is behind each.
    behind: Mutex<[Option<usize>; ITEMS]>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    /// For this one no thread can be made.
    fails: Option<usize>,
    limit: u32,
    /// How often each was run, and how many run now.
    ran: [AtomicU32; ITEMS],
    run: AtomicU32,
}
#[derive(Clone)]
struct Whole(Arc<World>);
impl Whole {
    fn new(limit: u32, fails: Option<usize>) -> Whole {
        Whole(Arc::new(World {
            items: Mutex::new(Items::new(limit)),
            behind: Mutex::new([None; ITEMS]),
            threads: Mutex::new(Vec::new()),
            fails,
            limit,
            ran: std::array::from_fn(|_| AtomicU32::new(0)),
            run: AtomicU32::new(0),
        }))
    }
    /// All threads have ended, and these items were run once each.
    fn ends(&self, items: &[usize]) {
        loop {
            let next = self.0.threads.lock().expect("nobody fails").pop();
            let Some(next) = next else {
                break;
            };
            next.join().expect("a thread ends")
        }
        for (which, ran) in self.0.ran.iter().enumerate() {
            let expected = u32::from(items.contains(&which));
            assert_eq!(ran.load(SeqCst), expected, "so often item {which} was run");
        }
        let items = self.0.items.lock().expect("nobody fails");
        assert!(items.line.is_none(), "somebody is left in line");
        assert_eq!(items.threads, 0, "so many threads are still counted");
    }
}
impl Keeps for Whole {
    type Item = usize;
    type Failed = &'static str;
    fn with<R>(&self, does: impl FnOnce(&mut Items<usize>) -> R) -> R {
        does(&mut self.0.items.lock().expect("nobody fails"))
    }
    fn makes_a_thread(&self, item: usize) -> Result<(), &'static str> {
        if self.0.fails == Some(item) {
            return Err("there is no thread");
        }
        let its = self.clone();
        let thread = thread::spawn(move || works(&its, item));
        self.0.threads.lock().expect("nobody fails").push(thread);
        Ok(())
    }
    fn puts_behind(&self, item: usize, next: usize) {
        self.0.behind.lock().expect("nobody fails")[item] = Some(next)
    }
    fn behind(&self, item: usize) -> Option<usize> {
        self.0.behind.lock().expect("nobody fails")[item]
    }
    fn runs(&self, item: usize) {
        let others = self.0.run.fetch_add(1, SeqCst);
        assert!(others < self.0.limit, "more run at once than may");
        self.0.ran[item].fetch_add(1, SeqCst);
        self.0.run.fetch_sub(1, SeqCst);
    }
}
/// With one thread at most, the others stand in line, and each is run once.
#[test]
fn everybody_in_line_is_run() {
    loom::model(|| {
        let all = Whole::new(1, None);
        for item in 0..3 {
            queues(&all, item).expect("there is a thread")
        }
        all.ends(&[0, 1, 2])
    })
}
/// The same with two threads, and two that queue.
#[test]
fn two_queue_at_once() {
    let mut model = loom::model::Builder::new();
    model.preemption_bound = Some(3);
    model.check(|| {
        let all = Whole::new(2, None);
        let its = all.clone();
        let other = thread::spawn(move || queues(&its, 0).expect("there is a thread"));
        for item in 1..3 {
            queues(&all, item).expect("there is a thread")
        }
        other.join().expect("it ends");
        all.ends(&[0, 1, 2])
    })
}
/// A thread can't be made: the first one, and the second beside another. Whoever wants it hears so, whether another one runs or not. It counts for nothing: the next one has a thread.
#[test]
fn a_thread_that_cant_be_made_is_nobodys() {
    loom::model(|| {
        for (limit, fails) in [(1, 0), (2, 1)] {
            let all = Whole::new(limit, Some(fails));
            let mut run = Vec::new();
            for item in 0..=fails + 1 {
                let said = queues(&all, item);
                if item == fails {
                    assert_eq!(said, Err("there is no thread"), "it stands in line");
                } else {
                    said.expect("there is a thread");
                    run.push(item)
                }
            }
            all.ends(&run)
        }
    })
}

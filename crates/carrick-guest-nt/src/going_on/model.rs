//! The rules, taken through the orders in which a few threads can use them, by loom. The threads run [`begins`], [`ends`], [`cancels`] and [`goes`], as the kernel
//! does. The locks are loom's, and so are the numbers of a status block, which the program reads without one.
//!
//! The core's operations can't be used under loom from outside carrick. So [`Core`] is what these rules know of them: a call makes one try without the lock, and finds
//! the end of that. Whatever comes later goes to the hidden thread. A program that goes hears of nothing.
extern crate std;
use super::*;
use crate::port::Fill;
use loom::{
    model::Builder,
    sync::{
        Condvar, Mutex,
        atomic::{
            AtomicU32, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release},
        },
    },
    thread,
};
use std::{
    collections::{BTreeMap, VecDeque},
    convert::Infallible,
    sync::Arc,
    thread::panicking,
    vec::Vec,
};

/// As the program sees it.
struct Block {
    count: AtomicUsize,
    status: AtomicU32,
}
impl Block {
    fn status(&self) -> NtStatus {
        NtStatus(self.status.load(Acquire))
    }
    fn is(&self) -> Answer {
        let status = self.status();
        let bytes = self.count.load(Relaxed);
        Answer { status, bytes }
    }
}
struct Event(Mutex<bool>, Condvar);
impl Event {
    fn is_set(&self) -> bool {
        *self.0.lock().expect("nobody fails")
    }
    fn waits(&self) {
        let mut is_set = self.0.lock().expect("nobody fails");
        while !*is_set {
            is_set = self.1.wait(is_set).expect("nobody fails")
        }
    }
}
type Packet = (Record, Answer);
/// Its places are counted as in the kernel, by [`Fill`], and all ports' together in `all`.
struct Port {
    its: Mutex<(Fill, VecDeque<Packet>)>,
    all: Mutex<u32>,
}
impl Port {
    fn new() -> Arc<Port> {
        Arc::new(Port {
            its: Mutex::new((Fill::NONE, VecDeque::new())),
            all: Mutex::new(0),
        })
    }
    fn promises(self: &Arc<Self>) -> Place {
        let mut its = self.its.lock().expect("nobody fails");
        assert!(its.0.takes_a_place(8).is_ok(), "it has room");
        *self.all.lock().expect("nobody fails") += 1;
        Place(self.clone(), true)
    }
    fn takes(&self) -> Option<Packet> {
        let mut its = self.its.lock().expect("nobody fails");
        let packet = its.1.pop_front()?;
        its.0.gives_a_place_back();
        *self.all.lock().expect("nobody fails") -= 1;
        Some(packet)
    }
    fn closes(&self) {
        let mut its = self.its.lock().expect("nobody fails");
        its.0.closes();
        let left = u32::try_from(its.1.len()).expect("a few");
        its.1.clear();
        *self.all.lock().expect("nobody fails") -= left
    }
    /// Every packet that has come, and then nobody has a place.
    fn has_all(&self) -> Vec<Packet> {
        let packets = std::iter::from_fn(|| self.takes()).collect();
        let its = self.its.lock().expect("nobody fails");
        let all = *self.all.lock().expect("nobody fails");
        assert_eq!((its.0.count(), all), (0, 0), "a place stays counted");
        packets
    }
}
/// If nobody can go on, loom takes the threads apart, and nothing of its own may be touched.
struct Place(Arc<Port>, bool);
impl Drop for Place {
    fn drop(&mut self) {
        if self.1 && !panicking() {
            let mut its = self.0.its.lock().expect("nobody fails");
            its.0.gives_a_place_back();
            *self.0.all.lock().expect("nobody fails") -= 1
        }
    }
}

struct Model;
impl Kinds for Model {
    type Block = Arc<Block>;
    type Event = Arc<Event>;
    type Place = Place;
    type Operation = u32;
    type Numbers = BTreeMap<ByNumber, u32>;
    type Records = BTreeMap<ByRecord, u32>;
    type List = Arc<Mutex<Begun<Model>>>;
    type Has = Mutex<Has<Model>>;
}
/// As the kernel's record, which leaves its list as it goes.
struct Kept(Told<Model>);
impl Drop for Kept {
    fn drop(&mut self) {
        if !panicking() {
            goes(&mut Locks, &self.0)
        }
    }
}
struct Locks;
impl Holds<Model> for Locks {
    fn list<R>(
        &mut self,
        list: &Arc<Mutex<Begun<Model>>>,
        run: impl FnOnce(&mut Begun<Model>) -> R,
    ) -> R {
        run(&mut list.lock().expect("nobody fails"))
    }
    fn has<R>(&mut self, its: &Mutex<Has<Model>>, run: impl FnOnce(&mut Has<Model>) -> R) -> R {
        run(&mut its.lock().expect("nobody fails"))
    }
}

/// How the core has an operation.
struct Operation {
    told: Arc<Kept>,
    is: Is,
}
enum Is {
    /// Its call tries it, with no lock. Somebody may cancel it meanwhile, or what it wants may come.
    Tried(Option<HowItEnds>),
    Waits,
}
#[derive(Default)]
struct Operations {
    all: BTreeMap<u32, Operation>,
    over: VecDeque<(Arc<Kept>, HowItEnds)>,
    /// No end comes any more.
    is_done: bool,
}
struct Core {
    its: Mutex<Operations>,
    news: Condvar,
}
impl Core {
    /// This has happened to an operation. If it waits, the hidden thread tells it. False if it's over, or was never here.
    fn happens(&self, nr: u32, how: HowItEnds) -> bool {
        let mut its = self.its.lock().expect("nobody fails");
        let Some(one) = its.all.get_mut(&nr) else {
            return false;
        };
        match &mut one.is {
            Is::Tried(end) => {
                end.get_or_insert(how);
            }
            Is::Waits => {
                let one = its.all.remove(&nr).expect("it was there");
                its.over.push_back((one.told, how));
                self.news.notify_all()
            }
        }
        true
    }
    /// What the call's own try comes to. `None` if the operation waits from now on.
    fn has_tried(&self, nr: u32, finds: Option<HowItEnds>) -> Option<HowItEnds> {
        let mut its = self.its.lock().expect("nobody fails");
        let one = its.all.get_mut(&nr)?;
        let end = match one.is {
            Is::Tried(end) => finds.or(end),
            Is::Waits => unreachable!("it's tried once"),
        };
        if end.is_some() {
            drop(its.all.remove(&nr))
        } else {
            one.is = Is::Waits
        }
        end
    }
}

const PROGRAM: ThreadNr = ThreadNr::FIRST;
/// Which thread somebody is.
fn nth_thread(n: usize) -> ThreadNr {
    let mut all = std::iter::successors(Some(PROGRAM), |nr| nr.after());
    all.nth(n).expect("there are many")
}
const CALLER: usize = 1;
const ANOTHER: usize = 2;
const HIDDEN: usize = 9;
/// What the core begins with: its number, whom to tell, and what the first try finds.
struct New {
    nr: u32,
    told: Arc<Kept>,
    finds: Option<HowItEnds>,
}
/// A thread.
struct Who<'a>(&'a Machine, usize);
impl Holds<Model> for Who<'_> {
    fn list<R>(
        &mut self,
        list: &Arc<Mutex<Begun<Model>>>,
        run: impl FnOnce(&mut Begun<Model>) -> R,
    ) -> R {
        Locks.list(list, run)
    }
    fn has<R>(&mut self, its: &Mutex<Has<Model>>, run: impl FnOnce(&mut Has<Model>) -> R) -> R {
        Locks.has(its, run)
    }
}
impl Tells<Model> for Who<'_> {
    fn is_its_call(&self, by: ThreadNr) -> bool {
        by == nth_thread(self.1)
    }
    fn count(&mut self, block: &Arc<Block>, bytes: usize) {
        block.count.store(bytes, Relaxed)
    }
    fn status(&mut self, block: &Arc<Block>, status: NtStatus) {
        block.status.store(status.0, Release)
    }
    fn sets(&mut self, event: &Arc<Event>) {
        *event.0.lock().expect("nobody fails") = true;
        event.1.notify_all()
    }
    fn brings(&mut self, mut place: Place, record: Record, answer: Answer) -> Result<(), Place> {
        let port = place.0.clone();
        let mut its = port.its.lock().expect("nobody fails");
        if !its.0.is_open() {
            return Err(place);
        }
        its.1.push_back((record, answer));
        place.1 = false;
        Ok(())
    }
}
impl Calls<Model> for Who<'_> {
    type New = New;
    type Refused = Infallible;
    fn pends(&mut self, block: &Arc<Block>) -> Result<(), Infallible> {
        block.status.store(NtStatus::STATUS_PENDING.0, Relaxed);
        Ok(())
    }
    fn resets(&mut self, event: &Arc<Event>) {
        *event.0.lock().expect("nobody fails") = false
    }
    fn begins(&mut self, new: New) -> Result<(), Infallible> {
        let New { nr, told, finds } = new;
        let core = &self.0.core;
        let its = Operation {
            told: told.clone(),
            is: Is::Tried(None),
        };
        let before = (core.its.lock().expect("nobody fails").all).insert(nr, its);
        assert!(before.is_none(), "two have one number");
        if let Some(how) = core.has_tried(nr, finds) {
            ends(self, &told.0, how, None)
        }
        Ok(())
    }
}
impl Cancels<Model> for Who<'_> {
    type Ends = Infallible;
    fn cancels(&mut self, nr: u32) -> bool {
        self.0.core.happens(nr, how(Why::Cancelled))
    }
    fn pauses(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

/// One side of a pipe, and all who have to do with it.
struct Machine {
    core: Core,
    list: Arc<Mutex<Begun<Model>>>,
    port: Arc<Port>,
}
/// An operation, as its program sees it.
struct Begins {
    told: Arc<Kept>,
    block: Arc<Block>,
    event: Arc<Event>,
    nr: u32,
}
const RECORD: Record = Record(0x1000);
const FIVE: usize = 5;
fn how(why: Why) -> HowItEnds {
    let bytes = if why == Why::Done { FIVE } else { 0 };
    HowItEnds { bytes, why }
}
const DONE: Answer = Answer {
    status: NtStatus::STATUS_SUCCESS,
    bytes: FIVE,
};
const CANCELLED: Answer = Answer {
    status: NtStatus::STATUS_CANCELLED,
    bytes: 0,
};
impl Machine {
    fn new() -> Arc<Machine> {
        Arc::new(Machine {
            core: Core {
                its: Mutex::new(Operations::default()),
                news: Condvar::new(),
            },
            list: Arc::default(),
            port: Port::new(),
        })
    }
    /// A read with this number, before anybody else knows of it.
    fn read(&self, nr: u32, record: Record, a_yes: AYes) -> Begins {
        let block = Arc::new(Block {
            count: AtomicUsize::new(77),
            status: AtomicU32::new(77),
        });
        let event = Arc::new(Event(Mutex::new(true), Condvar::new()));
        let rest = Rest {
            block: block.clone(),
            event: Some(event.clone()),
            place: Some(self.port.promises()),
            a_yes,
        };
        let told = Arc::new(Kept(Told {
            does: Does::Reads,
            by: nth_thread(CALLER),
            program: PROGRAM,
            record,
            list: self.list.clone(),
            has: Mutex::new(Has::new(rest)),
        }));
        Begins {
            told,
            block,
            event,
            nr,
        }
    }
    /// The whole call.
    fn calls(&self, its: &Begins, finds: Option<HowItEnds>) -> Said {
        let new = New {
            nr: its.nr,
            told: its.told.clone(),
            finds,
        };
        let room = Room {
            number: (),
            record: (),
        };
        let said = begins(&mut Who(self, CALLER), &its.told.0, room, its.nr, new);
        said.unwrap_or_else(|never| match never {})
    }
    /// One that waits.
    fn waits(&self, nr: u32, record: Record, a_yes: AYes) -> Begins {
        let its = self.read(nr, record, a_yes);
        assert_eq!(self.calls(&its, None), Said::GoesOn, "nothing is there");
        its
    }
    fn cancels(&self, record: Option<Record>) -> bool {
        let is_one = cancels(&mut Who(self, ANOTHER), &self.list, PROGRAM, record);
        is_one.unwrap_or_else(|never| match never {})
    }
    /// The hidden thread. It ends once all is told and nothing more [comes](Self::is_done).
    fn hides(self: &Arc<Self>) -> thread::JoinHandle<()> {
        let all = self.clone();
        thread::spawn(move || {
            loop {
                let mut its = all.core.its.lock().expect("nobody fails");
                let (told, how) = loop {
                    if let Some(one) = its.over.pop_front() {
                        break one;
                    }
                    if its.is_done {
                        return;
                    }
                    its = all.core.news.wait(its).expect("nobody fails")
                };
                drop(its);
                ends(&mut Who(&all, HIDDEN), &told.0, how, None)
            }
        })
    }
    fn is_done(&self) {
        self.core.its.lock().expect("nobody fails").is_done = true;
        self.core.news.notify_all()
    }
    /// So much is in use when nothing goes on.
    fn is_empty(&self) {
        let list = self.list.lock().expect("nobody fails");
        let left = (list.by_number.len(), list.by_record.len());
        assert_eq!(left, (0, 0), "an operation is left in the list")
    }
}
/// With so many switches between threads at most. The threads have a few holds each.
fn in_every_order(run: impl Fn() + Send + Sync + 'static) {
    let mut builder = Builder::new();
    builder.preemption_bound = Some(3);
    builder.check(run)
}
fn joined<T>(thread: thread::JoinHandle<T>) -> T {
    thread.join().expect("it hasn't failed")
}

/// What a read waits for comes while its call is on its way back. The call finds it in its own try and says yes, or the hidden thread tells it and the call says that it goes on.
/// The side brings no packet for a yes, so one of the two says it, and never both.
#[test]
fn an_end_beside_its_call_is_told_once() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.read(1, RECORD, AYes::BringsNone);
        let other = thread::spawn({
            let all = all.clone();
            move || all.core.happens(1, how(Why::Done))
        });
        let said = all.calls(&read, None);
        if !joined(other) {
            assert!(all.core.happens(1, how(Why::Done)), "it waits")
        }
        all.is_done();
        joined(hidden);
        let packets = all.port.has_all();
        match said {
            Said::Yes => assert!(packets.is_empty(), "it's told twice"),
            Said::GoesOn => assert_eq!(packets, [(RECORD, DONE)], "nobody has told it"),
            Said::No(why) => panic!("it says no: {why:?}"),
        }
        assert_eq!(read.block.is(), DONE);
        assert!(read.event.is_set(), "nobody has set the event");
        all.is_empty()
    })
}
/// The thread of a call stands still in the core for good, after its own try. The end is told all the same.
#[test]
fn an_end_needs_nobody_to_come_back() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.read(1, RECORD, AYes::BringsNone);
        let new = New {
            nr: 1,
            told: read.told.clone(),
            finds: None,
        };
        let mut call = Who(&all, CALLER);
        call.resets(&read.event);
        let begins = Calls::begins(&mut call, new);
        begins.unwrap_or_else(|never| match never {});
        assert!(all.core.happens(1, how(Why::Done)), "it waits");
        all.is_done();
        joined(hidden);
        assert!(read.event.is_set(), "the end waits for its call");
        assert_eq!(all.port.has_all(), [(RECORD, DONE)]);
        all.is_empty()
    })
}
/// Somebody cancels a read while its call makes the first try. If they hear yes, they may wait for the packet.
#[test]
fn a_cancel_beside_the_first_try_is_told() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.read(1, RECORD, AYes::BringsNone);
        let other = thread::spawn({
            let all = all.clone();
            move || all.cancels(Some(RECORD))
        });
        let said = all.calls(&read, None);
        let is_cancelled = joined(other);
        assert_eq!(said, Said::GoesOn, "who cancels waits for a packet");
        if !is_cancelled {
            assert!(all.cancels(Some(RECORD)), "it waits")
        }
        all.is_done();
        joined(hidden);
        let packets = all.port.has_all();
        assert_eq!(packets, [(RECORD, CANCELLED)], "who cancels waits for ever");
        assert!(read.event.is_set(), "nobody has set the event");
        all.is_empty()
    })
}
/// Nobody is at the other side, or the program's memory isn't there. The call says so, and nobody else does.
#[test]
fn a_no_is_told_by_the_call_alone() {
    loom::model(|| {
        for (why, says) in [
            (Why::NobodyIsThere, NtStatus::STATUS_PIPE_BROKEN),
            (
                Why::Failed(Failed::Fault),
                NtStatus::STATUS_ACCESS_VIOLATION,
            ),
        ] {
            let all = Machine::new();
            let read = all.read(1, RECORD, AYes::BringsAPacket);
            assert_eq!(all.calls(&read, Some(how(why))), Said::No(says));
            assert_eq!(all.port.has_all(), [], "a packet, and the call says no");
            assert!(!read.event.is_set(), "the event, and the call says no");
            all.is_empty()
        }
    })
}
/// The mode of a side is only about a yes in the call.
#[test]
fn a_mode_is_about_a_yes_in_the_call() {
    in_every_order(|| {
        for (a_yes, packets) in [(AYes::BringsAPacket, 1), (AYes::BringsNone, 0)] {
            let all = Machine::new();
            let read = all.read(1, RECORD, a_yes);
            assert_eq!(all.calls(&read, Some(how(Why::Done))), Said::Yes);
            assert_eq!(all.port.has_all().len(), packets, "after a yes in the call");
            assert_eq!(read.block.is(), DONE);
            assert!(read.event.is_set(), "nobody has set the event");
            all.is_empty()
        }
        for a_yes in [AYes::BringsAPacket, AYes::BringsNone] {
            let all = Machine::new();
            let _read = all.waits(1, RECORD, a_yes);
            assert!(all.core.happens(1, how(Why::Done)), "it waits");
            all.is_done();
            joined(all.hides());
            assert_eq!(all.port.has_all().len(), 1, "after a call that went on");
            all.is_empty()
        }
    })
}
/// The port goes beside the end. There may be a packet, and then it goes with the port.
#[test]
fn a_port_goes_beside_an_end() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.waits(1, RECORD, AYes::BringsAPacket);
        let port = thread::spawn({
            let port = all.port.clone();
            move || port.closes()
        });
        assert!(all.core.happens(1, how(Why::Done)), "it waits");
        all.is_done();
        joined(port);
        joined(hidden);
        assert_eq!(all.port.has_all(), [], "a packet at a port that is closed");
        assert!(read.event.is_set(), "nobody has set the event");
        assert_eq!(read.block.is(), DONE);
        all.is_empty()
    })
}
/// The end comes beside a cancel, and a third thread waits for the event. Whichever is first, it's told once, and by then the record is free.
#[test]
fn a_cancel_beside_an_end() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.waits(1, RECORD, AYes::BringsAPacket);
        let other = thread::spawn({
            let all = all.clone();
            move || all.cancels(Some(RECORD))
        });
        let is_done = all.core.happens(1, how(Why::Done));
        read.event.waits();
        all.is_empty();
        let is_cancelled = joined(other);
        assert_ne!(is_done, is_cancelled, "both are told that they were first");
        all.is_done();
        joined(hidden);
        let answer = if is_done { DONE } else { CANCELLED };
        assert_eq!(all.port.has_all(), [(RECORD, answer)], "it's told once");
        assert!(!all.cancels(Some(RECORD)), "it's over")
    })
}
/// Somebody cancels all, and in each of its pauses there is one more. It's over with those that were there.
#[test]
fn a_cancel_of_all_comes_to_its_end() {
    struct WithMore<'a>(Who<'a>, u32);
    impl Holds<Model> for WithMore<'_> {
        fn list<R>(
            &mut self,
            list: &Arc<Mutex<Begun<Model>>>,
            run: impl FnOnce(&mut Begun<Model>) -> R,
        ) -> R {
            self.0.list(list, run)
        }
        fn has<R>(&mut self, its: &Mutex<Has<Model>>, run: impl FnOnce(&mut Has<Model>) -> R) -> R {
            self.0.has(its, run)
        }
    }
    impl Cancels<Model> for WithMore<'_> {
        type Ends = Infallible;
        fn cancels(&mut self, nr: u32) -> bool {
            self.0.cancels(nr)
        }
        fn pauses(&mut self) -> Result<(), Infallible> {
            assert!(self.1 < 6, "a cancel that never comes to its end");
            self.1 += 1;
            self.0.0.waits(self.1, RECORD, AYes::BringsAPacket);
            Ok(())
        }
    }
    loom::model(|| {
        for record in [None, Some(RECORD)] {
            let all = Machine::new();
            for nr in [1, 2] {
                all.waits(nr, RECORD, AYes::BringsAPacket);
            }
            let mut who = WithMore(Who(&all, ANOTHER), 2);
            let is_one = cancels(&mut who, &all.list, PROGRAM, record);
            assert_eq!(is_one, Ok(true), "there were two");
            assert_eq!(who.1, 4, "a pause after each of them");
            all.is_done();
            joined(all.hides());
            assert_eq!(all.port.takes(), Some((RECORD, CANCELLED)));
            assert_eq!(all.port.takes(), Some((RECORD, CANCELLED)));
            assert_eq!(all.port.takes(), None, "those that came later go on")
        }
    })
}
/// A program looks at the status alone, again and again. As soon as it says that the read is done, the count is there.
#[test]
fn a_status_has_its_count() {
    in_every_order(|| {
        let all = Machine::new();
        let hidden = all.hides();
        let read = all.waits(1, RECORD, AYes::BringsAPacket);
        assert!(all.core.happens(1, how(Why::Done)), "it waits");
        all.is_done();
        while read.block.status() == NtStatus::STATUS_PENDING {
            thread::yield_now()
        }
        assert_eq!(read.block.is(), DONE, "the count comes after its status");
        joined(hidden);
        all.port.has_all();
    })
}
/// A program ends while some of its reads wait. It hears of nothing, and all that they had goes.
#[test]
fn a_program_ends_with_reads_that_wait() {
    loom::model(|| {
        let all = Machine::new();
        let reads = [1, 2, 3].map(|nr| all.waits(nr, RECORD, AYes::BringsAPacket));
        let its = core::mem::take(&mut all.core.its.lock().expect("nobody fails").all);
        drop(its);
        for Begins {
            told, block, event, ..
        } in reads
        {
            drop(told);
            assert_eq!(block.status(), NtStatus::STATUS_PENDING);
            assert!(!event.is_set(), "a program that has gone hears of an end")
        }
        assert_eq!(all.port.has_all(), []);
        all.is_empty()
    })
}
/// Windows takes two operations with one record, and ends both. Another program's record is another one.
#[test]
fn two_reads_have_one_record() {
    in_every_order(|| {
        let all = Machine::new();
        let both = [1, 2].map(|nr| all.waits(nr, RECORD, AYes::BringsAPacket));
        let other = all.waits(3, Record(RECORD.0 + 1), AYes::BringsAPacket);
        let hidden = all.hides();
        let of_another = nth_thread(ANOTHER);
        let its = cancels(&mut Who(&all, ANOTHER), &all.list, of_another, None);
        assert_eq!(its, Ok(false), "another program has none");
        assert!(all.cancels(Some(RECORD)), "there are two");
        assert!(!other.event.is_set(), "it has another record");
        assert!(all.core.happens(3, how(Why::Done)), "it still waits");
        all.is_done();
        joined(hidden);
        for its in both {
            assert!(its.event.is_set(), "nobody finds one of the two")
        }
        let of_both = (RECORD, CANCELLED);
        let last = (Record(RECORD.0 + 1), DONE);
        assert_eq!(all.port.has_all(), [of_both, of_both, last]);
        all.is_empty()
    })
}

/// What each end says to a program, in a block and in the call. The rows are those of `pipe_operations.json`, but for the failures.
#[test]
fn what_an_end_says() {
    use NtStatus as N;
    let half = |why| HowItEnds { bytes: 3, why };
    let of = |does, why| {
        let how = half(why);
        let Answer { status, bytes } = Answer::of(does, how);
        (status, bytes, Said::of(does, how))
    };
    let (cancelled, broken) = (N::STATUS_CANCELLED, N::STATUS_PIPE_BROKEN);
    for does in [Does::Reads, Does::Writes] {
        assert_eq!(of(does, Why::Done), (N::STATUS_SUCCESS, 3, Said::Yes));
        assert_eq!(of(does, Why::Cancelled), (cancelled, 0, Said::GoesOn));
        for (why, status) in [
            (Failed::Fault, N::STATUS_ACCESS_VIOLATION),
            (Failed::NoMemory, N::STATUS_INSUFFICIENT_RESOURCES),
        ] {
            assert_eq!(of(does, Why::Failed(why)), (status, 0, Said::No(status)));
        }
    }
    let (gone, own) = (Why::NobodyIsThere, Why::TheLastHandleHasGone);
    let closing = Said::No(N::STATUS_PIPE_CLOSING);
    assert_eq!(of(Does::Reads, gone), (broken, 0, Said::No(broken)));
    assert_eq!(of(Does::Writes, gone), (broken, 0, closing));
    assert_eq!(of(Does::Reads, own), (broken, 0, Said::GoesOn));
    assert_eq!(of(Does::Writes, own), (cancelled, 0, Said::GoesOn));
    // Somebody has come to a server.
    let (well, before) = (NtStatus::STATUS_SUCCESS, NtStatus::STATUS_PIPE_CONNECTED);
    assert_eq!(of(Does::Meets, gone), (well, 0, Said::No(before)));
    assert_eq!(of(Does::Meets, own), (broken, 0, Said::GoesOn))
}

//! Processes that never get as far as a program, on the fake CPU of the ladder. Each does one thing in the kernel, so a test decides the order.
extern crate std;
use crate::{
    budget::{Amount, Budget, Taken},
    mutexes::Itself,
    regs::{AskedRegs, Parts},
    stops::{Starts, Stops},
    threads::ThreadNr,
};
use carrick_arch::PAGE;
use carrick_kernel::{
    AllIdle, Ask, Cx, Exiting, Finding, Kinds, LastOut, Launch, Named, Personality, ProcessRole,
    Real, Roles, StallReport, ThreadRole, Trouble, run,
};
use carrick_ladder::{
    fake_cpu::{FakeCpu, FakeExtra, FakeRegs, Host},
    hosted::{Slow, boot_with, kill, launch_as, launch_in, stop},
};
use carrick_mem::{Bytes, ImageBytes, Pool, Pooled, Ref, TakeError, as_dyn};
use carrick_sync::{Alerts, At, Drain, MayAllocate, Top};
use carrick_wire::{End, News, PersonalityName, Setting, StartError, Ticks, WallTime};
use std::{
    boxed::Box,
    fs::File,
    sync::{Condvar, Mutex},
};

pub(crate) type S = Real<FakeCpu>;
const NAME: PersonalityName = PersonalityName::of(b"fake");

/// This CPU has few registers, so all of them are one part.
impl AskedRegs for FakeRegs {
    type Extra = FakeExtra;
    fn has_vectors(_: Parts) -> bool {
        MIDDLE.is_reached();
        true
    }
    fn parts_are(&mut self, _: Parts, from: &FakeRegs) {
        *self = from.clone()
    }
    fn vectors_are(to: &mut FakeExtra, from: &FakeExtra) {
        *to = *from
    }
}
/// Where a thread has taken a question, and hasn't answered it yet. A test can hold it there, with its CPU, while another one does something. So
/// the two are on CPUs of their own (`Thread::restrict`).
pub(crate) static MIDDLE: Middle = Middle(Mutex::new(Held::Nobody), Condvar::new());
pub(crate) struct Middle(Mutex<Held>, Condvar);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    Nobody,
    /// The next one that comes stays.
    Next,
    IsThere,
}
impl Middle {
    fn becomes(&self, to: Held) {
        *self.0.lock().expect("nobody failed") = to;
        self.1.notify_all()
    }
    fn waits(&self, for_: Held) {
        let now = self.0.lock().expect("nobody failed");
        let now = self.1.wait_while(now, |now| *now != for_);
        drop(now.expect("nobody failed"))
    }
    pub(crate) fn is_reached(&self) {
        let is_next = *self.0.lock().expect("nobody failed") == Held::Next;
        if is_next {
            self.becomes(Held::IsThere);
            self.waits(Held::Nobody)
        }
    }
    pub(crate) fn holds_the_next(&self) {
        self.becomes(Held::Next)
    }
    pub(crate) fn has_one(&self) {
        self.waits(Held::IsThere)
    }
    pub(crate) fn lets_go(&self) {
        self.becomes(Held::Nobody)
    }
}
/// For a process that nobody stops.
pub(crate) fn nobody_stops() -> Stops<S> {
    Stops::new(Starts::AtOnce)
}
/// The same, as somebody who waits.
pub(crate) fn somebody() -> Itself<S> {
    Itself::new(ThreadNr::FIRST, Starts::AtOnce)
}
/// More room than any test needs, for one that isn't about that.
pub(crate) fn plenty<H: MayAllocate>(at: &mut At<'_, H>) -> Result<Ref<Budget<S>>, TakeError> {
    let pool = Box::leak(Box::new(Pool::new::<S>()));
    Ref::new(at, pool, Budget::new(Amount::of(u32::MAX)))
}
/// Room for one record of such a test.
pub(crate) fn one_of_plenty<H: MayAllocate>(at: &mut At<'_, H>) -> Result<Taken<S>, TakeError> {
    let its = Budget::takes(&plenty(at)?, Amount::ONE);
    Ok(its.expect("there is plenty"))
}
/// What all processes of one test share.
pub(crate) trait Shared: Sized + Send + Sync + 'static {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError>;
    /// What one process does. `what` comes from the test.
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError>;
    /// The same, for a process that came with an [image](Processes::start_with).
    fn does_with(
        &'static self,
        cx: &mut Cx<'_, S>,
        what: &[u8],
        _: Option<ImageBytes>,
    ) -> Result<(), StartError> {
        self.does(cx, what)
    }
    /// Shows whatever waits, but for threads.
    fn audit(&self, _: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        Ok(())
    }
}
struct Kind<X: Shared> {
    roles: Pool<Role<X>>,
    shared: X,
}
/// The process, and the image that it came with.
struct Role<X: Shared>(&'static Kind<X>, Option<ImageBytes>);
impl<X: Shared> Pooled for Role<X> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<X: Shared> ProcessRole<S> for Role<X> {
    fn ending(&self, _: &mut LastOut<'_, S>, _: End) {}
    fn ask(&self, _: &mut At<'_, Top>, _: Ask) {}
    fn oom_weight(&self) -> u8 {
        0
    }
    fn audit(&self, _: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        Ok(())
    }
    fn describe(&self, _: &mut StallReport) {}
}
impl<X: Shared> ThreadRole<S> for Role<X> {
    /// It has no program, so it ends in any case.
    fn load(&self, cx: &mut Cx<'_, S>, what: &Bytes<S>) -> Result<(), StartError> {
        self.0.shared.does_with(cx, what, self.1)?;
        Err(StartError::BadProgram)
    }
    fn syscall(&self, _: &mut Cx<'_, S>, _: u16) {}
    fn trouble(&self, _: &mut Cx<'_, S>, _: Trouble) {}
    fn attention(&self, _: &mut Cx<'_, S>, _: Alerts) {}
    fn ending(&self, _: &mut Exiting<'_, S>) {}
}
impl<X: Shared> Named for Kind<X> {
    const NAME: PersonalityName = NAME;
}
impl<X: Shared> Personality<S> for Kind<X> {
    fn admit(
        &'static self,
        at: &mut At<'_, Top>,
        what: &Launch<S>,
    ) -> Result<Roles<S>, StartError> {
        let process = Ref::new(at, &self.roles, Role(self, what.image))?;
        let thread = Ref::new(at, &self.roles, Role(self, what.image))?;
        Ok(Roles {
            process: as_dyn!(process, dyn ProcessRole<S>),
            thread: as_dyn!(thread, dyn ThreadRole<S>),
        })
    }
    fn audit(&self, idle: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        self.shared.audit(idle)
    }
}

/// A machine with nothing but such processes.
pub(crate) struct Processes {
    host: Host,
    slow: Slow,
    job: u32,
}
impl Processes {
    pub(crate) fn of<X: Shared>(cpus: u32) -> Processes {
        let host = boot_with(cpus, 32 << 20, |record, cpu| {
            run::<FakeCpu>(record, cpu, |kinds, at| {
                let kind = Kind {
                    roles: Pool::new::<S>(),
                    shared: X::new(kinds, at)?,
                };
                kinds.add(at, kind)
            })
        });
        Processes {
            host,
            slow: Slow::new(PAGE),
            job: 0,
        }
    }
    /// One more. It comes back once all sleep or have gone, so nothing depends on who is faster.
    pub(crate) fn start(&mut self, what: &[u8]) {
        self.job += 1;
        launch_as(&mut self.host, NAME, self.job, [0; 3], what);
        self.slow.serve(&mut self.host, |_, _| ())
    }
    /// Two that meet each other, and it comes back once both sleep or have gone.
    pub(crate) fn start_both(&mut self, both: [&[u8]; 2]) {
        for what in both {
            self.job += 1;
            launch_as(&mut self.host, NAME, self.job, [0; 3], what)
        }
        self.slow.serve(&mut self.host, |_, _| ())
    }
    /// The same, and it comes with this image. Says how [`does_with`](Shared::does_with) has ended.
    pub(crate) fn start_with(&mut self, image: &File, what: &[u8]) -> Option<StartError> {
        self.job += 1;
        let there = self.host.map_image(image);
        launch_in(&mut self.host, NAME, Some(&there), self.job, [0; 3], what);
        self.slow.serve(&mut self.host, |_, _| ());
        self.slow.news.iter().find_map(|(job, news)| match news {
            News::NotStarted(why) if *job == self.job => Some(*why),
            News::Loaded | News::NotStarted(_) | News::Ended(_) => None,
        })
    }
    /// Ends the last one that was started, and comes back once all sleep or have gone.
    pub(crate) fn kill(&mut self) {
        kill(&mut self.host, self.job);
        self.slow.serve(&mut self.host, |_, _| ())
    }
    /// Time only passes from here on when a test says so.
    pub(crate) fn stop_the_clock(&mut self) {
        let _: Ticks = self.host.stop_the_clock();
    }
    /// It's later now, and no CPU has looked at its clock yet.
    pub(crate) fn time_passes(&mut self, by: Ticks) {
        self.host.time_passes(by)
    }
    /// What the host's wall clock says when the machine's counter is 0.
    pub(crate) fn set_wall(&mut self, to: WallTime) {
        self.host.set_wall(Setting::always(to))
    }
    /// Every CPU hears that a time has come. It comes back once all sleep again.
    pub(crate) fn alarms(&mut self) {
        while self.host.ring_due() > 0 {
            self.slow.serve(&mut self.host, |_, _| ())
        }
    }
    pub(crate) fn stop(self) {
        stop(self.host)
    }
}

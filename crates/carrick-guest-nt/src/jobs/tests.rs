//! What no program can make happen for certain: a job closes, or a program ends, between two steps of somebody who puts the program into the job. **Every order of the steps is tried,** and each
//! step is the kernel's own function.
extern crate std;
use super::*;
use crate::{
    fake::{Processes, S, Shared, plenty},
    nt::Nt,
};
use carrick_kernel::Kinds;
use carrick_ladder::alone::alone;
use carrick_mem::TakeError;
use carrick_nt_user::PriorityClass;
use carrick_wire::StartError;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::{vec, vec::Vec};

const ALL_ORDERS: u8 = 0;
const MANY: u8 = 1;
static DONE: AtomicU32 = AtomicU32::new(0);

/// Which one of those that are still at it takes the next step, again and again. It goes through all orders, one for each round.
struct Orders {
    /// Which one it was at each step, and how many there were.
    taken: Vec<(usize, usize)>,
    nth: usize,
}
impl Orders {
    fn first() -> Orders {
        Orders {
            taken: vec![],
            nth: 0,
        }
    }
    fn one_of(&mut self, count: usize) -> usize {
        if self.nth == self.taken.len() {
            self.taken.push((0, count))
        }
        let (which, there) = self.taken[self.nth];
        assert_eq!(there, count, "the same steps have another end");
        self.nth += 1;
        which
    }
    /// Whether there is another one.
    fn next(&mut self) -> bool {
        self.nth = 0;
        while let Some((which, count)) = self.taken.pop() {
            if which + 1 < count {
                self.taken.push((which + 1, count));
                return true;
            }
        }
        false
    }
}
/// Somebody who has some steps to go.
enum Who<'a> {
    Joins(Option<Joining<'a, S>>, Option<Result<(), NtStatus>>),
    /// The last handle goes.
    Closes(&'a Ref<Job<S>>, Option<Closing<S>>),
    Ends(Leaving<'a, S>),
}
impl Who<'_> {
    /// One hold. Whether there is more to do.
    fn steps(&mut self, cx: &mut Cx<'_, S>) -> bool {
        let at = &mut cx.at;
        match self {
            Who::Joins(its, how) => match its.take().expect("it has a step").goes_on(at) {
                Ok(more) => {
                    *its = Some(more);
                    true
                }
                Err(done) => {
                    *how = Some(done);
                    false
                }
            },
            Who::Closes(job, its @ None) => {
                *its = Job::one_less(job, at);
                assert!(its.is_some(), "it was the last handle");
                true
            }
            Who::Closes(_, Some(its)) => its.goes_on(at),
            Who::Ends(its) => its.goes_on(at),
        }
    }
    fn how(&self) -> Result<(), NtStatus> {
        match self {
            Who::Joins(_, Some(how)) => *how,
            Who::Joins(_, None) | Who::Closes(..) | Who::Ends(_) => unreachable!("it's not done"),
        }
    }
}
struct Jobs(Nt<S>);
impl Jobs {
    fn job(
        &'static self,
        cx: &mut Cx<'_, S>,
        limits: JobLimits,
    ) -> Result<Ref<Job<S>>, StartError> {
        let taken = crate::fake::one_of_plenty(&mut cx.at)?;
        let job = Ref::new(&mut cx.at, &self.0.jobs, Job::new(taken))?;
        job.one_more(&mut cx.at).expect("it's open");
        job.inside.with(&mut cx.at, |its, _| its.limits = limits);
        Ok(job)
    }
    /// One goes into a job, the job's last handle goes, and the third is the program that ends, or another thread that puts it into the same job.
    fn one_order(
        &'static self,
        cx: &mut Cx<'_, S>,
        orders: &mut Orders,
        it_ends: bool,
    ) -> Result<(), StartError> {
        let among = plenty(&mut cx.at)?;
        let class = PriorityClass::Normal;
        let (program, number) = self.0.new_program(&mut cx.at, &among, class)?;
        let job = self.job(cx, JobLimits::ENDS_ALL)?;
        let joins = |cx: &mut Cx<'_, S>| -> Result<Who<'_>, StartError> {
            let its = Joining::new(&mut cx.at, &among, (&job, &program, By::Asked))?;
            Ok(Who::Joins(Some(its), None))
        };
        let third = if it_ends {
            Who::Ends(Leaving::new(&program))
        } else {
            joins(cx)?
        };
        let mut all = [joins(cx)?, Who::Closes(&job, None), third];
        let (mut goes_on, mut has_begun) = ([true; 3], [false; 3]);
        while goes_on != [false; 3] {
            let there: Vec<_> = (0..3).filter(|&nth| goes_on[nth]).collect();
            let nth = there[orders.one_of(there.len())];
            goes_on[nth] = all[nth].steps(cx);
            has_begun[nth] = true;
            let [joins, closes, third] = goes_on.map(|goes_on| !goes_on);
            let is_in = job.has(&mut cx.at, number);
            if joins && third && it_ends {
                assert!(!is_in, "an ended program is in a job")
            }
            let others_are_done = it_ends || third;
            if !joins || !closes || !others_are_done {
                continue;
            }
            assert!(!is_in, "a program is in a job that has told everybody");
            let its = program.jobs().expect("it's a program");
            let listed = its.with(&mut cx.at, |its, _| its.from(Place::FIRST).is_some());
            assert!(!listed, "a closed job is in a program's list");
            if it_ends && has_begun[2] {
                continue;
            }
            let mut came_in = all[0].how().is_ok();
            if !it_ends {
                let other = all[2].how().is_ok();
                assert!(!(came_in && other), "it has come in twice");
                came_in |= other
            }
            let told = program.signal().with(&mut cx.at, |its, _| its.code);
            let tells = came_in.then_some(ENDED_BY_ITS_JOB);
            assert_eq!(
                told, tells,
                "nobody has told it, or somebody who shouldn't have"
            );
        }
        Ok(())
    }
    /// More than go in one stretch: programs in one job, and then jobs for one program.
    fn many(&'static self, cx: &mut Cx<'_, S>) -> Result<(), StartError> {
        const MANY: u32 = 200;
        let among = plenty(&mut cx.at)?;
        let class = PriorityClass::Normal;
        let job = self.job(cx, JobLimits::ENDS_ALL)?;
        let mut programs = Vec::new();
        for _ in 0..MANY {
            let (program, _) = self.0.new_program(&mut cx.at, &among, class)?;
            let its = Joining::new(&mut cx.at, &among, (&job, &program, By::Asked))?;
            assert_eq!(its.joins(&mut cx.at), Ok(()));
            programs.push(program)
        }
        let mut its = Job::one_less(&job, &mut cx.at).expect("it was the last handle");
        let mut stretches = 1;
        while its.stretch(&mut cx.at) {
            stretches += 1
        }
        assert_eq!(
            stretches,
            MANY.div_ceil(IN_ONE_STRETCH),
            "it tells all in one stretch"
        );
        for program in &programs {
            let told = program.signal().with(&mut cx.at, |its, _| its.code);
            assert_eq!(told, Some(ENDED_BY_ITS_JOB), "nobody has told it")
        }

        let (program, number) = self.0.new_program(&mut cx.at, &among, class)?;
        let mut jobs = Vec::new();
        for _ in 0..MANY {
            let job = self.job(cx, JobLimits::NONE)?;
            let its = Joining::new(&mut cx.at, &among, (&job, &program, By::Asked))?;
            assert_eq!(its.joins(&mut cx.at), Ok(()));
            jobs.push(job)
        }
        let mut its = Leaving::new(&program);
        let mut stretches = 1;
        while its.stretch(&mut cx.at) {
            stretches += 1
        }
        assert_eq!(
            stretches,
            MANY.div_ceil(IN_ONE_STRETCH),
            "it leaves a stretch at a time"
        );
        for job in &jobs {
            assert!(!job.has(&mut cx.at, number), "it's still in a job")
        }
        // Each job has only its own memory now, and the program keeps none.
        let left = among.now();
        assert_eq!(left, u64::from(MANY) + 1, "only the programs count");
        Ok(())
    }
}
impl Shared for Jobs {
    fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Ok(Jobs(Nt::new(kinds, at)?))
    }
    fn does(&'static self, cx: &mut Cx<'_, S>, what: &[u8]) -> Result<(), StartError> {
        match what {
            [ALL_ORDERS] => {
                for it_ends in [true, false] {
                    let mut orders = Orders::first();
                    let mut count = 0;
                    loop {
                        self.one_order(cx, &mut orders, it_ends)?;
                        count += 1;
                        // What has gone lies on this CPU's list until somebody looks there.
                        cx.breathe().expect("nobody ends this one");
                        if !orders.next() {
                            break;
                        }
                    }
                    assert!(count >= 200, "only {count} orders")
                }
            }
            [MANY] => self.many(cx)?,
            _ => unreachable!("no such byte"),
        }
        DONE.fetch_add(1, SeqCst);
        Ok(())
    }
}
fn does(name: &str, what: u8) {
    alone(name, || {
        let mut all = Processes::of::<Jobs>(1);
        all.start(&[what]);
        assert_eq!(DONE.load(SeqCst), 1, "it hasn't come to its end");
        all.stop()
    })
}
#[test]
fn whatever_comes_first() {
    does("jobs::tests::whatever_comes_first", ALL_ORDERS)
}
#[test]
fn a_job_tells_a_stretch_at_a_time() {
    does("jobs::tests::a_job_tells_a_stretch_at_a_time", MANY)
}

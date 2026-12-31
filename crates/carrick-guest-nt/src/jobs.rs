//! Jobs: some programs that belong together, and a limit for all of them ("Job Objects"). The only one that does something here is that all of them end as the job's last handle goes.
//!
//! **Who knows whom.** A job has a list of its programs, and a program one of its jobs. Each list has a lock of its own, and nobody ever has both. So a change of both is made in steps, and
//! each step looks again at what may have changed since the last one ([`Joining`]). Both lists end for certain: a job's with its last handle, and a program's with the program.
//!
//! **When a job closes.** A job counts its handles, and not who has it in hand just now. In the hold in which the last handle goes, the job is closed and gives its whole list away.
//! After that nobody comes in. So whoever was in before is told to end, and whoever comes later is refused.
//!
//! **Telling is not ending.** Whoever closes a job only tells its programs, a stretch at a time. Each of them ends by itself, and closes its own handles then, which may close other jobs. So a
//! chain of jobs needs no more room on a kernel stack than one.
use crate::{
    budget::{Amount, Budget, NoRecord, Taken},
    door::{self, Early},
    nt::NtThread,
    objects::{GoesAlong, Object, Right, Room, let_go as let_object_go},
    regs::{Call, NtRegs},
    threads::ThreadNr,
    waits::Waitable,
};
use carrick_arch::Arch;
use carrick_kernel::{Cx, LastOut};
use carrick_mem::{Apart, Map, Pooled, Ref, Sys, Transfer, Vacant};
use carrick_nt_abi::{ExtendedLimits, JobLimits, NtHandle, NtServiceId, NtStatus};
use carrick_sync::{At, Drain, Law, Level, Locked, ObjectL, Top};
use carrick_wire::{check, received, wrong};
use core::{mem, ptr};

/// What a program ends with that its job has ended (`child_ends.json`). Microsoft's pages don't say it.
pub(crate) const ENDED_BY_ITS_JOB: NtStatus = NtStatus::STATUS_SUCCESS;

/// Which job it is. The kernel finds its entry with this, in the list of a program.
///
/// Bare: an address of the kernel's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place(usize);
impl Place {
    const FIRST: Place = Place(0);
    fn of<S: Sys>(its: &Ref<Job<S>>) -> Place {
        Place(ptr::from_ref::<Job<S>>(its).addr())
    }
    fn after(self) -> Place {
        Place(self.0.saturating_add(1))
    }
}

/// A program in a job's list.
struct Member<S: Sys> {
    program: Ref<Waitable<S>>,
    _taken: Taken<S>,
}
type Members<S> = Map<ThreadNr, Member<S>, S>;
/// Memory for one, and its record.
type MemberRoom<S> = (Vacant<ThreadNr, Member<S>, S>, Taken<S>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    /// So many handles there are. A new job has none, until its maker has one.
    ///
    /// Bare: a count of handles.
    Open(u32),
    /// The last handle has gone, and nobody comes in any more. It stays so.
    Closed,
}
struct Inside<S: Sys> {
    is: Is,
    limits: JobLimits,
    /// By their numbers, so an entry is found without going through the others. Nobody else gets the number while the entry is there.
    all: Members<S>,
}
impl<S: Sys> Law for Inside<S> {
    /// Nobody waits for a job.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
/// Why a program goes into a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// Somebody wants it.
    Asked,
    /// Its maker is in the job. Then the job may have the limit that such a program stays out.
    ItsMaker,
}
/// What a job says to whoever puts a program into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comes {
    In,
    /// Nothing changes. It's in the job already, or it's a new program and has to stay out.
    StaysAsItIs,
}
pub(crate) struct Job<S: Sys> {
    inside: Locked<Inside<S>, ObjectL, S>,
    _taken: Taken<S>,
}
impl<S: Sys> Pooled for Job<S> {
    /// It was closed before, and whoever came later has been refused. So nobody is in it.
    fn last(&mut self, at: &mut At<'_, Drain>) {
        let is_empty =
            (self.inside).with(at, |its, _| its.all.starting_at(&ThreadNr::FIRST).is_none());
        check(is_empty, "a job went away with programs in it")
    }
}
impl<S: Sys> Job<S> {
    fn new(taken: Taken<S>) -> Job<S> {
        let nobody = Inside {
            is: Is::Open(0),
            limits: JobLimits::NONE,
            all: Map::default(),
        };
        Job {
            inside: Locked::new(nobody),
            _taken: taken,
        }
    }
    /// For each new handle, before it's there. It's refused if the last one has gone meanwhile.
    pub(crate) fn one_more<H: Level>(&self, at: &mut At<'_, H>) -> Result<(), NtStatus> {
        self.inside.with(at, |its, _| match &mut its.is {
            Is::Open(_) if wrong!(ASecondHandleOfAJobCountsForNobody) => {
                its.is = Is::Open(1);
                Ok(())
            }
            Is::Open(handles) => {
                *handles = handles.saturating_add(1);
                Ok(())
            }
            Is::Closed => Err(NtStatus::STATUS_INVALID_HANDLE),
        })
    }
    /// For each handle that has gone. If it was the last one, the caller goes on with what it gets here until that is done.
    fn one_less<H: Level>(this: &Ref<Self>, at: &mut At<'_, H>) -> Option<Closing<S>> {
        let (all, limits) = this.inside.with(at, |its, _| {
            let Is::Open(handles) = &mut its.is else {
                return None;
            };
            *handles = handles.saturating_sub(1);
            if *handles > 0 {
                return None;
            }
            its.is = Is::Closed;
            Some((mem::take(&mut its.all), its.limits))
        })?;
        Some(Closing {
            job: this.clone(),
            ends: limits.has(JobLimits::ENDS_ALL) && !wrong!(TheLastHandleTellsNobody),
            left: all.apart(),
            next: None,
        })
    }
    fn limits<H: Level>(&self, at: &mut At<'_, H>) -> JobLimits {
        self.inside.with(at, |its, _| its.limits)
    }
    fn has<H: Level>(&self, at: &mut At<'_, H>, number: ThreadNr) -> bool {
        (self.inside).with(at, |its, _| its.all.get(&number).is_some())
    }
    fn is_closed<H: Level>(&self, at: &mut At<'_, H>) -> bool {
        self.inside.with(at, |its, _| its.is == Is::Closed)
    }
    fn enters<H: Level>(
        &self,
        at: &mut At<'_, H>,
        (room, taken): MemberRoom<S>,
        program: &Ref<Waitable<S>>,
        by: By,
    ) -> Result<Comes, NtStatus> {
        let number = program.process_number()?;
        let member = Member {
            program: program.clone(),
            _taken: taken,
        };
        self.inside.with(at, |its, _| {
            let stays_out =
                its.limits.has(JobLimits::CHILDREN_LEAVE) || wrong!(AChildStaysOutOfItsMakersJob);
            if by == By::ItsMaker && stays_out {
                return Ok(Comes::StaysAsItIs);
            }
            if its.is == Is::Closed && !wrong!(AClosedJobTakesPrograms) {
                return match by {
                    // Its maker is told to end just now.
                    By::ItsMaker if its.limits.has(JobLimits::ENDS_ALL) => {
                        Err(NtStatus::STATUS_PROCESS_IS_TERMINATING)
                    }
                    By::ItsMaker => Ok(Comes::StaysAsItIs),
                    By::Asked => Err(NtStatus::STATUS_INVALID_HANDLE),
                };
            }
            if its.all.get(&number).is_some() {
                // Windows says yes, and it counts once (`child_ends.json`).
                return if wrong!(NobodyGoesIntoAJobTwice) {
                    Err(NtStatus::STATUS_ACCESS_DENIED)
                } else {
                    Ok(Comes::StaysAsItIs)
                };
            }
            let before = its.all.insert(room, number, member);
            check(before.is_none(), "a program is in a job twice");
            Ok(Comes::In)
        })
    }
    /// The entry goes after the hold.
    #[must_use = "it's dropped after the hold"]
    fn leaves<H: Level>(&self, at: &mut At<'_, H>, number: ThreadNr) -> Option<Member<S>> {
        self.inside.with(at, |its, _| its.all.remove(&number))
    }
}

/// A job in a program's list.
struct Listed<S: Sys> {
    job: Ref<Job<S>>,
    _taken: Taken<S>,
}
/// Memory for one, and its record.
type ListedRoom<S> = (Vacant<Place, Listed<S>, S>, Taken<S>);
/// The jobs that a program is in.
pub(crate) struct ItsJobs<S: Sys> {
    /// The program ends, and goes into no job any more.
    is_over: bool,
    all: Map<Place, Listed<S>, S>,
}
impl<S: Sys> Law for ItsJobs<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> ItsJobs<S> {
    pub(crate) fn none() -> ItsJobs<S> {
        ItsJobs {
            is_over: false,
            all: Map::default(),
        }
    }
    fn from(&self, from: Place) -> Option<(Place, Ref<Job<S>>)> {
        let its = self.all.starting_at(&from);
        its.map(|(place, its)| (*place, its.job.clone()))
    }
}
/// The entry goes after the hold.
#[must_use = "it's dropped after the hold"]
fn unlisted<S: Sys, H: Level>(
    at: &mut At<'_, H>,
    program: &Waitable<S>,
    job: &Ref<Job<S>>,
) -> Option<Listed<S>> {
    let its = program.jobs().ok()?;
    its.with(at, |its, _| its.all.remove(&Place::of(job)))
}

/// Somebody puts a program into a job. **Each step is one hold,** and between two of them anything can happen: the last handle goes, and the program ends. The steps after the first one mend that.
struct Joining<'a, S: Sys> {
    job: &'a Ref<Job<S>>,
    program: &'a Ref<Waitable<S>>,
    by: By,
    next: Step<S>,
}
enum Step<S: Sys> {
    /// Into the job's list. This one decides.
    Enters(MemberRoom<S>, ListedRoom<S>),
    /// Into the program's.
    IsListed(ListedRoom<S>),
    /// The program has ended meanwhile, and has looked for its jobs before this one was among them. So it goes out of the job again.
    GoesOut,
    /// Maybe the job has closed meanwhile, and has looked for its entry in the program's list before that was there.
    LooksAgain,
    /// It has, so the entry goes.
    IsUnlisted,
}
impl<'a, S: Sys> Joining<'a, S> {
    /// All the memory is there before the first hold. Both entries count among these records.
    fn new(
        at: &mut At<'_, Top>,
        among: &Ref<Budget<S>>,
        (job, program, by): (&'a Ref<Job<S>>, &'a Ref<Waitable<S>>, By),
    ) -> Result<Self, NoRecord> {
        let takes = || {
            let one = if wrong!(AnEntryOfAJobCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            };
            Budget::takes(among, one)
        };
        let entry = (Vacant::new(at)?, takes()?);
        let listed = (Vacant::new(at)?, takes()?);
        Ok(Joining {
            job,
            program,
            by,
            next: Step::Enters(entry, listed),
        })
    }
    /// The next step, or how it has ended.
    fn goes_on<H: Level>(mut self, at: &mut At<'_, H>) -> Result<Self, Result<(), NtStatus>> {
        let its = self.program.jobs().map_err(Err)?;
        self.next = match self.next {
            Step::Enters(entry, listed) => {
                match self
                    .job
                    .enters(at, entry, self.program, self.by)
                    .map_err(Err)?
                {
                    Comes::In => Step::IsListed(listed),
                    Comes::StaysAsItIs => return Err(Ok(())),
                }
            }
            Step::IsListed((room, taken)) => {
                let listed = Listed {
                    job: self.job.clone(),
                    _taken: taken,
                };
                let is_over = its.with(at, |its, _| {
                    if its.is_over {
                        return true;
                    }
                    let before = its.all.insert(room, Place::of(self.job), listed);
                    check(before.is_none(), "a job is in a program's list twice");
                    false
                });
                if is_over {
                    Step::GoesOut
                } else {
                    Step::LooksAgain
                }
            }
            Step::GoesOut => {
                if !wrong!(AnEndedProgramStaysInItsJob) {
                    let _entry = self
                        .job
                        .leaves(at, self.program.process_number().map_err(Err)?);
                }
                return Err(Err(NtStatus::STATUS_PROCESS_IS_TERMINATING));
            }
            Step::LooksAgain if self.job.is_closed(at) && !wrong!(AClosedJobStaysInAList) => {
                Step::IsUnlisted
            }
            Step::LooksAgain => return Err(Ok(())),
            Step::IsUnlisted => {
                let _entry = unlisted(at, self.program, self.job);
                return Err(Ok(()));
            }
        };
        Ok(self)
    }
    fn joins<H: Level>(mut self, at: &mut At<'_, H>) -> Result<(), NtStatus> {
        loop {
            self = match self.goes_on(at) {
                Ok(its) => its,
                Err(done) => return done,
            }
        }
    }
}

/// So many programs or jobs are looked at before others get a turn.
///
/// Bare: a count.
const IN_ONE_STRETCH: u32 = 64;
/// A job whose last handle has gone. Whoever has this goes on until it's done, also if somebody ends them meanwhile.
struct Closing<S: Sys> {
    job: Ref<Job<S>>,
    ends: bool,
    /// Those that were in it. Nobody else finds them there any more.
    left: Apart<ThreadNr, Member<S>, S>,
    /// Out of its own list already, and not told yet.
    next: Option<Member<S>>,
}
impl<S: Sys> Closing<S> {
    /// One step for one program. It says whether there may be more.
    fn goes_on<H: Level>(&mut self, at: &mut At<'_, H>) -> bool {
        if let Some(member) = self.next.take() {
            if self.ends {
                member.program.has_to_end(at, ENDED_BY_ITS_JOB)
            }
            return true;
        }
        let Some(member) = self.left.next() else {
            return false;
        };
        let _entry = unlisted(at, &member.program, &self.job);
        self.next = Some(member);
        true
    }
    /// Two steps for each of so many programs. If there may be more, the caller has to pause before the next stretch.
    fn stretch<H: Level>(&mut self, at: &mut At<'_, H>) -> bool {
        while wrong!(AJobTellsAllAtOnce) && self.goes_on(at) {}
        (0..IN_ONE_STRETCH.saturating_mul(2)).all(|_| self.goes_on(at))
    }
}
/// A handle of this job has gone. If it was the last one, its programs hear of it.
pub(crate) fn let_go<S: Sys>(cx: &mut Cx<'_, S>, job: &Ref<Job<S>>) -> Result<(), Early> {
    let mut end = Ok(());
    if let Some(mut its) = Job::one_less(job, &mut cx.at) {
        while its.stretch(&mut cx.at) {
            end = end.and(cx.breathe().map_err(|_| Early::Dying))
        }
    }
    end
}
/// The same as a process ends.
pub(crate) fn let_go_at_the_end<S: Sys>(last: &mut LastOut<'_, S>, job: &Ref<Job<S>>) {
    if let Some(mut its) = Job::one_less(job, &mut last.at()) {
        while its.stretch(&mut last.at()) {
            last.pauses()
        }
    }
}

/// A program that has ended, or never was. It goes out of its jobs, one after the other.
struct Leaving<'a, S: Sys> {
    program: &'a Waitable<S>,
    /// Out of the program's list already, and the program is still in the job's.
    next: Option<Listed<S>>,
}
impl<S: Sys> Leaving<'_, S> {
    fn new(program: &Waitable<S>) -> Leaving<'_, S> {
        Leaving {
            program,
            next: None,
        }
    }
    /// One step for one job. It says whether there may be more.
    fn goes_on<H: Level>(&mut self, at: &mut At<'_, H>) -> bool {
        let (Ok(its), Ok(number)) = (self.program.jobs(), self.program.process_number()) else {
            return false;
        };
        if let Some(listed) = self.next.take() {
            let _entry = listed.job.leaves(at, number);
            return true;
        }
        self.next = its.with(at, |its, _| {
            its.is_over = true;
            let first = its.all.starting_at(&Place::FIRST).map(|(place, _)| *place);
            first.and_then(|place| its.all.remove(&place))
        });
        self.next.is_some()
    }
    fn stretch<H: Level>(&mut self, at: &mut At<'_, H>) -> bool {
        (0..IN_ONE_STRETCH.saturating_mul(2)).all(|_| self.goes_on(at))
    }
}
/// A program that never was.
pub(crate) fn leaves<S: Sys>(cx: &mut Cx<'_, S>, program: &Waitable<S>) {
    let mut its = Leaving::new(program);
    while its.stretch(&mut cx.at) {
        // If this thread is ended meanwhile, the others still have to go.
        let (Ok(()) | Err(_)) = cx.breathe();
    }
}
/// A program ends. Whoever hears of that finds it in no job any more.
pub(crate) fn leaves_at_the_end<S: Sys>(last: &mut LastOut<'_, S>, program: &Waitable<S>) {
    if wrong!(AnEndedProgramKeepsItsJobs) {
        return;
    }
    let mut its = Leaving::new(program);
    while its.stretch(&mut last.at()) {
        last.pauses()
    }
}
/// A new program goes into each job of its maker's, but for those that don't want that. Nobody can see it yet. If one of the jobs is closing, its maker is about to end, and the new one never begins.
#[inline(never)]
pub(crate) fn goes_along<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    program: &Ref<Waitable<S>>,
) -> Result<(), Early> {
    let mut from = Place::FIRST;
    loop {
        let its = me.process.object.jobs()?;
        let Some((place, job)) = its.with(&mut cx.at, |its, _| its.from(from)) else {
            return Ok(());
        };
        joins(cx, me, (&job, program, By::ItsMaker))?;
        cx.breathe().map_err(|_| Early::Dying)?;
        from = place.after()
    }
}
#[inline(never)]
fn joins<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    who: (&Ref<Job<S>>, &Ref<Waitable<S>>, By),
) -> Result<(), Early> {
    let its = Joining::new(&mut cx.at, &me.process.session.records, who)?;
    Ok(its.joins(&mut cx.at)?)
}

/// A new handle in the caller's list, for whatever it is. An object that counts its handles hears of it first.
#[inline(never)]
pub(crate) fn adds<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    room: Room<S>,
    object: Object<S>,
    along: GoesAlong,
) -> Result<NtHandle, Early> {
    let counts = if let Object::Job(job) = &object {
        job.one_more(&mut cx.at)?;
        Some(Object::Job(job.clone()))
    } else {
        None
    };
    let its = &me.process.handles;
    let added = its.with(&mut cx.at, |all, _| all.add_marked(room, object, along));
    if let (Err(_), Some(object)) = (&added, counts) {
        let_object_go(cx, object)?
    }
    Ok(added?)
}

type Answers<S> = fn(&mut Cx<'_, S>, &NtThread<S>, &Call) -> Result<(), Early>;
/// The calls that are only for jobs. A function of its own, because a kernel's stack is short.
#[inline(never)]
pub(crate) fn asked<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
    which: NtServiceId,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let all: [(NtServiceId, Answers<S>); 5] = [
        (NtServiceId::MakesJob, make),
        (NtServiceId::LimitsJob, limit),
        (NtServiceId::TellsJob, tell),
        (NtServiceId::JoinsJob, join),
        (NtServiceId::IsInJob, is_in),
    ];
    let its = all.into_iter().find(|(its, _)| *its == which);
    let (_, answers) = its.ok_or(Early::Unwritten)?;
    answers(cx, me, call)
}
/// `CreateJobObjectW`, without a name. It gives back a handle.
fn make<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, _: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let session = &me.process.session;
    let room = Room::new(&mut cx.at, &session.records)?;
    let taken = session.takes(if wrong!(AJobCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let job = Ref::new(&mut cx.at, &me.process.kind.jobs, Job::new(taken))?;
    let handle = adds(cx, me, room, Object::Job(job), GoesAlong::No)?;
    cx.regs().gives([handle.as_u64(), 0]);
    Ok(())
}

/// `SetInformationJobObject` with the extended limits: a job, where the record is, and how long it is. All limits are said at once, so one that is left out has gone.
fn limit<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [job, at, len, _] = call.first;
    let job = me.process.job(&mut cx.at, NtHandle::from_raw(job))?;
    if door::index_of(len) != size_of::<ExtendedLimits>() {
        return Err(NtStatus::STATUS_INFO_LENGTH_MISMATCH.into());
    }
    let from =
        door::range(at, size_of::<ExtendedLimits>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let said: Result<ExtendedLimits, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let said = said.map_err(|why| door::not_copied(cx, why))?;
    let limits = JobLimits::of(said.flags).ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    // Whoever sets a limit must not think that there is one.
    if !limits.are_built() && !wrong!(ALimitIsLeftOut) {
        return Err(Early::Unwritten);
    }
    (job.inside).with(&mut cx.at, |its, _| its.limits = limits);
    Ok(())
}
/// `QueryInformationJobObject`, for the same record. It gives back the limits.
fn tell<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [job, ..] = call.first;
    let job = me.process.job(&mut cx.at, NtHandle::from_raw(job))?;
    let limits = job.limits(&mut cx.at);
    cx.regs().gives([limits.as_u32().into(), 0]);
    Ok(())
}
/// `AssignProcessToJobObject`: a job, and a program. The handle has to be good for both, to end the program and to set its quota.
///
/// **A program of another container can't be put into a job:** nobody has a handle of one. They come from `CreateProcessW`, from the own maker and from `OpenProcess`, and that looks only into the caller's own container.
fn join<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [job, program, ..] = call.first.map(NtHandle::from_raw);
    let job = me.process.job(&mut cx.at, job)?;
    let (program, may) = me.program(&mut cx.at, program)?;
    may.allows(Right::SetsItsQuota)?;
    may.allows(Right::Ends)?;
    joins(cx, me, (&job, &program, By::Asked))
}
/// `IsProcessInJob`: a program, and a job or null for any. It gives back 1 or 0.
fn is_in<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [program, job, ..] = call.first.map(NtHandle::from_raw);
    let (program, may) = me.program(&mut cx.at, program)?;
    may.allows(Right::AsksItsClass)?;
    let is_in = if job.is_null() {
        let its = program.jobs()?;
        let first = its.with(&mut cx.at, |its, _| its.from(Place::FIRST));
        first.is_some()
    } else {
        let job = me.process.job(&mut cx.at, job)?;
        job.has(&mut cx.at, program.process_number()?)
    };
    cx.regs().gives([is_in.into(), 0]);
    Ok(())
}
#[cfg(test)]
mod tests;

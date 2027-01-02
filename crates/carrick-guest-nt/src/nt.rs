//! What the kernel knows of NT: how a program starts, and how it ends.
use crate::{
    budget::{Amount, Budget, NoRecord},
    clock::Face,
    door, exception,
    files::{self, CurrentFolder, File, Folders, TheFolder, news::AllNews},
    handlers::Handlers,
    jobs::{self, Job},
    life::ThreadLife,
    load,
    memory::{Kept, Regions},
    mutexes::{Itself, Known, Session},
    objects::{self, Allows, GoesAlong, Handles, Object, Room},
    pipes::{AllPipes, By, ReadEnd, WriteEnd},
    port::{Port, Promised},
    programs::FoundRoom,
    regs::NtRegs,
    shares::Share,
    sockets::Socket,
    stops::{Question, Starts, Stops},
    tables::Tables,
    threads::{Busy, Ending, ItsMemory, Numbers, ThreadNr},
    timers::{There, Timer},
    turns,
    waits::Waitable,
    watches::Watchers,
};
use carrick_arch::{Arch, UserVa};
use carrick_files::{MemoryTrees, Node};
use carrick_kernel::*;
use carrick_mem::{Bytes, Pool, Pooled, Purse, Ref, Sys, TakeError, as_dyn};
use carrick_net::{Faces, Listeners, Net, Ways};
use carrick_nt_abi::{NtHandle, NtStatus, Opens};
use carrick_nt_payload::Start;
use carrick_nt_user::PriorityClass;
use carrick_sync::{Alerts, At, Drain, Law, Level, Locked, ObjectL, SignalsL, Top};
use carrick_wire::{End, How, PersonalityName, StartError, check, must, wrong};
use core::fmt::Write;

/// Its name in a kernel file and in a launch.
pub const NT: PersonalityName = PersonalityName::of(b"nt");

/// For one kernel.
pub struct Nt<S: Sys> {
    /// [`Personality::audit`] looks whether each has heard what it was asked.
    pub(crate) threads: Pool<NtThread<S>>,
    processes: Pool<NtProcess<S>>,
    pub(crate) waitables: Pool<Waitable<S>>,
    pub(crate) ports: Pool<Port<S>>,
    pub(crate) promised: Pool<Promised<S>>,
    pub(crate) jobs: Pool<Job<S>>,
    pub(crate) sockets: Pool<Socket<S>>,
    /// One for each container with a socket, and the same for the purses.
    pub(crate) networks: Pool<Net<S>>,
    pub(crate) purses: Pool<Purse<S>>,
    pub(crate) faces: Faces<S>,
    pub(crate) listeners: Listeners<S>,
    pub(crate) ways: Ways<S>,
    pub(crate) pipes: AllPipes<S>,
    pub(crate) files: Pool<File<S>>,
    pub(crate) news: AllNews<S>,
    pub(crate) shares: Pool<Share<S>>,
    pub(crate) questions: Pool<Question<S>>,
    /// One for each container.
    pub(crate) sessions: Pool<Session<S>>,
    /// Two for each container.
    pub(crate) budgets: Pool<Budget<S>>,
    pub(crate) known: Pool<Known<S>>,
    pub(crate) numbers: Locked<Numbers<S>, ObjectL, S>,
    /// Each that runs is in a CPU's clock, and [`Personality::audit`] shows it there.
    pub(crate) timers: Pool<Timer<S>>,
    pub(crate) timers_there: Locked<There, ObjectL, S>,
    watchers: Watchers<S>,
    /// One for each container.
    pub(crate) clocks: ClockPages<S, Face>,
    /// One for each container with a folder in which its programs make files.
    pub(crate) trees: MemoryTrees<S>,
    pub(crate) folders: Locked<Folders, ObjectL, S>,
    #[cfg(carrick_planted)]
    pub(crate) first_memory: Locked<TheFolder<S>, ObjectL, S>,
}
impl<S: Sys> Nt<S> {
    #[expect(
        clippy::large_stack_frames,
        reason = "once, before any program runs: a kernel that uses too much of a stack doesn't pass its audit"
    )]
    pub fn new(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        let threads = Pool::listed::<S, _>(at)?;
        let timers = Pool::listed::<S, _>(at)?;
        let watchers = Watchers::new(kinds, at)?;
        let pipes = AllPipes::new(kinds, at)?;
        let clocks = kinds.clock_pages();
        Ok(Self::of(threads, timers, watchers, pipes, clocks))
    }
    /// A function of its own, because each part of it is on the stack before it's in its place.
    #[inline(never)]
    #[expect(
        clippy::large_stack_frames,
        reason = "once, before any program runs: a kernel that uses too much of a stack doesn't pass its audit"
    )]
    fn of(
        threads: Pool<NtThread<S>>,
        timers: Pool<Timer<S>>,
        watchers: Watchers<S>,
        pipes: AllPipes<S>,
        clocks: ClockPages<S, Face>,
    ) -> Self {
        Nt {
            threads,
            processes: const { Pool::new::<S>() },
            waitables: const { Pool::new::<S>() },
            ports: const { Pool::new::<S>() },
            jobs: const { Pool::new::<S>() },
            sockets: const { Pool::new::<S>() },
            networks: const { Pool::new::<S>() },
            purses: const { Pool::new::<S>() },
            faces: Faces::default(),
            listeners: Listeners::default(),
            ways: Ways::default(),
            promised: const { Pool::new::<S>() },
            pipes,
            files: const { Pool::new::<S>() },
            news: const { AllNews::new() },
            shares: const { Pool::new::<S>() },
            questions: const { Pool::new::<S>() },
            sessions: const { Pool::new::<S>() },
            budgets: const { Pool::new::<S>() },
            known: const { Pool::new::<S>() },
            numbers: Locked::new(Numbers::none()),
            timers,
            timers_there: Locked::new(There::NONE),
            watchers,
            clocks,
            trees: const { MemoryTrees::new() },
            folders: Locked::new(Folders::NONE),
            #[cfg(carrick_planted)]
            first_memory: Locked::new(TheFolder::NONE),
        }
    }
    /// What a handle of a program that begins now is for, and its number.
    #[inline(never)]
    pub(crate) fn new_program(
        &'static self,
        at: &mut At<'_, Top>,
        among: &Ref<Budget<S>>,
        class: PriorityClass,
    ) -> Result<(Ref<Waitable<S>>, ThreadNr), NoRecord> {
        let taken = Budget::takes(
            among,
            if wrong!(AProgramCountsForNobody) {
                Amount::NONE
            } else {
                Amount::ONE
            },
        )?;
        let (number, share) = self.new_number(at)?;
        let object = Waitable::process(number, share, class, taken);
        let object = Ref::new(at, &self.waitables, object)?;
        Ok((object, number))
    }
    /// It has no thread yet. A function of its own, because each part of it is on the stack before it's in its place.
    #[inline(never)]
    fn new_process(
        &'static self,
        at: &mut At<'_, Top>,
        has: BeginsWith<S>,
    ) -> Result<Ref<NtProcess<S>>, NoRecord> {
        let makers = has.maker.as_ref().and_then(|its| its.class(at).ok());
        let class = PriorityClass::of_a_new_program(makers);
        let (object, number) = self.new_program(at, &has.session.records, class)?;
        let process = NtProcess {
            kind: self,
            object,
            number,
            handles: Locked::new(Handles::none()),
            handlers: Locked::new(Handlers::none()),
            tables: Locked::new(Tables::none()),
            regions: Kept::new(has.session.records.clone()),
            ending: Locked::new(Ending::NOT_YET),
            busy: Locked::new(Busy::FIRST),
            turn: turns::new(at, &self.waitables, &has.session)?,
            clock: has.clock,
            session: has.session,
            maker: has.maker,
            image: has.image,
            memory: Locked::new(has.memory),
            folder: Locked::new(CurrentFolder::FIRST),
            moved: Locked::new(Moved::default()),
            exceptions: has.exceptions,
            file: has.file,
        };
        Ok(Ref::new(at, &self.processes, process)?)
    }
    /// A program with its first thread, whoever starts it. It gets `its` handles last. If there is no room for it, they are still there, so the caller can give them back in portions.
    pub(crate) fn begins(
        &'static self,
        at: &mut At<'_, Top>,
        has: BeginsWith<S>,
        its: &mut Handles<S>,
    ) -> Result<Begun<S>, NoRecord>
    where
        <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
    {
        let (process, thread) = self.with_a_thread(at, has, its)?;
        Ok(Begun {
            process: process.clone(),
            thread: thread.object.clone(),
            roles: Roles {
                process: as_dyn!(process, dyn ProcessRole<S>),
                thread: as_dyn!(thread, dyn ThreadRole<S>),
            },
        })
    }
    pub(crate) fn with_a_thread(
        &'static self,
        at: &mut At<'_, Top>,
        has: BeginsWith<S>,
        its: &mut Handles<S>,
    ) -> Result<WithAThread<S>, NoRecord> {
        if wrong!(TheHandlesGoAtOnce) {
            drop(core::mem::replace(its, Handles::none()))
        }
        let starts = has.starts;
        let process = self.new_process(at, has)?;
        let (object, number) =
            self.new_thread(at, starts, &process.object, &process.session.records)?;
        let thread = NtThread {
            process: process.clone(),
            object,
            number,
            memory: None,
            #[cfg(carrick_planted)]
            maker: None,
        };
        let thread = Ref::new(at, &self.threads, thread)?;
        // Nobody else knows the program yet.
        (process.handles).with(at, |all, _| core::mem::swap(all, its));
        Ok((process, thread))
    }
    /// Its timers wait, each in a CPU's clock.
    pub(crate) fn shows(&self, idle: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        idle.each(&self.timers, |timer, idle| timer.shows(idle))
    }
}
/// What a program has when it begins, and doesn't get from its list of parts. A program that starts another one never says any of this itself.
pub(crate) struct BeginsWith<S: Sys> {
    /// These two belong to its container.
    pub(crate) clock: ClockMemory<S, Face>,
    pub(crate) session: Ref<Session<S>>,
    /// The program that starts it, unless somebody outside of the machine does.
    pub(crate) maker: Option<Ref<Waitable<S>>>,
    pub(crate) image: Option<Node<S>>,
    /// Its maker's, too.
    pub(crate) memory: TheFolder<S>,
    pub(crate) exceptions: UserVa,
    /// Its own handle of the file that it reads itself, or null: all of it is in its list. The first program gets one only as it loads ([`files::opens_the_first`]).
    pub(crate) file: NtHandle,
    /// When its first thread takes its first step.
    pub(crate) starts: Starts,
}
type WithAThread<S> = (Ref<NtProcess<S>>, Ref<NtThread<S>>);
/// A program that nobody can see yet.
pub(crate) struct Begun<S: Sys> {
    pub(crate) process: Ref<NtProcess<S>>,
    pub(crate) thread: Ref<Waitable<S>>,
    pub(crate) roles: Roles<S>,
}
impl<S: Sys> Named for Nt<S> {
    const NAME: PersonalityName = NT;
}
impl<S: Sys> Linked<S> for Nt<S>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    fn make(kinds: &Kinds<S>, at: &mut At<'_, Top>) -> Result<Self, TakeError> {
        Nt::new(kinds, at)
    }
}
impl<S: Sys> Personality<S> for Nt<S>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    /// Only the head of the payload is looked at here. Its thread reads all of it, and others get a turn meanwhile.
    fn admit(
        &'static self,
        at: &mut At<'_, Top>,
        what: &Launch<S>,
    ) -> Result<Roles<S>, StartError> {
        let start = Start::of(&what.payload).ok_or(StartError::BadProgram)?;
        let session = Session::new(self, at)?;
        let mut its = first_handles(at, what, &session.records)?;
        let has = BeginsWith {
            clock: self.clocks.new_page(at)?,
            session,
            maker: None,
            image: what.image.and_then(|image| Node::root_of(image).ok()),
            memory: TheFolder::NONE,
            exceptions: start.exceptions,
            file: NtHandle::NULL,
            starts: Starts::AtOnce,
        };
        Ok(self.begins(at, has, &mut its)?.roles)
    }
    fn audit(&self, idle: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        idle.each(&self.threads, |thread, idle| {
            thread.stops().has_heard(&mut idle.at())
        })?;
        self.pipes.going.operations.audit(idle)?;
        self.shows(idle)
    }
}

/// What a program has from its first step on: its input, its output, and one for errors. All three go along to a program that it starts
/// (`pipe_handles.json`).
#[inline(never)]
fn first_handles<S: Sys>(
    at: &mut At<'_, Top>,
    what: &Launch<S>,
    among: &Ref<Budget<S>>,
) -> Result<Handles<S>, StartError> {
    let [input, out, error] = what.stdio.clone();
    let mut handles = Handles::none();
    for (object, its) in [
        (Object::Input(input), NtHandle::FIRST_INPUT),
        (Object::Output(out), NtHandle::FIRST_OUTPUT),
        (Object::Output(error), NtHandle::FIRST_ERROR),
    ] {
        let added = handles.add_marked(Room::new(at, among)?, object, GoesAlong::Yes);
        check(added == Ok(its), "a program begins with other handles");
    }
    Ok(handles)
}

pub(crate) struct NtThread<S: Sys> {
    pub(crate) process: Ref<NtProcess<S>>,
    /// What a handle of it is for.
    pub(crate) object: Ref<Waitable<S>>,
    pub(crate) number: ThreadNr,
    /// Its stack and its block, which go with it. The first thread's belong to the program.
    pub(crate) memory: Option<ItsMemory>,
    /// Who has made it, for a mistake that waits for them to end.
    #[cfg(carrick_planted)]
    pub(crate) maker: Option<Ref<Waitable<S>>>,
}
impl<S: Sys> NtThread<S> {
    /// How others stop it, and ask it.
    pub(crate) fn stops(&self) -> &Stops<S> {
        &self.itself().stops
    }
    /// How a pipe knows this handle from another program's with the same number.
    pub(crate) fn by(&self, handle: NtHandle) -> By {
        By {
            program: self.process.number,
            handle,
        }
    }
    /// Those who sleep on an address.
    pub(crate) fn watchers(&self) -> &Watchers<S> {
        &self.process.kind.watchers
    }
    /// As somebody who waits, and who has mutexes.
    pub(crate) fn itself(&self) -> &Itself<S> {
        must(self.object.itself().ok(), "a thread's object is a thread's")
    }
    /// A program, and what this handle is good for. The program knows itself as the handle -1.
    pub(crate) fn program(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<(Ref<Waitable<S>>, Allows), NtStatus> {
        if handle == NtHandle::CURRENT_PROCESS {
            return Ok((self.process.object.clone(), Allows::ALL));
        }
        if handle == NtHandle::CURRENT_THREAD {
            return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH);
        }
        match self.process.handles.with(at, |all, _| all.get(handle))? {
            Object::Process(its, may) => Ok((its, may)),
            Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Thread(..)
            | Object::Port(_)
            | Object::Socket(_)
            | Object::Job(_)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// A thread, and what this handle is good for. It knows itself as the handle -2.
    pub(crate) fn thread(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<(Ref<Waitable<S>>, Allows), NtStatus> {
        if handle == NtHandle::CURRENT_THREAD {
            return Ok((self.object.clone(), Allows::ALL));
        }
        match self.process.handles.with(at, |all, _| all.get(handle))? {
            Object::Thread(its, may) => Ok((its, may)),
            Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Port(_)
            | Object::Socket(_)
            | Object::Job(_)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// Something that it can wait for. It knows itself as the handle -2, and its program as -1.
    pub(crate) fn waitable(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Ref<Waitable<S>>, NtStatus> {
        if handle == NtHandle::CURRENT_THREAD {
            return Ok(self.object.clone());
        }
        if handle == NtHandle::CURRENT_PROCESS {
            return Ok(self.process.object.clone());
        }
        match self.process.handles.with(at, |all, _| all.get(handle))? {
            Object::Waitable(its, _) | Object::Process(its, _) | Object::Thread(its, _) => Ok(its),
            Object::Input(_)
            | Object::Output(_)
            | Object::Port(_)
            | Object::Socket(_)
            | Object::Job(_)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
}
impl<S: Sys> Pooled for NtThread<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> ThreadRole<S> for NtThread<S>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    /// Later threads are known as soon as they are there.
    fn begins(&self, cx: &mut Cx<'_, S>) {
        let thread = cx.thread();
        if !wrong!(TheFirstThreadIsUnknown) {
            self.stops().runs(&mut cx.at, thread)
        }
    }
    fn load(&self, cx: &mut Cx<'_, S>, payload: &Bytes<S>) -> Result<(), StartError> {
        let kernel = cx.kernel();
        let NtProcess {
            regions,
            clock,
            image,
            object,
            session,
            ..
        } = &*self.process;
        let process = cx.process().clone();
        if let Some(code) = object.begins(&mut cx.at, kernel, process) {
            // Somebody has ended it before it was there. It goes on for as long as any other program that hears of its end.
            let how = How::Exited;
            let code = code.as_u32();
            cx.process().end_as(&mut cx.at, End { how, code })
        }
        let life = ThreadLife::of(kernel, cx.thread().clone());
        (self.itself().life).with(&mut cx.at, |its, _| *its = life);
        let room = FoundRoom::new(&mut cx.at)?;
        // A program that another one has started finds what that one has made.
        if let (None, Some(root)) = (&self.process.maker, image) {
            self.process.grows(cx, root)?
        }
        let its_file = match (&self.process.maker, image) {
            (None, Some(root)) => files::opens_the_first(cx, self, root)?,
            _ => self.process.file,
        };
        let begins = (self.number, its_file);
        load::load(cx, (payload, image.as_ref()), regions, begins, clock)?;
        // Its last thread takes it out again, and that is this one or a later one.
        let its = object.clone();
        (session.programs).with(&mut cx.at, |all, _| {
            all.comes(room, self.process.number, its)
        });
        Ok(())
    }
    fn syscall(&self, cx: &mut Cx<'_, S>, _: u16) {
        door::enter(cx, self)
    }
    /// The program hears of it, and it decides.
    fn trouble(&self, cx: &mut Cx<'_, S>, t: Trouble) {
        exception::hear(cx, t, self.process.exceptions)
    }
    /// Somebody stops it, or asks it something. If it's killed meanwhile, the kernel finds that out by itself.
    fn attention(&self, cx: &mut Cx<'_, S>, _: Alerts) {
        let (Ok(()) | Err(_)) = self.stops().looks(cx);
    }
    /// **Only here does anybody hear that a thread has ended.** It has already said so in its process. So if whoever hears it ends too, that one
    /// is the later one, and its code is the process's.
    ///
    /// Its mutexes are free before that, so whoever hears of its end finds them.
    fn ending(&self, exiting: &mut Exiting<'_, S>) {
        let itself = self.itself();
        for nth in 1usize.. {
            if !itself.leaves_one(&mut exiting.at()) {
                break;
            }
            if nth.is_multiple_of(IN_ONE_STRETCH) {
                exiting.pauses()
            }
        }
        let owns = itself.owns_nothing(&mut exiting.at());
        itself.stops.has_ended(&mut exiting.at());
        // Whoever hears of the end below finds it here already.
        let used = itself.used(&mut exiting.at());
        let _thread = (itself.life).with(&mut exiting.at(), |its, _| its.ends(used));
        self.object.has_ended(&mut exiting.at(), owns)
    }
}
/// So many handles, names, mutexes, handlers, tables or regions of an ended process go before others get a turn.
const IN_ONE_STRETCH: usize = 64;
pub(crate) struct NtProcess<S: Sys> {
    pub(crate) kind: &'static Nt<S>,
    /// What a handle of it is for. It has the number, and stays for as long as anybody has a handle.
    pub(crate) object: Ref<Waitable<S>>,
    pub(crate) number: ThreadNr,
    /// Its level comes before that of the threads of a process, because a new thread gets its handle in the hold in which it comes.
    pub(crate) handles: Locked<Handles<S>, SignalsL, S>,
    pub(crate) handlers: Locked<Handlers<S>, ObjectL, S>,
    /// Where the code is that it has written itself.
    pub(crate) tables: Locked<Tables<S>, ObjectL, S>,
    /// Which addresses belong together. Nobody changes them but in a change of its space.
    pub(crate) regions: Kept<S>,
    /// Its container's page with the time.
    pub(crate) clock: ClockMemory<S, Face>,
    /// All programs of its container have the same one.
    pub(crate) session: Ref<Session<S>>,
    /// It keeps the number of whoever has started this one, so no later program is taken for it.
    pub(crate) maker: Option<Ref<Waitable<S>>>,
    pub(crate) ending: Locked<Ending, ObjectL, S>,
    pub(crate) busy: Locked<Busy, ObjectL, S>,
    /// A mutex. Whoever has it may hear that a thread or the program begins or ends ([`turns`]).
    pub(crate) turn: Ref<Waitable<S>>,
    /// The root of the image that came along.
    pub(crate) image: Option<Node<S>>,
    /// The folder in which its container makes files.
    pub(crate) memory: Locked<TheFolder<S>, ObjectL, S>,
    pub(crate) folder: Locked<CurrentFolder, ObjectL, S>,
    /// What it has read and written until now.
    pub(crate) moved: Locked<Moved, ObjectL, S>,
    /// Where its threads go on after a failed instruction: in our `ntdll`.
    pub(crate) exceptions: UserVa,
    /// The handle with which its first thread begins, or null. Nobody asks later what has become of it.
    pub(crate) file: NtHandle,
}
/// How often a process has read and written, and how many bytes that was. A call that has said no doesn't count.
///
/// Bare: counts.
#[derive(Clone, Copy, Default)]
pub(crate) struct Moved {
    pub(crate) reads: u64,
    pub(crate) writes: u64,
    pub(crate) read: u64,
    pub(crate) written: u64,
}
impl Law for Moved {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl Moved {
    /// One read is done.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn has_read(&mut self, bytes: usize) {
        if !wrong!(AReadIsNoWork) {
            self.reads = self.reads.saturating_add(1)
        }
        self.read = self.read.saturating_add(bytes as u64);
    }
    /// One write is done.
    ///
    /// Bare: a count of bytes.
    pub(crate) fn has_written(&mut self, bytes: usize) {
        if !wrong!(AWriteIsNoWork) {
            self.writes = self.writes.saturating_add(1)
        }
        self.written = self.written.saturating_add(bytes as u64);
    }
}
pub(crate) enum Readable<S: Sys> {
    /// `None` is an input where nothing ever comes.
    Input(Option<Ref<Stream<S>>>),
    File(Ref<File<S>>),
    Pipe(Ref<ReadEnd<S>>),
}
pub(crate) enum Writable<S: Sys> {
    /// `None` is an output that nobody wants.
    Output(Option<Ref<Stream<S>>>),
    File(Ref<File<S>>),
    Pipe(Ref<WriteEnd<S>>),
}
impl<S: Sys> NtProcess<S> {
    pub(crate) fn ending(&self, at: &mut At<'_, Top>) -> Ending {
        self.ending.with(at, |its, _| *its)
    }
    /// What a program can write to.
    pub(crate) fn writable(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Writable<S>, NtStatus> {
        match self.handles.with(at, |all, _| all.get(handle)) {
            Ok(Object::Output(out)) => Ok(Writable::Output(out)),
            Ok(Object::WriteEnd(end)) => Ok(Writable::Pipe(end)),
            Ok(Object::File(its)) => Ok(Writable::File(its)),
            Ok(Object::Named(its)) => match its.writes() {
                Some(_) if its.listens(at) => Err(NtStatus::STATUS_PIPE_LISTENING),
                Some(end) => Ok(Writable::Pipe(end.clone())),
                None => Err(NtStatus::STATUS_ACCESS_DENIED),
            },
            Ok(Object::Nothing(how)) if how.has(Opens::TO_WRITE) => Ok(Writable::Output(None)),
            _ if wrong!(EveryHandleIsTheOutput) && handle != NtHandle::FIRST_OUTPUT => {
                self.writable(at, NtHandle::FIRST_OUTPUT)
            }
            // Real Windows Server 2025 returns `STATUS_ACCESS_DENIED` when writing to the input handle
            // (`write_edges.json`, `write_to_pipes.json`).
            Ok(Object::Input(_) | Object::Nothing(_) | Object::ReadEnd(_)) => {
                Err(NtStatus::STATUS_ACCESS_DENIED)
            }
            Ok(
                Object::Waitable(..)
                | Object::Process(..)
                | Object::Thread(..)
                | Object::Port(_)
                | Object::Socket(_)
                | Object::Job(_),
            ) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
            Err(why) => Err(why),
        }
    }
    /// What a program can read.
    pub(crate) fn readable(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Readable<S>, NtStatus> {
        match self.handles.with(at, |all, _| all.get(handle))? {
            Object::Input(its) => Ok(Readable::Input(its)),
            Object::File(its) => Ok(Readable::File(its)),
            Object::ReadEnd(its) => Ok(Readable::Pipe(its)),
            Object::Named(its) => match its.reads() {
                Some(_) if its.listens(at) => Err(NtStatus::STATUS_PIPE_LISTENING),
                Some(end) => Ok(Readable::Pipe(end.clone())),
                None => Err(NtStatus::STATUS_ACCESS_DENIED),
            },
            Object::Nothing(how) if how.has(Opens::TO_READ) || wrong!(ANulForWritingIsRead) => {
                Ok(Readable::Input(None))
            }
            Object::Output(_) | Object::Nothing(_) | Object::WriteEnd(_) => {
                Err(NtStatus::STATUS_ACCESS_DENIED)
            }
            Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::Port(_)
            | Object::Socket(_)
            | Object::Job(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    pub(crate) fn port(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Ref<Port<S>>, NtStatus> {
        match self.handles.with(at, |all, _| all.get(handle))? {
            Object::Port(its) => Ok(its),
            Object::Job(_)
            | Object::Socket(_)
            | Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    pub(crate) fn job(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Ref<Job<S>>, NtStatus> {
        match self.handles.with(at, |all, _| all.get(handle))? {
            Object::Job(its) => Ok(its),
            Object::Socket(_)
            | Object::Port(_)
            | Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    pub(crate) fn socket(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Ref<Socket<S>>, NtStatus> {
        match self.handles.with(at, |all, _| all.get(handle))? {
            Object::Socket(its) => Ok(its),
            Object::Port(_)
            | Object::Job(_)
            | Object::Input(_)
            | Object::Output(_)
            | Object::Waitable(..)
            | Object::Process(..)
            | Object::Thread(..)
            | Object::File(_)
            | Object::Nothing(_)
            | Object::ReadEnd(_)
            | Object::WriteEnd(_)
            | Object::Named(_) => Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH),
        }
    }
    /// From now on it's nobody's handle. What it was for may still have others.
    pub(crate) fn takes_back(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Object<S>, NtStatus> {
        self.handles.with(at, |all, _| all.take(handle))
    }
}
impl<S: Sys> Pooled for NtProcess<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
/// What whoever asks for the program's code hears. The core gives a code only if the program has ended by itself. Any other end has 0 there, which would say that all went well.
fn heard_as(end: End) -> NtStatus {
    match end.how {
        How::Exited | How::Faulted => NtStatus::from_raw(end.code),
        How::OutOfMemory | How::Killed if wrong!(AnyEndCanBeAGoodOne) => NtStatus::STATUS_SUCCESS,
        How::OutOfMemory => NtStatus::STATUS_NO_MEMORY,
        // All programs of its container go with it, so mostly nobody is left to ask.
        How::Killed => NtStatus::STATUS_UNSUCCESSFUL,
    }
}
/// What an ended process still has goes, and others get their turn.
fn go<S: Sys>(last: &mut LastOut<'_, S>, all: impl Iterator) {
    for (nth, _) in all.enumerate() {
        if nth % IN_ONE_STRETCH == IN_ONE_STRETCH - 1 {
            last.pauses()
        }
    }
}
impl<S: Sys> ProcessRole<S> for NtProcess<S> {
    /// Whoever hears that the program is over finds nothing of it any more, such as an open end of a pipe (`child_rules.json`).
    fn ending(&self, last: &mut LastOut<'_, S>, end: End) {
        let code = heard_as(end);
        let its = self.handles.with(&mut last.at(), |its, _| {
            core::mem::replace(its, Handles::none())
        });
        if wrong!(AHandleIsKept) {
            #[expect(clippy::mem_forget, reason = "that's the mistake")]
            core::mem::forget(its);
        } else {
            for (nth, held) in its.apart().enumerate() {
                objects::let_go_at_the_end(last, self.number, held.object);
                if nth % IN_ONE_STRETCH == IN_ONE_STRETCH - 1 {
                    last.pauses()
                }
            }
        }
        jobs::leaves_at_the_end(last, &self.object);
        let its = (self.handlers).with(&mut last.at(), |its, _| {
            core::mem::replace(its, Handlers::none())
        });
        go(last, its.apart());
        let its = (self.tables).with(&mut last.at(), |its, _| {
            core::mem::replace(its, Tables::none())
        });
        go(last, its.apart());
        let its = (self.regions).with(&mut last.at(), |its, _| {
            core::mem::replace(its, Regions::none())
        });
        go(last, its.apart());
        self.lets_go_of_its_memory(&mut last.at());
        // Whoever hears that it's over can't open it any more.
        let _found = (self.session.programs).with(&mut last.at(), |all, _| all.goes(self.number));
        // What this thread still does counts for nobody.
        let used = last.spent().usage;
        if wrong!(AnEndIsToldBeforeThePipes) {
            self.object.is_over(&mut last.at(), code, used);
            // Whoever hears of it has time to look. Without that nobody would notice for certain: this CPU closes what is on its list as soon as
            // the kernel is through with this thread, and that takes less time than another CPU needs to wake up and read.
            for _ in 0..200_000 {
                core::hint::spin_loop()
            }
            return;
        }
        // Whoever lets go of the last handle of a pipe has only noted that on this CPU's list. The pipe is closed here.
        S::drains(&mut last.at());
        self.object.is_over(&mut last.at(), code, used)
    }
    fn clock_page(&self) -> Option<Ref<ClockPage<S>>> {
        (!wrong!(TheClockStands)).then(|| self.clock.page())
    }
    /// It can't be asked, only killed. NT would start a new thread in the process for it, and the kernel starts none by itself yet.
    fn ask(&self, _: &mut At<'_, Top>, _: Ask) {}
    fn oom_weight(&self) -> u8 {
        1
    }
    fn audit(&self, _: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        Ok(())
    }
    fn describe(&self, out: &mut StallReport) {
        // A report that is full has no room to say so.
        let (Ok(()) | Err(_)) = out.write_str("an NT process");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program's own code is what it says, also 0. If anybody else has ended it, the core has 0 there, and nobody may take that for a good end.
    #[test]
    fn only_a_program_says_that_it_ended_well() {
        let heard = |how, code| heard_as(End { how, code }).as_u32();
        for code in [0, 1, 0xc000_0005] {
            assert_eq!(heard(How::Exited, code), code);
            assert_eq!(heard(How::Faulted, code), code);
        }
        for (how, number) in [(How::OutOfMemory, 0xc000_0017), (How::Killed, 0xc000_0001)] {
            assert_eq!(heard(how, 0), number, "{how:?}: it looks like a good end");
        }
    }
}
